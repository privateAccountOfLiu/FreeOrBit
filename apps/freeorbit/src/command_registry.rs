use crate::ui::i18n::{Language, localized};

mod availability;
pub(crate) use availability::CommandAvailability;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppCommand {
    NewDocument,
    OpenFile,
    OpenProcess,
    OpenRawDevice,
    Save,
    SaveAs,
    Reload,
    CloseTab,
    PreviousTab,
    NextTab,
    Undo,
    Redo,
    FindReplace,
    GoToAddress,
    AddBookmark,
    PreviousResult,
    NextResult,
    StaticAnalysis,
    Checksum,
    CompareFiles,
    Disassembly,
    Orf,
    NumericSearch,
    Script,
    AndroidWorkbench,
    BinaryWorkspace,
    MemoryWorkspace,
    CompareWorkspace,
    ToggleExplorer,
    ToggleInspector,
    About,
}

impl AppCommand {
    pub(crate) const ALL: [Self; 31] = [
        Self::NewDocument,
        Self::OpenFile,
        Self::OpenProcess,
        Self::OpenRawDevice,
        Self::Save,
        Self::SaveAs,
        Self::Reload,
        Self::CloseTab,
        Self::PreviousTab,
        Self::NextTab,
        Self::Undo,
        Self::Redo,
        Self::FindReplace,
        Self::GoToAddress,
        Self::AddBookmark,
        Self::PreviousResult,
        Self::NextResult,
        Self::StaticAnalysis,
        Self::Checksum,
        Self::CompareFiles,
        Self::Disassembly,
        Self::Orf,
        Self::NumericSearch,
        Self::Script,
        Self::AndroidWorkbench,
        Self::BinaryWorkspace,
        Self::MemoryWorkspace,
        Self::CompareWorkspace,
        Self::ToggleExplorer,
        Self::ToggleInspector,
        Self::About,
    ];

