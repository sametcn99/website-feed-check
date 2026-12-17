param([string]$Archive, [string]$Version)
$ErrorActionPreference = 'Stop'
$tmp = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
$env:WFC_INSTALL_DIR = Join-Path $tmp 'test bin'
$env:WFC_RELEASE_DIR = $tmp
$exe = Join-Path $env:WFC_INSTALL_DIR 'website-feed-check.exe'
$asset = Join-Path $tmp ([IO.Path]::GetFileName($Archive))
$manifest = Join-Path $tmp 'SHA256SUMS'
function Check-Installed {
    if ((& $exe --version) -ne "website-feed-check $Version") { throw 'Wrong version' }
}
try {
    [IO.Directory]::CreateDirectory($tmp) | Out-Null
    Copy-Item -LiteralPath $Archive -Destination $asset
    $row = (Get-FileHash -LiteralPath $asset -Algorithm SHA256).Hash + '  ' + [IO.Path]::GetFileName($asset)
    Set-Content -LiteralPath $manifest -Encoding ascii -Value $row
    & ./install.ps1
    Check-Installed
    Remove-Item -LiteralPath $asset
    & ./install.ps1
    Set-Content -LiteralPath $manifest -Encoding ascii -Value $row.Replace("-v$Version-", '-v0.0.0-')
    & ./install.ps1
    Check-Installed
    $new = [IO.Path]::GetFileName($asset).Replace("-v$Version-", '-v9999.0.0-')
    Set-Content -LiteralPath $manifest -Encoding ascii -Value $row.Replace("-v$Version-", '-v9999.0.0-')
    Set-Content -LiteralPath (Join-Path $tmp $new) -Value 'corrupt'
    try {
        & ./install.ps1
        throw 'Incorrectly accepted corrupted archive'
    } catch {
        if ($_.Exception.Message -notlike '*SHA-256 mismatch*') { throw }
    }
    Check-Installed
} finally {
    Remove-Item -Recurse -Force -LiteralPath $tmp
}
