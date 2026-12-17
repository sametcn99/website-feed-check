# Windows PowerShell 5.1 or PowerShell 7. Run in a child scope.
& {
    $ErrorActionPreference = 'Stop'
    $name = 'website-feed-check'
    $releases = 'https://github.com/sametcn99/website-feed-check/releases'
    $bin = $env:WFC_INSTALL_DIR
    if (!$bin) { $bin = Join-Path $env:LOCALAPPDATA 'Programs\website-feed-check' }
    if (![IO.Path]::IsPathRooted($bin)) { throw 'WFC_INSTALL_DIR must be an absolute path' }
    $cpu = $env:PROCESSOR_ARCHITEW6432
    if (!$cpu) { $cpu = $env:PROCESSOR_ARCHITECTURE }
    $arch = switch ($cpu) {
        'AMD64' { 'x86_64' }
        'ARM64' { 'aarch64' }
        default { throw "Unsupported Windows CPU: $cpu" }
    }
    $target = "$arch-pc-windows-msvc"
    $exe = "$name.exe"
    $dest = Join-Path $bin $exe
    function Get-ReleaseFile([string]$asset, [string]$path) {
        if ($env:WFC_RELEASE_DIR) {
            $source = Join-Path $env:WFC_RELEASE_DIR ([IO.Path]::GetFileName($asset))
            [IO.File]::Copy($source, $path)
        } else {
            $ProgressPreference = 'SilentlyContinue'
            Invoke-WebRequest -UseBasicParsing -Uri "$releases/$asset" -OutFile $path -TimeoutSec 120
        }
    }
    function Set-InstallPath {
        if ($env:WFC_INSTALL_DIR -or $env:WFC_NO_PATH -eq '1') { return }
        $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
        if (($userPath -split ';') -notcontains $bin) {
            $newPath = if ($userPath) { "$bin;$userPath" } else { $bin }
            [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
        }
        if (($env:Path -split ';') -notcontains $bin) { $env:Path = "$bin;$env:Path" }
        $active = Get-Command $exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($active -and $active.Source -ne $dest) {
            Write-Warning "Another copy is earlier on PATH at $($active.Source). Use $dest directly."
        }
    }

    [IO.Directory]::CreateDirectory($bin) | Out-Null
    $lockPath = Join-Path $bin '.install.lock'
    $lock = [IO.FileStream]::new($lockPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite,
        [IO.FileShare]::None, 4096, [IO.FileOptions]::DeleteOnClose)
    $stage = Join-Path $bin ([IO.Path]::GetRandomFileName())
    try {
        [IO.Directory]::CreateDirectory($stage) | Out-Null
        $manifest = Join-Path $stage 'SHA256SUMS'
        Get-ReleaseFile 'latest/download/SHA256SUMS' $manifest
        $pattern = "^(?<sha>[a-fA-F0-9]{64})\s+$name-v(?<version>[0-9]+\.[0-9]+\.[0-9]+)-$target\.zip$"
        $rows = @(Get-Content -LiteralPath $manifest | Where-Object { $_ -cmatch $pattern })
        if ($rows.Count -ne 1 -or $rows[0] -cnotmatch $pattern) {
            throw "No unique stable checksum for $target"
        }
        $expected = $Matches.sha
        $version = $Matches.version
        $asset = "$name-v$version-$target.zip"
        $installed = $dest
        if (!(Test-Path -LiteralPath $dest) -and !$env:WFC_INSTALL_DIR) {
            $active = Get-Command $exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
            if ($active) { $installed = $active.Source }
        }
        if (Test-Path -LiteralPath $installed) {
            $item = Get-Item -LiteralPath $installed
            if ($item.PSIsContainer -or ($installed -eq $dest -and ($item.Attributes -band [IO.FileAttributes]::ReparsePoint))) {
                throw "Refusing to replace a link or directory at $dest"
            }
            $current = & $installed --version
            if ($LASTEXITCODE -ne 0 -or $current -isnot [string] -or
                $current -cnotmatch '^website-feed-check ([0-9]+\.[0-9]+\.[0-9]+)(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$') {
                throw "Cannot identify the installed version at $installed"
            }
            $old = [version]$Matches[1]
            $pre = $Matches[2]
            if ($old -gt [version]$version -or ($old -eq [version]$version -and !$pre)) {
                Write-Host "$current installed. No changes needed."
                if ($installed -eq $dest) { Set-InstallPath }
                return
            }
            Write-Host "Updating $current to $version"
        }
        $archive = Join-Path $stage $asset
        Get-ReleaseFile "download/v$version/$asset" $archive
        if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $expected) {
            throw 'SHA-256 mismatch. Installation cancelled.'
        }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $candidate = Join-Path $stage $exe
        $zip = [IO.Compression.ZipFile]::OpenRead($archive)
        try {
            $entry = $zip.GetEntry($exe)
            if (!$entry) { throw "Missing $exe in archive" }
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $candidate)
        } finally { $zip.Dispose() }
        $reported = & $candidate --version
        if ($LASTEXITCODE -ne 0 -or $reported -isnot [string] -or $reported -cne "$name $version") {
            throw 'Downloaded program failed version check'
        }
        if ([IO.File]::Exists($dest)) {
            [IO.File]::Replace($candidate, $dest, (Join-Path $stage 'previous.exe'))
        } else {
            [IO.File]::Move($candidate, $dest)
        }
        Write-Host "Installed $name $version ($target) at $dest"
        Set-InstallPath
    } finally {
        $lock.Dispose()
        if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
    }
}