    pub(crate) const fn shortcut(self) -> &'static str {
        match self {
            Self::NewDocument => "Ctrl+N",
            Self::OpenFile => "Ctrl+O",
            Self::OpenProcess => "Ctrl+Shift+O",
            Self::Save => "Ctrl+S",
            Self::SaveAs => "Ctrl+Shift+S",
            Self::Reload => "F5",
            Self::CloseTab => "Ctrl+W",
            Self::PreviousTab => "Ctrl+Shift+Tab",
            Self::NextTab => "Ctrl+Tab",
            Self::Undo => "Ctrl+Z",
            Self::Redo => "Ctrl+Shift+Z",
            Self::FindReplace => "Ctrl+F",
            Self::GoToAddress => "Ctrl+G",
            Self::AddBookmark => "Ctrl+B",
            Self::PreviousResult => "Shift+F3",
            Self::NextResult => "F3",
            _ => "",
        }
    }

    pub(crate) const fn category(self) -> &'static str {
        match self {
            Self::NewDocument
            | Self::OpenFile
            | Self::OpenProcess
            | Self::OpenRawDevice
            | Self::Save
            | Self::SaveAs
            | Self::Reload
            | Self::CloseTab => "File",
            Self::Undo | Self::Redo => "Edit",
            Self::FindReplace | Self::PreviousResult | Self::NextResult => "Search",
            Self::GoToAddress | Self::AddBookmark => "Edit",
            Self::StaticAnalysis
            | Self::Checksum
            | Self::CompareFiles
            | Self::Disassembly
            | Self::Orf
            | Self::NumericSearch
            | Self::Script
            | Self::AndroidWorkbench => "Tools",
            Self::BinaryWorkspace
            | Self::MemoryWorkspace
            | Self::CompareWorkspace
            | Self::PreviousTab
            | Self::NextTab
            | Self::ToggleExplorer
            | Self::ToggleInspector => "View",
            Self::About => "Help",
        }
    }

    pub(crate) fn title(self, language: Language) -> &'static str {
        match self {
            Self::NewDocument => localized(language, "New Document", "新建文档"),
            Self::OpenFile => localized(language, "Open File", "打开文件"),
            Self::OpenProcess => localized(language, "Open Process", "打开进程"),
            Self::OpenRawDevice => {
                localized(language, "Open Raw Disk / Volume", "打开原始磁盘 / 卷")
            }
            Self::Save => localized(language, "Save", "保存"),
            Self::SaveAs => localized(language, "Save As", "另存为"),
            Self::Reload => localized(language, "Reload / Refresh", "重新加载 / 刷新"),
            Self::CloseTab => localized(language, "Close Current Tab", "关闭当前标签页"),
            Self::PreviousTab => localized(language, "Previous Tab", "上一个标签页"),
            Self::NextTab => localized(language, "Next Tab", "下一个标签页"),
            Self::Undo => localized(language, "Undo", "撤销"),
            Self::Redo => localized(language, "Redo", "重做"),
            Self::FindReplace => localized(language, "Find & Replace", "查找和替换"),
            Self::GoToAddress => localized(language, "Go to Address", "转到地址"),
            Self::AddBookmark => localized(language, "Add Bookmark at Cursor", "在光标处添加书签"),
            Self::PreviousResult => localized(language, "Previous Search Result", "上一个搜索结果"),
            Self::NextResult => localized(language, "Next Search Result", "下一个搜索结果"),
            Self::StaticAnalysis => localized(language, "Open Static Analysis", "打开静态分析"),
            Self::Checksum => localized(language, "Calculate Checksum / Hash", "计算校验和 / 哈希"),
            Self::CompareFiles => localized(language, "Compare Files", "比较文件"),
            Self::Disassembly => localized(language, "Open Disassembly", "打开反汇编"),
            Self::Orf => localized(language, "Open ORF Parser", "打开 ORF 解析器"),
            Self::NumericSearch => localized(language, "Open Numeric Search", "打开数值搜索"),
            Self::Script => localized(language, "Open Script Workbench", "打开脚本工作台"),
            Self::AndroidWorkbench => localized(
                language,
                "Open Android / ADB Workbench",
                "打开 Android / ADB 工作台",
            ),
            Self::BinaryWorkspace => {
                localized(language, "Use Binary Workspace", "使用二进制工作区")
            }
            Self::MemoryWorkspace => localized(language, "Use Memory Workspace", "使用内存工作区"),
            Self::CompareWorkspace => {
                localized(language, "Use Compare Workspace", "使用比较工作区")
            }
            Self::ToggleExplorer => localized(language, "Toggle Explorer", "显示或隐藏资源管理器"),
            Self::ToggleInspector => localized(language, "Toggle Inspector", "显示或隐藏检查器"),
            Self::About => localized(language, "About FreeOrBit", "关于 FreeOrBit"),
        }
    }

    pub(crate) fn keywords(self) -> &'static str {
        match self {
            Self::NewDocument => "new create blank",
            Self::OpenFile => "open import binary file",
            Self::OpenProcess => "process memory live attach pid",
            Self::OpenRawDevice => "raw disk volume physical device",
            Self::Save => "save write file",
            Self::SaveAs => "save as export copy",
            Self::Reload => "reload refresh live device",
            Self::CloseTab => "close current document tab",
            Self::PreviousTab => "previous document tab cycle switch",
            Self::NextTab => "next document tab cycle switch",
            Self::Undo => "undo revert edit",
            Self::Redo => "redo repeat edit",
            Self::FindReplace => "find replace search text bytes",
            Self::GoToAddress => "go to address offset jump navigate",
            Self::AddBookmark => "bookmark add mark offset",
            Self::PreviousResult => "previous search result match",
            Self::NextResult => "next search result match",
            Self::StaticAnalysis => {
                "static analysis pe elf macho imports exports sections strings metadata"
            }
            Self::Checksum => "checksum hash digest md5 sha",
            Self::CompareFiles => "compare diff files",
            Self::Disassembly => "disassembly asm instructions capstone",
            Self::Orf => "orf sliding window parser",
            Self::NumericSearch => "numeric typed value scan",
            Self::Script => "script automation bounded dsl",
            Self::AndroidWorkbench => "android adb frida il2cpp",
            Self::BinaryWorkspace => "layout binary workspace panels",
            Self::MemoryWorkspace => "layout memory workspace panels",
            Self::CompareWorkspace => "layout compare workspace panels",
            Self::ToggleExplorer => "show hide explorer left panel",
            Self::ToggleInspector => "show hide inspector right panel",
            Self::About => "about version information",
        }
    }
}

pub(crate) fn command_matches(query: &str, language: Language) -> Vec<AppCommand> {
    let terms = query
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>();
    if terms.is_empty() {
        return AppCommand::ALL.to_vec();
    }
    let mut matches = AppCommand::ALL
        .into_iter()
        .filter_map(|command| {
            let title = command.title(language).to_ascii_lowercase();
            let searchable = format!(
                "{title} {} {} {}",
                command.category(),
                command.keywords(),
                command.shortcut()
            )
            .to_ascii_lowercase();
            if !terms.iter().all(|term| searchable.contains(term)) {
                return None;
            }
            let score = if title.starts_with(&terms[0]) {
                0
            } else if title.contains(&terms[0]) {
                1
            } else {
                2
            };
            Some((score, command))
        })
        .collect::<Vec<_>>();
    matches.sort_by_key(|(score, command)| (*score, command.title(language)));
    matches.into_iter().map(|(_, command)| command).collect()
}
