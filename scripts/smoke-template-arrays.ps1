param(
    [string]$Converter='dist/release/examples/import_bt_template.exe',
    [string]$Reader='dist/release/examples/template_array_page.exe',
    [string]$UpstreamTgaTemplate
)
$ErrorActionPreference='Stop'
$workspace=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$converterPath=(Resolve-Path -LiteralPath $Converter).Path
$readerPath=(Resolve-Path -LiteralPath $Reader).Path
$definitionPath=[IO.Path]::GetTempFileName()
$dataPath=[IO.Path]::GetTempFileName()
try {
    $json=& $converterPath (Join-Path $workspace 'examples/template-array/rows.bt') little --array rows
    if ($LASTEXITCODE -ne 0) { throw 'Uniform array export failed' }
    [IO.File]::WriteAllText($definitionPath,($json -join "`n"),[Text.UTF8Encoding]::new($false))
    $count=100000
    $data=[byte[]]::new(11+$count*7)
    [BitConverter]::GetBytes([uint64]$count).CopyTo($data,0)
    $data[8]=2; $data[10]=1
    ([byte[]]@(171,1,2,3,4,5,6)).CopyTo($data,$data.Length-7)
    [IO.File]::WriteAllBytes($dataPath,$data)
    $json=& $readerPath $dataPath $definitionPath ($count-1) 1 --inner '.pixels' 1 1
    if ($LASTEXITCODE -ne 0) { throw 'Uniform array page failed' }
    $result=($json -join "`n") | ConvertFrom-Json -Depth 100
    if ($result.page.array.count -ne $count -or $result.page.array.stride -ne 7 -or
        $result.page.array.prefix_bytes_read -ne 11 -or $result.page.bytes_read -ne 1 -or
        $result.page.fields[0].offset -ne (11+($count-1)*7) -or
        $result.inner.fields[0].value -ne '04:0605' -or
        $result.inner.fields[0].offset -ne ($data.Length-3)) {
        throw 'Last-row direct addressing, inner paging, or typed values differed'
    }
    Write-Output 'Uniform template arrays passed: 100,000 records, 11 header bytes, one selected marker byte, final pixel page only.'
    if ($UpstreamTgaTemplate) {
        $source=(Resolve-Path -LiteralPath $UpstreamTgaTemplate).Path
        $json=& $converterPath $source little --array TGALines
        if ($LASTEXITCODE -ne 0) { throw 'Original TGA array export failed' }
        [IO.File]::WriteAllText($definitionPath,($json -join "`n"),[Text.UTF8Encoding]::new($false))
        $data=[byte[]]::new(18+60000*6)
        $data[2]=2; $data[12]=96; $data[13]=234; $data[14]=2; $data[16]=24
        ([byte[]]@(16,17,18)).CopyTo($data,$data.Length-3)
        [IO.File]::WriteAllBytes($dataPath,$data)
        $json=& $readerPath $dataPath $definitionPath 59999 1 --inner '.Pixel' 1 1
        if ($LASTEXITCODE -ne 0) { throw 'Original TGA array page failed' }
        $result=($json -join "`n") | ConvertFrom-Json -Depth 100
        if ($result.page.array.count -ne 60000 -or $result.page.array.stride -ne 6 -or
            $result.page.array.prefix_bytes_read -ne 18 -or $result.page.bytes_read -ne 0 -or
            $result.page.fields[0].offset -ne 360012 -or
            $result.inner.fields[0].offset -ne 360015 -or
            $result.inner.fields[0].value -ne 'B=016 G=017 R=018') {
            throw 'Original TGA array grouping, ranges, summary or read-free row metadata differed'
        }
        Write-Output 'Original TGA array passed: 60,000 rows, last row at 360012, no row-body reads until final pixel at 360015.'
    }
} finally {
    Remove-Item -LiteralPath $definitionPath,$dataPath
}
