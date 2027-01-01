pub(crate) fn localized(
    language: Language,
    english: &'static str,
    chinese: &'static str,
) -> &'static str {
    match language {
        Language::English => english,
        Language::SimplifiedChinese => chinese,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    English,
    SimplifiedChinese,
}

#[derive(Debug, Clone, Copy)]
pub enum Text {
    File,
    Edit,
    Search,
    Tools,
    View,
    Help,
    New,
    Open,
    OpenRecent,
    NoRecentFiles,
    ClearRecentFiles,
    OpenProcess,
    OpenRawDevice,
    Save,
    SaveAs,
    Reload,
    Undo,
    Redo,
    Cut,
    CopyHex,
    CopyAscii,
    FindReplace,
    PreviousResult,
    NextResult,
    Checksum,
    Compare,
    Disassembly,
    NumericSearch,
    Script,
    AndroidWorkbench,
    ImportHex,
    ExportSelection,
    ConvertSelection,
    Theme,
    System,
    Light,
    Dark,
    HighContrast,
    ScaleDensity,
    UiScale,
    Compact,
    Comfortable,
    Spacious,
    EditorDefaults,
    AdaptiveRowWidth,
    LittleEndian,
    BigEndian,
    WorkspacePanel,
    InspectorPanel,
    RestorePanels,
    Language,
    English,
    SimplifiedChinese,
    MemoryMap,
    Selection,
    Length,
    Insert,
    Overwrite,
    Dismiss,
    CancelAll,
    Tasks,
    ReadOnly,
    StandardUser,
    Administrator,
}

pub const fn tr(language: Language, text: Text) -> &'static str {
    match language {
        Language::English => english(text),
        Language::SimplifiedChinese => simplified_chinese(text),
    }
}

const fn english(text: Text) -> &'static str {
    match text {
        Text::File => "File",
        Text::Edit => "Edit",
        Text::Search => "Search",
        Text::Tools => "Tools",
        Text::View => "View",
        Text::Help => "Help",
        Text::New => "New",
        Text::Open => "Open…",
        Text::OpenRecent => "Open Recent",
        Text::NoRecentFiles => "No recent files",
        Text::ClearRecentFiles => "Clear recent files",
        Text::OpenProcess => "Open Process…",
        Text::OpenRawDevice => "Open Raw Disk / Volume…",
        Text::Save => "Save",
        Text::SaveAs => "Save As…",
        Text::Reload => "Reload / Refresh",
        Text::Undo => "Undo",
        Text::Redo => "Redo",
        Text::Cut => "Cut",
        Text::CopyHex => "Copy Hex",
        Text::CopyAscii => "Copy ASCII",
        Text::FindReplace => "Find / Replace",
        Text::PreviousResult => "Previous result",
        Text::NextResult => "Next result",
        Text::Checksum => "Calculate checksum / hash",
        Text::Compare => "Compare files…",
        Text::Disassembly => "Disassembly…",
        Text::NumericSearch => "Numeric search…",
        Text::Script => "FreeOrBit Script…",
        Text::AndroidWorkbench => "Android / ADB Workbench…",
        Text::ImportHex => "Import hex text…",
        Text::ExportSelection => "Export selection as hex text…",
        Text::ConvertSelection => "Convert selection…",
        Text::Theme => "THEME",
        Text::System => "System",
        Text::Light => "Light",
        Text::Dark => "Dark",
        Text::HighContrast => "High contrast",
        Text::ScaleDensity => "SCALE AND DENSITY",
        Text::UiScale => "UI scale",
        Text::Compact => "Compact",
        Text::Comfortable => "Comfortable",
        Text::Spacious => "Spacious",
        Text::EditorDefaults => "EDITOR DEFAULTS",
        Text::AdaptiveRowWidth => "Adaptive row width",
        Text::LittleEndian => "Little endian",
        Text::BigEndian => "Big endian",
        Text::WorkspacePanel => "Workspace panel",
        Text::InspectorPanel => "Inspector panel",
        Text::RestorePanels => "Restore workspace panels",
        Text::Language => "LANGUAGE",
        Text::English => "English",
        Text::SimplifiedChinese => "简体中文",
        Text::MemoryMap => "Memory Map",
        Text::Selection => "SELECTION",
        Text::Length => "LENGTH",
        Text::Insert => "INSERT",
        Text::Overwrite => "OVERWRITE",
        Text::Dismiss => "Dismiss",
        Text::CancelAll => "Cancel all",
        Text::Tasks => "TASKS",
        Text::ReadOnly => "READ ONLY",
        Text::StandardUser => "STANDARD USER",
        Text::Administrator => "ADMIN",
    }
}

