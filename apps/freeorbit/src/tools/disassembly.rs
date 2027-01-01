use super::task::TaskSlot;
use freeorbit_core::{
    CancellationPolicy, DocumentSnapshot, JobEvent, JobKind, JobManager, JobOwner,
};
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(test)]
mod lifecycle_tests;
mod view;
use std::time::{Duration, Instant};

use eframe::egui;
use freeorbit_core::{
    ByteView, DisassembledInstruction, DisassemblyArchitecture, DisassemblyOptions,
    disassemble_view_at, parse_pe_image,
};

const MAX_BYTES: usize = 4096;
const MAX_INSTRUCTIONS: usize = 1000;
const REFRESH_DEBOUNCE: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct InputSignature {
    owner: JobOwner,
    cursor: u64,
    selection: Option<(u64, u64)>,
    architecture: DisassemblyArchitecture,
}

pub(crate) enum Action {
    Refresh,
    Navigate(u64),
    Export,
}

struct DisassemblyResult {
    instructions: Vec<DisassembledInstruction>,
    file_range: (u64, u64),
    virtual_address: Option<u64>,
    architecture: DisassemblyArchitecture,
}

fn decode(
    snapshot: &DocumentSnapshot,
    cursor: u64,
    selection: Option<(u64, u64)>,
    mut architecture: DisassemblyArchitecture,
    detect: bool,
) -> Result<DisassemblyResult, String> {
    let pe = parse_pe_image(snapshot).ok();
    if detect
        && let Some(detected) = pe
            .as_ref()
            .and_then(|image| architecture_for_machine(image.machine))
    {
        architecture = detected;
    }
    let (start, end) = selection.unwrap_or_else(|| {
        let start = if cursor == 0 {
            pe.as_ref()
                .and_then(|image| image.entry_point_file_offset())
                .filter(|offset| *offset < snapshot.len())
                .unwrap_or(0)
        } else {
            cursor
        };
        (
            start,
            start.saturating_add(MAX_BYTES as u64).min(snapshot.len()),
        )
    });
    let start_address = pe
        .as_ref()
        .and_then(|image| image.virtual_address_for_file_offset(start))
        .unwrap_or(start);
    let instructions = disassemble_view_at(
        snapshot,
        start..end,
        start_address,
        architecture,
        DisassemblyOptions {
            max_bytes: MAX_BYTES,
            max_instructions: MAX_INSTRUCTIONS,
        },
    )
    .map_err(|error| error.to_string())?;
    Ok(DisassemblyResult {
        instructions,
        file_range: (start, end),
        virtual_address: (start_address != start).then_some(start_address),
        architecture,
    })
}

pub(crate) struct DisassemblyTool {
    pub(crate) open: bool,
    architecture: DisassemblyArchitecture,
    instructions: Vec<DisassembledInstruction>,
    file_range: (u64, u64),
    virtual_address: Option<u64>,
    observed: Option<InputSignature>,
    changed_at: Option<Instant>,
    column_widths: Vec<f32>,
    task: TaskSlot<DisassemblyResult>,
    export_task: TaskSlot<PathBuf>,
    result_owner: Option<JobOwner>,
    result_architecture: DisassemblyArchitecture,
}

impl Default for DisassemblyTool {
    fn default() -> Self {
        Self {
            open: false,
            architecture: DisassemblyArchitecture::X86_64,
            instructions: Vec::new(),
            file_range: (0, 0),
            virtual_address: None,
            observed: None,
            changed_at: None,
            column_widths: Vec::new(),
            task: TaskSlot::default(),
            export_task: TaskSlot::default(),
            result_owner: None,
            result_architecture: DisassemblyArchitecture::X86_64,
        }
    }
}

impl DisassemblyTool {
    pub(crate) fn enable_ui_preview(&mut self) {
        let start_address = 0x1400_1000_u64;
        self.open = false;
        self.architecture = DisassemblyArchitecture::X86_64;
        self.file_range = (0x400, 0x800);
        self.virtual_address = Some(start_address);
        self.instructions = (0_u64..256)
            .map(|index| DisassembledInstruction {
                address: start_address + index * 4,
                bytes: vec![0x48, 0x8B, 0x44, index as u8],
                mnemonic: if index % 5 == 0 { "call" } else { "mov" }.to_owned(),
                operands: if index == 2 {
                    "qword ptr [rip + a_very_long_symbol_name_that_must_stay_inside_the_operands_column]"
                        .to_owned()
                } else {
                    format!("rax, qword ptr [rbx + 0x{:X}]", index * 8)
                },
            })
            .collect();
    }

