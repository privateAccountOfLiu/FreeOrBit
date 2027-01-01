use std::sync::Arc;

use crate::{Document, DocumentError, MemorySource};

use super::{
    ParseLimits, StructureAnalysis, StructureFormat, builtins,
    formats::{
        parse_gif, parse_jpeg, parse_mp3, parse_mp4, parse_pdf, parse_pe, parse_webp, parse_zip,
    },
};

const DETECTION_PREFIX: u64 = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchStrength {
    Extension,
    Weak,
    Strong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinTemplateRegistration {
    pub format: StructureFormat,
    pub id: &'static str,
    pub name: &'static str,
    pub schema_version: u32,
    pub priority: i32,
    pub extensions: &'static [&'static str],
}

type Parser = fn(&Document, ParseLimits) -> StructureAnalysis;
type Probe = fn(&[u8]) -> Option<MatchStrength>;

struct Registration {
    public: BuiltinTemplateRegistration,
    probe: Probe,
    parser: Parser,
}

const fn registration(
    format: StructureFormat,
    id: &'static str,
    name: &'static str,
    priority: i32,
    extensions: &'static [&'static str],
    probe: Probe,
    parser: Parser,
) -> Registration {
    Registration {
        public: BuiltinTemplateRegistration {
            format,
            id,
            name,
            schema_version: 1,
            priority,
            extensions,
        },
        probe,
        parser,
    }
}

static REGISTRY: &[Registration] = &[
    registration(
        StructureFormat::Pe,
        "builtin.pe.headers",
        "PE Headers",
        100,
        &["exe", "dll"],
        probe_pe,
        parse_pe,
    ),
    registration(
        StructureFormat::Png,
        "builtin.png_ihdr",
        "PNG IHDR",
        110,
        &["png"],
        probe_png_ihdr,
        builtins::parse_png,
    ),
    registration(
        StructureFormat::Png,
        "builtin.png",
        "PNG",
        100,
        &["png"],
        probe_png,
        builtins::parse_png,
    ),
    registration(
        StructureFormat::Jpeg,
        "builtin.jpeg.header",
        "JPEG Header",
        90,
        &["jpg", "jpeg", "jpe"],
        probe_jpeg,
        parse_jpeg,
    ),
    registration(
        StructureFormat::Gif,
        "builtin.gif.header",
        "GIF Header",
        90,
        &["gif"],
        probe_gif,
        parse_gif,
    ),
    registration(
        StructureFormat::WebP,
        "builtin.webp.header",
        "WebP Header",
        90,
        &["webp"],
        probe_webp,
        parse_webp,
    ),
    registration(
        StructureFormat::Zip,
        "builtin.zip.local_header",
        "ZIP Local File Header",
        90,
        &["zip", "jar", "apk"],
        probe_zip,
        parse_zip,
    ),
    registration(
        StructureFormat::Pdf,
        "builtin.pdf.header",
        "PDF Header",
        90,
        &["pdf"],
        probe_pdf,
        parse_pdf,
    ),
    registration(
        StructureFormat::Mp4,
        "builtin.mp4.ftyp",
        "ISO Base Media File Type Box",
        90,
        &["mp4", "m4v", "mov"],
        probe_mp4,
        parse_mp4,
    ),
    registration(
        StructureFormat::Mp3,
        "builtin.mp3.header",
        "MP3 Header",
        80,
        &["mp3"],
        probe_mp3,
        parse_mp3,
    ),
];

pub fn builtin_template_registrations() -> Vec<BuiltinTemplateRegistration> {
    REGISTRY.iter().map(|entry| entry.public).collect()
}

pub fn identify_structure(data: &[u8]) -> StructureFormat {
    detect(data, None)
        .map(|(entry, _)| entry.public.format)
        .unwrap_or(StructureFormat::Unknown)
}

pub fn detect_builtin_structure(
    document: &Document,
) -> Result<Option<(BuiltinTemplateRegistration, MatchStrength)>, DocumentError> {
    let prefix = document.read(0, document.len().min(DETECTION_PREFIX) as usize)?;
    Ok(detect(&prefix, document.path()).map(|(entry, strength)| (entry.public, strength)))
}