const fn simplified_chinese(text: Text) -> &'static str {
    match text {
        Text::File => "文件",
        Text::Edit => "编辑",
        Text::Search => "搜索",
        Text::Tools => "工具",
        Text::View => "视图",
        Text::Help => "帮助",
        Text::New => "新建",
        Text::Open => "打开…",
        Text::OpenRecent => "最近打开",
        Text::NoRecentFiles => "暂无最近文件",
        Text::ClearRecentFiles => "清除最近文件",
        Text::OpenProcess => "打开进程内存…",
        Text::OpenRawDevice => "打开原始磁盘 / 卷…",
        Text::Save => "保存",
        Text::SaveAs => "另存为…",
        Text::Reload => "重新加载 / 刷新",
        Text::Undo => "撤销",
        Text::Redo => "重做",
        Text::Cut => "剪切",
        Text::CopyHex => "复制 Hex",
        Text::CopyAscii => "复制 ASCII",
        Text::FindReplace => "查找 / 替换",
        Text::PreviousResult => "上一个结果",
        Text::NextResult => "下一个结果",
        Text::Checksum => "计算校验和 / 哈希",
        Text::Compare => "比较文件…",
        Text::Disassembly => "反汇编…",
        Text::NumericSearch => "数值搜索…",
        Text::Script => "FreeOrBit 脚本…",
        Text::AndroidWorkbench => "Android / ADB 工作台…",
        Text::ImportHex => "导入十六进制文本…",
        Text::ExportSelection => "将选区导出为十六进制文本…",
        Text::ConvertSelection => "转换选区…",
        Text::Theme => "主题",
        Text::System => "跟随系统",
        Text::Light => "浅色",
        Text::Dark => "深色",
        Text::HighContrast => "高对比度",
        Text::ScaleDensity => "缩放与密度",
        Text::UiScale => "界面缩放",
        Text::Compact => "紧凑",
        Text::Comfortable => "舒适",
        Text::Spacious => "宽松",
        Text::EditorDefaults => "编辑器默认值",
        Text::AdaptiveRowWidth => "自适应行宽",
        Text::LittleEndian => "小端序",
        Text::BigEndian => "大端序",
        Text::WorkspacePanel => "工作区面板",
        Text::InspectorPanel => "检查器面板",
        Text::RestorePanels => "恢复工作区面板",
        Text::Language => "语言",
        Text::English => "English",
        Text::SimplifiedChinese => "简体中文",
        Text::MemoryMap => "内存映射",
        Text::Selection => "选区",
        Text::Length => "长度",
        Text::Insert => "插入",
        Text::Overwrite => "覆盖",
        Text::Dismiss => "关闭提示",
        Text::CancelAll => "全部取消",
        Text::Tasks => "任务",
        Text::ReadOnly => "只读",
        Text::StandardUser => "标准用户",
        Text::Administrator => "管理员",
    }
}

/// Per-context language keeps dock panels and independent tool windows in sync.
pub fn set_language(context: &eframe::egui::Context, language: Language) {
    context.data_mut(|data| data.insert_temp(eframe::egui::Id::new("ui_language"), language));
}

pub fn language(context: &eframe::egui::Context) -> Language {
    context.data(|data| {
        data.get_temp(eframe::egui::Id::new("ui_language"))
            .unwrap_or_default()
    })
}

/// Only call for interface copy, never for file names, commands or sample data.
pub fn text<'a>(context: &eframe::egui::Context, english: &'a str) -> &'a str {
    translate(language(context), english)
}

/// Only localize generated names. The session name stays stable for persistence.
pub(crate) fn document_name(
    language: Language,
    name: &str,
    unsaved: bool,
) -> std::borrow::Cow<'_, str> {
    if unsaved && language == Language::SimplifiedChinese {
        if name == "Untitled" {
            return "未命名".into();
        }
        if let Some(number) = name.strip_prefix("Untitled ")
            && !number.is_empty()
            && number.bytes().all(|b| b.is_ascii_digit())
        {
            return format!("未命名 {number}").into();
        }
    }
    name.into()
}

pub fn translate(language: Language, english: &str) -> &str {
    if language == Language::SimplifiedChinese
        && let Some((_, chinese)) = UI_TRANSLATIONS.iter().find(|(key, _)| *key == english)
    {
        return chinese;
    }
    english
}