    pub(crate) fn refresh(
        &mut self,
        jobs: &mut JobManager,
        snapshot: DocumentSnapshot,
        owner: JobOwner,
        cursor: u64,
        selection: Option<(u64, u64)>,
    ) -> Result<(), String> {
        let architecture = self.architecture;
        let detect = !self.open;
        self.task.submit(
            jobs,
            JobKind::Disassembly,
            owner,
            CancellationPolicy::DiscardResult,
            move |_| decode(&snapshot, cursor, selection, architecture, detect),
        )?;
        self.open = true;
        self.changed_at = None;
        self.observed = Some(InputSignature {
            owner,
            cursor,
            selection,
            architecture,
        });
        Ok(())
    }

    pub(crate) fn accepts(&self, event: &JobEvent) -> bool {
        self.task.accepts(event) || self.export_task.accepts(event)
    }

    pub(crate) fn handle_event(&mut self, event: JobEvent, current: bool) -> Result<(), String> {
        if self.export_task.accepts(&event) {
            self.export_task.receive(event, true)?;
            return Ok(());
        }
        if let Some((owner, result)) = self.task.receive(event, current)? {
            self.instructions = result.instructions;
            self.file_range = result.file_range;
            self.virtual_address = result.virtual_address;
            self.architecture = result.architecture;
            self.result_architecture = result.architecture;
            if let Some(signature) = self.observed.as_mut() {
                signature.architecture = result.architecture;
            }
            self.result_owner = Some(owner);
        }
        Ok(())
    }

    pub(crate) fn navigation_owner(&self) -> Option<JobOwner> {
        self.result_owner
    }

    pub(crate) fn export(&mut self, jobs: &mut JobManager, path: PathBuf) -> Result<(), String> {
        if self.export_task.running() {
            return Err("Disassembly export is already running".into());
        }
        let report = Self {
            instructions: self.instructions.clone(),
            file_range: self.file_range,
            virtual_address: self.virtual_address,
            result_architecture: self.result_architecture,
            ..Default::default()
        };
        let owner = self.result_owner.ok_or("No disassembly report to export")?;
        self.export_task.submit(
            jobs,
            JobKind::Export,
            owner,
            CancellationPolicy::PreserveSuccessfulResult,
            move |context| {
                let parent = path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
                let mut temporary =
                    tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
                report.write_report(temporary.as_file_mut())?;
                if context.is_cancelled() {
                    return Err("Disassembly export cancelled".into());
                }
                temporary.as_file().sync_all().map_err(|e| e.to_string())?;
                temporary.persist(&path).map_err(|e| e.to_string())?;
                Ok(path)
            },
        )
    }

    fn write_report(&self, output: &mut impl Write) -> Result<(), String> {
        writeln!(output, "# FreeOrBit disassembly").map_err(|error| error.to_string())?;
        writeln!(
            output,
            "# Architecture: {}",
            architecture_name(self.result_architecture)
        )
        .map_err(|error| error.to_string())?;
        writeln!(
            output,
            "# File range: 0x{:X}-0x{:X}",
            self.file_range.0, self.file_range.1
        )
        .map_err(|error| error.to_string())?;
        writeln!(output, "\nAddress\tFile offset\tBytes\tMnemonic\tOperands")
            .map_err(|error| error.to_string())?;
        for instruction in &self.instructions {
            let file = self
                .file_offset(instruction.address)
                .map(|offset| format!("{offset:08X}"))
                .unwrap_or_else(|| "-".to_owned());
            writeln!(
                output,
                "{:016X}\t{}\t{}\t{}\t{}",
                instruction.address,
                file,
                spaced_hex(&instruction.bytes),
                instruction.mnemonic,
                instruction.operands
            )
            .map_err(|error| error.to_string())?;
        }
        output.flush().map_err(|error| error.to_string())
    }

