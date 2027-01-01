use crate::app::FreeOrBitApp;
use crate::persistence::RowWidthPolicy;
use crate::ui::{
    controls::Icon,
    dock::DockTab,
    i18n::{self, Language},
    theme,
};
use eframe::egui::{self, Event, PointerButton};

fn editor() -> (FreeOrBitApp, egui::Context) {
    let mut app = FreeOrBitApp::default();
    let context = egui::Context::default();
    theme::configure(&context);
    app.preferences.language = Language::SimplifiedChinese;
    app.preferences.row_width = RowWidthPolicy::Bytes8;
    app.current_mut().document.insert(0, &[0; 4096]).unwrap();
    (app, context)
}

fn frame(
    app: &mut FreeOrBitApp,
    context: &egui::Context,
    width: f32,
    events: Vec<Event>,
) -> Vec<(String, egui::Rect)> {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 640.0));
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        },
        |ui| {
            i18n::set_language(ui.ctx(), app.preferences.language);
            app.panels.adapt(ui.available_width());
            app.handle_input(ui.ctx());
            app.command_palette_window(ui.ctx());
            app.top_bar(ui);
            app.status_bar(ui);
            app.notification_bar(ui);
            app.workspace_area(ui);
        },
    );
    fn collect_labels(
        shape: &egui::epaint::Shape,
        clip: egui::Rect,
        out: &mut Vec<(String, egui::Rect)>,
    ) {
        match shape {
            egui::epaint::Shape::Text(t) => {
                let rect = t.galley.rect.translate(t.pos.to_vec2());
                if clip.contains(rect.center()) {
                    out.push((t.galley.text().to_owned(), rect));
                }
            }
            egui::epaint::Shape::Vec(shapes) => {
                for s in shapes {
                    collect_labels(s, clip, out);
                }
            }
            _ => {}
        }
    }
    let mut labels = Vec::new();
    for item in &output.shapes {
        collect_labels(&item.shape, item.clip_rect, &mut labels);
    }
    output.drop_without_applying_deltas();
    labels
}

fn click(
    app: &mut FreeOrBitApp,
    context: &egui::Context,
    width: f32,
    label: &str,
    button: PointerButton,
) {
    frame(app, context, width, vec![]);
    let labels = frame(app, context, width, vec![]);
    let pos = labels
        .iter()
        .rfind(|(text, _)| text == label)
        .unwrap_or_else(|| panic!("missing {label} at {width}"))
        .1
        .center();
    pointer_click(app, context, width, pos, button);
}
fn click_tool(app: &mut FreeOrBitApp, context: &egui::Context, width: f32, icon: Icon) {
    frame(app, context, width, vec![]);
    frame(app, context, width, vec![]);
    let pos = context.read_response(icon.tool_id()).unwrap().rect.center();
    pointer_click(app, context, width, pos, PointerButton::Primary);
}
fn pointer_click(
    app: &mut FreeOrBitApp,
    context: &egui::Context,
    width: f32,
    pos: egui::Pos2,
    button: PointerButton,
) {
    for pressed in [true, false] {
        frame(
            app,
            context,
            width,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
}

#[test]
fn notices_open_upward_and_can_be_copied_and_dismissed() {
    for width in [480., 1360.] {
        let (mut app, context) = editor();
        app.error = Some("文件访问失败\n请检查路径".into());
        click(
            &mut app,
            &context,
            width,
            "文件访问失败 请检查路径",
            PointerButton::Primary,
        );
        let labels = frame(&mut app, &context, width, vec![]);
        let y = |s| {
            labels
                .iter()
                .find(|(text, _)| text == s)
                .unwrap_or_else(|| panic!("missing {s}"))
                .1
                .center()
                .y
        };
        assert!(y("提示详情") < y("文件访问失败 请检查路径"));
        click_tool(&mut app, &context, width, Icon::Copy);
        assert_eq!(app.error.as_deref(), Some("文件访问失败\n请检查路径"));
        click_tool(&mut app, &context, width, Icon::Close);
        assert!(app.error.is_none());
    }
}

#[test]
fn palette_wheel_keeps_the_list_scrolled_and_the_footer_in_place() {
    use crate::command_registry::AppCommand;
    let (mut app, context) = editor();
    app.preferences.language = Language::English;
    app.open_command_palette();
    let mut draw = |events| frame(&mut app, &context, 960.0, events);
    for _ in 0..4 {
        draw(vec![]);
    }
    let names = draw(vec![]);
    let first = AppCommand::ALL[0].title(Language::English);
    let row = names.iter().find(|(text, _)| text == first).unwrap().1;
    let footer = names
        .iter()
        .find(|(text, _)| text.contains("Navigate"))
        .unwrap()
        .1;
    draw(vec![Event::PointerMoved(row.center())]);
    draw(vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -320.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    }]);
    for _ in 0..25 {
        draw(vec![]);
    }
    let after = draw(vec![]);
    assert!(!after.iter().any(|(text, _)| text == first));
    let moved_footer = after
        .iter()
        .find(|(text, _)| text.contains("Navigate"))
        .unwrap()
        .1;
    assert!((moved_footer.top() - footer.top()).abs() < 1.0);
    assert!(after.iter().any(|(text, _)| {
        AppCommand::ALL[1..]
            .iter()
            .any(|cmd| text == cmd.title(Language::English))
    }));
}

