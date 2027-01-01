param(
    [string]$Converter = 'dist/release/examples/import_bt_template.exe',
    [string]$AnalysisHost = 'dist/release/examples/analysis_host.exe',
    [string]$PcxTemplate,
    [string]$GlbBoxSample,
    [string]$UpstreamGlbTemplate,
    [string]$UpstreamQoiTemplate,
    [string]$UpstreamTgaTemplate
)

$ErrorActionPreference = 'Stop'
$workspace = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$schemaPath = Join-Path $workspace 'templates/schema-v1.json'
$source = Join-Path $workspace 'examples/bt-import/packet.bt'
$data = Join-Path $workspace 'examples/bt-import/data.txt'
$converterPath = (Resolve-Path -LiteralPath $Converter).Path
$hostPath = (Resolve-Path -LiteralPath $AnalysisHost).Path

function Convert-BinaryTemplate([string]$SourcePath, [string]$ByteOrder = 'little') {
    $json = & $converterPath $SourcePath $ByteOrder
    if ($LASTEXITCODE -ne 0) { throw "Binary Template conversion failed: $SourcePath" }
    if (-not (($json -join "`n") | Test-Json -SchemaFile $schemaPath -ErrorAction SilentlyContinue)) {
        throw "Generated template did not conform to schema-v1: $SourcePath"
    }
    $json | ConvertFrom-Json -Depth 100
}

function Invoke-TemplateAnalysis($Template, [string]$DataPath) {
    $request = @{ version = 1; operation = @{ kind = 'parse_template'; request = @{ template = $Template } }} |
        ConvertTo-Json -Compress -Depth 100
    $response = $request | & $hostPath $DataPath
    if ($LASTEXITCODE -ne 0) { throw "Analysis host exited with an error: $DataPath" }
    $reply = $response | ConvertFrom-Json -Depth 100
    if ($reply.status -ne 'ok' -or $reply.payload.result.analysis.status -ne 'complete') {
        throw "Generated JSON could not be analyzed: $response"
    }
    $reply.payload.result.analysis
}

function Invoke-TemplateBytes($Template, [byte[]]$Bytes) {
    $fixturePath = [System.IO.Path]::GetTempFileName()
    try {
        [System.IO.File]::WriteAllBytes($fixturePath, $Bytes)
        Invoke-TemplateAnalysis $Template $fixturePath
    } finally {
        Remove-Item -LiteralPath $fixturePath
    }
}

