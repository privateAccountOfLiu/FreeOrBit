use crate::app::FreeOrBitApp;
use crate::tools::source_input::parse_offset;
use freeorbit_core::parse_pe_image;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum GoToAddressMode {
    Auto,
    Offset,
    VirtualAddress,
    RelativeVirtualAddress,
    PhysicalAddress,
}

pub(in crate::app) fn parse_goto_address(
    text: &str,
) -> Result<(GoToAddressMode, u64), &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err("address is empty");
    }
    let (mode, value) =
        text.split_once(':')
            .map_or((GoToAddressMode::Auto, text), |(prefix, value)| {
                let mode = match prefix.trim().to_ascii_lowercase().as_str() {
                    "offset" | "off" | "file" => GoToAddressMode::Offset,
                    "va" => GoToAddressMode::VirtualAddress,
                    "rva" => GoToAddressMode::RelativeVirtualAddress,
                    "physical" | "phys" | "pa" => GoToAddressMode::PhysicalAddress,
                    _ => return (GoToAddressMode::Auto, text),
                };
                (mode, value.trim())
            });
    parse_offset(value)
        .map(|address| (mode, address))
        .ok_or("expected decimal or 0x-prefixed hexadecimal address")
}

pub(in crate::app) fn parse_module_goto(text: &str) -> Option<(&str, u64)> {
    let value = text.trim().strip_prefix("module:")?.trim();
    let (name, offset) = value.rsplit_once('+')?;
    let name = name.trim();
    (!name.is_empty())
        .then(|| parse_offset(offset).map(|offset| (name, offset)))
        .flatten()
}

impl FreeOrBitApp {
    pub(in crate::app) fn goto(&mut self) {
        let input = self.navigation.goto_text.trim().to_owned();
        let parsed = parse_module_goto(&input).map_or_else(
            || self.resolve_non_module_goto(&input),
            |module| self.resolve_module_goto(module),
        );
        match parsed {
            Ok(offset) if offset <= self.current().document.len() => {
                let tab = self.current_mut();
                tab.move_cursor(offset, false);
                tab.view.first_row = offset / tab.view.bytes_per_row;
                self.reveal_editor();
                self.navigation.goto_history.retain(|item| item != &input);
                self.navigation.goto_history.insert(0, input);
                self.navigation.goto_history.truncate(20);
                self.persistence_coordinator.mark_settings();
                self.error = None;
            }
            Err(error) => self.error = Some(format!("Go To: {error}")),
            _ => self.error = Some("Go To: address is outside this document".to_owned()),
        }
    }

    pub(in crate::app) fn resolve_non_module_goto(&self, input: &str) -> Result<u64, String> {
        parse_goto_address(input)
            .map_err(str::to_owned)
            .and_then(|(mode, address)| {
                let tab = self.current();
                match mode {
                    GoToAddressMode::Offset => Ok(address),
                    GoToAddressMode::Auto => Ok(tab
                        .address_base
                        .and_then(|base| address.checked_sub(base))
                        .unwrap_or(address)),
                    GoToAddressMode::VirtualAddress => {
                        if tab.process_source.is_some() || tab.snapshot_origin.is_some() {
                            tab.address_base
                                .and_then(|base| address.checked_sub(base))
                                .ok_or_else(|| {
                                    "virtual address is below this session base".to_owned()
                                })
                        } else {
                            let image = parse_pe_image(&tab.document).map_err(|_| {
                                "VA mode requires a valid PE file or memory session".to_owned()
                            })?;
                            let rva = address
                                .checked_sub(image.image_base)
                                .and_then(|value| u32::try_from(value).ok())
                                .ok_or_else(|| {
                                    "virtual address is outside the PE image".to_owned()
                                })?;
                            image.rva_to_file_offset(rva).ok_or_else(|| {
                                "virtual address has no file-backed PE bytes".to_owned()
                            })
                        }
                    }
                    GoToAddressMode::RelativeVirtualAddress => {
                        let rva =
                            u32::try_from(address).map_err(|_| "RVA exceeds 32 bits".to_owned())?;
                        parse_pe_image(&tab.document)
                            .map_err(|_| "RVA mode requires a valid PE file".to_owned())?
                            .rva_to_file_offset(rva)
                            .ok_or_else(|| "RVA has no file-backed PE bytes".to_owned())
                    }
                    GoToAddressMode::PhysicalAddress => {
                        if tab.raw_device_source.is_none() {
                            return Err(
                                "physical mode requires a raw disk/volume session".to_owned()
                            );
                        }
                        tab.address_base
                            .and_then(|base| address.checked_sub(base))
                            .ok_or_else(|| {
                                "physical address is below this device slice base".to_owned()
                            })
                    }
                }
            })
    }

    pub(in crate::app) fn resolve_module_goto(&self, module: (&str, u64)) -> Result<u64, String> {
        let tab = self.current();
        let source = tab
            .process_source
            .as_ref()
            .ok_or_else(|| "module mode requires a LIVE process session".to_owned())?;
        let modules = source.modules()?;
        let info = modules
            .iter()
            .find(|info| {
                info.name.eq_ignore_ascii_case(module.0)
                    || Path::new(&info.path)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.eq_ignore_ascii_case(module.0))
            })
            .ok_or_else(|| format!("module '{}' was not found", module.0))?;
        if module.1 >= info.size {
            return Err(format!(
                "module offset 0x{:X} exceeds {} ({} bytes)",
                module.1, info.name, info.size
            ));
        }
        info.base
            .checked_add(module.1)
            .and_then(|address| address.checked_sub(source.base_address()))
            .ok_or_else(|| "module address is outside this process session".to_owned())
    }
}
