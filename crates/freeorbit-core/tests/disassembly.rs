use std::sync::Arc;

use freeorbit_core::{
    DisassemblyArchitecture, DisassemblyError, DisassemblyOptions, Document, MemorySource,
    disassemble_document, disassemble_document_at, disassemble_view_at,
};

fn document(data: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(data.to_vec())))
}

fn options(max_bytes: usize, max_instructions: usize) -> DisassemblyOptions {
    DisassemblyOptions {
        max_bytes,
        max_instructions,
    }
}

#[test]
fn disassembles_known_x86_64_bytes() {
    let document = document(&[0x55, 0x48, 0x89, 0xE5, 0xC3]);

    let instructions = disassemble_document(
        &document,
        0..document.len(),
        DisassemblyArchitecture::X86_64,
        options(64, 16),
    )
    .unwrap();

    assert_eq!(instructions.len(), 3);
    assert_eq!(instructions[0].address, 0);
    assert_eq!(instructions[0].bytes, [0x55]);
    assert_eq!(instructions[0].mnemonic, "push");
    assert_eq!(instructions[0].operands, "rbp");
    assert_eq!(instructions[1].address, 1);
    assert_eq!(instructions[1].bytes, [0x48, 0x89, 0xE5]);
    assert_eq!(instructions[1].mnemonic, "mov");
    assert_eq!(instructions[1].operands, "rbp, rsp");
    assert_eq!(instructions[2].mnemonic, "ret");
}

#[test]
fn disassembles_known_x86_32_bytes_at_range_address() {
    let document = document(&[0xCC, 0x55, 0x89, 0xE5, 0xC3, 0xCC]);

    let instructions = disassemble_document(
        &document,
        1..5,
        DisassemblyArchitecture::X86_32,
        options(4, 16),
    )
    .unwrap();

    assert_eq!(instructions.len(), 3);
    assert_eq!(instructions[0].address, 1);
    assert_eq!(instructions[0].mnemonic, "push");
    assert_eq!(instructions[0].operands, "ebp");
    assert_eq!(instructions[1].bytes, [0x89, 0xE5]);
    assert_eq!(instructions[1].operands, "ebp, esp");
    assert_eq!(instructions[2].address, 4);
}

#[test]
fn disassembles_file_range_at_virtual_address() {
    let document = document(&[0xCC, 0x90, 0xC3]);
    let instructions = disassemble_document_at(
        &document,
        1..3,
        0x1400_1000,
        DisassemblyArchitecture::X86_64,
        options(8, 8),
    )
    .unwrap();
    assert_eq!(instructions[0].address, 0x1400_1000);
    assert_eq!(instructions[1].address, 0x1400_1001);
}

#[test]
fn disassembles_immutable_document_snapshot() {
    let mut document = document(&[0x90, 0xC3]);
    let snapshot = document.snapshot();
    document.overwrite(0, &[0xCC]).unwrap();
    let instructions = disassemble_view_at(
        &snapshot,
        0..2,
        0x1000,
        DisassemblyArchitecture::X86_64,
        options(8, 8),
    )
    .unwrap();
    assert_eq!(instructions[0].mnemonic, "nop");
    assert_eq!(instructions[0].address, 0x1000);
}

#[test]
fn rejects_reversed_and_out_of_document_ranges() {
    let document = document(&[0x90]);
    let reversed_start = 1;
    let reversed_end = 0;

    for range in [reversed_start..reversed_end, 0..2, 2..2] {
        assert!(matches!(
            disassemble_document(
                &document,
                range,
                DisassemblyArchitecture::X86_64,
                options(16, 16),
            ),
            Err(DisassemblyError::InvalidRange)
        ));
    }
}

#[test]
fn enforces_byte_and_instruction_limits() {
    let document = document(&[0x90, 0x90, 0x90, 0xC3]);

    let byte_limited = disassemble_document(
        &document,
        0..document.len(),
        DisassemblyArchitecture::X86_64,
        options(2, 10),
    )
    .unwrap();
    let instruction_limited = disassemble_document(
        &document,
        0..document.len(),
        DisassemblyArchitecture::X86_64,
        options(10, 2),
    )
    .unwrap();

    assert_eq!(byte_limited.len(), 2);
    assert_eq!(
        byte_limited
            .iter()
            .map(|item| item.bytes.len())
            .sum::<usize>(),
        2
    );
    assert_eq!(instruction_limited.len(), 2);
}

#[test]
fn zero_limits_return_no_instructions() {
    let document = document(&[0x90]);

    for options in [options(0, 1), options(1, 0)] {
        assert!(
            disassemble_document(&document, 0..1, DisassemblyArchitecture::X86_64, options,)
                .unwrap()
                .is_empty()
        );
    }
}
