use super::source_requests::DeviceSliceRequest;
use crate::ui::controls as widgets;
use crate::ui::i18n::{Language, localized};
use eframe::egui::{self, Vec2};
pub(crate) struct RawDeviceDialog {
    pub(crate) show_raw_device_dialog: bool,
    raw_device_path: String,
    raw_device_offset: String,
    raw_device_length: String,
}
impl Default for RawDeviceDialog {
    fn default() -> Self {
        Self {
            show_raw_device_dialog: false,
            raw_device_path: r"\\.\PhysicalDrive0".to_owned(),
            raw_device_offset: "0".to_owned(),
            raw_device_length: "8192".to_owned(),
        }
    }
}
impl RawDeviceDialog {
    pub(crate) fn request(&self) -> Result<DeviceSliceRequest, &'static str> {
        let path = self.raw_device_path.trim().to_owned();
        if path.is_empty() {
            return Err("Device path cannot be empty");
        }
        let offset = super::source_input::parse_offset(&self.raw_device_offset)
            .ok_or("Device offset must be decimal or 0x-prefixed hex")?;
        let length = super::source_input::parse_offset(&self.raw_device_length)
            .ok_or("Device length must be decimal or 0x-prefixed hex")?;
        let request = DeviceSliceRequest {
            path,
            offset,
            length,
        };
        request.validate()?;
        Ok(request)
    }
    pub(crate) fn show(&mut self, context: &egui::Context, language: Language, busy: bool) -> bool {
        if !self.show_raw_device_dialog {
            return false;
        }
        let mut visible = self.show_raw_device_dialog;
        let mut open = false;
        widgets::dialog_window(context, localized(
            language,
            "Open Raw Disk / Volume",
            "打开原始磁盘 / 卷",
        ), &mut visible, Vec2::new(560.0, 450.0))
            .show(context, |ui| {
                widgets::dialog_header(
                    ui,
                    localized(language, "Open a device slice", "打开设备切片"),
                    localized(
                        language,
                        "Choose a physical drive or volume and a bounded byte range.",
                        "选择物理磁盘或卷，并指定有界字节范围。",
                    ),
                );
                widgets::info_banner(
                    ui,
                    localized(language, "Read-only by default", "默认只读"),
                    localized(
                        language,
                        "This session requests read access only. Edits stay in an overlay; Save exports a copy. Administrator rights may be required.",
                        "此会话仅申请读取权限。编辑保留在覆盖层中，保存操作会导出副本；部分设备可能需要管理员权限。",
                    ),
                );
                ui.add_space(12.0);
                egui::Grid::new("raw_device_form")
                    .num_columns(2)
                    .spacing([16.0, 10.0])
                    .show(ui, |ui| {
                        widgets::form_label(ui, crate::ui::i18n::text(ui.ctx(), "Device path"));
                        ui.add(
                            widgets::text_input(&mut self.raw_device_path)
                                .desired_width(360.0)
                                .hint_text(r"\\.\PhysicalDrive0, PhysicalDrive0 or C:"),
                        );
                        ui.end_row();
                        widgets::form_label(ui, crate::ui::i18n::text(ui.ctx(), "Byte offset / LBA"));
                        ui.add(
                            widgets::text_input(&mut self.raw_device_offset)
                                .desired_width(220.0)
                                .hint_text("0 or 0x1000"),
                        );
                        ui.end_row();
                        widgets::form_label(ui, crate::ui::i18n::text(ui.ctx(), "Slice length"));
                        ui.add(
                            widgets::text_input(&mut self.raw_device_length)
                                .desired_width(220.0)
                                .hint_text("8192, max 67108864"),
                        );
                        ui.end_row();
                    });
                widgets::action_bar(ui, |ui| {
                    if ui
                        .add_enabled(
                            !busy,
                            widgets::primary_action_button(ui, crate::ui::i18n::text(ui.ctx(), "Open read-only")),
                        )
                        .clicked()
                    {
                        open = true;
                    }
                    if busy {
                        ui.spinner();
                    }
                });
            });
        self.show_raw_device_dialog = visible;
        open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn request_validates_bounds_without_opening_device() {
        let mut dialog = RawDeviceDialog::default();
        assert_eq!(dialog.request().unwrap().length, 8192);
        dialog.raw_device_offset = "0X1000".into();
        assert_eq!(dialog.request().unwrap().offset, 4096);
        dialog.raw_device_length = "0".into();
        assert!(dialog.request().is_err());
        dialog.raw_device_length = "67108865".into();
        assert!(dialog.request().is_err());
        dialog.raw_device_length = "1".into();
        dialog.raw_device_offset = u64::MAX.to_string();
        assert!(dialog.request().is_err());
        dialog.raw_device_offset = "-1".into();
        assert!(dialog.request().is_err());
        dialog.raw_device_offset = "0".into();
        dialog.raw_device_path = " ".into();
        assert!(dialog.request().is_err());
    }
}
