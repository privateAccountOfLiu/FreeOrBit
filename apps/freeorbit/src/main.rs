mod app;
mod command_registry;
mod document_tab;
mod persistence;
mod tools;
pub mod ui;

use std::fs::OpenOptions;
use std::io::Write;
use std::panic;
use std::path::PathBuf;

use app::FreeOrBitApp;
use std::sync::Arc;
use ui::theme;

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    if arguments.next().is_some_and(|arg| arg == "--mcp-stdio") {
        if let Err(error) = freeorbit_core::mcp::run_stdio(arguments) {
            eprintln!("FreeOrBit MCP: {error}");
            std::process::exit(2);
        }
        return;
    }
    install_panic_log();
    if let Err(error) = run() {
        write_startup_log(&format!("Startup error: {error:#}"));
        show_startup_error(&error.to_string());
    }
}

fn run() -> eframe::Result<()> {
    let startup = parse_startup_arguments(std::env::args_os().skip(1));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("FreeOrBit")
            .with_inner_size(startup.ui_size.unwrap_or([1360.0, 860.0]))
            .with_min_inner_size([960.0, 640.0])
            .with_icon(Arc::new(ui::brand::window_icon(false))),
        ..Default::default()
    };
    eframe::run_native(
        "FreeOrBit",
        options,
        Box::new(move |context| {
            theme::configure(&context.egui_ctx);
            let (mut settings, warning) = if startup.ui_screenshot.is_some() {
                (persistence::Settings::default(), None)
            } else {
                match persistence::settings_path() {
                    Some(path) => match persistence::load(&path) {
                        Ok(settings) => (settings, None),
                        Err(error) => (
                            persistence::Settings::default(),
                            Some(format!("Settings were reset: {error}")),
                        ),
                    },
                    None => (persistence::Settings::default(), None),
                }
            };
            if let Some(preference) = startup.ui_theme {
                settings.theme = preference;
            }
            theme::set_preference(&context.egui_ctx, settings.theme);
            theme::set_density(&context.egui_ctx, settings.ui_density);
            theme::set_scale(&context.egui_ctx, settings.ui_scale_percent);
            let restore_workspace =
                startup.files.is_empty() && !startup.smoke_test && startup.ui_screenshot.is_none();
            let mut app = FreeOrBitApp::with_files_and_settings(startup.files, settings, warning);
            if restore_workspace && let Some(path) = persistence::workspace_path() {
                match persistence::load_workspace(&path) {
                    Ok(workspace) => {
                        let warnings = app.restore_workspace(workspace);
                        if !warnings.is_empty() {
                            write_startup_log(&warnings.join(" | "));
                        }
                    }
                    Err(error) => {
                        let quarantine = persistence::quarantine_workspace(&path)
                            .map(|path| format!("; quarantined as {}", path.display()))
                            .unwrap_or_default();
                        write_startup_log(&format!(
                            "Workspace recovery was reset: {error}{quarantine}"
                        ));
                    }
                }
            }
            if startup.smoke_test {
                app.disable_workspace_persistence();
                app.enable_smoke_test();
            }
            if let Some(path) = startup.ui_screenshot {
                app.disable_workspace_persistence();
                if let Some(scenario) = startup.ui_scenario.as_deref() {
                    app.enable_ui_scenario(scenario);
                }
                app.enable_ui_screenshot(path);
            }
            Ok(Box::new(app))
        }),
    )
}

struct StartupArguments {
    files: Vec<PathBuf>,
    smoke_test: bool,
    ui_screenshot: Option<PathBuf>,
    ui_theme: Option<theme::ThemePreference>,
    ui_size: Option<[f32; 2]>,
    ui_scenario: Option<String>,
}

fn parse_startup_arguments(
    arguments: impl IntoIterator<Item = std::ffi::OsString>,
) -> StartupArguments {
    let mut files = Vec::new();
    let mut smoke_test = false;
    let mut ui_screenshot = None;
    let mut ui_theme = None;
    let mut ui_size = None;
    let mut ui_scenario = None;
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        if argument == "--smoke-test" {
            smoke_test = true;
            continue;
        }
        if argument == "--ui-screenshot" {
            ui_screenshot = arguments.next().map(PathBuf::from);
            continue;
        }
        if argument == "--ui-theme" {
            ui_theme = arguments
                .next()
                .and_then(|value| match value.to_string_lossy().as_ref() {
                    "light" => Some(theme::ThemePreference::Light),
                    "dark" => Some(theme::ThemePreference::Dark),
                    "high-contrast" => Some(theme::ThemePreference::HighContrast),
                    "system" => Some(theme::ThemePreference::System),
                    _ => None,
                });
            continue;
        }
        if argument == "--ui-size" {
            ui_size = arguments.next().and_then(|value| {
                let value = value.to_string_lossy();
                let (width, height) = value.split_once('x')?;
                Some([width.parse().ok()?, height.parse().ok()?])
            });
            continue;
        }
        if argument == "--ui-scenario" {
            ui_scenario = arguments
                .next()
                .map(|value| value.to_string_lossy().into_owned());
            continue;
        }
        if argument.to_string_lossy().starts_with('-') {
            continue;
        }
        let path = PathBuf::from(argument);
        if path.is_file() {
            files.push(path.canonicalize().unwrap_or(path));
        }
    }
    StartupArguments {
        files,
        smoke_test,
        ui_screenshot,
        ui_theme,
        ui_size,
        ui_scenario,
    }
}

fn install_panic_log() {
    let default_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        write_startup_log(&format!("Panic: {info}"));
        default_hook(info);
    }));
}

fn write_startup_log(message: &str) {
    let Some(path) = log_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{message}");
    }
}

fn log_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|path| path.join("FreeOrBit").join("logs").join("startup.log"))
}

#[cfg(windows)]
fn show_startup_error(message: &str) {
    let _ = std::process::Command::new("msg")
        .args(["*", &format!("FreeOrBit failed to start: {message}")])
        .spawn();
}

#[cfg(not(windows))]
fn show_startup_error(message: &str) {
    eprintln!("FreeOrBit failed to start: {message}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_paths_ignore_options_and_missing_files() {
        let path = std::env::temp_dir().join(format!(
            "freeorbit-cli-{}-{}.bin",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::write(&path, b"data").unwrap();
        let startup = parse_startup_arguments([
            std::ffi::OsString::from("--ignored"),
            std::ffi::OsString::from("--smoke-test"),
            std::ffi::OsString::from("--ui-screenshot"),
            std::ffi::OsString::from("capture.png"),
            std::ffi::OsString::from("--ui-theme"),
            std::ffi::OsString::from("light"),
            std::ffi::OsString::from("--ui-size"),
            std::ffi::OsString::from("1024x640"),
            std::ffi::OsString::from("--ui-scenario"),
            std::ffi::OsString::from("find"),
            path.clone().into_os_string(),
            std::ffi::OsString::from("missing.bin"),
        ]);
        assert_eq!(startup.files, vec![path.canonicalize().unwrap()]);
        assert!(startup.smoke_test);
        assert_eq!(startup.ui_screenshot, Some(PathBuf::from("capture.png")));
        assert_eq!(startup.ui_theme, Some(theme::ThemePreference::Light));
        assert_eq!(startup.ui_size, Some([1024.0, 640.0]));
        assert_eq!(startup.ui_scenario.as_deref(), Some("find"));
        std::fs::remove_file(path).unwrap();
    }
}
