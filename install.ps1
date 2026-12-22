param([switch]$CliOnly, [switch]$SessionPathOnly, [switch]$Bootstrap)

& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
    if ($env:OS -ne 'Windows_NT' -or $arch -ne 'AMD64' -or $env:LOCALAPPDATA -notmatch '^[A-Za-z]:\\[^;]+$') {
        throw 'Agent Mesh requires Windows x64 and an absolute LOCALAPPDATA directory'
    }

    $tag = $env:AGENT_MESH_INSTALL_VERSION
    if ($Bootstrap) {
        $tag = 'v0.7.0'
    } elseif (!$tag) {
        $tag = (Invoke-RestMethod -Uri 'https://api.github.com/repos/benwu95/agent-mesh/releases/latest' -TimeoutSec 20).tag_name
    }
    if ($tag -cnotmatch '\Av?([0-9]+\.[0-9]+\.[0-9]+)\z') { throw 'Invalid Agent Mesh release version' }
    $version = $Matches[1]
    $base = "https://github.com/benwu95/agent-mesh/releases/download/v$version"
    $name = 'agent-mesh-x86_64-pc-windows-msvc'
    $asset = if ($Bootstrap) { "$name.exe" } else { "$name.zip" }
    $timeout = if ($Bootstrap) { 22 } else { 120 }
    $dir = Join-Path $env:LOCALAPPDATA 'Programs\agent-mesh'
    $parent = if ($Bootstrap) { $dir } else { [IO.Path]::GetTempPath() }
    $stage = Join-Path $parent ('.agent-mesh.' + [guid]::NewGuid())
    $download = Join-Path $stage $asset
    [IO.Directory]::CreateDirectory($stage) | Out-Null
    try {
        $manifest = Join-Path $stage 'SHA256SUMS'
        Invoke-WebRequest -UseBasicParsing -Uri "$base/SHA256SUMS" -OutFile $manifest -TimeoutSec $timeout
        $entries = @(Get-Content -LiteralPath $manifest | Where-Object { ($_ -split '\s+')[1] -ceq $asset })
        if ($entries.Count -ne 1 -or $entries[0] -notmatch ('^([a-f0-9]{64})\s+' + [regex]::Escape($asset) + '$')) {
            throw "Missing or duplicate checksum for $asset"
        }
        $expected = $Matches[1]
        Invoke-WebRequest -UseBasicParsing -Uri "$base/$asset" -OutFile $download -TimeoutSec $timeout
        if ((Get-FileHash -LiteralPath $download -Algorithm SHA256).Hash -ne $expected) {
            throw "Checksum mismatch for $asset"
        }
        if ($Bootstrap) {
            $exe = $download
        } else {
            Add-Type -AssemblyName System.IO.Compression.FileSystem
            $package = Join-Path $stage 'package'
            [IO.Compression.ZipFile]::ExtractToDirectory($download, $package)
            $exe = Join-Path $package 'agent-mesh.exe'
        }
        $actual = & $exe --version
        if ($LASTEXITCODE -or $actual -cne "agent-mesh $version") { throw 'Unexpected Agent Mesh binary version' }
        if ($Bootstrap) {
            # A different provider may have completed first. Never overwrite its CLI.
            $dest = Join-Path $dir 'agent-mesh.exe'
            try { [IO.File]::Move($exe, $dest) }
            catch [IO.IOException] { if (![IO.File]::Exists($dest)) { throw } }
        } else {
            # These released ZIPs reject an empty provider list during default installation.
            if (!$CliOnly -and $version -in '0.6.0','0.6.1') {
                $report = & $exe --home $stage --json doctor | ConvertFrom-Json
                if ($LASTEXITCODE -or $null -eq $report.available_cli) { throw 'Could not detect provider CLIs' }
                $CliOnly = $report.available_cli.Count -eq 0
            }
            & (Join-Path $package 'install-local.ps1') -CliOnly:$CliOnly -SessionPathOnly:$SessionPathOnly
        }
    } finally {
        [IO.Directory]::Delete($stage, $true)
    }
}