# Exercise the published descriptor through a second request to the same host.
# Never infer an analysis ID or accept page geometry from a client fixture.
function Invoke-TemplatePageBytes($Template, [byte[]]$Bytes, [string]$Suffix, [uint64]$Start) {
    $fixturePath = [System.IO.Path]::GetTempFileName()
    $pageHost = $null
    try {
        [System.IO.File]::WriteAllBytes($fixturePath, $Bytes)
        $startInfo = [Diagnostics.ProcessStartInfo]::new($hostPath)
        $startInfo.ArgumentList.Add($fixturePath)
        $startInfo.UseShellExecute = $false
        $startInfo.CreateNoWindow = $true
        $startInfo.RedirectStandardInput = $true
        $startInfo.RedirectStandardOutput = $true
        $pageHost = [Diagnostics.Process]::Start($startInfo)
        $request = @{ version = 1; operation = @{ kind = 'parse_template'; request = @{ template = $Template } }}
        $pageHost.StandardInput.WriteLine(($request | ConvertTo-Json -Compress -Depth 100))
        $pending = $pageHost.StandardOutput.ReadLineAsync()
        if (-not $pending.Wait(10000)) { throw 'Timed out parsing the page fixture' }
        $parsed = $pending.Result | ConvertFrom-Json -Depth 100
        if ($parsed.status -ne 'ok' -or $parsed.payload.result.analysis.status -ne 'complete') {
            throw 'Page fixture did not produce a complete analysis'
        }
        $paths = @($parsed.payload.result.analysis.paged_arrays.PSObject.Properties |
            Where-Object { $_.Name -and $_.Name.EndsWith($Suffix) } | Sort-Object { $_.Value.offset })
        if ($paths.Count -eq 0) {
            $outer = @($parsed.payload.result.analysis.record_arrays.PSObject.Properties | Sort-Object { $_.Value.descriptor.offset })
            if ($outer.Count -ne 1) { throw "Expected one published outer record array before $Suffix" }
            $query = @{analysis_id=$parsed.payload.result.analysis_id;path=$outer[0].Name;start=($outer[0].Value.descriptor.count-1);page_size=1}
            $pageHost.StandardInput.WriteLine((@{version=1;operation=@{kind='read_array_page';request=$query}} | ConvertTo-Json -Compress -Depth 100))
            $pending = $pageHost.StandardOutput.ReadLineAsync()
            if (-not $pending.Wait(10000)) { throw 'Timed out publishing the outer page' }
            $published = $pending.Result | ConvertFrom-Json -Depth 100
            if ($published.status -ne 'ok' -or $published.payload.result.page.kind -ne 'template') { throw 'Outer record page failed' }
            $paths = @($published.payload.result.page.result.paged_arrays.PSObject.Properties |
                Where-Object { $_.Name -and $_.Name.EndsWith($Suffix) } | Sort-Object { $_.Value.offset })
        }
        if ($paths.Count -eq 0) { throw "Missing page fixture array: $Suffix" }
        $query = @{ analysis_id = $parsed.payload.result.analysis_id; path = $paths[-1].Name; start = $Start; page_size = 1 }
        $request = @{ version = 1; operation = @{ kind = 'read_array_page'; request = $query }}
        $pageHost.StandardInput.WriteLine(($request | ConvertTo-Json -Compress -Depth 100))
        $pending = $pageHost.StandardOutput.ReadLineAsync()
        if (-not $pending.Wait(10000)) { throw 'Timed out reading the page fixture' }
        $page = $pending.Result | ConvertFrom-Json -Depth 100
        if ($page.status -ne 'ok' -or $page.payload.result.page.kind -ne 'packed') {
            throw 'Page fixture did not return a packed array page'
        }
        $pageHost.StandardInput.Close()
        if (-not $pageHost.WaitForExit(10000) -or $pageHost.ExitCode -ne 0) {
            throw 'Page fixture host did not exit cleanly'
        }
        $page.payload.result.page.result
    } finally {
        if ($pageHost) {
            if (-not $pageHost.HasExited) { $pageHost.Kill() }
            $pageHost.Dispose()
        }
        Remove-Item -LiteralPath $fixturePath
    }
}

