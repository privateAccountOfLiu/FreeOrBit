//! External executable-array fixtures for smoke captures and router tests.
use super::{Arc, Document, FreeOrBitApp, MemorySource, dock};

type Fixture = (&'static [u8], &'static str, &'static str);
const INDEPENDENT: Fixture = (
    include_bytes!("../../../../../examples/layout-array/data.txt"),
    include_str!("../../../../../templates/layout-record-array.json"),
    "records",
);
const GUARDED: Fixture = (
    include_bytes!("../../../../../examples/layout-array/guarded/data.txt"),
    include_str!("../../../../../examples/layout-array/guarded/template.json"),
    "records",
);
const BOUNDED_STREAM: Fixture = (
    include_bytes!("../../../../../examples/layout-array/bounded-stream/data.txt"),
    include_str!("../../../../../examples/layout-array/bounded-stream/template.json"),
    "frame.packets",
);
const UNION: Fixture = (
    include_bytes!("../../../../../examples/scripts/unions/data.txt"),
    include_str!("../../../../../templates/layout-union-array.json"),
    "records",
);
const CARRY: Fixture = (
    include_bytes!("../../../../../examples/layout-array/carry/data.txt"),
    include_str!("../../../../../templates/layout-carry-array.json"),
    "records",
);
const NESTED: Fixture = (
    include_bytes!("../../../../../examples/layout-array/nested/data.txt"),
    include_str!("../../../../../templates/layout-nested-array.json"),
    "frame.packet.records",
);
const DEFERRED: Fixture = (
    include_bytes!("../../../../../examples/layout-array/deferred/data.txt"),
    include_str!("../../../../../templates/layout-deferred-array.json"),
    "frame.packet.records",
);

impl FreeOrBitApp {
    pub(super) fn enable_layout_page_scenario(&mut self, scenario: &str) -> bool {
        let ((data, source, array_path), page) = match scenario {
            "layout-bounded-stream" => (BOUNDED_STREAM, Some((0, "frame.packets[0]"))),
            "layout-bounded-stream-preview" => (BOUNDED_STREAM, None),
            "layout-guarded-array" => (GUARDED, Some((1, "records[1]"))),
            "layout-guarded-array-preview" => (GUARDED, None),
            "layout-array" => (INDEPENDENT, Some((0, "records[0].name[1]"))),
            "layout-array-tail" => (INDEPENDENT, Some((6, "records[6].name[1]"))),
            "layout-array-preview" => (INDEPENDENT, None),
            "layout-union-array" => (UNION, Some((1, "records[1].payload[1].text[1].name[0]"))),
            "layout-union-array-preview" => (UNION, None),
            "layout-carry-array" => (CARRY, Some((3, "records[3].payload[0]"))),
            "layout-carry-array-preview" => (CARRY, None),
            "layout-nested-array" => (NESTED, Some((1, "frame.packet.records[1].payload[0]"))),
            "layout-nested-array-preview" => (NESTED, None),
            "layout-deferred-array" => (DEFERRED, Some((1, "frame.packet.records[1].payload[0]"))),
            "layout-deferred-array-pending" | "layout-deferred-array-preview" => (DEFERRED, None),
            _ => return false,
        };
        let tab = self.current_mut();
        tab.document = Document::new(Arc::new(MemorySource::new(data.to_vec())));
        let draft = scenario.ends_with("-preview");
        let action = if !draft {
            tab.structure.load_json_text(source, &tab.document).unwrap();
            tab.structure.ensure_analysis(&tab.document).unwrap();
            page.and_then(|(start, path)| {
                tab.structure.selected_path = Some(path.into());
                tab.structure.array_action(array_path, start, 2)
            })
        } else {
            tab.structure.begin_template_draft(source.into());
            None
        };
        self.ui_structure_default_open = true;
        self.reveal_panel(dock::DockTab::Structure);
        if let Some(action) = action {
            self.handle_structure_action(action);
        } else if draft {
            self.submit_template_preview(source.into(), false);
        }
        true
    }
}