/// Translate the stable prefix of a runtime status/error message while
/// preserving the dynamic diagnostic details (paths, addresses and OS text).
pub fn runtime_message(language: Language, message: &str) -> String {
    if language == Language::English {
        return message.to_owned();
    }
    const EXACT: &[(&str, &str)] = &[
        (
            "FreeOrBit is already running as administrator",
            "FreeOrBit 当前已以管理员身份运行",
        ),
        (
            "Save, export or undo all modified sessions before restarting as administrator",
            "以管理员身份重启前，请先保存、导出或撤销所有已修改会话",
        ),
        (
            "Probe the selected Android device ABI before installing",
            "安装前请先探测所选 Android 设备的 ABI",
        ),
        (
            "Selected frida-server is not an ELF binary",
            "所选 frida-server 不是 ELF 二进制文件",
        ),
        (
            "Selected process is no longer available",
            "所选进程已不可用",
        ),
        (
            "SeDebugPrivilege enabled for this run",
            "SeDebugPrivilege 已为本次运行启用",
        ),
        (
            "Background task returned an unknown result",
            "后台任务返回了未知结果",
        ),
        (
            "Search result discarded because the document changed",
            "文档已发生变化，搜索结果已丢弃",
        ),
        ("No matches found", "未找到匹配项"),
        (
            "Digest result discarded because the document changed",
            "文档已发生变化，摘要结果已丢弃",
        ),
        ("Nothing to convert", "没有可转换的内容"),
        ("Replaced 1 match", "已替换 1 个匹配项"),
    ];
    if let Some((_, chinese)) = EXACT.iter().find(|(english, _)| *english == message) {
        return (*chinese).to_owned();
    }
    if let Some(rest) = message.strip_prefix("Showing first ")
        && let Some(count) = rest.strip_suffix(" search results")
    {
        return format!("显示前 {count} 条搜索结果");
    }
    if let Some(rest) = message.strip_prefix("Replaced ")
        && let Some(count) = rest.strip_suffix(" matches as one undo step")
    {
        return format!("已替换 {count} 个匹配项（作为一个撤销步骤）");
    }
    if let Some(rest) = message.strip_prefix("Conversion preview limited to the first ")
        && let Some(bytes) = rest.strip_suffix(" bytes")
    {
        return format!("转换预览仅显示前 {bytes} 字节");
    }
    const PREFIXES: &[(&str, &str)] = &[
        ("Settings: ", "设置："),
        ("Workspace autosave: ", "工作区自动保存："),
        (
            "Process refresh before write review: ",
            "写入预览前刷新进程：",
        ),
        ("Cannot read edited overlay: ", "无法读取编辑覆盖层："),
        ("Controlled process write: ", "受控进程写入："),
        ("Controlled disk overlay limit: ", "受控磁盘覆盖层限制："),
        ("Cannot read device overlay: ", "无法读取设备覆盖层："),
        ("Controlled device write: ", "受控设备写入："),
        ("Open raw device: ", "打开原始设备："),
        ("Windows integration: ", "Windows 集成："),
        ("Locate executable: ", "定位可执行文件："),
        ("Restart as administrator: ", "以管理员身份重启："),
        ("Script: ", "脚本："),
        ("ADB: ", "ADB："),
        ("Frida: ", "Frida："),
        ("frida-server: ", "frida-server："),
        ("Cannot inspect frida-server: ", "无法检查 frida-server："),
        (
            "Frida server audit unavailable: ",
            "Frida 服务端审计不可用：",
        ),
        ("Frida output export: ", "Frida 输出导出："),
        ("Process list: ", "进程列表："),
        ("Attach process: ", "附加进程："),
        ("SeDebugPrivilege: ", "SeDebugPrivilege："),
        ("Memory map: ", "内存映射："),
        ("Memory snapshot: ", "内存快照："),
        ("Recent file no longer exists: ", "最近文件已不存在："),
        ("File no longer exists: ", "文件已不存在："),
        ("Go To: ", "转到："),
        ("Search: ", "搜索："),
        ("Digest: ", "摘要："),
        ("Static analysis: ", "静态分析："),
        ("Background task: ", "后台任务："),
        ("Byte tools: ", "字节工具："),
        ("Read snapshot: ", "读取快照："),
        ("Compare LIVE memory: ", "比较实时内存："),
        ("Disassembly: ", "反汇编："),
        ("Error: ", "错误："),
    ];
    PREFIXES
        .iter()
        .find_map(|(english, chinese)| {
            message
                .strip_prefix(english)
                .map(|detail| format!("{chinese}{detail}"))
        })
        .unwrap_or_else(|| message.to_owned())
}

