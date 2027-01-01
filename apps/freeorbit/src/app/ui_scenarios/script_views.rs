//! External script-array fixture, exercised through the normal job controller.
use super::{Arc, Document, FreeOrBitApp, MemorySource};
use crate::tools::script::ScriptAction;

impl FreeOrBitApp {
    pub(super) fn enable_script_view_scenario(&mut self, scenario: &str) -> bool {
        if matches!(
            scenario,
            "script-bounded-stream" | "script-position-debugger"
        ) {
            self.current_mut().document =
                Document::new(Arc::new(MemorySource::new(vec![2, 65, 66, 1, 67])));
            let source = include_str!("../../../../../examples/scripts/bounded-stream.fobscript");
            let script = &mut self.analysis_tools.script;
            script.set_source(source);
            script.open();
            let action = if scenario == "script-position-debugger" {
                let line = source
                    .lines()
                    .position(|line| line.trim() == "field_bytes payload $size")
                    .unwrap()
                    + 1;
                script.set_debug_configuration(&line.to_string(), false);
                script.set_watch_expression(
                    "{cursor:tell(), remaining:remaining(), end:view_end(), eof:eof()}",
                );
                ScriptAction::Debug
            } else {
                ScriptAction::Preview
            };
            self.handle_script_action(action);
            return true;
        }
        if matches!(
            scenario,
            "script-guarded-flow" | "script-condition-error" | "script-module-error"
        ) {
            self.current_mut().document =
                Document::new(Arc::new(MemorySource::new(vec![2, 1, 65, 2, 66, 67, 238])));
            let script = &mut self.analysis_tools.script;
            if scenario == "script-guarded-flow" {
                script.set_source(include_str!(
                    "../../../../../examples/scripts/guarded-flow.fobscript"
                ));
            } else if scenario == "script-module-error" {
                script.set_source_bundle("# Read-only library snapshot\nimport \"lib/check.fobscript\" as checks\ncall result checks::check 0",std::collections::BTreeMap::from([("lib/check.fobscript".into(),"# A general invariant, not a file-format branch\nfunction check value\nassert_value $value > 0\nreturn $value\nendfunction".into())]));
            } else {
                script.set_source("# Failed checks never apply planned edits\nwrite 0 AA\nassert_value 0\nmessage unreachable");
            }
            script.open();
            self.handle_script_action(ScriptAction::Preview);
            return true;
        }
        if !matches!(
            scenario,
            "script-lazy-arrays" | "script-lazy-arrays-debugger"
        ) {
            return false;
        }
        let data = include_bytes!("../../../../../examples/scripts/lazy-arrays/data.txt");
        let source = include_str!("../../../../../examples/scripts/lazy-arrays/read.fobscript");
        self.current_mut().document = Document::new(Arc::new(MemorySource::new(data.to_vec())));
        let script = &mut self.analysis_tools.script;
        script.set_source(source);
        script.open();
        let action = if scenario.ends_with("-debugger") {
            let line = source
                .lines()
                .position(|line| line.starts_with("let extent"))
                .expect("fixture line")
                + 1;
            script.set_debug_configuration(&line.to_string(), false);
            script.set_watch_expression("$last.text");
            ScriptAction::Debug
        } else {
            ScriptAction::Preview
        };
        self.handle_script_action(action);
        true
    }
}