#[test]
fn compact_status_keeps_the_address_and_user_on_one_row() {
    let (mut app, context) = editor();
    app.is_administrator = false;
    for (language, role) in [
        (Language::English, "USER"),
        (Language::SimplifiedChinese, "用户"),
    ] {
        app.preferences.language = language;
        frame(&mut app, &context, 480.0, vec![]);
        let labels = frame(&mut app, &context, 480.0, vec![]);
        let address = labels
            .iter()
            .find(|(text, _)| text == "0x0000000000000000")
            .unwrap()
            .1;
        let user = labels
            .iter()
            .find(|(text, _)| text == role)
            .unwrap_or_else(|| {
                panic!(
                    "missing {role}, status {:?}",
                    labels
                        .iter()
                        .filter(|(_, rect)| rect.center().y > 600.)
                        .collect::<Vec<_>>()
                )
            })
            .1;
        assert!((address.center().y - user.center().y).abs() < 2.0);
        assert!(user.right() < 480.0);
    }
}

#[test]
fn panel_picker_can_override_and_restore_auto_layout() {
    let (mut app, context) = editor();
    for (label, expected) in [("单面板布局", Some(DockTab::Documents)), ("自动布局", None)]
    {
        let picker = if app.panels.single_panel().is_some() {
            "文档"
        } else {
            "面板"
        };
        click(&mut app, &context, 960.0, picker, PointerButton::Primary);
        click(&mut app, &context, 960.0, label, PointerButton::Primary);
        assert_eq!(app.panels.single_panel(), expected);
    }
}

#[test]
fn repeated_analysis_shortcut_reuses_the_pending_scan() {
    let (mut app, context) = editor();
    click_tool(&mut app, &context, 960.0, Icon::Analysis);
    assert!(app.panels.visible(DockTab::StaticAnalysis));
    assert_eq!(app.jobs.active_count(), 1);
    app.reveal_editor();
    app.open_static_analysis();
    assert_eq!(app.jobs.active_count(), 1);
    assert!(app.panels.visible(DockTab::StaticAnalysis));
}

#[test]
fn compact_toggle_returns_to_editor_without_closing_the_inspector() {
    let mut app = FreeOrBitApp::default();
    app.panels.adapt(800.0);
    app.toggle_panel(DockTab::Inspector);
    assert!(app.panels.visible(DockTab::Inspector));
    app.toggle_panel(DockTab::Inspector);
    assert!(app.panels.visible(DockTab::Documents));
    assert!(app.panels.contains(DockTab::Inspector));
}

#[test]
fn workspace_shortcuts_focus_existing_tabs_in_both_layouts() {
    for width in [960.0, 800.0] {
        let (mut app, context) = editor();
        click_tool(&mut app, &context, width, Icon::Hash);
        assert!(app.panels.visible(DockTab::Checksum));
        assert!(!app.panels.visible(DockTab::Inspector));
        assert_eq!(app.panels.visible(DockTab::Documents), width == 960.0);
        click_tool(&mut app, &context, width, Icon::Hex);
        assert!(app.panels.visible(DockTab::Documents));
        assert_eq!(app.panels.tree().iter_leaves().count(), 3);
    }
}

#[test]
fn header_click_changes_row_width_and_right_click_resets_after_overflow() {
    let (mut app, context) = editor();
    for (label, next) in [("8 B", 16), ("16 B", 32), ("32 B", 8), ("8 B", 16)] {
        click(&mut app, &context, 960.0, label, PointerButton::Primary);
        assert_eq!(app.row_width_override, Some(next));
    }
    click(&mut app, &context, 960.0, "16 B", PointerButton::Secondary);
    assert_eq!(app.row_width_override, None);
    assert_eq!(app.current().view.cursor, 0);
}

#[test]
fn hidden_editor_ignores_text_paste_and_undo_until_navigation() {
    let (mut app, context) = editor();
    app.reveal_panel(DockTab::StaticAnalysis);
    let before = app.current().document.revision();
    for event in [
        Event::Text("FF".into()),
        Event::Paste("12".into()),
        Event::Key {
            key: egui::Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        },
    ] {
        frame(&mut app, &context, 960.0, vec![event]);
        assert_eq!(app.current().document.revision(), before);
    }
    app.navigation.goto_text = "0x20".into();
    app.goto();
    assert!(app.panels.visible(DockTab::Documents));
    assert_eq!(app.current().view.cursor, 32);
    frame(&mut app, &context, 960.0, vec![Event::Text("FF".into())]);
    assert_ne!(app.current().document.revision(), before);
}

#[test]
fn long_tabs_leave_room_for_panel_picker_and_command_palette() {
    let (mut app, context) = editor();
    app.enable_ui_scenario("tabs");
    app.current_mut().document.insert(0, &[0; 4096]).unwrap();
    for language in [Language::English, Language::SimplifiedChinese] {
        app.preferences.language = language;
        for width in [480.0, 640.0, 730.0, 800.0, 882.0, 960.0, 1202.0, 1360.0] {
            frame(&mut app, &context, width, vec![]);
            let labels = frame(&mut app, &context, width, vec![]);
            let picker = app
                .panels
                .single_panel()
                .map_or(i18n::localized(language, "Panels", "面板"), |tab| {
                    tab.title(language)
                });
            let (_, rect) = labels
                .iter()
                .find(|(text, r)| r.top() < 124.0 && text == picker)
                .unwrap_or_else(|| panic!("missing {picker} at {width}"));
            assert!(rect.right() <= width && rect.left() >= 0.0);
            for icon in [
                Icon::Palette,
                Icon::Save,
                Icon::GoTo,
                Icon::Search,
                if width < 730.0 {
                    Icon::More
                } else {
                    Icon::Compare
                },
            ] {
                let r = context
                    .read_response(icon.tool_id())
                    .unwrap_or_else(|| panic!("missing {icon:?} at {width}"))
                    .rect;
                assert!(
                    r.right() <= width && r.left() >= 0.0,
                    "{icon:?} at {width} {r:?}"
                );
            }
        }
    }
}