$template = Convert-BinaryTemplate $source 'big'
    $scalarTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/scalar-display.bt')
    $scalar = Invoke-TemplateBytes $scalarTemplate @(2,0,0,0,0,0,0,0,1,0,0,0,63,253,255,255,255,4,0,0,0,238)
    $scalarFields=$scalar.fields[0].children
    if($scalarFields[0].value -ne '2' -or $scalarFields[0].display_value -ne '4 bytes' -or
        $scalarFields[1].value -ne '0' -or $scalarFields[1].display_value -ne '0' -or
        $scalarFields[2].display_value -ne 'ready' -or $scalarFields[3].display_value -ne '0.50' -or
        $scalarFields[-1].offset -ne 21 -or $scalar.paged_arrays.'layout.rows'.offset -ne 13) {
        throw 'Scalar presentation overwrote raw values, lost a recipe or changed physical geometry'
    }
    $scalarPage=Invoke-TemplatePageBytes $scalarTemplate @(2,0,0,0,0,0,0,0,1,0,0,0,63,253,255,255,255,4,0,0,0,238) '.rows' 0
    if($scalarPage.fields[0].value -ne '-3' -or $scalarPage.fields[0].display_value -ne '-6 bytes') {
        throw 'Paged scalar presentation did not preserve the signed raw value'
    }
    Write-Output 'Scalar callbacks passed: raw/edit values preserved, bounded arithmetic/enum/float display, and lazy signed pages.'
    $guardedTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/short-circuit.bt')
    foreach ($divisor in @(0, 10)) {
        $guarded = Invoke-TemplateBytes $guardedTemplate @($divisor,5,10,11,238)
        $expectedCount = if ($divisor -eq 0) { 2 } else { 1 }
        $expectedMarker = if ($divisor -eq 0) { 4 } else { 3 }
        $branchName = if ($divisor -eq 0) { 'fallback' } else { 'accepted' }
        if ($guarded.paged_arrays.'layout.payload'.count -ne $expectedCount -or
            $guarded.fields[0].children[-1].offset -ne $expectedMarker -or
            $guarded.fields[0].children[1].children[0].children[0].name -ne $branchName) {
            throw 'Guarded arithmetic or selected conditional layout failed'
        }
    }
    Write-Output 'Guarded expressions passed: zero divisor skips division; edits select the correct branch, payload length and marker offset.'
    $mutableTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/mutable-locals.bt')
    $controlTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/controlled-loops.bt')
    $controlled = Invoke-TemplateBytes $controlTemplate @(5,0,2,255,238,10,11,12,13,14,15,16)
    $controlMarker = @($controlled.fields[0].children | Where-Object path -eq 'layout.marker')[0]
    if($controlMarker.offset -ne 4 -or $controlMarker.value -ne '238' -or
        $controlled.paged_arrays.'layout.payload'.offset -ne 5 -or $controlled.paged_arrays.'layout.payload'.count -ne 7) {
        throw 'Loop control did not preserve steps, exit position and post-test state'
    }
    Write-Output 'Loop control passed: continue/for step, early break, post-test continue, marker at 4 and payload at 5.'
    $loopTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/ordered-loops.bt')
    $looped = Invoke-TemplateBytes $loopTemplate @(2,1,10,2,20,21,238,30,31,32)
    $marker = @($looped.fields[0].children | Where-Object path -eq 'layout.marker')[0]
    if($marker.offset -ne 6 -or $marker.value -ne '238' -or
        $looped.paged_arrays.'layout.tail'.offset -ne 7 -or $looped.paged_arrays.'layout.tail'.count -ne 3) {
        throw 'Ordered loops lost per-iteration extents, accumulated locals or for-initializer visibility'
    }
    Write-Output 'Ordered loops passed: two variable records, computation-only while, marker at 6, tail at 7.'
    $mutable = Invoke-TemplateBytes $mutableTemplate @(2,16,17,0,238)
    if ($mutable.paged_arrays.'layout.payload'.count -ne 2 -or
        $mutable.fields[0].children[-1].offset -ne 4 -or $mutable.fields[0].children[-1].value -ne '238') {
        throw 'Mutable local assignments lost their branch state or final cursor'
    }
    Write-Output 'Mutable locals passed: branch assignment, compound update, increment and bounded cursor skip.'
    $cursorTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/cursor-locals.bt')
    $cursor = Invoke-TemplateBytes $cursorTemplate @(8,2,16,17,18,0,0,0,52,18,238)
    $cursorFields=$cursor.fields[0].children
    if ($cursorFields.Count -ne 5 -or $cursorFields[1].offset -ne 8 -or $cursorFields[1].value -ne '4660' -or
        $cursorFields[2].offset -ne 1 -or $cursorFields[4].offset -ne 10 -or
        $cursor.paged_arrays.'layout.payload'.offset -ne 2 -or $cursor.paged_arrays.'layout.payload'.count -ne 3) {
        throw 'Cursor locals did not retain restored positions, private bindings and computed pages'
    }
    Write-Output 'Cursor locals passed: remote word at 8, restored count at 1, lazy payload at 2, trailer at 10, no local byte rows.'
if ($template.id -ne 'import.bt.packet' -or $template.matchers.Count -ne 0) {
    throw 'Unexpected JSON identity or matcher'
}
$analysis = Invoke-TemplateAnalysis $template $data
$fields = $analysis.fields[0].children
$array = $analysis.paged_arrays.'layout.rows'
if ($fields[0].name -ne 'Packet header' -or
    $fields[0].description -notlike '*display hints (not applied): open=true*' -or
    $fields[0].children[1].name -ne 'Row tag' -or
    $fields[0].children[0].children[0].value -ne '16961' -or
    $array.count -ne 32 -or $array.offset -ne 4 -or $array.stride -ne 3 -or
    $fields[2].children.Count -ne 0 -or $fields[3].offset -ne 100 -or $fields[3].value -ne '8511') {
    throw 'Mixed endian fields, metadata-only array or trailer extent did not match'
}
Write-Output 'Binary Template import passed: JSON round trip, mixed endian, 32 unmaterialized rows, trailer at 0x64.'