const UI_TRANSLATIONS: &[(&str, &str)] = &[
    (
        "I am authorized to instrument this device and accept root/process risk.",
        "我已获授权对该设备进行插桩，并接受 root 权限及进程操作风险。",
    ),
    (
        "I understand that LIVE process state may change and Undo is best effort only.",
        "我理解实时进程状态可能变化，撤销只能尽力恢复，无法保证成功。",
    ),
    (
        "Attempt FSCTL_LOCK_VOLUME for each range (recommended for volume paths)",
        "尝试为每个范围执行 FSCTL_LOCK_VOLUME 锁卷（卷路径推荐开启）",
    ),
    (
        "Dismount the volume after locking (can disrupt running applications)",
        "锁定后卸载卷（可能中断正在运行的应用）",
    ),
    (
        "I verified the exact device, physical offsets/LBAs and replacement bytes above.",
        "我已核对上述目标设备、物理偏移 / LBA 和待写入字节。",
    ),
    ("Readable", "可读"),
    ("Writable", "可写"),
    ("Executable", "可执行"),
    ("Guard", "保护页"),
    ("Highlight matching bytes", "高亮相同字节"),
    ("Size", "大小"),
    ("Edit Structure Field", "编辑结构字段"),
    ("Edit field value", "编辑字段值"),
    (
        "Enter a replacement value for this field. The document is updated only after you confirm.",
        "输入此字段的替换值，确认后才会修改文档。",
    ),
    (
        "Hex bytes, e.g. DE AD BE EF",
        "十六进制字节，例如 DE AD BE EF",
    ),
    (
        "ASCII text with the exact field length",
        "与字段长度相同的 ASCII 文本",
    ),
    (
        "Decimal or 0x-prefixed integer; decimal float",
        "十进制或 0x 前缀整数；十进制浮点数",
    ),
    ("Add bookmark", "添加书签"),
    ("Add folder…", "添加文件夹…"),
    ("Attach read-only", "只读附加"),
    ("Built-in detection", "内置识别"),
    ("Diagnostics", "诊断信息"),
    ("Additional diagnostics are hidden", "其余诊断信息已隐藏"),
    ("Byte comparison matrix", "字节比较矩阵"),
    ("Byte offset / LBA", "字节偏移 / LBA"),
    ("Byte order", "字节序"),
    ("Bytes", "字节"),
    ("CAPABILITIES", "功能"),
    ("Cancel", "取消"),
    ("Choose GumJS / IL2CPP .js…", "选择 GumJS / IL2CPP 脚本…"),
    ("Choose local server…", "选择本地服务端…"),
    ("Clear", "清除"),
    ("Close", "关闭"),
    ("Close Others", "关闭其他标签"),
    ("Collapse subtree", "折叠子树"),
    ("Convert selection…", "转换选区…"),
    ("Copy ASCII", "复制 ASCII"),
    (
        "Copy Hex                    Ctrl+C",
        "复制十六进制              Ctrl+C",
    ),
    ("Copy Path", "复制路径"),
    ("Copy offset", "复制偏移"),
    ("Copy path", "复制路径"),
    ("Copy preview", "复制预览"),
    ("Copy value", "复制值"),
    ("Copy display value", "复制显示值"),
    ("Display value", "显示值"),
    ("Raw value", "原始值"),
    ("DEVICE", "设备"),
    ("DISK", "磁盘"),
    ("Dec", "递减"),
    ("Decoded instructions", "解码指令"),
    ("Device path", "设备路径"),
    ("Disassemble here", "从此处反汇编"),
    ("Discard and Reload", "放弃修改并重新加载"),
    ("Don't Save", "不保存"),
    ("Double-click to navigate", "双击跳转"),
    ("Dump RVA to tab", "转储 RVA 到新标签"),
    ("Dump VA", "转储虚拟地址"),
    ("Dump to tab", "转储到新标签"),
    ("Edit value…", "编辑值…"),
    ("Enable for this run", "仅本次运行启用"),
    (
        "Enter a minimum, a maximum, or both.",
        "请输入下限、上限或两者。",
    ),
    ("Expand subtree", "展开子树"),
    ("Export matching bytes…", "导出相同字节…"),
    ("Export output…", "导出输出…"),
    ("Export selection…", "导出选区…"),
    ("Export…", "导出…"),
    ("FRIDA SERVER LIFECYCLE", "Frida 服务端管理"),
    ("FRIDA SIDECAR", "Frida 独立进程"),
    ("Fill", "填充"),
    ("Fill selection with 00", "用 00 填充选区"),
    ("Fill selection with FF", "用 FF 填充选区"),
    ("Filter", "筛选"),
    (
        "Filter fields, paths, types, or values…",
        "筛选字段、路径、类型或值…",
    ),
    (
        "Filter address, state, type, module or path",
        "按地址、状态、类型、模块或路径筛选",
    ),
    ("Filter by name, PID or path", "按名称、PID 或路径筛选"),
    ("Filter packages/processes", "筛选软件包或进程"),
    ("Find next", "查找下一个"),
    ("First readable region", "首个可读区域"),
    ("Go to address", "转到地址"),
    ("Hex comparison", "十六进制比较"),
    (
        "Hex replacement accepts bytes such as 90 FF; an empty value deletes matches.",
        "十六进制替换值支持 90 FF 等字节；留空将删除匹配内容。",
    ),
    (
        "Hex-view addresses are relative to this virtual address",
        "十六进制视图中的地址以此虚拟地址为基准",
    ),
    ("IL2CPP summary", "IL2CPP 概要"),
    ("Inc", "递增"),
    (
        "Large byte fields show a preview; edit the full range in the hex editor.",
        "大型字节字段仅显示预览；请在十六进制编辑器中编辑完整范围。",
    ),
    ("LAYOUT PRESETS", "布局预设"),
    ("LIVE", "实时"),
    ("List processes", "列出进程"),
    ("Load JSON…", "加载 JSON…"),
    ("Load a JSON safe template", "加载 JSON 安全模板"),
    ("External", "外部模板"),
    (
        "Decimal or 0x-prefixed unsigned integer",
        "十进制或 0x 前缀的无符号整数",
    ),
    (
        "UTF-8 text; exact byte length; use \\n and \\u{HEX} escapes",
        "UTF-8 文本；字节长度必须精确匹配；可用 \\n 和 \\u{HEX} 转义",
    ),
    (
        "UTF-16LE text; exact byte length; use \\n and \\u{HEX} escapes",
        "UTF-16LE 文本；字节长度必须精确匹配；可用 \\n 和 \\u{HEX} 转义",
    ),
    (
        "Encoded text must use exactly the field's byte length; escapes are supported.",
        "编码后的字节数必须与字段长度一致；支持文本转义。",
    ),
    (
        "Only this bit slice changes; neighboring bits are preserved.",
        "只修改当前位段，其余位保持不变。",
    ),
    ("JSON safe template", "JSON 安全模板"),
    ("schema", "模式版本"),
    ("Locate", "定位"),
    (
        "Locate structure field       Ctrl+J",
        "定位结构字段              Ctrl+J",
    ),
    (
        "Locate the deepest field at the cursor (Ctrl+J)",
        "定位光标所在的最深层字段（Ctrl+J）",
    ),
    ("Logcat (500)", "日志（500 行）"),
    ("MEMORY AND BUILT-IN AGENTS", "内存与内置脚本"),
    ("Maximum", "上限"),
    ("Merge", "合并"),
    ("Minimum", "下限"),
    ("Module", "模块"),
    ("Modules JSON", "模块 JSON"),
    ("NEW ", "新建"),
    ("Name", "名称"),
    ("Navigate to offset", "跳转到偏移"),
    ("No data", "暂无数据"),
    ("No matching fields", "没有匹配的字段"),
    (
        "No decoded instructions in the active range.",
        "当前范围内没有解码指令。",
    ),
    ("ORF / Sliding-window parser…", "ORF / 滑动窗口解析器…"),
    ("OUTPUT", "输出"),
    ("Offset", "偏移"),
    ("Open read-only", "只读打开"),
    ("Optional", "可选"),
    ("PACKAGES", "软件包"),
    ("PID or application identifier", "PID 或应用标识"),
    ("PROCESSES", "进程"),
    ("PULL AND OPEN", "拉取并打开"),
    ("Packages", "软件包"),
    (
        "Paste                       Ctrl+V",
        "粘贴                      Ctrl+V",
    ),
    ("Probe", "检测"),
    ("Probe version", "检测版本"),
    ("Processes", "进程"),
    ("Pull…", "拉取…"),
    ("Push + chmod", "推送并设置权限"),
    ("Refresh", "刷新"),
    ("Refresh devices", "刷新设备"),
    ("Replace", "替换"),
    ("Replace all", "全部替换"),
    ("Replace current", "替换当前项"),
    ("Replacement value", "替换值"),
    ("Reveal in Explorer", "在资源管理器中显示"),
    ("Run", "运行"),
    ("Run once", "运行一次"),
    ("SAFE SHELL", "安全 Shell"),
    ("SAFETY MODEL", "安全机制"),
    ("Save", "保存"),
    ("Scanning…", "正在扫描…"),
    ("Scope", "范围"),
    ("Search", "搜索"),
    (
        "Select an address to navigate to its file offset.",
        "选择地址可跳转到对应文件偏移。",
    ),
    ("Selected", "已选择"),
    ("Selection", "选区"),
    ("Slice length", "读取长度"),
    ("Snapshot region", "创建区域快照"),
    ("Start", "开始"),
    ("Start VA (optional)", "起始虚拟地址（可选）"),
    ("Stop + cleanup", "停止并清理"),
    ("Swap 16", "交换 16 位字节序"),
    ("Swap 32", "交换 32 位字节序"),
    ("Target mode", "目标模式"),
    ("Type", "类型"),
    ("Type FRIDA SERVER", "输入 FRIDA SERVER 确认"),
    ("Type WRITE DISK", "输入 WRITE DISK 确认"),
    ("Write Field", "写入字段"),
    ("Write and verify", "写入并校验"),
    ("Write sectors and verify", "写入扇区并校验"),
    ("No active device", "尚未选择设备"),
    (
        "Select a connected device on the Device page before running ADB tools.",
        "运行 ADB 工具前，请先在设备页选择已连接的设备。",
    ),
    ("Choose how to combine bookmarks", "选择书签合并方式"),
    (
        "Merge preserves existing offsets. Replace discards the current bookmark list.",
        "合并会保留现有偏移；替换会丢弃当前书签列表。",
    ),
    ("Instruction decoder", "指令解码器"),
    (
        "Automatically follows the active cursor, selection and document revision.",
        "自动跟随当前光标、选区和文档修改。",
    ),
    ("Active range", "当前范围"),
    ("Disassembly architecture", "反汇编架构"),
    ("Address", "地址"),
    ("Mnem.", "助记符"),
    ("Mnemonic", "助记符"),
    ("Operands", "操作数"),
    ("File", "文件"),
    ("Search numeric values", "搜索数值"),
    ("Numeric search", "数值搜索"),
    (
        "Find typed values at every byte offset within an inclusive range.",
        "在指定范围内逐字节搜索符合条件的数值，包含上下限。",
    ),
    ("No numeric results", "暂无数值搜索结果"),
    (
        "Enter a minimum, a maximum, or both, then run the search.",
        "输入下限、上限或两者，然后开始搜索。",
    ),
    ("Raw bytes", "原始字节"),
    ("Value", "值"),
    ("Numeric type", "数值类型"),
    ("Search scope", "搜索范围"),
    ("Whole document", "整个文档"),
    ("Cursor to end", "从光标到末尾"),
    ("Hex bytes", "十六进制字节"),
    ("ASCII text", "ASCII 文本"),
    ("8 bytes per row", "每行 8 字节"),
    ("16 bytes per row", "每行 16 字节"),
    ("32 bytes per row", "每行 32 字节"),
    ("Machine", "目标机器"),
    ("Image base", "映像基址"),
    ("Entry point RVA", "入口点 RVA"),
    ("Entry point file offset", "入口点文件偏移"),
    ("Entry point section", "入口点所在节"),
    ("Size of image", "映像大小"),
    ("Size of headers", "头部大小"),
    ("Section alignment", "节区对齐"),
    ("File alignment", "文件对齐"),
    ("PE checksum", "PE 校验和"),
    ("Characteristics", "特征标志"),
    ("DLL characteristics", "DLL 特征标志"),
    ("Overlay", "附加数据"),
    (
        "Process and raw-device sessions open read-only by default.",
        "进程和原始设备会话默认以只读方式打开。",
    ),
    (
        "Process writes require transient rights, explicit typed confirmation, verification and audit.",
        "写入进程需要临时权限、手动输入确认、校验和审计。",
    ),
    (
        "Scripts and templates are bounded and never receive native handles.",
        "脚本和模板受资源限制，不会获得原生句柄。",
    ),
    (
        "Long analysis work uses immutable snapshots and cancellable jobs.",
        "耗时分析使用不可变快照，并支持取消任务。",
    ),
    (
        "Authorized devices only · local binary · fixed FreeOrBit remote path",
        "仅限已授权设备 · 本地程序文件 · 固定远端路径",
    ),
    (
        "No automatic download is performed: verify the official source, version and architecture before selecting the binary.",
        "不会自动下载：请选择来源可信、版本和架构匹配的官方程序。",
    ),
    (
        "Choose a local destination, then open the pulled file in a new tab.",
        "选择本地保存位置，拉取后在新标签中打开文件。",
    ),
    ("Absolute VA · max 1 MiB", "绝对虚拟地址 · 最大 1 MiB"),
    (
        "Quiet execution, 15-second inner timeout, bounded output",
        "静默执行 · 内部超时 15 秒 · 输出大小受限",
    ),
    (
        "Spawn arguments: one argv item per line (max 32 / 8 KiB)",
        "启动参数：每行一项（最多 32 项 / 8 KiB）",
    ),
    (
        "Spawn mode always uses --kill-on-exit so a failed or timed-out probe does not leave an orphan target.",
        "启动模式始终使用 --kill-on-exit，避免检测失败或超时后留下孤立进程。",
    ),
    (
        "The originating device session changed; this plan is stale.",
        "原始设备会话已变化，此写入计划已失效。",
    ),
    (
        "The originating session or revision changed. Close this review and create a new plan.",
        "原始会话或版本已变化。请关闭此预览并重新创建计划。",
    ),
    (
        "This widens which Windows processes the current FreeOrBit instance may inspect.",
        "这会扩大当前 FreeOrBit 实例可检查的 Windows 进程范围。",
    ),
    (
        "Administrator tokens may still lack this privilege; Windows will report that explicitly.",
        "管理员令牌也可能缺少此权限；Windows 会明确报告该情况。",
    ),
    (
        "SeDebugPrivilege: Enabled for this run",
        "SeDebugPrivilege：已为本次运行启用",
    ),
    (
        "64-bit Hex/ASCII editing · PE and common formats · search/replace · hashes",
        "64 位十六进制 / ASCII 编辑 · PE 与常见格式 · 查找替换 · 哈希",
    ),
    (
        "disassembly · compare · ORF/numeric scans · memory maps/snapshots · ADB",
        "反汇编 · 文件比较 · ORF / 数值扫描 · 内存映射与快照 · ADB",
    ),
    (
        "64 KiB source · 1,000 statements · 1 MiB access · 64 KiB output",
        "脚本 64 KiB · 1,000 条语句 · 访问 1 MiB · 输出 64 KiB",
    ),
    (
        "Built-in agents are one-shot, bounded and cleaned up after Attach; output is strict marker JSON, not a persistent RPC session.",
        "内置脚本单次执行、受资源限制，附加结束后自动清理；输出为标记 JSON，不建立持久 RPC 会话。",
    ),
    (
        "Optional and isolated: CLI failures do not affect ADB or the editor. Uses the selected ADB serial when present.",
        "可选且独立运行：命令行失败不影响 ADB 或编辑器；优先使用已选设备的序列号。",
    ),
    (
        "It does not acquire target handles now, does not persist across restart, and does not bypass controlled-write confirmation, race checks, verification or audit.",
        "此操作不会立即获取目标句柄，重启后失效，也不会绕过受控写入确认、竞争检查、校验或审计。",
    ),
    (
        "Arguments are split on whitespace and passed directly after `adb shell --`; quoting, pipes, redirection and shell operators are intentionally unsupported.",
        "参数按空白分隔，直接传给 adb shell --；不支持引号、管道、重定向或 Shell 运算符。",
    ),
    ("ADB executable", "ADB 可执行文件"),
    (
        "adb or absolute platform-tools path",
        "adb 或 platform-tools 的绝对路径",
    ),
    ("No device selected", "未选择设备"),
    ("unknown model", "未知型号"),
    ("unknown", "未知"),
    ("Android device", "Android 设备"),
    ("not installed / unavailable", "未安装 / 不可用"),
    ("Package", "软件包"),
    ("Process", "进程"),
    ("Architecture", "架构"),
    ("Image path", "映像路径"),
    ("Unavailable", "不可用"),
    ("Attach", "附加"),
    ("Spawn", "启动"),
    (
        "frida or absolute frida.exe path",
        "frida 或 frida.exe 的绝对路径",
    ),
    (
        "Apache-2.0 · FreeOrBit contributors",
        "Apache-2.0 · FreeOrBit 贡献者",
    ),
    ("About FreeOrBit…", "关于 FreeOrBit…"),
    ("Extension", "扩展名"),
    ("Current handler", "当前处理程序"),
    ("Use", "使用"),
    ("Binary workspace", "二进制工作区"),
    ("Memory workspace", "内存工作区"),
    ("Compare workspace", "比较工作区"),
    ("Layout", "布局"),
    ("Panels", "面板"),
    ("More", "更多"),
    ("Hex", "十六进制"),
    ("Value contains", "数值包含"),
    ("to", "至"),
    ("Phase", "阶段"),
    ("Parsed value", "解析值"),
    ("Property", "属性"),
    ("Metric", "指标"),
    ("Region", "区域"),
    ("Kind", "类型"),
    ("Enc.", "编码"),
    ("Chars", "字符数"),
    ("String", "字符串"),
    ("Ordinal", "序号"),
    ("Function", "函数"),
    ("File offset", "文件偏移"),
    ("Forwarder", "转发目标"),
    (
        "Select a readable region up to 256 MiB",
        "请选择不超过 256 MiB 的可读区域",
    ),
    ("All types", "所有类型"),
    ("Memory region type", "内存区域类型"),
    ("Image", "映像"),
    ("Mapped", "映射"),
    ("Private", "私有"),
    ("Already running as administrator", "当前已以管理员身份运行"),
    ("UTF-8 text", "UTF-8 文本"),
    ("UTF-16 LE text", "UTF-16 LE 文本"),
    ("UTF-16 BE text", "UTF-16 BE 文本"),
    ("int8 (signed)", "有符号 int8"),
    ("uint8", "无符号 uint8"),
    ("int16 little-endian", "int16 小端序"),
    ("int16 big-endian", "int16 大端序"),
    ("uint16 little-endian", "uint16 小端序"),
    ("uint16 big-endian", "uint16 大端序"),
    ("int32 little-endian", "int32 小端序"),
    ("int32 big-endian", "int32 大端序"),
    ("uint32 little-endian", "uint32 小端序"),
    ("uint32 big-endian", "uint32 大端序"),
    ("int64 little-endian", "int64 小端序"),
    ("int64 big-endian", "int64 大端序"),
    ("uint64 little-endian", "uint64 小端序"),
    ("uint64 big-endian", "uint64 大端序"),
    ("float16 little-endian", "float16 小端序"),
    ("float16 big-endian", "float16 大端序"),
    ("float32 little-endian", "float32 小端序"),
    ("float32 big-endian", "float32 大端序"),
    ("float64 little-endian", "float64 小端序"),
    ("float64 big-endian", "float64 大端序"),
    ("Unknown", "未知"),
    (
        "Enter or click to navigate · Right-click to copy value",
        "按 Enter 或单击跳转 · 右键复制数值",
    ),
    ("Unknown binary", "未知二进制格式"),
    ("Unknown PE machine", "未知 PE 架构"),
    ("Little endian", "小端序"),
    ("Big endian", "大端序"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_names_only_change_in_the_view() {
        let zh = Language::SimplifiedChinese;
        assert_eq!(document_name(zh, "Untitled", true), "未命名");
        assert_eq!(document_name(zh, "Untitled 3", true), "未命名 3");
        assert_eq!(document_name(zh, "Untitled 3", false), "Untitled 3");
        assert_eq!(document_name(zh, "Untitled draft", true), "Untitled draft");
        assert_eq!(
            document_name(Language::English, "Untitled", true),
            "Untitled"
        );
    }

    #[test]
    fn interface_catalog_has_unique_keys_and_chinese_translations() {
        let mut keys = std::collections::HashSet::new();
        for &(english, chinese) in UI_TRANSLATIONS {
            assert!(keys.insert(english), "duplicate translation: {english}");
            assert!(
                chinese
                    .chars()
                    .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
                "{english}"
            );
            assert_eq!(translate(Language::English, english), english);
            assert_eq!(translate(Language::SimplifiedChinese, english), chinese);
        }
    }

    #[test]
    fn language_switches_are_context_local_and_preserve_unknown_text() {
        let context = eframe::egui::Context::default();
        set_language(&context, Language::SimplifiedChinese);
        assert_eq!(text(&context, "Refresh"), "刷新");
        assert_eq!(text(&context, "mov rax, [rbx]"), "mov rax, [rbx]");
        set_language(&context, Language::English);
        assert_eq!(text(&context, "Refresh"), "Refresh");
    }

    #[test]
    fn runtime_messages_translate_known_prefixes_and_preserve_details() {
        assert_eq!(
            runtime_message(Language::SimplifiedChinese, "ADB: exit code 127"),
            "ADB：exit code 127"
        );
        assert_eq!(
            runtime_message(Language::SimplifiedChinese, "opaque diagnostic"),
            "opaque diagnostic"
        );
    }

    #[test]
    fn both_languages_cover_every_declared_key() {
        assert_eq!(tr(Language::English, Text::File), "File");
        assert_eq!(tr(Language::SimplifiedChinese, Text::File), "文件");
        assert_eq!(
            tr(Language::SimplifiedChinese, Text::HighContrast),
            "高对比度"
        );
    }
}
