param([string]$Executable = 'dist/release/examples/mcp_stdio.exe', [switch]$Desktop)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$data = Join-Path $root 'examples/layout-array/deferred/data.txt'
$templatePath = Join-Path $root 'templates/layout-deferred-array.json'
$before = (Get-FileHash -LiteralPath $data -Algorithm SHA256).Hash
$start = [Diagnostics.ProcessStartInfo]::new((Resolve-Path -LiteralPath $Executable).Path)
if ($Desktop) { $start.ArgumentList.Add('--mcp-stdio') }
$start.ArgumentList.Add($data)
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$start.RedirectStandardInput = $true
$start.RedirectStandardOutput = $true
$process = [Diagnostics.Process]::Start($start)
$script:nextToolRequestId = 0

function Send-Message([hashtable]$Message) {
    $Message.jsonrpc = '2.0'
    $process.StandardInput.WriteLine(($Message | ConvertTo-Json -Depth 100 -Compress))
    $process.StandardInput.Flush()
}

function Invoke-Request([string]$Id, [string]$Method, [hashtable]$Parameters = @{}) {
    Send-Message @{ id = $Id; method = $Method; params = $Parameters }
    $pending = $process.StandardOutput.ReadLineAsync()
    if (-not $pending.Wait(10000)) { throw "No MCP reply for $Method" }
    $response = $pending.Result | ConvertFrom-Json -Depth 100
    if ($response.jsonrpc -ne '2.0' -or $response.id -ne $Id) {
        throw "Unexpected JSON-RPC frame for $Method"
    }
    $response
}

function Invoke-Tool([string]$Name, [hashtable]$Arguments = @{}) {
    $script:nextToolRequestId++
    $response = Invoke-Request "call-$script:nextToolRequestId" 'tools/call' @{ name = $Name; arguments = $Arguments }
    if ($response.error -or $response.result.structuredContent.version -ne 1) {
        throw "Invalid tool response for $Name"
    }
    $response.result
}

