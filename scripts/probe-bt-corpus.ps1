param(
    [Parameter(Mandatory)]
    [string]$CorpusDirectory,
    [string]$Converter = 'dist/release/examples/import_bt_template.exe',
    [ValidateSet('little', 'big')]
    [string]$ByteOrder = 'little'
)

$ErrorActionPreference = 'Stop'
$program = (Resolve-Path -LiteralPath $Converter).Path
$schemaPath = Join-Path $PSScriptRoot '../templates/schema-v1.json'
$inputs = @(Get-ChildItem -LiteralPath $CorpusDirectory -File -Filter '*.bt' | Sort-Object Name)
if ($inputs.Count -eq 0) {
    throw "No .bt files found in $CorpusDirectory"
}

foreach ($inputFile in $inputs) {
    $output = & $program $inputFile.FullName $ByteOrder 2>&1
    $status = 'unsupported'
    $detail = $output -join ' '
    if ($LASTEXITCODE -eq 0) {
        if (($output -join "`n") | Test-Json -SchemaFile $schemaPath -ErrorAction SilentlyContinue) {
            $status = 'converted'
            $detail = ''
        } else {
            $status = 'invalid-json'
            $detail = 'Generated template failed schema-v1 validation'
        }
    }
    [pscustomobject]@{
        File = $inputFile.Name
        SHA256 = (Get-FileHash -LiteralPath $inputFile.FullName -Algorithm SHA256).Hash
        Status = $status
        Detail = $detail
    }
}
