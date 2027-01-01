use crate::{
    persistence::{ByteOrderPreference, RowWidthPolicy, Settings, WorkspaceLayout},
    ui::{
        i18n::Language,
        theme::{ThemePreference, UiDensity},
    },
};

/// Persisted presentation choices, independent of document and tool state.
pub(in crate::app) struct AppPreferences {
    pub(in crate::app) theme: ThemePreference,
    pub(in crate::app) scale_percent: u16,
    pub(in crate::app) density: UiDensity,
    pub(in crate::app) row_width: RowWidthPolicy,
    pub(in crate::app) byte_order: ByteOrderPreference,
    pub(in crate::app) language: Language,
    pub(in crate::app) workspace_layout: WorkspaceLayout,
    pub(in crate::app) show_workspace: bool,
    pub(in crate::app) show_inspector: bool,
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self::from_settings(&Settings::default())
    }
}

impl AppPreferences {
    pub(in crate::app) fn from_settings(settings: &Settings) -> Self {
        Self {
            theme: settings.theme,
            scale_percent: settings.ui_scale_percent.clamp(80, 200),
            density: settings.ui_density,
            row_width: settings.row_width,
            byte_order: settings.byte_order,
            language: settings.language,
            workspace_layout: settings.workspace_layout,
            show_workspace: settings.show_workspace,
            show_inspector: settings.show_inspector,
        }
    }

    pub(in crate::app) fn write_to_settings(&self, settings: &mut Settings) {
        settings.theme = self.theme;
        settings.ui_scale_percent = self.scale_percent;
        settings.ui_density = self.density;
        settings.row_width = self.row_width;
        settings.byte_order = self.byte_order;
        settings.language = self.language;
        settings.workspace_layout = self.workspace_layout;
        settings.show_workspace = self.show_workspace;
        settings.show_inspector = self.show_inspector;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_through_preferences() {
        let original = Settings {
            theme: ThemePreference::Dark,
            ui_scale_percent: 125,
            ui_density: UiDensity::Compact,
            row_width: RowWidthPolicy::Bytes8,
            byte_order: ByteOrderPreference::Big,
            language: Language::SimplifiedChinese,
            workspace_layout: WorkspaceLayout::Memory,
            show_workspace: false,
            show_inspector: false,
            ..Settings::default()
        };
        let preferences = AppPreferences::from_settings(&original);
        let mut saved = Settings::default();
        preferences.write_to_settings(&mut saved);
        assert_eq!(saved.theme, original.theme);
        assert_eq!(saved.ui_scale_percent, original.ui_scale_percent);
        assert_eq!(saved.ui_density, original.ui_density);
        assert_eq!(saved.row_width, original.row_width);
        assert_eq!(saved.byte_order, original.byte_order);
        assert_eq!(saved.language, original.language);
        assert_eq!(saved.workspace_layout, original.workspace_layout);
        assert_eq!(saved.show_workspace, original.show_workspace);
        assert_eq!(saved.show_inspector, original.show_inspector);
    }

    #[test]
    fn startup_scale_is_bounded() {
        let settings = Settings {
            ui_scale_percent: u16::MAX,
            ..Settings::default()
        };
        assert_eq!(AppPreferences::from_settings(&settings).scale_percent, 200);
    }
}