try {
    $early = Invoke-Request 'early' 'tools/list'
    if ($early.error.code -ne -32002) { throw 'Tools were available before initialization' }
    $init = Invoke-Request 'init' 'initialize' @{
        protocolVersion = '2025-11-25'; capabilities = @{}; clientInfo = @{ name = 'FreeOrBit smoke'; version = '1' }
    }
    if ($init.result.protocolVersion -ne '2025-11-25' -or $null -eq $init.result.capabilities.tools) {
        throw 'MCP protocol negotiation failed'
    }
    Send-Message @{ method = 'notifications/initialized' }
    $resources = Invoke-Request 'resources' 'resources/list'
    if ($null -eq $init.result.capabilities.resources -or $resources.result.resources.Count -ne 2) { throw 'Missing template resources' }
    foreach ($resource in $resources.result.resources) {
        $read = Invoke-Request $resource.name 'resources/read' @{uri = $resource.uri}
        $json = $read.result.contents[0].text | ConvertFrom-Json -Depth 100
        if ($resource.name -eq 'checked-packet.json') {
            $sample = Invoke-Tool 'validate_template' @{ template = $json }
            if ($sample.isError -or $sample.structuredContent.payload.result.id -ne 'example.checked_packet') { throw 'Invalid embedded template' }
        } elseif (-not $json.'$defs'.field) { throw 'Invalid embedded schema' }
    }
    $missing = Invoke-Request 'missing' 'resources/read' @{uri = 'file:///outside.json'}
    if ($missing.error.code -ne -32002) { throw 'MCP accepted a non-embedded resource' }
    $list = Invoke-Request 'catalog' 'tools/list'
    $tools = $list.result.tools
    if ($tools.Count -ne 11 -or @($tools | Where-Object { $_.inputSchema.type -ne 'object' -or -not $_.annotations.readOnlyHint }).Count -ne 0) {
        throw 'Unexpected tool catalog'
    }
    $describe = Invoke-Tool 'describe_source'
    if ($describe.isError -or $describe.structuredContent.payload.result.binding.length -ne (Get-Item -LiteralPath $data).Length) {
        throw 'Selected source binding mismatch'
    }
    $rejected = Invoke-Tool 'describe_source' @{ path = $templatePath }
    if (-not $rejected.isError -or $rejected.structuredContent.payload.code -ne 'invalid_request') {
        throw 'Source selection escaped the startup binding'
    }
    $template = Get-Content -LiteralPath $templatePath -Raw | ConvertFrom-Json -Depth 100
    $parsed = Invoke-Tool 'parse_template' @{ template = $template }
    $record = $parsed.structuredContent.payload.result
    if ($parsed.isError -or $record.analysis.status -ne 'deferred') { throw 'Expected a deferred analysis' }
    $bytes = Invoke-Tool 'read_bytes' @{ offset = 1; length = 3 }
    if ($bytes.isError -or $bytes.structuredContent.payload.result.hex -ne '334243') { throw 'Byte inspection failed' }
    $badRange = Invoke-Tool 'read_bytes' @{ offset = 0; length = 4097 }
    if (-not $badRange.isError) { throw 'Oversized byte request accepted' }
    $summary = Invoke-Tool 'analyze_static'
    if ($summary.isError -or $summary.structuredContent.payload.result.sha256 -ne $before) { throw 'Static summary mismatch' }
    $page = Invoke-Tool 'search_strings' @{ page_size = 1; contains = 'BCD'; encoding = 'utf8' }
    if ($page.isError -or $page.structuredContent.payload.result.total -ne 0) { throw 'Unexpected unterminated short text' }
    $checked = Get-Content -LiteralPath (Join-Path $root 'templates/checked-packet.json') -Raw | ConvertFrom-Json -Depth 100
    $validation = Invoke-Tool 'validate_template' @{ template = $checked }
    if ($validation.isError -or $validation.structuredContent.payload.result.id -ne 'example.checked_packet') { throw 'Template validation failed' }
    $math = Invoke-Tool 'run_script' @{source = "let word align_up(ceil_div(9,2),4)`nassert_value bits(0b1111_1111,4,4)==0o17 && 1_024==0x4_00 && clamp(`$word,1,16)==8"}
    if ($math.isError -or $math.structuredContent.payload.result.values.word.value -ne 8) { throw "Script layout helpers failed: $($math.content.text)" }
    $query = @{
        analysis_id = $record.analysis_id; path = 'frame.packet.records'; start = 2; page_size = 1
        budget = @{ records = 1; statements = 1000; bytes_read = 64 }
    }
    $seek = Invoke-Tool 'read_array_page' $query
    $resolved = Invoke-Tool 'read_array_page' $query
    if ($seek.structuredContent.payload.result.page.result.state -ne 'seeking' -or
        $resolved.structuredContent.payload.result.page.result.state -ne 'array_end' -or
        -not $resolved.structuredContent.payload.result.analysis_changed) {
        throw 'MCP calls did not share the host index'
    }
    $current = Invoke-Tool 'get_analysis' @{ analysis_id = $record.analysis_id }
    $tail = $current.structuredContent.payload.result.analysis.fields[0].children[0].children[1]
    if ($tail.offset -ne 6 -or $tail.value -ne '33') { throw 'Expected the trailer at offset 6' }
    $closed = Invoke-Tool 'close_analysis' @{ analysis_id = $record.analysis_id }
    $expired = Invoke-Tool 'get_analysis' @{ analysis_id = $record.analysis_id }
    if ($closed.structuredContent.payload.kind -ne 'closed' -or
        -not $expired.isError -or $expired.structuredContent.payload.code -ne 'unknown_analysis') {
        throw 'Analysis lifetime fence failed'
    }
    $sized = Invoke-Tool 'parse_template' @{
        template = @{
            schema_version = 1; id = 'sized'; name = 'View-sized payload'
            fields = @(@{ id = 'frame'; name = 'Frame'; at = 0
                presentation = @{ value = @(@{ kind = 'choice'; cases = @(@{
                    field = 'marker'; equals = 10; text = 'Final newline'
                }); fallback = 'Other' }) }
                kind = @{ type = 'sequence'; fields = @(
                    @{ id = 'payload'; name = 'Payload'; at = 0; kind = @{
                        type = 'paged_array'; element = 'u8'; count = 1000
                        count_from = @{ at = 0; dtype = 'u64le'; view_length = $true; expr = '$raw - 1' }
                    } },
                    @{ id = 'marker'; name = 'Marker'; at = 0; kind = @{ type = 'scalar'; dtype = 'u8' } }
                ) }
            })
        }
    }
    $sizedAnalysis = $sized.structuredContent.payload.result.analysis
    $logicalSize = (Get-Item -LiteralPath $data).Length
    if ($sized.isError -or $sizedAnalysis.status -ne 'complete' -or
        $sizedAnalysis.paged_arrays.'frame.payload'.count -ne ($logicalSize - 1) -or
        $sizedAnalysis.fields[0].children[1].offset -ne ($logicalSize - 1) -or
        $sizedAnalysis.fields[0].value -ne 'Final newline') {
        throw 'View-length and presentation JSON did not round trip over MCP'
    }
    $boundInputs = Invoke-Tool 'parse_template' @{ template = @{
        schema_version=1; id='bound_inputs'; name='Read-free expression inputs'
        fields=@(
            @{id='marker';name='Marker';at=($logicalSize-1);kind=@{type='scalar';dtype='u8'}},
            @{id='prefix';name='Prefix';at=0;kind=@{type='paged_array';element='u8';count=$logicalSize
                count_from=@{at=0;dtype='u64le';view_length=$true;expr='$extent - ($marker == 10)'
                    sources=@{
                        extent=@{at=0;dtype='u64le';view_length=$true}
                        marker=@{at=0;dtype='u8';field='marker'}
                    }
                }
            }}
        )
    }}
    $boundResult=$boundInputs.structuredContent.payload.result
    if ($boundInputs.isError -or $boundResult.analysis.status -ne 'complete' -or
        $boundResult.analysis.paged_arrays.prefix.count -ne ($logicalSize-1)) {
        throw 'Named field/view-length expression inputs failed over MCP'
    }
    $boundPage=Invoke-Tool 'read_array_page' @{analysis_id=$boundResult.analysis_id;path='prefix';start=($logicalSize-2);page_size=1}
    if ($boundPage.isError -or $boundPage.structuredContent.payload.result.page.result.fields[0].value -ne '90' -or
        $boundPage.structuredContent.payload.result.page.result.fields[0].offset -ne ($logicalSize-2)) {
        throw 'Named-input array page failed over MCP'
    }
    $nested = Invoke-Tool 'parse_template' @{
        template = @{
            schema_version = 1; id = 'nested'; name = 'Nested count'
            fields = @(@{ id = 'frame'; name = 'Frame'; at = 0; kind = @{ type = 'sequence'; fields = @(
                @{ id = 'head'; name = 'Header'; at = 0; kind = @{ type = 'struct'; fields = @(
                    @{ id = 'n'; name = 'Count'; at = 1; kind = @{ type = 'scalar'; dtype = 'u8' } }
                ) } },
                @{ id = 'record'; name = 'Conditional record'; at = 0; kind = @{
                    type = 'sequence'; fields = @(
                        @{ id = 'select'; name = 'Selected record body'; at = 0; kind = @{
                            type = 'switch'
                            selector = @{ at = 0; dtype = 'u8'; field = 'head'; members = @('n') }
                            cases = @(@{ value = 51; fields = @(@{ id = 'payload'; name = 'Payload'; at = 0; kind = @{
                                type = 'paged_array'; element = 'u8'; count = 10
                                count_from = @{ at = 0; dtype = 'u8'; field = 'head'; members = @('n'); expr = '$raw - 49' }
                            } }) })
                        } },
                        @{ id = 'tail'; name = 'Tail'; at = 0; kind = @{ type = 'scalar'; dtype = 'u8' } }
                    )
                } }
            ) } })
        }
    }
    $nestedAnalysis = $nested.structuredContent.payload.result.analysis
    $payload = $nestedAnalysis.paged_arrays.'frame.record.select.payload'
    if ($nested.isError -or $nestedAnalysis.status -ne 'complete' -or
        $payload.offset -ne 2 -or $payload.count -ne 2 -or
        $nestedAnalysis.fields[0].children[1].children[1].offset -ne 4) {
        throw 'Nested source or record branch did not resolve through MCP'
    }
    $script = Invoke-Tool 'run_script' @{ source = "packed_view b u8 0 9`nfield_item marker b 7" }
    if ($script.isError -or $script.structuredContent.payload.result.structure[0].value -ne '90') {
        throw 'Read-only script result mismatch'
    }
    $numeric = Invoke-Tool 'run_script' @{ source = 'let n number_text(18446744073709551615, {format:"hex_upper", width:16, zero_pad:1})' }
    if ($numeric.isError -or $numeric.structuredContent.payload.result.values.n.value -ne 'FFFFFFFFFFFFFFFF') {
        throw 'Bounded numeric script text failed over MCP'
    }
    $shown = Invoke-Tool 'parse_template' @{
        template = @{
            schema_version=1; id='shown'; name='Shown records'
            types=@{
                Bits=@{kind='bitfield';storage='u8';slices=@(@{id='high';name='High';lsb=6;width=2})}
                Raw=@{kind='record';fields=@(@{name='bits';type='Bits'})}
                Shown=@{kind='presented';target='Raw';presentation=@{value=@(
                    @{kind='choice';cases=@(@{field='bits';members=@('high');op='ge';equals=1;text='known bit'})},
                    @{kind='literal';text=':'},
                    @{kind='unsigned_decimal';field='bits';members=@('high')}
                )}}
                Row=@{kind='record';fields=@(@{name='nested';type='Shown'})}
            }
            fields=@(@{id='rows';name='Rows';at=0;kind=@{type='paged_array';element='Row';count=9}})
        }
    }
    $shownId = $shown.structuredContent.payload.result.analysis_id
    if ($shown.isError) { throw 'Presented type metadata failed over MCP' }
    $shownPage = Invoke-Tool 'read_array_page' @{analysis_id=$shownId;path='rows';start=0;page_size=1}
    if ($shownPage.isError -or $shownPage.structuredContent.payload.result.page.result.fields[0].children[0].value -ne 'known bit:1') {
        throw 'Nested presentation did not survive MCP paging'
    }
    $unknown = Invoke-Tool 'read_array_page' @{analysis_id=$shownId;path='rows';start=8;page_size=1}
    if ($unknown.isError -or $unknown.structuredContent.payload.result.page.result.diagnostics[0].severity -ne 'warning' -or
        $unknown.structuredContent.payload.result.page.result.fields[0].size -ne 1) {
        throw 'Unmatched display predicate did not preserve its geometry and warning'
    }
    $uniform = Invoke-Tool 'open_template_array' @{definition=@{
        prefix=@{schema_version=1;id='prefix';name='Prefix';fields=@()}
        item=@{id='row';name='Row';at=0;kind=@{type='sequence';fields=@(
            @{id='tag';name='Tag';at=0;kind=@{type='scalar';dtype='u8'}},
            @{id='payload';name='Payload';at=0;kind=@{type='paged_array';element='u8';count=2}}
        )}}
        count=3
    }}
    $uniformResult=$uniform.structuredContent.payload.result
    if ($uniform.isError -or $uniformResult.array.count -ne 3 -or $uniformResult.array.stride -ne 3 -or
        $uniformResult.array.prefix_bytes_read -ne 0) { throw 'Uniform array metadata open failed' }
    $uniformId=$uniformResult.analysis_id
    $unpublished=Invoke-Tool 'read_array_page' @{analysis_id=$uniformId;path='items[2].payload';start=1;page_size=1}
    if (-not $unpublished.isError -or $unpublished.structuredContent.payload.code -ne 'unknown_array') {
        throw 'A guessed inner array path was accepted before publication'
    }
    $rowPage=Invoke-Tool 'read_array_page' @{analysis_id=$uniformId;path='items';start=2;page_size=1}
    $row=$rowPage.structuredContent.payload.result.page.result
    if ($rowPage.isError -or $row.bytes_read -ne 1 -or $row.fields[0].offset -ne 6 -or
        $row.fields[0].children[0].value -ne '33' -or $row.paged_arrays.'items[2].payload'.offset -ne 7) {
        throw 'Uniform array did not seek directly or retain its lazy payload'
    }
    $inner=Invoke-Tool 'read_array_page' @{analysis_id=$uniformId;path='items[2].payload';start=1;page_size=1}
    if ($inner.isError -or $inner.structuredContent.payload.result.page.result.fields[0].value -ne '10') {
        throw 'Published inner array could not be paged'
    }
    $null=Invoke-Tool 'close_analysis' @{analysis_id=$uniformId}
    $expired=Invoke-Tool 'read_array_page' @{analysis_id=$uniformId;path='items';start=0;page_size=1}
    if (-not $expired.isError -or $expired.structuredContent.payload.code -ne 'unknown_analysis') {
        throw 'Uniform array survived closing its analysis'
    }
    $installed = Invoke-Tool 'parse_template' @{template=@{
        schema_version=1;id='record_pages';name='Record pages';fields=@(
            @{id='rows';name='Rows';at=0;kind=@{type='record_array';count=3;item=@{
                id='row';name='Row';at=0;kind=@{type='sequence';fields=@(
                    @{id='tag';name='Tag';at=0;kind=@{type='scalar';dtype='u8'}},
                    @{id='payload';name='Payload';at=0;kind=@{type='paged_array';element='u8';count=2}}
                )}
            }}}
        )
    }}
    $installedId=$installed.structuredContent.payload.result.analysis_id
    if ($installed.isError -or $installed.structuredContent.payload.result.analysis.record_arrays.rows.descriptor.count -ne 3) {
        throw 'Schema-v1 record array failed to open'
    }
    $recordPage=Invoke-Tool 'read_array_page' @{analysis_id=$installedId;path='rows';start=2;page_size=1}
    $payloadPage=Invoke-Tool 'read_array_page' @{analysis_id=$installedId;path='rows[2].payload';start=1;page_size=1}
    if ($recordPage.isError -or $payloadPage.isError -or
        $recordPage.structuredContent.payload.result.page.result.bytes_read -ne 1 -or
        $payloadPage.structuredContent.payload.result.page.result.fields[0].value -ne '10') {
        throw 'Schema-v1 record and nested payload paging failed'
    }
    $logical = Invoke-Tool 'parse_template' @{template=@{
        schema_version=1;id='cursor_locals';name='Cursor locals';fields=@(
            @{id='root';name='Root';at=0;kind=@{type='sequence';fields=@(
                @{id='saved';name='Saved';at=0;kind=@{type='local';dtype='u64le';value=@{at=0;dtype='u64le';view_length=$true;expr='$cursor';sources=@{cursor=@{at=0;dtype='u64le';cursor=$true}}}}},
                @{id='seek';name='Seek';at=0;kind=@{type='seek';value=@{at=0;dtype='u64le';view_length=$true;expr='7'}}},
                @{id='marker';name='Marker';at=0;kind=@{type='scalar';dtype='u8'}},
                @{id='back';name='Back';at=0;kind=@{type='seek';value=@{at=0;dtype='u64le';field='saved'}}},
                @{id='first';name='First';at=0;kind=@{type='scalar';dtype='u8'}},
                @{id='length';name='Length';at=0;kind=@{type='local';dtype='u64le';value=@{at=0;dtype='u64le';view_length=$true;expr='0'}}},
                @{id='set_length';name='Set length';at=0;kind=@{type='assign';target='length';value=@{at=0;dtype='u64le';view_length=$true;expr='$raw-$cursor';sources=@{cursor=@{at=0;dtype='u64le';cursor=$true}}}}},
                @{id='payload';name='Payload';at=0;kind=@{type='paged_array';element='u8';count=9;count_from=@{at=0;dtype='u64le';field='length'}}}
            )}}
        )
    }}
    $logicalId=$logical.structuredContent.payload.result.analysis_id
    $logicalRoot=$logical.structuredContent.payload.result.analysis.fields[0]
    if ($logical.isError -or $logicalRoot.children.Count -ne 3 -or
        $logicalRoot.children[0].value -ne '90' -or $logicalRoot.children[1].offset -ne 0 -or
        $logical.structuredContent.payload.result.analysis.paged_arrays.'root.payload'.count -ne 8) {
        throw 'Non-storage locals or restored cursor failed through MCP'
    }
    $logicalPage=Invoke-Tool 'read_array_page' @{analysis_id=$logicalId;path='root.payload';start=7;page_size=1}
    if ($logicalPage.isError -or $logicalPage.structuredContent.payload.result.page.result.fields[0].value -ne '10') {
        throw 'Computed local count did not retain its exact lazy page range'
    }
    $looped = Invoke-Tool 'parse_template' @{template=@{
        schema_version=1;id='ordered_loop';name='Loop';fields=@(
            @{id='root';name='Root';at=0;kind=@{type='sequence';fields=@(
                @{id='n';name='N';at=0;kind=@{type='local';dtype='u8';value=@{at=0;dtype='u64le';view_length=$true;expr='0'}}},
                @{id='walk';name='Walk';at=0;kind=@{type='loop';max_iterations=2;
                    condition=@{at=0;dtype='u8';field='n';expr='$raw<2'};
                    item=@{id='body';name='Body';at=0;kind=@{type='sequence';fields=@(
                        @{id='byte';name='Byte';at=0;kind=@{type='scalar';dtype='u8'}},
                        @{id='continue';name='Continue';at=0;kind=@{type='continue'}},
                        @{id='unreachable';name='Unreachable';at=0;kind=@{type='scalar';dtype='u8'}}
                    )}};
                    step=@{id='step';name='Step';at=0;kind=@{type='sequence';fields=@(
                        @{id='inc';name='Increment';at=0;kind=@{type='assign';target='n';value=@{at=0;dtype='u8';field='n';expr='$raw+1'}}}
                    )}}
                }},
                @{id='tail';name='Tail';at=0;kind=@{type='scalar';dtype='u8'}}
            )}}
        )
    }}
    $loopRoot=$looped.structuredContent.payload.result.analysis.fields[0]
    if($looped.isError -or $loopRoot.children.Count -ne 2 -or
        $loopRoot.children[0].children.Count -ne 2 -or
        $loopRoot.children[0].children[0].children[0].value -ne '65' -or
        $loopRoot.children[0].children[1].children[0].value -ne '51' -or
        $loopRoot.children[1].offset -ne 2 -or $loopRoot.children[1].value -ne '66') {
        throw 'Ordered loop condition, scoped items or separate step failed through MCP'
    }
    $postTest=Invoke-Tool 'parse_template' @{template=@{
        schema_version=1;id='post_test';name='Post test';fields=@(
            @{id='root';name='Root';at=0;kind=@{type='sequence';fields=@(
                @{id='walk';name='Walk';at=0;kind=@{type='loop';post_test=$true;max_iterations=1;
                    condition=@{at=0;dtype='u64le';view_length=$true;expr='1/0'};
                    item=@{id='body';name='Body';at=0;kind=@{type='sequence';fields=@(
                        @{id='exit';name='Exit';at=0;kind=@{type='break'}},
                        @{id='unreachable';name='Unreachable';at=0;kind=@{type='scalar';dtype='u8'}}
                    )}}
                }},
                @{id='first';name='First';at=0;kind=@{type='scalar';dtype='u8'}}
            )}}
        )
    }}
    $postRoot=$postTest.structuredContent.payload.result.analysis.fields[0]
    if($postTest.isError -or $postRoot.children[0].children.Count -ne 1 -or
        $postRoot.children[0].size -ne 0 -or $postRoot.children[1].offset -ne 0 -or
        $postRoot.children[1].value -ne '65') {
        throw 'Post-test break evaluated its skipped condition or consumed unreachable storage'
    }
    $guarded=Invoke-Tool 'parse_template' @{template=@{
        schema_version=1;id='guarded';name='Guarded inputs';fields=@(
            @{id='root';name='Root';at=0;kind=@{type='sequence';fields=@(
                @{id='n';name='N';at=0;kind=@{type='local';dtype='u8';value=@{at=99;dtype='u8';expr='1 || $raw'}}},
                @{id='choice';name='Choice';at=0;kind=@{type='if';
                    condition=@{at=99;dtype='u8';expr='0 && $raw'};
                    then=@{id='bad_branch';name='Unreachable';at=0;kind=@{type='sequence';fields=@(
                        @{id='bad';name='Invalid read';at=99;kind=@{type='scalar';dtype='u8'}}
                    )}};
                    otherwise=@{id='first';name='First';at=0;kind=@{type='scalar';dtype='u8'}}
                }},
                @{id='bytes';name='Bytes';at=0;kind=@{type='paged_array';element='u8';count=9;
                    count_from=@{at=99;dtype='u8';expr='0 ? $raw : 1'}}},
                @{id='marker';name='Marker';at=0;kind=@{type='scalar';dtype='u8'}}
            )}}
        )
    }}
    $guardedResult=$guarded.structuredContent.payload.result
    $guardedRoot=$guardedResult.analysis.fields[0]
    if($guarded.isError -or $guardedResult.analysis.status -ne 'complete' -or
        $guardedRoot.children[0].children[0].value -ne '65' -or
        $guardedResult.analysis.paged_arrays.'root.bytes'.offset -ne 1 -or
        $guardedResult.analysis.paged_arrays.'root.bytes'.count -ne 1 -or
        $guardedRoot.children[-1].offset -ne 2 -or $guardedRoot.children[-1].value -ne '66') {
        throw 'MCP evaluated skipped input reads or used the wrong conditional extent'
    }
    $guardedScript=Invoke-Tool 'run_script' @{source=(Get-Content -LiteralPath (Join-Path $root 'examples/scripts/short-circuit.fobscript') -Raw)}
    if($guardedScript.isError -or $guardedScript.structuredContent.payload.result.values.width.value -ne 2 -or
        $guardedScript.structuredContent.payload.result.values.flag.value -ne 1) {
        throw 'Typed short-circuit/conditional script failed through MCP'
    }
    $scaledRecipe=@{scalar=$true;value=@(@{kind='number';field='raw';expr='$raw*2';options=@{format='unsigned_decimal'}})}
    $scaled=Invoke-Tool 'parse_template' @{template=@{
        schema_version=1;id='scaled';name='Scalar display';
        types=@{Scaled=@{kind='presented';target='u8';presentation=$scaledRecipe}};
        fields=@(
            @{id='first';name='First';at=0;presentation=$scaledRecipe;kind=@{type='scalar';dtype='u8'}},
            @{id='rows';name='Rows';at=1;kind=@{type='paged_array';element='Scaled';count=2}}
        )
    }}
    $scaledResult=$scaled.structuredContent.payload.result
    $scaledField=$scaledResult.analysis.fields[0]
    if($scaled.isError -or $scaledField.value -ne '65' -or $scaledField.display_value -ne '130' -or $scaledField.dtype -ne 'u8') {
        throw 'MCP scalar display replaced the original raw/edit value'
    }
    $scaledPage=Invoke-Tool 'read_array_page' @{analysis_id=$scaledResult.analysis_id;path='rows';start=0;page_size=1}
    $scaledPageResult=$scaledPage.structuredContent.payload.result.page.result
    if($scaledPage.isError -or $scaledPageResult.fields[0].value -ne '51' -or $scaledPageResult.fields[0].display_value -ne '102' -or
        $scaledPageResult.page.values[0].value -ne 51) {
        throw 'MCP packed scalar page no longer separates decoded values and presentation'
    }
    $rawScript=@('typedef Scaled u8','field original Scaled','let doubled $original*2') -join [Environment]::NewLine
    $rawRead=Invoke-Tool 'run_script' @{source=$rawScript}
    if($rawRead.isError -or $rawRead.structuredContent.payload.result.values.original.value -ne 65 -or
        $rawRead.structuredContent.payload.result.values.doubled.value -ne 130) {
        throw ('Script typed scalar read failed: '+($rawRead | ConvertTo-Json -Depth 100 -Compress))
    }
    $flow=Invoke-Tool 'run_script' @{source=(@('let n 0','let total 0','while $n<4','let n $n+1','if $n<3','continue','endif','let total $total+$n','endwhile','assert_value $total==7') -join [Environment]::NewLine)}
    if($flow.isError -or $flow.structuredContent.payload.result.values.total.value -ne 7){throw 'Expression predicates, while and assertions failed through MCP'}
    $conditionFailure=Invoke-Tool 'run_script' @{source="import `"lib/check.fobscript`" as checks`ncall result checks::check 0";modules=@{'lib/check.fobscript'="function check value`nassert_value `$value != 0`nreturn `$value`nendfunction"}}
    $diagnostic=$conditionFailure.structuredContent.payload.diagnostic
    if(-not $conditionFailure.isError -or $conditionFailure.structuredContent.payload.code -ne 'script_error' -or
        $diagnostic.kind -ne 'assertion' -or $diagnostic.source -ne 'lib/check.fobscript' -or $diagnostic.line -ne 2){
        throw 'Structured script failure lost its original module/line over MCP'
    }
    $guardedLayout=Get-Content -LiteralPath (Join-Path $root 'examples/layout-array/guarded/template.json') -Raw | ConvertFrom-Json -Depth 100
    $guardedParsed=Invoke-Tool 'parse_template' @{template=$guardedLayout}
    $invalidRecord=Invoke-Tool 'read_array_page' @{analysis_id=$guardedParsed.structuredContent.payload.result.analysis_id;path='records';start=0;page_size=1}
    if(-not $invalidRecord.isError -or $invalidRecord.structuredContent.payload.diagnostic.line -ne 3){
        throw 'Executable layout failures lost their script source location'
    }
    $denied = Invoke-Tool 'run_script' @{ source = 'write 0 00' }
    $positionSource=@('let count 0','while !eof()','let byte read_u8','let count $count+1','endwhile','assert_value $count==view_end()','let last tell()','let left remaining()','assert_value eof()') -join [Environment]::NewLine
    $position=Invoke-Tool 'run_script' @{source=$positionSource}
    $positionPlan=$position.structuredContent.payload.result
    if($position.isError -or $positionPlan.values.count.value -ne $logicalSize -or
        $positionPlan.values.last.value -ne $logicalSize -or $positionPlan.values.left.value -ne 0 -or
        $positionPlan.edits.Count -ne 0) {
        throw 'Position-aware EOF script failed against the selected immutable source'
    }
    $windowTemplate=Get-Content -LiteralPath (Join-Path $root 'examples/layout-array/bounded-stream/template.json') -Raw | ConvertFrom-Json -Depth 100
    $windowParsed=Invoke-Tool 'parse_template' @{template=$windowTemplate}
    $windowResult=$windowParsed.structuredContent.payload.result
    $windowPage=Invoke-Tool 'read_array_page' @{analysis_id=$windowResult.analysis_id;path='frame.packets';start=0;page_size=1}
    $windowRecord=$windowPage.structuredContent.payload.result.page.result.items[0]
    if($windowParsed.isError -or $windowPage.isError -or $windowRecord.offset -ne 1 -or $windowRecord.size -ne 5 -or
        $windowRecord.field.children[0].children.Count -ne 2 -or
        $windowRecord.field.children[0].children[1].offset -ne 5 -or
        $windowResult.analysis.fields[0].children[2].offset -ne 6 -or
        $windowResult.analysis.fields[0].children[2].value -ne '33') {
        throw 'EOF escaped the reserved executable-layout window over MCP'
    }
    if (-not $denied.isError -or $denied.structuredContent.payload.code -ne 'permission_denied') {
        throw 'MCP script escaped read-only permissions'
    }
    $process.StandardInput.Close()
    if (-not $process.WaitForExit(10000) -or $process.ExitCode -ne 0) { throw 'MCP server did not exit cleanly' }
    if ((Get-FileHash -LiteralPath $data -Algorithm SHA256).Hash -ne $before) { throw 'Source bytes changed' }
    Write-Output 'MCP stdio passed: negotiation, eleven read-only tools, range and static inspection, checked template assertions and layout helpers, bound source, deferred/presented/uniform paging, published child lifetime, cached/lazy inputs, predicate loops/assertions, structured module/layout diagnostics, scalar raw/display separation, raw typed scripts, position-aware EOF and reserved-window parsing, read-only permissions, close and EOF.'
} finally {
    if (-not $process.HasExited) { $process.Kill() }
    $process.Dispose()
}
