use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

use adler2::Adler32;
use crc32fast::Hasher as Crc32;
use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};

use crate::{ByteView, DocumentError};

const DIGEST_CHUNK_SIZE: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DigestAlgorithm {
    Crc32,
    Adler32,
    Md5,
    Sha1,
    Sha256,
    Sha512,
}

impl DigestAlgorithm {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Crc32 => "CRC32",
            Self::Adler32 => "Adler32",
            Self::Md5 => "MD5",
            Self::Sha1 => "SHA1",
            Self::Sha256 => "SHA256",
            Self::Sha512 => "SHA512",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigestResult {
    pub algorithm: &'static str,
    pub hex: String,
}

pub fn digest_document<V: ByteView + ?Sized>(
    document: &V,
    range: Range<u64>,
    algorithm: DigestAlgorithm,
) -> Result<DigestResult, DocumentError> {
    digest_document_cancellable(document, range, algorithm, None)
}

pub fn digest_document_cancellable<V: ByteView + ?Sized>(
    document: &V,
    range: Range<u64>,
    algorithm: DigestAlgorithm,
    cancellation: Option<&AtomicBool>,
) -> Result<DigestResult, DocumentError> {
    digest_with_progress(document, range, algorithm, cancellation, |_, _| {})
}

pub fn digest_with_progress<V: ByteView + ?Sized>(
    document: &V,
    range: Range<u64>,
    algorithm: DigestAlgorithm,
    cancellation: Option<&AtomicBool>,
    mut progress: impl FnMut(u64, u64),
) -> Result<DigestResult, DocumentError> {
    let hex = match algorithm {
        DigestAlgorithm::Crc32 => {
            let mut hasher = Crc32::new();
            for_each_range_chunk(document, range, cancellation, &mut progress, |chunk| {
                hasher.update(chunk)
            })?;
            format!("{:08x}", hasher.finalize())
        }
        DigestAlgorithm::Adler32 => {
            let mut hasher = Adler32::new();
            for_each_range_chunk(document, range, cancellation, &mut progress, |chunk| {
                hasher.write_slice(chunk)
            })?;
            format!("{:08x}", hasher.checksum())
        }
        DigestAlgorithm::Md5 => digest_hex::<Md5, _>(document, range, cancellation, &mut progress)?,
        DigestAlgorithm::Sha1 => {
            digest_hex::<Sha1, _>(document, range, cancellation, &mut progress)?
        }
        DigestAlgorithm::Sha256 => {
            digest_hex::<Sha256, _>(document, range, cancellation, &mut progress)?
        }
        DigestAlgorithm::Sha512 => {
            digest_hex::<Sha512, _>(document, range, cancellation, &mut progress)?
        }
    };

    Ok(DigestResult {
        algorithm: algorithm.name(),
        hex,
    })
}

fn digest_hex<D: Digest + Default, V: ByteView + ?Sized>(
    document: &V,
    range: Range<u64>,
    cancellation: Option<&AtomicBool>,
    mut progress: &mut dyn FnMut(u64, u64),
) -> Result<String, DocumentError> {
    let mut hasher = D::new();
    for_each_range_chunk(document, range, cancellation, &mut progress, |chunk| {
        hasher.update(chunk)
    })?;
    let bytes = hasher.finalize();
    let mut hex = String::with_capacity(bytes.len() * 2);
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    for byte in bytes {
        hex.push(DIGITS[(byte >> 4) as usize] as char);
        hex.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    Ok(hex)
}

fn for_each_range_chunk<V: ByteView + ?Sized>(
    document: &V,
    range: Range<u64>,
    cancellation: Option<&AtomicBool>,
    progress: &mut dyn FnMut(u64, u64),
    mut consume: impl FnMut(&[u8]),
) -> Result<(), DocumentError> {
    if range.start > range.end || range.end > document.len() {
        return Err(DocumentError::OutOfBounds);
    }
    let mut buffer = vec![0_u8; DIGEST_CHUNK_SIZE];
    let mut offset = range.start;
    let total = range.end - range.start;
    progress(0, total);
    while offset < range.end {
        if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(DocumentError::Cancelled);
        }
        let count = (range.end - offset).min(DIGEST_CHUNK_SIZE as u64) as usize;
        let read = document.read_into(offset, &mut buffer[..count])?;
        if read != count {
            return Err(DocumentError::OutOfBounds);
        }
        consume(&buffer[..read]);
        offset += read as u64;
        progress(offset - range.start, total);
    }
    Ok(())
}
