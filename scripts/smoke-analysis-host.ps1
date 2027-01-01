param([string]$Executable = "dist/release/examples/analysis_host.exe")

$ErrorActionPreference = 'Stop'
$workspace = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$program = (Resolve-Path -LiteralPath $Executable).Path
$data = Join-Path $workspace 'examples/layout-array/deferred/data.txt'
$templatePath = Join-Path $workspace 'templates/layout-deferred-array.json'
$before = (Get-FileHash -LiteralPath $data -Algorithm SHA256).Hash
$startInfo = [System.Diagnostics.ProcessStartInfo]::new($program)
$startInfo.ArgumentList.Add($data)
$startInfo.UseShellExecute = $false
$startInfo.CreateNoWindow = $true
$startInfo.RedirectStandardInput = $true
$startInfo.RedirectStandardOutput = $true
$hostProcess = [System.Diagnostics.Process]::Start($startInfo)

function Invoke-AnalysisRequest([hashtable]$Operation) {
    $request = @{ version = 1; operation = $Operation } | ConvertTo-Json -Depth 100 -Compress
    $hostProcess.StandardInput.WriteLine($request)
    $hostProcess.StandardInput.Flush()
    $pending = $hostProcess.StandardOutput.ReadLineAsync()
    if (-not $pending.Wait(10000)) { throw 'Analysis host did not reply in time' }
    $line = $pending.GetAwaiter().GetResult()
    if ($null -eq $line) { throw 'Analysis host closed stdout early' }
    $response = $line | ConvertFrom-Json -Depth 100
    if ($response.version -ne 1) { throw 'Invalid analysis response version' }
    $response
}