$branchSource = Join-Path $workspace 'examples/bt-import/conditional.bt'
$branchData = Join-Path $workspace 'examples/bt-import/conditional-data.txt'
$branchAnalysis = Invoke-TemplateAnalysis (Convert-BinaryTemplate $branchSource) $branchData
$branchFields = $branchAnalysis.fields[0].children
if ($branchAnalysis.paged_arrays.'layout.bt-if-0.then.words'.count -ne 2 -or
    $branchAnalysis.paged_arrays.'layout.bt-if-0.default.legacy' -or
    $branchFields[2].children[0].children[0].name -ne 'flag' -or
    $branchFields[3].offset -ne 6 -or $branchFields[3].value -ne '8511') {
    throw 'Conditional template did not select the expected layout'
}
Write-Output 'Conditional import passed: only selected array, switch arm and trailer at 0x6.'

$dynamicSource = Join-Path $workspace 'examples/bt-import/dynamic-selector.bt'
$dynamicData = Join-Path $workspace 'examples/bt-import/dynamic-selector-data.txt'
$dynamicTemplate = Convert-BinaryTemplate $dynamicSource
$dynamicAnalysis = Invoke-TemplateAnalysis $dynamicTemplate $dynamicData
$dynamicFields = $dynamicAnalysis.fields[0].children
if ($dynamicTemplate.fields[0].kind.fields[3].kind.selector.field -ne 'kind' -or
    $dynamicFields[2].offset -ne 33 -or $dynamicFields[2].type -notlike '*.Primary)' -or
    $dynamicFields[3].children[0].name -ne 'case Primary' -or
    $dynamicFields[3].children[0].children[0].name -ne 'flag' -or
    $dynamicFields[4].offset -ne 35 -or $dynamicAnalysis.paged_arrays.'layout.payload'.count -ne 33 -or
    $dynamicAnalysis.paged_arrays.'layout.payload'.offset -ne 36 -or
    $dynamicFields[6].offset -ne 69 -or $dynamicFields[6].value -ne '63') {
    throw 'Dynamic selector, array length or trailer mismatch'
}
Write-Output 'Dynamic import passed: selector at 0x21, 33 payload bytes after the selected branch, trailer at 0x45.'

$nestedSource = Join-Path $workspace 'examples/bt-import/nested-count.bt'
$nestedTemplate = Convert-BinaryTemplate $nestedSource
$nestedAnalysis = Invoke-TemplateAnalysis $nestedTemplate $dynamicData
$nestedFields = $nestedAnalysis.fields[0].children
if ($nestedTemplate.definitions.PSObject.Properties.Name.Count -ne 1 -or
    $nestedFields[0].name -ne 'Packet prefix' -or
    $nestedFields[0].children[1].name -ne 'Segment bytes' -or
    $nestedFields[0].size -ne 33 -or $nestedFields[3].size -ne 34 -or
    $nestedAnalysis.paged_arrays.'layout.prefix.body'.count -ne 32 -or
    $nestedAnalysis.paged_arrays.'layout.payload.body'.count -ne 33 -or
    $nestedFields[4].offset -ne 69) {
    throw 'Reusable variable struct import produced incorrect extents'
}
Write-Output 'Nested count import passed: one reusable definition, two variable record extents, trailer at 0x45.'

$bitTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/padded-bits.bt')
$bits = Invoke-TemplateBytes $bitTemplate @(209, 5, 0, 153, 163, 0, 20, 85)
$bitHeader = $bits.fields[0].children[0]
$bitRows = $bits.paged_arrays.'layout.rows'
if ($bitHeader.size -ne 4 -or $bitHeader.children[0].children[0].type -notlike '*(On)' -or
    $bitHeader.children[0].children[1].value -ne '6' -or
    $bitHeader.children[1].children[0].value -ne '5' -or
    $bitHeader.children[2].offset -ne 3 -or $bitRows.offset -ne 4 -or $bitRows.stride -ne 4) {
    throw 'Padded bitfield layout, enum label or packed row extent did not match'
}
Write-Output 'Padded bits passed: exact storage units, enum label, and fixed-stride paged row.'

$loopTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/records-to-end.bt')
$loop = Invoke-TemplateBytes $loopTemplate @(10, 2, 65, 66, 1, 67)
$records = $loop.fields[0].children[1]
if ($records.type -ne 'repeat_records' -or $records.size -ne 5 -or
    $records.children.Count -ne 2 -or $records.children[1].offset -ne 4 -or
    $records.children[0].value -ne 'payload 2' -or $records.children[1].value -ne 'payload 1' -or
    $loop.paged_arrays.'layout.packet[1].bytes'.offset -ne 5) {
    throw 'EOF loop did not produce two exact, indexed variable records'
}
$countedTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/counted-records.bt')
$counted = Invoke-TemplateBytes $countedTemplate @(2, 2, 65, 66, 1, 67, 127)
if ($counted.fields[0].children[1].children.Count -ne 2 -or
    $counted.fields[0].children[2].offset -ne 6 -or
    $counted.fields[0].children[2].value -ne '127') {
    throw 'Counted variable records consumed the wrong extent'
}
Write-Output 'Record loops passed: indexed payloads up to EOF and exact count followed by trailer at 0x6.'

$sizedTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/sized-payload.bt')
$sized = Invoke-TemplateBytes $sizedTemplate @(18, 52, 255, 88, 89, 171, 205)
$sizedFields = $sized.fields[0].children
if ($sizedFields[0].value -ne '4660: unset' -or
    $sized.paged_arrays.'layout.payload'.count -ne 2 -or
    $sizedFields[2].offset -ne 5 -or $sizedFields[2].value -ne '43981') {
    throw 'View-length payload, computed display text or trailer did not match'
}
Write-Output 'Sized payload passed: computed text, lazy payload, exact trailer.'

$membersTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/nested-members.bt')
$members = Invoke-TemplateBytes $membersTemplate @(2, 97, 98, 0, 2, 255, 254, 128, 88, 89, 67, 68, 69, 70, 71, 72)
$memberFields = $members.fields[0].children
$memberBody = $members.paged_arrays.'layout.body'
if ($memberFields[0].children[2].offset -ne 3 -or
    $memberBody.count -ne 2 -or $memberBody.offset -ne 8 -or
    $memberFields[2].children[0].children[0].value -ne '17475' -or
    $memberFields[3].children[0].children[0].value -ne '17989' -or
    $memberFields[4].offset -ne 14) {
    throw 'Nested member count, signed branch, bit slice, or trailer did not match'
}
Write-Output 'Nested member import passed: variable record, mixed byte order, bit selector and exact trailer.'

$controlTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/record-branches.bt')
$control = Invoke-TemplateBytes $controlTemplate @(3, 3, 128, 88, 89, 90, 18, 52, 86, 120, 7, 0, 1, 2, 3, 4, 154, 188, 222, 240)
$controlFields = $control.fields[0].children
$controlRows = $controlFields[1].children
$controlBody = $control.paged_arrays.'layout.packets[0].bt-if-0.then.body'
if ($controlRows[0].size -ne 9 -or $controlRows[0].value -ne '3/22136' -or
    $controlRows[1].offset -ne 10 -or $controlRows[1].size -ne 8 -or $controlRows[1].value -ne '7/39612' -or
    $controlBody.count -ne 3 -or $controlBody.offset -ne 3 -or $controlFields[2].offset -ne 18) {
    throw 'Record-local branches did not preserve captured counts, summaries or per-item extents'
}
Write-Output 'Record branch import passed: 9- and 8-byte records, lazy payload and trailer at 0x12.'

$numericTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/numeric-text.bt')
$numericBytes = [Collections.Generic.List[byte]]::new()
$numericBytes.AddRange([byte[]]@(175, 255, 244, 255, 255, 255, 255, 255, 255, 255, 255, 63, 160, 0, 0, 192, 4, 0, 0, 0, 0, 0, 0))
$caption = [byte[]]::new(80)
[Text.Encoding]::ASCII.GetBytes('Hello').CopyTo($caption, 0)
$numericBytes.AddRange($caption)
$numeric = Invoke-TemplateBytes $numericTemplate $numericBytes.ToArray()
if ($numeric.fields[0].children[0].value -ne 'AF/-0012/18446744073709551615/  1.25/-2.500/Hello') {
    throw 'Numeric callback summary mismatch'
}
Write-Output 'Numeric callback passed: exact u64, hex, sign padding, fixed floats and bounded ASCII.'

$displayTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/paged-display.bt')
$display = Invoke-TemplateBytes $displayTemplate @(
    63, 160, 0, 0, 192, 32, 0, 0, 7,
    63, 160, 0, 0, 192, 32, 0, 0, 8,
    63, 160, 0, 0, 192, 32, 0, 0, 9
)
if ($display.fields[0].children[0].value -ne 'row 7' -or
    $display.fields[0].children[0].children[0].value -ne '1.25/-2.50' -or
    $display.fields[0].children[0].children[0].description -ne 'Position' -or
    $display.paged_arrays.'layout.rows'.count -ne 2 -or
    $display.paged_arrays.'layout.rows'.stride -ne 9) {
    throw 'Named type presentation lost nested text or changed the packed array extent'
}
Write-Output 'Named display passed: nested summaries, computed comments, nine-byte paged records.'

$returnTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/display-returns.bt')
$returns = Invoke-TemplateBytes $returnTemplate @(1,255,254,0,2,0,3,1,7,0,0,0,1,255,255,0)
if ($returns.fields[0].children[0].value -ne 'known' -or
    $returns.fields[0].children[0].description -ne 'negative' -or
    $returns.paged_arrays.'layout.rows'.count -ne 3 -or
    $returns.paged_arrays.'layout.rows'.stride -ne 4) {
    throw 'Return-only callbacks lost grouped labels, signed comparisons or array layout'
}
Write-Output 'Return callbacks passed: grouped switch labels, signed if/else text and four-byte rows.'

$memberTextTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/member-text.bt')
$memberText = Invoke-TemplateBytes $memberTextTemplate @(
    1,65,98,0,33,253,255,0,0,192,63,35,170,
    2,67,100,0,63,0,4,191,0,0,0,28,106,
    3,69,102,0,63,255,251,64,32,0,0,32,135
)
$memberTextRoot = $memberText.fields[0].children[0]
if ($memberTextRoot.value -ne 'Ab/-3/1.50/017' -or
    $memberTextRoot.description -ne 'high' -or
    $memberTextRoot.children[1].children[3].value -ne '03:11:2A' -or
    $memberText.paged_arrays.'layout.rows'.stride -ne 13) {
    throw 'Nested numeric, ASCII and bit-slice text disagreed with its packed layout'
}
Write-Output 'Member text passed: nested ASCII, signed and float values, and formatted bit slices.'

$uniformTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/uniform-records.bt')
$uniform = Invoke-TemplateBytes $uniformTemplate @(2,0,2,0,2,1,35,69,2,103,137,3,171,205,4,239,1,239,190)
if ($uniform.fields[0].description -notlike '*display calls (not applied)*SetBackColor(cLtGray)*' -or
    $uniform.fields[0].children[1].children.Count -ne 0 -or
    $uniform.record_arrays.'layout.rows'.descriptor.offset -ne 5 -or
    $uniform.record_arrays.'layout.rows'.descriptor.stride -ne 6 -or
    $uniform.record_arrays.'layout.rows'.descriptor.count -ne 2 -or
    $uniform.fields[0].children[2].offset -ne 17 -or
    $uniform.fields[0].children[2].value -ne '48879') {
    throw 'Outer-driven uniform records lost exact row extents, paged pixels or display provenance'
}
Write-Output 'Uniform records passed: outer-header branch/count, per-row pixel pages, exact trailer, unapplied color provenance.'

$computedTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/computed-counts.bt')
$computedBytes = [byte[]]@(0,3,0,2,160,1,35,69,2,103,137,3,171,205,4,239,1,170,187,204,221,127)
$computed = Invoke-TemplateBytes $computedTemplate $computedBytes
if ($computed.paged_arrays.'layout.pixels'.count -ne 4 -or
    $computed.paged_arrays.'layout.pixels'.offset -ne 5 -or
    $computed.paged_arrays.'layout.remaining'.offset -ne 17 -or
    $computed.paged_arrays.'layout.remaining'.count -ne 4 -or
    $computed.fields[0].children[3].offset -ne 21 -or
    $computed.fields[0].children[3].value -ne '127') {
    throw 'Compound counts lost nested/bit/signed inputs, endian, or checked FileSize arithmetic'
}
$computedPage = Invoke-TemplatePageBytes $computedTemplate $computedBytes '.pixels' 3
if ($computedPage.fields[0].offset -ne 14 -or $computedPage.fields[0].value -ne '04:01EF') {
    throw 'Compound-count array page lost its original scalar geometry and text'
}
Write-Output 'Computed counts passed: cached mixed-endian header inputs, bit slices, four pixels, FileSize remainder and exact page text.'

