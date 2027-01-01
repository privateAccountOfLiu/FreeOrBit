use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
    theme,
};
use eframe::egui::{self, RichText};

struct CommandGroup {
    title_en: &'static str,
    title_zh: &'static str,
    commands: &'static str,
    note_en: &'static str,
    note_zh: &'static str,
}

const GROUPS: &[CommandGroup] = &[
    CommandGroup {
        title_en: "Parser position expressions",
        title_zh: "解析位置表达式",
        commands: "tell() · remaining() · eof() · view_end()",
        note_en: "Read-free values refreshed before each statement: absolute cursor, remaining bytes, numeric EOF and exclusive view end. Executable layouts use their reserved byte-window end, not the native file size. Functions and watches share the current position; carry reducers remain value-only. EOF does not mean sparse bytes are readable.",
        note_zh: "每条语句前更新的只读值：绝对游标、剩余字节、数值 EOF、视图结束偏移（不含）。可执行布局遵守保留字节窗口，不使用原文件大小。函数和观察共用当前位置；carry 归约器仍只允许纯值。EOF 不代表稀疏字节可读。",
    },
    CommandGroup {
        title_en: "Expression control and assertions",
        title_zh: "表达式控制与断言",
        commands: "if EXPR / else / endif · while EXPR / endwhile · assert_value EXPR · break · continue",
        note_en: "Numeric truth, pure typed expressions and short-circuit operators are shared. While re-evaluates its predicate; every visit consumes the same statement budget. Transfers close inner field groups. False assertions discard all planned edits and keep the original source location.",
        note_zh: "共用数值真假、纯类型表达式和短路运算。while 每次重新求值条件，所有访问计入同一步数预算；跳转会闭合内层字段分组。断言失败丢弃修改计划并保留原始源码位置。",
    },
    CommandGroup {
        title_en: "On-demand array views",
        title_zh: "按需读取数组",
        commands: "packed_view NAME TYPE OFFSET COUNT · layout_view NAME LAYOUT OFFSET COUNT SPAN [ARGS] · layout_view_indexed … · let VALUE read_item VIEW INDEX · field_item NAME VIEW INDEX · let N array_count VIEW · let SIZE array_extent VIEW · close_view VIEW",
        note_en: "Opening a view reads no items. Use a byte span or * for the remaining source. Fixed elements seek directly; variable records reuse verified checkpoints and share the script's byte and step limits. field_item publishes exact read-only ranges without moving the cursor. Views stay local; returned values work in watches.",
        note_zh: "打开视图时不读取记录。范围可指定字节数，或用 * 表示源的剩余部分。定宽元素直接定位；变长记录复用已验证的检查点，共用脚本的字节和步数预算。field_item 发布精确的只读范围，不移动游标。视图仅限当前作用域，读出的值可用于观察。",
    },
    CommandGroup {
        title_en: "Parameterized unions",
        title_zh: "参数化联合体",
        commands: "union_layout NAME [PARAMS] · view NAME LAYOUT [ARGS] · endunion_layout · field_layout NAME UNION [ARGS]",
        note_en: "Each named view calls a layout from the same byte offset. The union advances by the largest observed extent, even if its last view is shorter. Views have separate locals and share ordinary script budgets and permissions. Browse their read-only fields in script results or a JSON layout_array.",
        note_zh: "每个命名视图从相同字节偏移调用布局。联合体按最大的实际范围推进，即使最后一个视图更短。各视图的局部变量独立，共用脚本预算和权限。可在脚本结果或 JSON layout_array 中浏览其只读字段。",
    },
    CommandGroup {
        title_en: "Parameterized layouts",
        title_zh: "参数化变长布局",
        commands: "layout NAME [PARAMS] / endlayout · field_layout NAME LAYOUT [ARGS] · array NAME / endarray",
        note_en: "Layouts can branch, loop, call functions and instantiate nested layouts. Instances return only observed fields as owned records; array groups retain zero/one/many variable-size items without inferring a stride. Parameters/computed locals/publications are excluded. A bare return completes the instance. Functions/layouts share 64 declarations, 8 parameters, 32 frames and cumulative value/result budgets. No new read/write grants or .bt syntax.",
        note_zh: "布局可包含条件、循环、函数和嵌套布局。实例将实际字段返回为按值持有的记录；array 分组保留零/一/多项变长记录，不推断固定步长。参数、计算局部变量和普通发布结果不混入记录。裸 return 完成实例。函数/布局共用 64 声明、8 参数、32 栈帧及累积值/结果预算；不新增读写权限或 .bt 语法。",
    },
    CommandGroup {
        title_en: "Namespaced libraries",
        title_zh: "命名空间脚本库",
        commands: "import \"lib.fobscript\" as Wire · call value Wire::decode · let value read_typed Wire::Header · $Wire::Mode.Ready · sizeof(\"Wire::Header\")",
        note_en: "Plain imports retain their containing namespace; aliases create child namespaces. Short library names resolve locally, never accidentally to globals; use ::NAME for an explicit root reference. Functions, typed IO and pure watches share the same lexical scope. A file:line breakpoint covers every alias of that source. Libraries still grant no filesystem or write permission.",
        note_zh: "普通导入保留所在命名空间；别名创建子命名空间。库内短名称仅在本地解析，不会误绑定全局同名定义；::名称 显式引用根作用域。函数、类型读写和纯观察共用词法作用域。同一 文件:行号 断点覆盖该源码的所有别名实例。导入仍不授予文件系统或写入权限。",
    },
    CommandGroup {
        title_en: "Overlapping unions",
        title_zh: "重叠联合体",
        commands: "union_type NAME / member NAME TYPE / endunion · offsetof(\"TYPE\",\"MEMBER\") · write_union TYPE MEMBER OFFSET EXPRESSION",
        note_en: "Packed union members share offset zero; size is the largest member. read_typed observes every view, including in arrays/records and watches. Select one member explicitly for writes: only its bytes change, tail bytes are preserved, and complete union storage must exist. Bulk write_typed of unions is ambiguous and rejected. No implicit ABI padding or active tag.",
        note_zh: "紧密布局联合体的成员从相同位置开始，大小取最大成员。read_typed 可在数组、记录和观察中读取全部视图。写入必须明确选择成员：只改该成员字节，保留尾部，且完整联合体存储必须在源范围内。write_typed 批量写联合体有歧义，会拒绝。无隐式 ABI 填充或活动标签。",
    },
    CommandGroup {
        title_en: "Bit-mask flags",
        title_zh: "位标志",
        commands: "flags NAME UNSIGNED_TYPE / member NAME [MASK] / endflags · flag_info(\"TYPE\",VALUE) · $Flags.Member",
        note_en: "Unsigned flags share template/script layouts and aliases. Exact masks take precedence; other values show matching members, unknown bits and known-but-unlabeled bits. flag_info returns value/members/unknown_bits/unlabeled_bits without byte access. Writes retain ordinary grants and one-Undo apply.",
        note_zh: "无符号标志共用模板/脚本布局与别名。优先显示精确掩码；其他值显示匹配成员、未知位及缺少完整标签的已知位。flag_info 无需读字节，返回 value/members/unknown_bits/unlabeled_bits。写入仍需权限且整体只形成一笔撤销事务。",
    },
    CommandGroup {
        title_en: "Arrays and records",
        title_zh: "数组与记录",
        commands: "[VALUE, ...] · {key: VALUE, ...} · $value.member · $value[INDEX_OR_KEY] · array/record · get/set/append · keys/has · json/from_json",
        note_en: "Owned, by-value collections work in functions, imported libraries, publications and pure watches. set/append return a new value; 32 value levels and 1,024 total descendants share the 64 KiB storage budget. Large observations are browsable in 32-item pages; JSON is tagged and lossless, not arbitrary file access.",
        note_zh: "按值持有的集合可用于函数、脚本库、发布结果与纯观察。set/append 返回新值；32 层值、1,024 个后代项共用 64 KiB 存储预算。大集合每页查看 32 项；JSON 使用无损类型标签，不涉及任意文件访问。",
    },
    CommandGroup {
        title_en: "Script libraries",
        title_zh: "脚本库",
        commands: "import \"lib/records.fobscript\" · library.fobscript:LINE breakpoints",
        note_en: "Open a script file to load relative UTF-8 libraries under its directory. Libraries declare functions/types only; exports share one namespace. All sources share 64 KiB, 32 libraries and 16 import levels. Reload snapshots after changing files. Into/Over/Out preserve file/line locations.",
        note_zh: "打开脚本文件以加载其目录内的相对路径 UTF-8 脚本库。库仅声明函数和类型，导出使用同一命名空间。全部源码共享 64 KiB、32 个库、16 层导入限制。修改文件后重新加载快照；进入/跨过/跳出保留文件和行号。",
    },
    CommandGroup {
        title_en: "Reusable packed types",
        title_zh: "可复用紧密布局类型",
        commands: "typedef NAME TYPE · enum NAME INTEGER_TYPE / member NAME [LITERAL] / endenum · flags NAME UNSIGNED_TYPE / member NAME [MASK] / endflags · flag_info(\"TYPE\",MASK) · record_type NAME / member NAME TYPE / endrecord · array_type NAME ELEMENT COUNT · bitfield_type NAME UNSIGNED_TYPE / slice NAME LSB WIDTH / endbitfield · sizeof(\"TYPE\") · $Enum.Member · let NAME read_typed TYPE · let NAME read_typed_at TYPE OFFSET · write_typed TYPE OFFSET EXPR",
        note_en: "Top-level records, fixed arrays and aliases share layouts with JSON templates. read_typed returns owned values; field also expands their exact read-only ranges. write_typed checks shape/ranges before overlay edits. sizeof is pure. publish_scalar remains scalar-only; publish_value observes computed collections. Enum constants work in functions and watches.",
        note_zh: "顶层记录、固定数组和别名与 JSON 模板共用布局。read_typed 返回按值持有的集合；field 还会展开精确的只读字节范围。write_typed 检查形状与范围后才编辑覆盖层。sizeof 为纯查询。publish_scalar 仍只接受标量，publish_value 可观察计算得到的集合。函数和观察可引用枚举常量。",
    },
    CommandGroup {
        title_en: "Programmable structures",
        title_zh: "可编程结构",
        commands: "struct NAME / endstruct · field NAME TYPE · field_array NAME ELEMENT COUNT_EXPR · field_bytes NAME LENGTH · field_ascii/field_utf8 NAME BYTES · field_utf16le NAME UNITS · field_ascii_z/field_utf8_z NAME MAX_BYTES · field_utf16le_z NAME MAX_UNITS",
        note_en: "Fields also assign owned locals, including records and arrays. field_array evaluates a runtime count once; records retain declared order and unions keep overlapping ranges. Empty arrays consume no bytes. Functions and loops can generate variable-length structures. Expanded tree nodes and publications share the 256-node / 64 KiB budget; fields stay read-only.",
        note_zh: "字段同时设置按值持有的局部变量，包括记录和数组。field_array 在运行时求值一次数量；记录保留声明顺序，联合体保留重叠范围。空数组不读取字节。函数、循环可生成变长结构。展开的树节点与发布结果共享 256 节点 / 64 KiB 预算；字段仍为只读。",
    },
    CommandGroup {
        title_en: "Navigate",
        title_zh: "定位",
        commands: "seek OFFSET · skip DELTA · align BOUNDARY · tell · cursor [OFFSET]",
        note_en: "The cursor is separate from the editor selection. align accepts power-of-two boundaries from 2 to 4096.",
        note_zh: "脚本游标独立于编辑器选区。align 的边界须为 2 到 4096 的 2 次幂。",
    },
    CommandGroup {
        title_en: "Read bytes and text",
        title_zh: "读取字节与文本",
        commands: "read OFFSET SIZE · read_next SIZE · read_ascii/read_utf8 OFFSET SIZE · read_ascii_next/read_utf8_next SIZE · read_utf16le OFFSET UNITS · read_utf16le_next UNITS · read_ascii_z/read_utf8_z OFFSET MAX_BYTES · read_utf16le_z OFFSET MAX_UNITS · read_ascii_z_next/read_utf8_z_next MAX_BYTES · read_utf16le_z_next MAX_UNITS",
        note_en: "Absolute reads leave the cursor unchanged. _next reads at the cursor and advances by the requested length or past a NUL terminator. UTF-16LE lengths count 16-bit units.",
        note_zh: "绝对偏移读取不移动游标；_next 从游标读取，按指定长度或越过 NUL 终止符推进。UTF-16LE 长度按 16 位码元计算。",
    },
    CommandGroup {
        title_en: "Read typed values",
        title_zh: "读取类型值",
        commands: "read_u8 · read_i8 · read_u16le/be · read_u32le/be · read_u64le/be · read_i16/i32/i64le/be · read_f32/f64le/be · read_u16le_at OFFSET",
        note_en: "All scalar types support _at for an absolute read that does not move the cursor. Plain typed reads advance it.",
        note_zh: "所有标量类型都支持 _at 绝对偏移读取且不移动游标；普通类型读取会推进游标。",
    },
    CommandGroup {
        title_en: "Search",
        title_zh: "搜索",
        commands: "find HEX · find_ascii TEXT · find_range OFFSET SIZE HEX · find_ascii_range OFFSET SIZE TEXT · find_first HEX · find_first_ascii TEXT · find_first_range OFFSET SIZE HEX · find_first_ascii_range OFFSET SIZE TEXT",
        note_en: "find_first moves to the first match; let hit tell saves its offset. No match stops the script.",
        note_zh: "find_first 将游标移至首个命中；let hit tell 可保存该偏移。未命中会终止脚本。",
    },
    CommandGroup {
        title_en: "Variables and flow",
        title_zh: "变量与流程",
        commands: "let NAME VALUE · if_eq/ne/lt/le/gt/ge LEFT RIGHT · else · endif · repeat COUNT [INDEX] · break · continue · endrepeat",
        note_en: "Checked integers/floats, quoted text and byte arrays; + concatenates matching text/bytes. Pure built-ins: len, chars, u64, i64, f64, text, number_text, bytes, hex, unhex, substr, slice and at. number_text(value, {format: \"hex_upper\", width: 4, zero_pad: 1}) uses bounded numeric formatting. Active and suspended locals share a 64 KiB retained-value budget.",
        note_zh: "支持检查溢出的整数/浮点、带引号文本及字节数组；+ 拼接同类文本或字节。纯函数：len、chars、u64、i64、f64、text、number_text、bytes、hex、unhex、substr、slice、at。number_text(value, {format: \"hex_upper\", width: 4, zero_pad: 1}) 可按限定格式显示数值。当前与挂起栈帧的局部值共享 64 KiB 存储预算。",
    },
    CommandGroup {
        title_en: "Reusable functions",
        title_zh: "可复用函数",
        commands: "function NAME [PARAM ...] · return [EXPR] · endfunction · call RESULT NAME [ARG ...]",
        note_en: "Up to 8 typed parameters, isolated locals and a typed return value. Quote text or group spaced argument expressions in parentheses. Empty/fallthrough returns unsigned 0. Up to 64 functions and 32 calls deep; permissions and all budgets remain shared.",
        note_zh: "最多 8 个类型参数、隔离的局部变量及类型返回值。文本用引号，带空格表达式用括号分组。空返回或函数末尾返回无符号 0。最多 64 个函数、32 层调用；权限及所有预算共享。",
    },
    CommandGroup {
        title_en: "Validate and edit",
        title_zh: "校验与编辑",
        commands: "assert OFFSET HEX · write OFFSET HEX · write_ascii/utf8/utf16le OFFSET TEXT · write_value_ascii/utf8/utf16le/bytes OFFSET EXPR · write_u16le/be OFFSET VALUE · write_f32/f64le/be OFFSET VALUE · copy DEST SOURCE SIZE · fill OFFSET SIZE BYTE · xor OFFSET SIZE BYTE",
        note_en: "Writes are planned and committed as one Undo step. Integer writes support signed/unsigned 8/16/32/64-bit values. Legacy text writes stay literal; write_value uses expressions. Float writes reject non-finite values and f32 overflow/underflow; f32 rounds to the nearest representable value.",
        note_zh: "写入统一规划并作为一次撤销提交。整数写入支持有/无符号 8/16/32/64 位。旧文本写入保持字面量；write_value 使用表达式。浮点写入拒绝非有限值及 f32 溢出/下溢；f32 舍入到可表示值。",
    },
    CommandGroup {
        title_en: "Context and output",
        title_zh: "上下文与输出",
        commands: "session · region_count · region INDEX · region_at OFFSET · message TEXT · message_value EXPR · let NAME session_length/region_count",
        note_en: "Context commands require host permission. Quoted text accepts \\n, \\r, \\t, \\\\ and \\xNN escapes.",
        note_zh: "上下文命令须由宿主授权。带引号的文本支持 \\n、\\r、\\t、\\\\ 和 \\xNN 转义。",
    },
    CommandGroup {
        title_en: "Structured results",
        title_zh: "结构化结果",
        commands: "publish NAME EXPR · publish_value NAME EXPR · publish_text NAME TEXT · publish_bytes NAME OFFSET SIZE · publish_bytes_next NAME SIZE · publish_scalar NAME OFFSET DTYPE · publish_scalar_next NAME DTYPE",
        note_en: "Publishes ordered, named values for integrations without parsing output text. Byte and scalar results retain source ranges for navigation and require read permission.",
        note_zh: "按顺序发布具名结果，集成端无需解析文本；字节和标量结果保留源范围供跳转，并需要读取权限。",
    },
    CommandGroup {
        title_en: "Published text from bytes",
        title_zh: "发布文档文本",
        commands: "publish_ascii/utf8/utf16le NAME OFFSET SIZE · publish_ascii/utf8/utf16le_next NAME SIZE · publish_ascii/utf8/utf16le_z NAME OFFSET MAX · publish_ascii/utf8/utf16le_z_next NAME MAX",
        note_en: "Publishes strictly decoded text with its source range. _z consumes the terminator; UTF-16LE sizes count code units. Invalid encoding fails the script.",
        note_zh: "严格解码并附带源范围；_z 包含终止符，UTF-16LE 长度按码元计。编码无效时脚本失败。",
    },
];

pub(super) fn show(ui: &mut egui::Ui, language: Language) {
    widgets::card(ui, |ui| {
        let secondary = theme::colors(ui.ctx()).text_secondary;
        for (index, group) in GROUPS.iter().enumerate() {
            if index != 0 {
                ui.add_space(5.0);
                ui.separator();
                ui.add_space(5.0);
            }
            ui.add(
                egui::Label::new(
                    RichText::new(localized(language, group.title_en, group.title_zh)).strong(),
                )
                .wrap(),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(group.commands)
                        .monospace()
                        .small()
                        .color(secondary),
                )
                .wrap(),
            );
            ui.add(egui::Label::new(localized(language, group.note_en, group.note_zh)).wrap());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_wraps_within_a_narrow_dialog_in_both_languages() {
        for language in [Language::English, Language::SimplifiedChinese] {
            let context = egui::Context::default();
            let output = context.run_ui(Default::default(), |ui| {
                ui.set_width(240.0);
                show(ui, language);
                assert!(ui.min_rect().width() <= 240.5);
            });
            output.drop_without_applying_deltas();
        }
    }
}