try {
    $source = Invoke-AnalysisRequest @{ kind = 'describe' }
    if ($source.status -ne 'ok' -or $source.payload.result.binding.length -ne (Get-Item -LiteralPath $data).Length) {
        throw 'Host source binding mismatch'
    }
    $template = Get-Content -LiteralPath $templatePath -Raw | ConvertFrom-Json -Depth 100
    $opened = Invoke-AnalysisRequest @{ kind = 'parse_template'; request = @{ template = $template } }
    if ($opened.status -ne 'ok' -or $opened.payload.result.analysis.status -ne 'deferred') {
        throw 'Expected metadata-only template parse'
    }
    $analysisId = $opened.payload.result.analysis_id
    $seek = @{ kind = 'read_array_page'; request = @{
        analysis_id = $analysisId; path = 'frame.packet.records'; start = 2; page_size = 1
        budget = @{ records = 1; statements = 1000; bytes_read = 64 }
    }}
    $first = Invoke-AnalysisRequest $seek
    $final = Invoke-AnalysisRequest $seek
    if ($first.status -ne 'ok' -or $final.status -ne 'ok') { throw 'Index batch failed' }
    $firstPage = $first.payload.result.page.result
    $finalPage = $final.payload.result.page.result
    if ($firstPage.state -ne 'seeking' -or $firstPage.position.offset -ne 2 -or
        $finalPage.state -ne 'array_end' -or $finalPage.position.offset -ne 6 -or
        $firstPage.array.index_id -ne $finalPage.array.index_id -or
        $first.payload.result.analysis_changed -or -not $final.payload.result.analysis_changed) {
        throw 'Host did not reuse the verified index or publish the resolved extent'
    }
    $resolved = Invoke-AnalysisRequest @{ kind = 'get_analysis'; request = @{ analysis_id = $analysisId } }
    $tail = $resolved.payload.result.analysis.fields[0].children[0].children[1]
    if ($resolved.status -ne 'ok' -or $tail.offset -ne 6 -or $tail.value -ne '33') {
        throw 'Dependent trailer was not resolved at offset 6'
    }
    $observed = Invoke-AnalysisRequest @{ kind = 'run_script'; request = @{
        source = "packed_view b u8 0 9`nfield_item marker b 7"
    }}
    if ($observed.status -ne 'ok' -or $observed.payload.result.structure[0].value -ne '90' -or
        $observed.payload.result.edits.Count -ne 0) { throw 'Read-only script result mismatch' }
    $denied = Invoke-AnalysisRequest @{ kind = 'run_script'; request = @{ source = 'write 0 00' } }
    if ($denied.status -ne 'error' -or $denied.payload.code -ne 'permission_denied') { throw 'Host accepted a script write' }
    $bitScript = Invoke-AnalysisRequest @{ kind = 'run_script'; request = @{
        source = "bitfield_type Flags u8`nslice high 6 1`nendbitfield`nlet flags read_typed Flags`nlet high `$flags.high`nlet raw `$flags.__raw"
    }}
    if ($bitScript.status -ne 'ok' -or $bitScript.payload.result.values.high.value -ne 1 -or
        $bitScript.payload.result.values.raw.value -ne 65) { throw 'Script bitfield read mismatch' }
    $closed = Invoke-AnalysisRequest @{ kind = 'close_analysis'; request = @{ analysis_id = $analysisId } }
    $expired = Invoke-AnalysisRequest @{ kind = 'get_analysis'; request = @{ analysis_id = $analysisId } }
    if ($closed.payload.kind -ne 'closed' -or $expired.payload.code -ne 'unknown_analysis') { throw 'Analysis lifetime fence failed' }

    $recordTemplate = @{
        schema_version = 1; id = 'smoke.records'; name = 'Record paging smoke'
        types = @{ Flags = @{ kind = 'bitfield'; storage = 'u8'; slices = @(
            @{ id = 'high'; name = 'High'; lsb = 6; width = 1 }
        ) }}
        fields = @(@{ id = 'packets'; name = 'Packets'; at = 0; kind = @{
            type = 'repeat_records'; max_count = 1; count = 1
            item = @{ id = 'packet'; name = 'Packet'; at = 0; presentation = @{
                value = @(
                    @{ kind = 'literal'; text = 'Header ' }
                    @{ kind = 'unsigned_decimal'; field = 'header' }
                )
                comment = @(@{ kind = 'ascii'; field = 'payload' })
            }; kind = @{
                type = 'sequence'; fields = @(
                    @{ id = 'header'; name = 'Header'; at = 0; kind = @{ type = 'scalar'; dtype = 'u8' } }
                    @{ id = 'payload'; name = 'Payload'; at = 0; kind = @{ type = 'paged_array'; count = 2; element = 'Flags' } }
                )
            }}
        }})
    }
    $recordAnalysis = Invoke-AnalysisRequest @{ kind = 'parse_template'; request = @{ template = $recordTemplate } }
    $recordId = $recordAnalysis.payload.result.analysis_id
    $recordPath = 'packets[0].payload'
    $recordPage = Invoke-AnalysisRequest @{ kind = 'read_array_page'; request = @{
        analysis_id = $recordId; path = $recordPath; start = 1; page_size = 1
    }}
    $recordByte = $recordPage.payload.result.page.result.fields[0]
    $record = $recordAnalysis.payload.result.analysis.fields[0].children[0]
    if ($recordAnalysis.status -ne 'ok' -or $recordAnalysis.payload.result.analysis.status -ne 'complete' -or
        $record.value -ne 'Header 65' -or $record.description -ne '3B' -or
        $recordPage.status -ne 'ok' -or $recordByte.path -ne 'packets[0].payload[1]' -or
        $recordByte.offset -ne 2 -or $recordByte.value -ne '66' -or
        $recordByte.children[0].value -ne '1' -or $recordByte.children[0].bit_slice.storage -ne 'u8' -or
        $recordByte.children[0].bit_slice.lsb -ne 6 -or $recordByte.children[0].bit_slice.width -ne 1) {
        throw 'Repeated record payload could not be paged at its indexed path'
    }
    $null = Invoke-AnalysisRequest @{ kind = 'close_analysis'; request = @{ analysis_id = $recordId } }

    $hostProcess.StandardInput.Close()
    if (-not $hostProcess.WaitForExit(10000) -or $hostProcess.ExitCode -ne 0) { throw 'Analysis host did not exit cleanly' }
    $after = (Get-FileHash -LiteralPath $data -Algorithm SHA256).Hash
    if ($after -ne $before) { throw 'Fixture was modified' }
    Write-Output "Analysis host passed: stable source, seeking @ 0x2, array end/trailer @ 0x6, read-only script, indexed record payload and closed analysis."
}
finally {
    if (-not $hostProcess.HasExited) { $hostProcess.Kill() }
    $hostProcess.Dispose()
}
