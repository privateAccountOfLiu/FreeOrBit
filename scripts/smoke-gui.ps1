param(
    [string]$Executable = "dist/release/freeorbit.exe",
    [int]$TimeoutSeconds = 15
)

$resolved = Resolve-Path -LiteralPath $Executable -ErrorAction Stop
$process = Start-Process -FilePath $resolved.Path -ArgumentList "--smoke-test" -PassThru -WindowStyle Hidden
if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
    $process.Kill()
    throw "FreeOrBit GUI smoke test timed out after $TimeoutSeconds seconds"
}
if ($process.ExitCode -ne 0) {
    throw "FreeOrBit GUI smoke test exited with code $($process.ExitCode)"
}
Write-Output "FreeOrBit GUI smoke test passed: $($resolved.Path)"

# Second round: pass the executable itself as a file argument, simulating
# "drag a file onto the icon" / Explorer "Open with" launches.
$second = Start-Process -FilePath $resolved.Path -ArgumentList @("--smoke-test", "`"$($resolved.Path)`"") -PassThru -WindowStyle Hidden
if (-not $second.WaitForExit($TimeoutSeconds * 1000)) {
    $second.Kill()
    throw "FreeOrBit GUI argv smoke test timed out after $TimeoutSeconds seconds"
}
if ($second.ExitCode -ne 0) {
    throw "FreeOrBit GUI argv smoke test exited with code $($second.ExitCode)"
}
Write-Output "FreeOrBit GUI argv smoke test passed (file path argument)"