    pub(crate) fn auto_refresh_due(
        &mut self,
        owner: JobOwner,
        cursor: u64,
        selection: Option<(u64, u64)>,
        context: &egui::Context,
        jobs: &JobManager,
    ) -> bool {
        if !self.open {
            return false;
        }
        let signature = InputSignature {
            owner,
            cursor,
            selection,
            architecture: self.architecture,
        };
        if self.observed != Some(signature) {
            self.task.retire(jobs);
            self.observed = Some(signature);
            self.changed_at = Some(Instant::now());
            context.request_repaint_after(REFRESH_DEBOUNCE);
            return false;
        }
        self.changed_at
            .is_some_and(|changed| changed.elapsed() >= REFRESH_DEBOUNCE)
    }

    fn file_offset(&self, address: u64) -> Option<u64> {
        let start_address = self.virtual_address.unwrap_or(self.file_range.0);
        self.file_range
            .0
            .checked_add(address.checked_sub(start_address)?)
            .filter(|offset| *offset < self.file_range.1)
    }
}
fn architecture_for_machine(machine: u16) -> Option<DisassemblyArchitecture> {
    match machine {
        0x014C => Some(DisassemblyArchitecture::X86_32),
        0x8664 => Some(DisassemblyArchitecture::X86_64),
        0x01C0 | 0x01C2 | 0x01C4 => Some(DisassemblyArchitecture::Arm),
        0xAA64 => Some(DisassemblyArchitecture::Arm64),
        _ => None,
    }
}

fn architecture_name(architecture: DisassemblyArchitecture) -> &'static str {
    match architecture {
        DisassemblyArchitecture::X86_64 => "x86-64",
        DisassemblyArchitecture::X86_32 => "x86-32",
        DisassemblyArchitecture::Arm64 => "ARM64",
        DisassemblyArchitecture::Arm => "ARM",
        DisassemblyArchitecture::Thumb => "Thumb",
        DisassemblyArchitecture::Mips32LittleEndian => "MIPS32 LE",
        DisassemblyArchitecture::RiscV64 => "RISC-V 64",
    }
}

fn architecture_choices() -> &'static [(DisassemblyArchitecture, &'static str)] {
    &[
        (DisassemblyArchitecture::X86_64, "x86-64"),
        (DisassemblyArchitecture::X86_32, "x86-32"),
        (DisassemblyArchitecture::Arm64, "ARM64"),
        (DisassemblyArchitecture::Arm, "ARM"),
        (DisassemblyArchitecture::Thumb, "Thumb"),
        (DisassemblyArchitecture::Mips32LittleEndian, "MIPS32 LE"),
        (DisassemblyArchitecture::RiscV64, "RISC-V 64"),
    ]
}

fn spaced_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_instruction_table_and_toolbar_stay_inside_the_card_column() {
        let context = egui::Context::default();
        crate::ui::theme::set_preference(&context, crate::ui::theme::ThemePreference::Dark);
        let mut window = DisassemblyTool::default();
        window.enable_ui_preview();
        let output = context.run_ui(Default::default(), |ui| {
            ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
            let panel = ui.scope_builder(
                egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                    ui.cursor().min,
                    egui::vec2(260.0, 760.0),
                )),
                |ui| window.show_contents(ui),
            );
            assert!(
                panel.response.rect.width() <= 260.1,
                "panel expanded to {}",
                panel.response.rect.width()
            );
        });
        output.drop_without_applying_deltas();
    }

    #[test]
    fn supported_pe_machines_select_architectures() {
        assert_eq!(
            architecture_for_machine(0x014C),
            Some(DisassemblyArchitecture::X86_32)
        );
        assert_eq!(
            architecture_for_machine(0x8664),
            Some(DisassemblyArchitecture::X86_64)
        );
        assert_eq!(architecture_for_machine(0x0166), None);
    }

    #[test]
    fn file_offsets_follow_virtual_instruction_addresses() {
        let window = DisassemblyTool {
            file_range: (0x200, 0x220),
            virtual_address: Some(0x1400_1000),
            ..Default::default()
        };
        assert_eq!(window.file_offset(0x1400_1005), Some(0x205));
        assert_eq!(window.file_offset(0x1400_1020), None);
        assert_eq!(window.file_offset(0x1000), None);
    }
}
