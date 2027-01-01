use std::ops::Range;

use capstone::Capstone;
use capstone::Endian;
use capstone::arch::BuildsCapstone;
use capstone::prelude::BuildsCapstoneEndian;
use thiserror::Error;

use crate::{ByteView, Document, DocumentError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisassemblyArchitecture {
    X86_64,
    X86_32,
    Arm64,
    Arm,
    Thumb,
    Mips32LittleEndian,
    RiscV64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisassemblyOptions {
    pub max_bytes: usize,
    pub max_instructions: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisassembledInstruction {
    pub address: u64,
    pub bytes: Vec<u8>,
    pub mnemonic: String,
    pub operands: String,
}

#[derive(Debug, Error)]
pub enum DisassemblyError {
    #[error("disassembly range is outside the document")]
    InvalidRange,
    #[error("failed to initialize or run the disassembler: {0}")]
    Capstone(#[from] capstone::Error),
    #[error(transparent)]
    Document(#[from] DocumentError),
}

pub fn disassemble_document(
    document: &Document,
    range: Range<u64>,
    architecture: DisassemblyArchitecture,
    options: DisassemblyOptions,
) -> Result<Vec<DisassembledInstruction>, DisassemblyError> {
    let start_address = range.start;
    disassemble_document_at(document, range, start_address, architecture, options)
}

pub fn disassemble_document_at(
    document: &Document,
    range: Range<u64>,
    start_address: u64,
    architecture: DisassemblyArchitecture,
    options: DisassemblyOptions,
) -> Result<Vec<DisassembledInstruction>, DisassemblyError> {
    disassemble_view_at(document, range, start_address, architecture, options)
}

pub fn disassemble_view_at(
    document: &dyn ByteView,
    range: Range<u64>,
    start_address: u64,
    architecture: DisassemblyArchitecture,
    options: DisassemblyOptions,
) -> Result<Vec<DisassembledInstruction>, DisassemblyError> {
    if range.start > range.end || range.end > document.len() {
        return Err(DisassemblyError::InvalidRange);
    }

    let byte_count = (range.end - range.start).min(options.max_bytes as u64);
    if byte_count == 0 || options.max_instructions == 0 {
        return Ok(Vec::new());
    }

    let end = range.start + byte_count;
    let code = document.read(range.start, (end - range.start) as usize)?;

    let capstone = build_capstone(architecture)?;
    let instructions = capstone.disasm_count(&code, start_address, options.max_instructions)?;
    Ok(instructions
        .iter()
        .map(|instruction| DisassembledInstruction {
            address: instruction.address(),
            bytes: instruction.bytes().to_vec(),
            mnemonic: instruction.mnemonic().unwrap_or_default().to_owned(),
            operands: instruction.op_str().unwrap_or_default().to_owned(),
        })
        .collect())
}

fn build_capstone(architecture: DisassemblyArchitecture) -> Result<Capstone, capstone::Error> {
    use capstone::arch::{arm, arm64, mips, riscv, x86};

    match architecture {
        DisassemblyArchitecture::X86_64 => {
            Capstone::new().x86().mode(x86::ArchMode::Mode64).build()
        }
        DisassemblyArchitecture::X86_32 => {
            Capstone::new().x86().mode(x86::ArchMode::Mode32).build()
        }
        DisassemblyArchitecture::Arm64 => {
            Capstone::new().arm64().mode(arm64::ArchMode::Arm).build()
        }
        DisassemblyArchitecture::Arm => Capstone::new().arm().mode(arm::ArchMode::Arm).build(),
        DisassemblyArchitecture::Thumb => Capstone::new().arm().mode(arm::ArchMode::Thumb).build(),
        DisassemblyArchitecture::Mips32LittleEndian => Capstone::new()
            .mips()
            .mode(mips::ArchMode::Mips32)
            .endian(Endian::Little)
            .build(),
        DisassemblyArchitecture::RiscV64 => Capstone::new()
            .riscv()
            .mode(riscv::ArchMode::RiscV64)
            .endian(Endian::Little)
            .build(),
    }
}