pub fn parse_structure(data: &[u8]) -> StructureAnalysis {
    let document = Document::new(Arc::new(MemorySource::new(data.to_vec())));
    parse_document_structure(&document).expect("memory document reads cannot fail")
}

pub fn parse_document_structure(document: &Document) -> Result<StructureAnalysis, DocumentError> {
    let prefix = document.read(0, document.len().min(DETECTION_PREFIX) as usize)?;
    Ok(match detect(&prefix, document.path()) {
        Some((entry, _)) => (entry.parser)(document, ParseLimits::default()),
        None => builtins::parse_unknown(document),
    })
}

fn detect(
    prefix: &[u8],
    path: Option<&std::path::Path>,
) -> Option<(&'static Registration, MatchStrength)> {
    REGISTRY
        .iter()
        .filter_map(|entry| {
            let strength = (entry.probe)(prefix).or_else(|| {
                path.and_then(std::path::Path::extension)
                    .and_then(|extension| extension.to_str())
                    .filter(|extension| {
                        entry
                            .public
                            .extensions
                            .iter()
                            .any(|candidate| extension.eq_ignore_ascii_case(candidate))
                    })
                    .map(|_| MatchStrength::Extension)
            })?;
            Some((entry, strength))
        })
        .max_by(|(left, left_strength), (right, right_strength)| {
            left_strength
                .cmp(right_strength)
                .then_with(|| left.public.priority.cmp(&right.public.priority))
                .then_with(|| right.public.id.cmp(left.public.id))
        })
}

fn probe_pe(data: &[u8]) -> Option<MatchStrength> {
    data.starts_with(b"MZ").then_some(MatchStrength::Strong)
}
fn probe_png(data: &[u8]) -> Option<MatchStrength> {
    data.starts_with(builtins::PNG_SIGNATURE)
        .then_some(MatchStrength::Strong)
}
fn probe_png_ihdr(data: &[u8]) -> Option<MatchStrength> {
    (data.starts_with(builtins::PNG_SIGNATURE) && data.get(12..16) == Some(b"IHDR"))
        .then_some(MatchStrength::Strong)
}
fn probe_jpeg(data: &[u8]) -> Option<MatchStrength> {
    data.starts_with(&[0xff, 0xd8])
        .then_some(MatchStrength::Strong)
}
fn probe_gif(data: &[u8]) -> Option<MatchStrength> {
    matches!(data.get(..6), Some(b"GIF87a" | b"GIF89a")).then_some(MatchStrength::Strong)
}
fn probe_webp(data: &[u8]) -> Option<MatchStrength> {
    (data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP")).then_some(MatchStrength::Strong)
}
fn probe_zip(data: &[u8]) -> Option<MatchStrength> {
    data.starts_with(b"PK\x03\x04")
        .then_some(MatchStrength::Strong)
}
fn probe_pdf(data: &[u8]) -> Option<MatchStrength> {
    data.starts_with(b"%PDF-").then_some(MatchStrength::Strong)
}
fn probe_mp4(data: &[u8]) -> Option<MatchStrength> {
    if data.get(4..8) != Some(b"ftyp") {
        return None;
    }
    let size = data
        .get(..4)
        .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
        .map(u32::from_be_bytes)?;
    let reasonable = if size == 1 {
        data.get(8..16)
            .and_then(|bytes| <[u8; 8]>::try_from(bytes).ok())
            .map(u64::from_be_bytes)
            .is_some_and(|extended| extended >= 24)
    } else {
        size >= 16
    };
    reasonable.then_some(MatchStrength::Strong)
}
fn probe_mp3(data: &[u8]) -> Option<MatchStrength> {
    if data.starts_with(b"ID3") {
        Some(MatchStrength::Strong)
    } else if valid_mpeg_audio_header(data) {
        Some(MatchStrength::Weak)
    } else {
        None
    }
}

fn valid_mpeg_audio_header(data: &[u8]) -> bool {
    if data.len() < 4 || data[0] != 0xff || data[1] & 0xe0 != 0xe0 {
        return false;
    }
    let version = (data[1] >> 3) & 0x03;
    let layer = (data[1] >> 1) & 0x03;
    let bitrate = data[2] >> 4;
    let sample_rate = (data[2] >> 2) & 0x03;
    version != 0x01 && layer != 0 && bitrate != 0 && bitrate != 0x0f && sample_rate != 0x03
}
