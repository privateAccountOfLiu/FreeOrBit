param(
    [string]$OutputDirectory = "artifacts/ui",
    [string[]]$Names = @(),
    [string]$Executable = "",
    [string]$SampleFile = "",
    [ValidateSet("en", "zh-CN")][string]$Language = "en"
)

$ErrorActionPreference = "Stop"
$workspace = Split-Path -Parent $PSScriptRoot
$output = Join-Path $workspace $OutputDirectory
New-Item -ItemType Directory -Path $output -Force | Out-Null

Push-Location $workspace
try {
    if ($Executable) {
        $executablePath = (Resolve-Path -LiteralPath $Executable -ErrorAction Stop).Path
    } else {
        cargo build -p freeorbit --quiet
        if ($LASTEXITCODE -ne 0) {
            throw "FreeOrBit debug build failed with exit code $LASTEXITCODE"
        }
        $executablePath = Join-Path $workspace "target/debug/freeorbit.exe"
    }
    $samplePath = if ($SampleFile) { (Resolve-Path -LiteralPath $SampleFile -ErrorAction Stop).Path } else { $executablePath }
    $captures = @(
        @{ Name = "shell-light"; Theme = "light"; Size = "1360x860"; Scenario = ""; File = "" },
        @{ Name = "shell-dark"; Theme = "dark"; Size = "1360x860"; Scenario = ""; File = "" },
        @{ Name = "shell-high-contrast"; Theme = "high-contrast"; Size = "1360x860"; Scenario = ""; File = "" },
        @{ Name = "empty-state"; Theme = "dark"; Size = "1360x720"; Scenario = ""; File = "" },
        @{ Name = "empty-state-compact"; Theme = "dark"; Size = "800x450"; Scenario = ""; File = "" },
        @{ Name = "workbench"; Theme = "dark"; Size = "1360x860"; Scenario = ""; File = $samplePath },
        @{ Name = "inspector-task"; Theme = "dark"; Size = "1440x900"; Scenario = "task-preview"; File = $samplePath },
        @{ Name = "notification-wide"; Theme = "dark"; Size = "1360x860"; Scenario = "notification"; File = $samplePath },
        @{ Name = "analysis-wide"; Theme = "dark"; Size = "1440x900"; Scenario = "analysis-workspace"; File = $samplePath },
        @{ Name = "compare-wide"; Theme = "dark"; Size = "1440x900"; Scenario = "compare"; File = $samplePath },
        @{ Name = "orf-wide"; Theme = "dark"; Size = "1600x1000"; Scenario = "orf-results"; File = $samplePath },
        @{ Name = "hash-wide"; Theme = "dark"; Size = "1440x900"; Scenario = "checksum"; File = "" },
        @{ Name = "workbench-compact"; Theme = "light"; Size = "800x600"; Scenario = ""; File = $samplePath },
        @{ Name = "workbench-scaled"; Theme = "dark"; Size = "480x320"; Scenario = ""; File = $samplePath },
        @{ Name = "editor-minimum"; Theme = "dark"; Size = "960x640"; Scenario = ""; File = $samplePath },
        @{ Name = "panels-scroll"; Theme = "light"; Size = "1360x480"; Scenario = "panels"; File = "" },
        @{ Name = "editor-structure"; Theme = "light"; Size = "1360x860"; Scenario = "structure"; File = $samplePath },
        @{ Name = "editor-structure-compact"; Theme = "light"; Size = "800x600"; Scenario = "structure"; File = $samplePath },
        @{ Name = "bitfield-template"; Theme = "light"; Size = "1360x860"; Scenario = "bitfield-template"; File = "" },
        @{ Name = "bitfield-edit"; Theme = "light"; Size = "1024x640"; Scenario = "bitfield-edit"; File = "" },
        @{ Name = "text-template"; Theme = "light"; Size = "1360x860"; Scenario = "text-template"; File = "" },
        @{ Name = "text-template-edit"; Theme = "light"; Size = "1024x640"; Scenario = "text-template-edit"; File = "" },
        @{ Name = "scaled-template"; Theme = "light"; Size = "1360x860"; Scenario = "scaled-template"; File = "" },
        @{ Name = "explorer"; Theme = "light"; Size = "1360x860"; Scenario = "explorer"; File = "" },
        @{ Name = "find"; Theme = "light"; Size = "1360x860"; Scenario = "find"; File = "" },
        @{ Name = "save-confirm"; Theme = "light"; Size = "1024x640"; Scenario = "save-confirm"; File = "" },
        @{ Name = "reload-confirm"; Theme = "light"; Size = "1024x640"; Scenario = "reload-confirm"; File = "" },
        @{ Name = "command-palette"; Theme = "dark"; Size = "1024x640"; Scenario = "commands"; File = "" },
        @{ Name = "command-palette-scaled"; Theme = "dark"; Size = "480x320"; Scenario = "commands"; File = "" },
        @{ Name = "open-process"; Theme = "light"; Size = "1024x640"; Scenario = "open-process"; File = "" },
        @{ Name = "open-process-wide"; Theme = "dark"; Size = "1360x860"; Scenario = "open-process"; File = $samplePath },
        @{ Name = "open-process-scaled"; Theme = "dark"; Size = "480x320"; Scenario = "open-process"; File = "" },
        @{ Name = "numeric-search-wide"; Theme = "dark"; Size = "1440x900"; Scenario = "numeric-search"; File = $samplePath },
        @{ Name = "memory-map-wide"; Theme = "dark"; Size = "1440x900"; Scenario = "memory-map"; File = "" },
        @{ Name = "numeric-search-compact"; Theme = "dark"; Size = "800x600"; Scenario = "numeric-search"; File = "" },
        @{ Name = "numeric-search-scaled"; Theme = "dark"; Size = "480x320"; Scenario = "numeric-search"; File = "" },
        @{ Name = "memory-map-scaled"; Theme = "dark"; Size = "480x320"; Scenario = "memory-map"; File = "" },
        @{ Name = "memory-map-compact"; Theme = "dark"; Size = "800x600"; Scenario = "memory-map"; File = "" },
        @{ Name = "notification-scaled"; Theme = "dark"; Size = "480x320"; Scenario = "notification"; File = $samplePath },
        @{ Name = "memory-map"; Theme = "light"; Size = "1360x860"; Scenario = "memory-map"; File = "" },
        @{ Name = "numeric-search"; Theme = "light"; Size = "1024x640"; Scenario = "numeric-search"; File = "" },
        @{ Name = "conversion"; Theme = "light"; Size = "1024x640"; Scenario = "conversion"; File = "" },
        @{ Name = "integration-narrow"; Theme = "dark"; Size = "480x320"; Scenario = "integration"; File = "" },
        @{ Name = "integration"; Theme = "light"; Size = "1024x640"; Scenario = "integration"; File = "" },
        @{ Name = "debug-privilege"; Theme = "light"; Size = "1024x640"; Scenario = "debug-privilege"; File = "" },
        @{ Name = "bookmark-edit"; Theme = "light"; Size = "1024x640"; Scenario = "bookmark-edit"; File = "" },
        @{ Name = "bookmark-import"; Theme = "light"; Size = "1024x640"; Scenario = "bookmark-import"; File = "" },
        @{ Name = "process-write"; Theme = "light"; Size = "1360x860"; Scenario = "process-write"; File = "" },
        @{ Name = "device-write"; Theme = "light"; Size = "1360x860"; Scenario = "device-write"; File = "" },
        @{ Name = "structure-edit"; Theme = "light"; Size = "1024x640"; Scenario = "structure-edit"; File = "" },
        @{ Name = "static-analysis"; Theme = "light"; Size = "1360x860"; Scenario = "static-analysis"; File = $samplePath },
        @{ Name = "static-analysis-compact"; Theme = "light"; Size = "800x600"; Scenario = "static-analysis"; File = $samplePath },
        @{ Name = "static-analysis-narrow"; Theme = "light"; Size = "800x600"; Scenario = "static-analysis-narrow"; File = $samplePath },
        @{ Name = "static-analysis-scanning"; Theme = "dark"; Size = "800x600"; Scenario = "static-analysis-scanning"; File = "" },
        @{ Name = "static-analysis-strings"; Theme = "light"; Size = "1360x860"; Scenario = "static-analysis-strings"; File = $samplePath },
        @{ Name = "static-analysis-utf16"; Theme = "light"; Size = "1360x860"; Scenario = "static-analysis-utf16"; File = $samplePath },
        @{ Name = "strings"; Theme = "light"; Size = "1360x860"; Scenario = "strings"; File = "" },
        @{ Name = "checksum"; Theme = "light"; Size = "960x640"; Scenario = "checksum"; File = "" },
        @{ Name = "checksum-manual"; Theme = "dark"; Size = "1360x860"; Scenario = "checksum-manual"; File = "" },
        @{ Name = "compare"; Theme = "light"; Size = "1360x860"; Scenario = "compare"; File = "" },
        @{ Name = "compare-compact"; Theme = "dark"; Size = "960x640"; Scenario = "compare"; File = "" },
        @{ Name = "bookmarks"; Theme = "light"; Size = "1024x640"; Scenario = "bookmarks"; File = "" },
        @{ Name = "search-results"; Theme = "dark"; Size = "1024x640"; Scenario = "search-results"; File = "" },
        @{ Name = "disassembly"; Theme = "dark"; Size = "1360x860"; Scenario = "disassembly"; File = "" },
        @{ Name = "orf-compact"; Theme = "dark"; Size = "760x600"; Scenario = "orf-results"; File = "" },
        @{ Name = "orf-results"; Theme = "light"; Size = "1360x860"; Scenario = "orf-results"; File = "" },
        @{ Name = "tabs-overflow"; Theme = "dark"; Size = "960x640"; Scenario = "tabs"; File = "" },
        @{ Name = "toolbar-notification-narrow"; Theme = "dark"; Size = "800x600"; Scenario = "notification"; File = "" },
        @{ Name = "script"; Theme = "light"; Size = "1360x860"; Scenario = "script"; File = "" },
        @{ Name = "script-guarded-flow"; Theme = "light"; Size = "1360x860"; Scenario = "script-guarded-flow"; File = "" },
        @{ Name = "script-bounded-stream"; Theme = "light"; Size = "1360x860"; Scenario = "script-bounded-stream"; File = "" },
        @{ Name = "script-bounded-stream-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-bounded-stream"; File = "" },
        @{ Name = "script-position-debugger"; Theme = "dark"; Size = "1360x860"; Scenario = "script-position-debugger"; File = "" },
        @{ Name = "script-position-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-position-debugger"; File = "" },
        @{ Name = "layout-bounded-stream"; Theme = "light"; Size = "1360x860"; Scenario = "layout-bounded-stream"; File = "" },
        @{ Name = "layout-bounded-stream-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "layout-bounded-stream-preview"; File = "" },
        @{ Name = "layout-guarded-array"; Theme = "light"; Size = "1360x860"; Scenario = "layout-guarded-array"; File = "" },
        @{ Name = "script-condition-error"; Theme = "light"; Size = "1360x860"; Scenario = "script-condition-error"; File = "" },
        @{ Name = "script-condition-error-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-condition-error"; File = "" },
        @{ Name = "script-module-error"; Theme = "dark"; Size = "1360x860"; Scenario = "script-module-error"; File = "" },
        @{ Name = "script-module-error-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-module-error"; File = "" },
        @{ Name = "script-compact"; Theme = "light"; Size = "800x600"; Scenario = "script"; File = "" },
        @{ Name = "script-preview"; Theme = "light"; Size = "1360x860"; Scenario = "script-preview"; File = "" },
        @{ Name = "script-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-preview"; File = "" },
        @{ Name = "script-debugger"; Theme = "light"; Size = "1360x860"; Scenario = "script-debugger"; File = "" },
        @{ Name = "script-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-debugger"; File = "" },
        @{ Name = "script-functions"; Theme = "light"; Size = "1360x860"; Scenario = "script-functions"; File = "" },
        @{ Name = "script-functions-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-functions"; File = "" },
        @{ Name = "script-structure"; Theme = "light"; Size = "1360x860"; Scenario = "script-structure"; File = "" },
        @{ Name = "script-structure-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-structure"; File = "" },
        @{ Name = "script-structure-debugger"; Theme = "light"; Size = "1360x860"; Scenario = "script-structure-debugger"; File = "" },
        @{ Name = "script-structure-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-structure-debugger"; File = "" },
        @{ Name = "script-structure-panel"; Theme = "light"; Size = "1360x860"; Scenario = "script-structure-panel"; File = "" },
        @{ Name = "script-structure-panel-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-structure-panel"; File = "" },
        @{ Name = "script-values"; Theme = "light"; Size = "1360x860"; Scenario = "script-values"; File = "" },
        @{ Name = "script-modules"; Theme = "light"; Size = "1360x860"; Scenario = "script-modules"; File = "" },
        @{ Name = "named-union-script"; Theme = "light"; Size = "1360x860"; Scenario = "named-union-script"; File = "" },
        @{ Name = "layout-script"; Theme = "light"; Size = "1360x860"; Scenario = "layout-script"; File = "" },
        @{ Name = "layout-script-compact"; Theme = "light"; Size = "800x600"; Scenario = "layout-script"; File = "" },
        @{ Name = "layout-debugger"; Theme = "light"; Size = "1360x860"; Scenario = "layout-debugger"; File = "" },
        @{ Name = "layout-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "layout-debugger"; File = "" },
        @{ Name = "layout-structure"; Theme = "light"; Size = "1360x860"; Scenario = "layout-structure"; File = "" },
        @{ Name = "layout-structure-compact"; Theme = "light"; Size = "800x600"; Scenario = "layout-structure"; File = "" },
        @{ Name = "paged-array"; Theme = "light"; Size = "1360x860"; Scenario = "paged-array"; File = "" },
        @{ Name = "layout-array"; Theme = "light"; Size = "1360x860"; Scenario = "layout-array"; File = "" },
        @{ Name = "layout-array-tail-compact"; Theme = "light"; Size = "800x600"; Scenario = "layout-array-tail"; File = "" },
        @{ Name = "layout-array-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "layout-array-preview"; File = "" },
        @{ Name = "layout-union-array"; Theme = "light"; Size = "1360x860"; Scenario = "layout-union-array"; File = "" },
        @{ Name = "layout-union-array-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "layout-union-array-preview"; File = "" },
        @{ Name = "layout-carry-array"; Theme = "light"; Size = "1360x860"; Scenario = "layout-carry-array"; File = "" },
        @{ Name = "layout-carry-array-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "layout-carry-array-preview"; File = "" },
        @{ Name = "layout-nested-array"; Theme = "light"; Size = "1360x860"; Scenario = "layout-nested-array"; File = "" },
        @{ Name = "layout-nested-array-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "layout-nested-array-preview"; File = "" },
        @{ Name = "layout-deferred-array"; Theme = "light"; Size = "1360x860"; Scenario = "layout-deferred-array"; File = "" },
        @{ Name = "layout-deferred-array-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "layout-deferred-array-preview"; File = "" },
        @{ Name = "bt-import-preview"; Theme = "light"; Size = "1360x860"; Scenario = "bt-import-preview"; File = "" },
        @{ Name = "bt-import-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "bt-import-preview"; File = "" },
        @{ Name = "bt-branch-preview"; Theme = "light"; Size = "1360x860"; Scenario = "bt-branch-preview"; File = "" },
        @{ Name = "bt-branch-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "bt-branch-preview"; File = "" },
        @{ Name = "bt-uniform-preview"; Theme = "light"; Size = "1360x860"; Scenario = "bt-uniform-preview"; File = "" },
        @{ Name = "bt-uniform-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "bt-uniform-preview"; File = "" },
        @{ Name = "bt-uniform-preview-dark"; Theme = "dark"; Size = "1360x860"; Scenario = "bt-uniform-preview"; File = "" },
        @{ Name = "bt-computed-preview"; Theme = "light"; Size = "1360x860"; Scenario = "bt-computed-preview"; File = "" },
        @{ Name = "bt-array-preview"; Theme = "light"; Size = "1360x860"; Scenario = "bt-array-preview"; File = "" },
        @{ Name = "bt-cursor-preview"; Theme = "light"; Size = "1360x860"; Scenario = "bt-cursor-preview"; File = "" },
        @{ Name = "bt-mutable-preview"; Theme = "light"; Size = "1360x860"; Scenario = "bt-mutable-preview"; File = "" },
        @{ Name = "bt-loop-preview"; Theme = "light"; Size = "1360x860"; Scenario = "bt-loop-preview"; File = "" },
        @{ Name = "bt-short-circuit-preview"; Theme = "light"; Size = "1360x860"; Scenario = "bt-short-circuit-preview"; File = "" },
        @{ Name = "bt-scalar-preview"; Theme = "light"; Size = "1360x860"; Scenario = "bt-scalar-preview"; File = "" },
        @{ Name = "bt-scalar-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "bt-scalar-preview"; File = "" },
        @{ Name = "bt-scalar-preview-dark"; Theme = "dark"; Size = "1360x860"; Scenario = "bt-scalar-preview"; File = "" },
        @{ Name = "bt-short-circuit-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "bt-short-circuit-preview"; File = "" },
        @{ Name = "bt-short-circuit-preview-dark"; Theme = "dark"; Size = "1360x860"; Scenario = "bt-short-circuit-preview"; File = "" },
        @{ Name = "bt-control-preview"; Theme = "light"; Size = "1360x860"; Scenario = "bt-control-preview"; File = "" },
        @{ Name = "bt-control-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "bt-control-preview"; File = "" },
        @{ Name = "bt-control-preview-dark"; Theme = "dark"; Size = "1360x860"; Scenario = "bt-control-preview"; File = "" },
        @{ Name = "bt-loop-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "bt-loop-preview"; File = "" },
        @{ Name = "bt-loop-preview-dark"; Theme = "dark"; Size = "1360x860"; Scenario = "bt-loop-preview"; File = "" },
        @{ Name = "bt-mutable-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "bt-mutable-preview"; File = "" },
        @{ Name = "bt-mutable-preview-dark"; Theme = "dark"; Size = "1360x860"; Scenario = "bt-mutable-preview"; File = "" },
        @{ Name = "bt-cursor-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "bt-cursor-preview"; File = "" },
        @{ Name = "bt-cursor-preview-dark"; Theme = "dark"; Size = "1360x860"; Scenario = "bt-cursor-preview"; File = "" },
        @{ Name = "bt-array-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "bt-array-preview"; File = "" },
        @{ Name = "bt-array-preview-dark"; Theme = "dark"; Size = "1360x860"; Scenario = "bt-array-preview"; File = "" },
        @{ Name = "bt-computed-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "bt-computed-preview"; File = "" },
        @{ Name = "paged-array-compact"; Theme = "light"; Size = "800x600"; Scenario = "paged-array"; File = "" },
        @{ Name = "paged-array-tail"; Theme = "light"; Size = "1360x860"; Scenario = "paged-array-tail"; File = "" },
        @{ Name = "paged-array-tail-compact"; Theme = "light"; Size = "800x600"; Scenario = "paged-array-tail"; File = "" },
        @{ Name = "paged-array-preview"; Theme = "light"; Size = "1360x860"; Scenario = "paged-array-preview"; File = "" },
        @{ Name = "paged-array-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "paged-array-preview"; File = "" },
        @{ Name = "dynamic-array-script"; Theme = "light"; Size = "1360x860"; Scenario = "dynamic-array-script"; File = "" },
        @{ Name = "dynamic-array-script-compact"; Theme = "light"; Size = "800x600"; Scenario = "dynamic-array-script"; File = "" },
        @{ Name = "dynamic-array-debugger"; Theme = "light"; Size = "1360x860"; Scenario = "dynamic-array-debugger"; File = "" },
        @{ Name = "dynamic-array-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "dynamic-array-debugger"; File = "" },
        @{ Name = "dynamic-array-template"; Theme = "light"; Size = "1360x860"; Scenario = "dynamic-array-template"; File = "" },
        @{ Name = "dynamic-array-template-compact"; Theme = "light"; Size = "800x600"; Scenario = "dynamic-array-template"; File = "" },
        @{ Name = "namespace-script"; Theme = "light"; Size = "1360x860"; Scenario = "namespace-script"; File = "" },
        @{ Name = "namespace-script-compact"; Theme = "light"; Size = "800x600"; Scenario = "namespace-script"; File = "" },
        @{ Name = "namespace-debugger"; Theme = "light"; Size = "1360x860"; Scenario = "namespace-debugger"; File = "" },
        @{ Name = "namespace-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "namespace-debugger"; File = "" },
        @{ Name = "namespace-template"; Theme = "light"; Size = "1360x860"; Scenario = "namespace-template"; File = "" },
        @{ Name = "namespace-template-compact"; Theme = "light"; Size = "800x600"; Scenario = "namespace-template"; File = "" },
        @{ Name = "named-union-script-compact"; Theme = "light"; Size = "800x600"; Scenario = "named-union-script"; File = "" },
        @{ Name = "named-union-debugger"; Theme = "light"; Size = "1360x860"; Scenario = "named-union-debugger"; File = "" },
        @{ Name = "named-union-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "named-union-debugger"; File = "" },
        @{ Name = "named-union-template"; Theme = "light"; Size = "1360x860"; Scenario = "named-union-template"; File = "" },
        @{ Name = "named-union-template-compact"; Theme = "light"; Size = "800x600"; Scenario = "named-union-template"; File = "" },
        @{ Name = "named-flags-script"; Theme = "light"; Size = "1360x860"; Scenario = "named-flags-script"; File = "" },
        @{ Name = "named-flags-script-compact"; Theme = "light"; Size = "800x600"; Scenario = "named-flags-script"; File = "" },
        @{ Name = "named-flags-debugger"; Theme = "light"; Size = "1360x860"; Scenario = "named-flags-debugger"; File = "" },
        @{ Name = "named-flags-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "named-flags-debugger"; File = "" },
        @{ Name = "named-flags-template"; Theme = "light"; Size = "1360x860"; Scenario = "named-flags-template"; File = "" },
        @{ Name = "named-flags-template-compact"; Theme = "light"; Size = "800x600"; Scenario = "named-flags-template"; File = "" },
        @{ Name = "packed-types-script"; Theme = "light"; Size = "1360x860"; Scenario = "packed-types-script"; File = "" },
        @{ Name = "packed-types-script-compact"; Theme = "light"; Size = "800x600"; Scenario = "packed-types-script"; File = "" },
        @{ Name = "packed-types-debugger"; Theme = "light"; Size = "1360x860"; Scenario = "packed-types-debugger"; File = "" },
        @{ Name = "packed-types-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "packed-types-debugger"; File = "" },
        @{ Name = "packed-types-template"; Theme = "light"; Size = "1360x860"; Scenario = "packed-types-template"; File = "" },
        @{ Name = "packed-types-template-compact"; Theme = "light"; Size = "800x600"; Scenario = "packed-types-template"; File = "" },
        @{ Name = "script-composites"; Theme = "light"; Size = "1360x860"; Scenario = "script-composites"; File = "" },
        @{ Name = "script-composites-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-composites"; File = "" },
        @{ Name = "script-composites-debugger"; Theme = "light"; Size = "1360x860"; Scenario = "script-composites-debugger"; File = "" },
        @{ Name = "script-composites-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-composites-debugger"; File = "" },
        @{ Name = "script-composites-paged"; Theme = "light"; Size = "1360x860"; Scenario = "script-composites-paged"; File = "" },
        @{ Name = "script-composites-paged-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-composites-paged"; File = "" },
        @{ Name = "script-lazy-arrays"; Theme = "light"; Size = "1360x860"; Scenario = "script-lazy-arrays"; File = "" },
        @{ Name = "script-lazy-arrays-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-lazy-arrays-debugger"; File = "" },
        @{ Name = "script-modules-sources"; Theme = "light"; Size = "1360x860"; Scenario = "script-modules-sources"; File = "" },
        @{ Name = "script-modules-sources-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-modules-sources"; File = "" },
        @{ Name = "script-modules-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-modules"; File = "" },
        @{ Name = "script-modules-debugger"; Theme = "light"; Size = "1360x860"; Scenario = "script-modules-debugger"; File = "" },
        @{ Name = "script-modules-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-modules-debugger"; File = "" },
        @{ Name = "named-types-template"; Theme = "light"; Size = "1360x860"; Scenario = "named-types-template"; File = "" },
        @{ Name = "named-types-template-compact"; Theme = "light"; Size = "800x600"; Scenario = "named-types-template"; File = "" },
        @{ Name = "named-types-script"; Theme = "light"; Size = "1360x860"; Scenario = "named-types-script"; File = "" },
        @{ Name = "named-types-script-compact"; Theme = "light"; Size = "800x600"; Scenario = "named-types-script"; File = "" },
        @{ Name = "named-types-debugger"; Theme = "light"; Size = "1360x860"; Scenario = "named-types-debugger"; File = "" },
        @{ Name = "named-types-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "named-types-debugger"; File = "" },
        @{ Name = "script-values-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-values"; File = "" },
        @{ Name = "script-values-debugger"; Theme = "light"; Size = "1360x860"; Scenario = "script-values-debugger"; File = "" },
        @{ Name = "script-values-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-values-debugger"; File = "" },
        @{ Name = "script-values-write"; Theme = "light"; Size = "1360x860"; Scenario = "script-values-write"; File = "" },
        @{ Name = "script-values-write-compact"; Theme = "light"; Size = "800x600"; Scenario = "script-values-write"; File = "" },
        @{ Name = "template-debugger"; Theme = "light"; Size = "1360x860"; Scenario = "template-debugger"; File = "" },
        @{ Name = "template-debugger-compact"; Theme = "light"; Size = "800x600"; Scenario = "template-debugger"; File = "" },
        @{ Name = "template-preview"; Theme = "light"; Size = "1360x860"; Scenario = "template-preview"; File = "" },
        @{ Name = "template-preview-compact"; Theme = "light"; Size = "800x600"; Scenario = "template-preview"; File = "" },
        @{ Name = "raw-device"; Theme = "light"; Size = "1360x860"; Scenario = "raw-device"; File = "" },
        @{ Name = "about-dark"; Theme = "dark"; Size = "1360x860"; Scenario = "about"; File = "" },
        @{ Name = "brand-dark"; Theme = "dark"; Size = "1120x760"; Scenario = ""; File = "" },
        @{ Name = "brand-light"; Theme = "light"; Size = "1120x760"; Scenario = ""; File = "" },
        @{ Name = "workbench-light"; Theme = "light"; Size = "1360x860"; Scenario = ""; File = $samplePath },
        @{ Name = "about"; Theme = "light"; Size = "1024x640"; Scenario = "about"; File = "" },
        @{ Name = "android-workbench"; Theme = "dark"; Size = "1360x860"; Scenario = "adb"; File = "" },
        @{ Name = "android-adb-tools"; Theme = "dark"; Size = "1360x860"; Scenario = "adb-tools"; File = "" },
        @{ Name = "android-frida"; Theme = "dark"; Size = "1360x860"; Scenario = "frida"; File = "" }
    )

    if ($Names.Count -gt 0) {
        foreach ($name in $Names) {
            if ($name -notin $captures.Name) {
                throw "Unknown UI capture: $name"
            }
        }
        $captures = @($captures | Where-Object { $_.Name -in $Names })
    }
    foreach ($capture in $captures) {
        $path = Join-Path $output ($capture.Name + ".png")
        $arguments = @("--ui-theme", $capture.Theme, "--ui-size", $capture.Size)
        if ($Language -eq "zh-CN") {
            $arguments += @("--ui-scenario", ("zh-" + $capture.Scenario))
        } elseif ($capture.Scenario) {
            $arguments += @("--ui-scenario", $capture.Scenario)
        }
        $arguments += @("--ui-screenshot", $path)
        if ($capture.File) {
            $arguments += $capture.File
        }

        $process = Start-Process -FilePath $executablePath -ArgumentList $arguments -PassThru -WindowStyle Hidden
        if (-not $process.WaitForExit(30000)) {
            $process.Kill()
            throw "UI capture '$($capture.Name)' timed out"
        }
        if ($process.ExitCode -ne 0) {
            throw "UI capture '$($capture.Name)' exited with code $($process.ExitCode)"
        }
        $item = Get-Item -LiteralPath $path
        if ($item.Length -lt 1024) {
            throw "UI capture '$($capture.Name)' is unexpectedly small"
        }
        Write-Output "Captured $($capture.Name): $path"
    }
}
finally {
    Pop-Location
}