# Optional real upstream source; third-party code is not bundled or executed.
if ($PcxTemplate) {
    $pcxSource = (Resolve-Path -LiteralPath $PcxTemplate).Path
    $pcx = Convert-BinaryTemplate $pcxSource
    $fixture = [byte[]]::new(128)
    $fixture[0] = 10
    $fixture[1] = 4
    $fixture[2] = 1
    $fixture[3] = 8
    $fixture[8] = 63
    $fixture[10] = 31
    $fixture[65] = 1
    $fixture[66] = 64
    $pcxAnalysis = Invoke-TemplateBytes $pcx $fixture
    $header = $pcxAnalysis.fields[0].children[0]
    $revision = $header.children | Where-Object name -eq 'version'
    if ($header.size -ne 128 -or $revision.offset -ne 1 -or $revision.value -ne '4' -or
        $revision.type -notlike '*.v5Win)' -or
        $header.children[-1].offset -ne 74 -or $header.children[-1].size -ne 54) {
        throw 'The original PCX template did not parse the 128-byte synthetic header as expected'
    }
    Write-Output 'PCX import passed: 128-byte header, labeled version at 0x01, and final field at 0x4A.'
}

# Optional genuine Khronos Box.glb bytes, not the unsupported upstream GLB.bt.
if ($GlbBoxSample) {
    $glbPath = (Resolve-Path -LiteralPath $GlbBoxSample).Path
    $glbSize = (Get-Item -LiteralPath $glbPath).Length
    $glbTemplate = Convert-BinaryTemplate (Join-Path $workspace 'examples/bt-import/glb-layout.bt')
    $glb = Invoke-TemplateAnalysis $glbTemplate $glbPath
    $header = $glb.fields[0].children[0]
    $chunks = $glb.fields[0].children[1]
    $jsonChunk = $glb.paged_arrays.'layout.chunk[0].payload'
    $binChunk = $glb.paged_arrays.'layout.chunk[1].payload'
    if ($header.size -ne 12 -or $header.children[0].value -ne '1179937895' -or
        $header.children[1].value -ne '2' -or $header.children[2].value -ne "$glbSize" -or
        $chunks.children.Count -ne 2 -or $chunks.children[0].children[1].type -notlike '*.Json)' -or
        $chunks.children[1].children[1].type -notlike '*.Binary)' -or
        $jsonChunk.offset -ne 20 -or $binChunk.offset -ne ($jsonChunk.offset + $jsonChunk.byte_len + 8) -or
        ($binChunk.offset + $binChunk.byte_len) -ne $glbSize) {
        throw 'The Box.glb header or indexed chunk extents did not match'
    }
    Write-Output "GLB layout passed: 12-byte header, JSON payload at $($jsonChunk.offset), BIN payload at $($binChunk.offset), EOF at $glbSize."
    if ($UpstreamGlbTemplate) {
        $original = Convert-BinaryTemplate (Resolve-Path -LiteralPath $UpstreamGlbTemplate).Path
        $analysis = Invoke-TemplateAnalysis $original $glbPath
        $sourceHeader = $analysis.fields[0].children[0]
        $sourceChunks = $analysis.fields[0].children[1].children
        if ($sourceHeader.size -ne 12 -or $sourceHeader.value -ne 'glTF (header) - 12' -or
            $sourceHeader.description -notlike "*glTF v2, File Size: ${glbSize}b*" -or
            $sourceChunks.Count -ne 2 -or
            $sourceChunks[0].value -ne "JSON - $($jsonChunk.byte_len)" -or
            $sourceChunks[1].value -ne "BIN - $($binChunk.byte_len)" -or
            $analysis.paged_arrays.'layout.chunk[0].data'.offset -ne $jsonChunk.offset -or
            $analysis.paged_arrays.'layout.chunk[1].data'.offset -ne $binChunk.offset) {
            throw 'Unmodified GLB.bt did not preserve its summaries and chunk extents'
        }
        Write-Output 'Upstream GLB import passed: static header value, computed comment and both chunk summaries.'
    }
} elseif ($UpstreamGlbTemplate) {
    throw '-UpstreamGlbTemplate requires -GlbBoxSample'
}

