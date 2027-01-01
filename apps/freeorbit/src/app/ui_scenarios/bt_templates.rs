//! Template-import scenarios own their fixtures and use the normal draft flow.
use super::*;

impl FreeOrBitApp {
    pub(super) fn enable_bt_template_scenario(&mut self, scenario: &str) -> bool {
        if scenario == "bt-array-preview" {
            let count = 100_000u64;
            let mut bytes = count.to_le_bytes().to_vec();
            bytes.extend([2, 0, 1]);
            bytes.resize(11 + count as usize * 7, 0);
            bytes.push(127);
            return self.show_bt_fixture(
                &bytes,
                include_str!("../../../../../examples/template-array/rows.bt"),
                "100,000 records · on-demand arrays",
            );
        }
        let (data, source, name): (&[u8], &str, &str) = match scenario {
            "bt-scalar-preview" => (
                &[
                    2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 63, 253, 255, 255, 255, 4, 0, 0, 0, 238,
                ],
                include_str!("../../../../../examples/bt-import/scalar-display.bt"),
                "Scalar display text · raw values remain editable",
            ),
            "bt-short-circuit-preview" => (
                &[0, 5, 10, 11, 238],
                include_str!("../../../../../examples/bt-import/short-circuit.bt"),
                "Guarded arithmetic and conditional values · .bt import",
            ),
            "bt-control-preview" => (
                &[5, 0, 2, 255, 238, 10, 11, 12, 13, 14, 15, 16],
                include_str!("../../../../../examples/bt-import/controlled-loops.bt"),
                "Break, continue and do-while · .bt import",
            ),
            "bt-loop-preview" => (
                &[2, 1, 10, 2, 20, 21, 238, 30, 31, 32],
                include_str!("../../../../../examples/bt-import/ordered-loops.bt"),
                "Ordered records and computation loops · .bt import",
            ),
            "bt-mutable-preview" => (
                &[2, 16, 17, 0, 238],
                include_str!("../../../../../examples/bt-import/mutable-locals.bt"),
                "Mutable local values · .bt import",
            ),
            "bt-cursor-preview" => (
                &[8, 2, 16, 17, 18, 0, 0, 0, 52, 18, 238],
                include_str!("../../../../../examples/bt-import/cursor-locals.bt"),
                "Local values and restored cursors · .bt import",
            ),
            "bt-import-preview" => (
                include_bytes!("../../../../../examples/bt-import/data.txt"),
                include_str!("../../../../../examples/bt-import/packet.bt"),
                "Packet · .bt import",
            ),
            "bt-branch-preview" => (
                include_bytes!("../../../../../examples/bt-import/conditional-data.txt"),
                include_str!("../../../../../examples/bt-import/conditional.bt"),
                "Conditional packet · .bt import",
            ),
            "bt-uniform-preview" => (
                &[
                    2, 0, 2, 0, 2, 1, 35, 69, 2, 103, 137, 3, 171, 205, 4, 239, 1, 239, 190,
                ],
                include_str!("../../../../../examples/bt-import/uniform-records.bt"),
                "Uniform records · .bt import",
            ),
            "bt-computed-preview" => (
                &[
                    0, 3, 0, 2, 160, 1, 35, 69, 2, 103, 137, 3, 171, 205, 4, 239, 1, 170, 187, 204,
                    221, 127,
                ],
                include_str!("../../../../../examples/bt-import/computed-counts.bt"),
                "Computed counts · .bt import",
            ),
            _ => return false,
        };
        self.show_bt_fixture(data, source, name)
    }

    fn show_bt_fixture(&mut self, data: &[u8], source: &str, name: &str) -> bool {
        self.current_mut().document = Document::new(Arc::new(MemorySource::new(data.to_vec())));
        self.reveal_panel(dock::DockTab::Structure);
        self.preview_bt_source(source, name)
            .expect("supported Binary Template fixture");
        true
    }
}