if ($UpstreamQoiTemplate) {
    $original = Convert-BinaryTemplate (Resolve-Path -LiteralPath $UpstreamQoiTemplate).Path
    # 1x1, four channels, one RGBA opcode, followed by the eight-byte end marker.
    $analysis = Invoke-TemplateBytes $original @(
        113, 111, 105, 102, 0, 0, 0, 1, 0, 0, 0, 1, 4, 0,
        255, 22, 44, 66, 255, 0, 0, 0, 0, 0, 0, 0, 1
    )
    $qoiFields = $analysis.fields[0].children
    $body = $analysis.paged_arrays.'layout.data.data'
    if ($qoiFields[0].size -ne 14 -or
        $qoiFields[0].value -ne 'width: 1, height: 1, channels: 4 (RGBA), colorspace: 0 (sRGB with linear alpha)' -or
        $body.offset -ne 14 -or $body.count -ne 5 -or
        $qoiFields[2].offset -ne 19 -or $qoiFields[2].size -ne 8) {
        throw 'The original QOI template did not preserve its summary and file extents'
    }
    Write-Output 'Upstream QOI import passed: 14-byte header, five on-demand bytes, end marker at 0x13.'
}

if ($UpstreamTgaTemplate) {
    $original = Convert-BinaryTemplate (Resolve-Path -LiteralPath $UpstreamTgaTemplate).Path
    # Uncompressed 2x3 true-color header plus eighteen BGR pixel bytes.
    # Preserve the original template's declared Width/Height row grouping.
    $analysis = Invoke-TemplateBytes $original @(
        0,0,2,0,0,0,0,0,0,0,0,0,2,0,3,0,24,0,
        1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18
    )
    $root = $analysis.fields[0]
    $header = $root.children[0]
    $lines = $root.children[-1]
    $outer = $analysis.record_arrays.'layout.TGALines'.descriptor
    if ($header.size -ne 18 -or $header.value -ne 'Uncompressed, True-color Image' -or
        $header.children[-1].value -ne 'Res: 2x3^24' -or
        $lines.offset -ne 18 -or $lines.size -ne 18 -or $lines.children.Count -ne 0 -or
        $outer.offset -ne 18 -or $outer.count -ne 2 -or $outer.stride -ne 9 -or
        $root.description -notlike '*SetBackColor(cSilver)*') {
        throw 'Unmodified TGA.bt did not preserve header text, original row grouping or pixel ranges'
    }
    Write-Output 'Upstream TGA import passed: 18-byte header, original two-row grouping, nine-byte pixel pages at 18/27.'
    $pixelPage = Invoke-TemplatePageBytes $original @(
        0,0,2,0,0,0,0,0,0,0,0,0,2,0,3,0,24,0,
        1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18
    ) '.Pixel' 2
    if ($pixelPage.fields.Count -ne 1 -or $pixelPage.diagnostics.Count -ne 0 -or
        $pixelPage.fields[0].offset -ne 33 -or $pixelPage.fields[0].size -ne 3 -or
        $pixelPage.fields[0].value -ne 'B=016 G=017 R=018' -or
        $pixelPage.fields[0].children[0].value -ne '16' -or
        $pixelPage.fields[0].children[2].value -ne '18') {
        throw 'Unmodified TGA.bt pixel page lost its exact range, scalar values or custom text'
    }
    Write-Output 'Upstream TGA page passed: final BGR pixel at 33, original numeric callback and raw editable channels.'
    $indexed = Invoke-TemplateBytes $original @(
        2,1,1,0,0,2,0,24,0,0,0,0,2,0,3,0,8,0,
        65,66,1,2,3,4,5,6,0,1,0,1,0,1
    )
    $indexRows = $indexed.record_arrays.'layout.TGALines'.descriptor
    $map = @($indexed.paged_arrays.PSObject.Properties |
        Where-Object { $_.Name.EndsWith('.ColorMap') } | ForEach-Object Value)
    if ($indexed.fields[0].children[0].value -ne 'Uncompressed, Color-mapped Image' -or
        $indexed.paged_arrays.'layout.bt-if-0.then.ImageID'.offset -ne 18 -or
        $map.Count -ne 1 -or $map[0].offset -ne 20 -or $map[0].count -ne 2 -or
        $map[0].stride -ne 3 -or $indexRows.count -ne 2 -or
        $indexRows.offset -ne 26 -or $indexRows.stride -ne 3) {
        throw 'Unmodified TGA.bt lost image ID, color map, or indexed pixel branches'
    }
    Write-Output 'Upstream TGA indexed import passed: two-byte ID, two colors at 20, three-index pages at 26/29.'
}
