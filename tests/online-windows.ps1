[CmdletBinding()]
param([string]$ProviderStub)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$online = Join-Path $repo 'install.ps1'
$release = Join-Path $repo 'target/release'
$fixtureName = 'agent-mesh-x86_64-pc-windows-msvc'
$fixtureVersion = (Get-Content -Raw (Join-Path $repo '.claude-plugin/plugin.json') | ConvertFrom-Json).version
$fixtureBase = "https://github.com/benwu95/agent-mesh/releases/download/v$fixtureVersion"
$fixtureLog = [Collections.Generic.List[string]]::new()
$fixtureRoot = Join-Path ([IO.Path]::GetTempPath()) "online test $([guid]::NewGuid())"
$savedOnline = $env:LOCALAPPDATA, $env:Path, $env:AGENT_MESH_INSTALL_VERSION
$failure = ''
$fixtureZip = Join-Path $release "$fixtureName.zip"
$fixtureExe = Join-Path $release 'agent-mesh.exe'
function Invoke-RestMethod($Uri, $TimeoutSec) {
    if ($Uri -eq 'https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.ps1') {
        return [IO.File]::ReadAllText($online)
    }
    if ($Uri -ne 'https://api.github.com/repos/benwu95/agent-mesh/releases/latest' -or !$TimeoutSec) {
        throw "Unexpected URL $Uri"
    }
    $fixtureLog.Add('latest')
    return @{tag_name="v$fixtureVersion"}
}
function Invoke-WebRequest([switch]$UseBasicParsing, $Uri, $OutFile, $TimeoutSec) {
    $fixtureLog.Add($Uri)
    $file = if ($Bootstrap) { "$fixtureName.exe" } else { "$fixtureName.zip" }
    if (!$TimeoutSec -or ($Bootstrap -and $TimeoutSec -gt 22)) { throw 'Invalid timeout' }
    $src = if ($Bootstrap) { $fixtureExe } else { $fixtureZip }
    if ($Uri -eq "$fixtureBase/SHA256SUMS") {
        $entry = "$((Get-FileHash -LiteralPath $src).Hash.ToLowerInvariant())  $file"
        switch ($failure) {
            'missing' { $entry = "$entry.other" }
            'duplicate' { $entry = "$entry`n$entry" }
            'checksum' { $entry = ('0' * 64) + "  $file" }
            'network' { throw 'Download failed' }
        }
        [IO.File]::WriteAllText($OutFile, "$entry`n")
    } elseif ($Uri -eq "$fixtureBase/$file") {
        [IO.File]::Copy($src, $OutFile)
        if ($failure -eq 'race') {
            [IO.File]::Copy($fixtureExe, $installed)
            [IO.File]::SetLastWriteTimeUtc($installed, [datetime]'2001-01-01')
        }
    } else { throw "Unexpected download $Uri" }
}
function Assert-Requests($expected) {
    if (($fixtureLog -join '|') -cne ($expected -join '|')) { throw "Unexpected requests $fixtureLog" }
    $fixtureLog.Clear()
}
[IO.Directory]::CreateDirectory($fixtureRoot) | Out-Null
Push-Location -LiteralPath $fixtureRoot
try {
    $env:AGENT_MESH_INSTALL_VERSION = $null
    $env:LOCALAPPDATA = $fixtureRoot
    $env:Path = "$env:SystemRoot\System32"
    if ($ProviderStub) {
        Copy-Item -LiteralPath $ProviderStub -Destination (Join-Path $fixtureRoot 'agy.exe')
        # Exercise the literal pipeline without changing the user's registry PATH.
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $bundle = Join-Path $fixtureRoot 'bundle'
        [IO.Compression.ZipFile]::ExtractToDirectory($fixtureZip, $bundle)
        $script = Join-Path $bundle 'install-local.ps1'
        Move-Item -LiteralPath $script -Destination (Join-Path $bundle 'archive.ps1')
        [IO.File]::WriteAllText($script, 'param([switch]$CliOnly, [switch]$SessionPathOnly)
if ($fixtureVersion -in "0.6.0","0.6.1" -and !$CliOnly -and $env:Path -eq "$env:SystemRoot\System32") {
    throw "Legacy ZIP requires -CliOnly without providers"
}
& "$PSScriptRoot/archive.ps1" -SessionPathOnly -CliOnly:$CliOnly')
        $fixtureZip = Join-Path $fixtureRoot "$fixtureName.zip"
        [IO.Compression.ZipFile]::CreateFromDirectory($bundle, $fixtureZip)
        irm https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.ps1 | iex
        Assert-Requests @('latest', "$fixtureBase/SHA256SUMS", "$fixtureBase/$fixtureName.zip")
        $dir = Join-Path $fixtureRoot 'Programs\agent-mesh'
        if (!(Test-Path -LiteralPath (Join-Path $dir 'agent-mesh.exe')) -or (Test-Path -LiteralPath (Join-Path $dir 'marketplace'))) {
            throw 'Default online installation without providers failed'
        }
        $env:Path = "$fixtureRoot;$env:Path"
        $called = Join-Path $fixtureRoot 'agy.called'
        $env:AGENT_MESH_INSTALL_VERSION = "v$fixtureVersion"
        Remove-Item -LiteralPath (Join-Path $dir 'agent-mesh.exe')
        & $online -CliOnly -SessionPathOnly
        Assert-Requests @("$fixtureBase/SHA256SUMS", "$fixtureBase/$fixtureName.zip")
        if (!(Test-Path -LiteralPath (Join-Path $dir 'agent-mesh.exe')) -or (Test-Path -LiteralPath $called) -or (Test-Path -LiteralPath (Join-Path $dir 'marketplace'))) {
            throw 'Pinned CLI-only installation must skip available providers'
        }
        $env:AGENT_MESH_INSTALL_VERSION = $null
        irm https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.ps1 | iex
        Assert-Requests @('latest', "$fixtureBase/SHA256SUMS", "$fixtureBase/$fixtureName.zip")
        if (!(Test-Path -LiteralPath $called) -or !(Test-Path -LiteralPath (Join-Path $dir 'marketplace/hooks.json'))) {
            throw 'Default installation must register the detected provider'
        }
        return
    }
    $env:AGENT_MESH_INSTALL_VERSION = "v$fixtureVersion"
    $installed = Join-Path $fixtureRoot 'Programs\agent-mesh\agent-mesh.exe'
    & $online -SessionPathOnly
    Assert-Requests @("$fixtureBase/SHA256SUMS", "$fixtureBase/$fixtureName.zip")
    if (!(Test-Path -LiteralPath $installed) -or (Get-ChildItem -LiteralPath (Split-Path $installed) -Directory)) {
        throw 'Provider-free installation failed'
    }
    Remove-Item -LiteralPath $installed
    $env:Path = "$env:SystemRoot\System32"
    & $online -CliOnly -SessionPathOnly
    Assert-Requests @("$fixtureBase/SHA256SUMS", "$fixtureBase/$fixtureName.zip")
    if (!(Test-Path -LiteralPath $installed) -or (Split-Path $installed) -notin ($env:Path -split ';')) {
        throw 'CLI-only installation failed'
    }
    $before = (Get-FileHash -LiteralPath $installed).Hash
    $launcher = Join-Path $repo 'bin/agent-mesh.ps1'
    if ((& $launcher --version) -ne "agent-mesh $fixtureVersion") { throw 'Default CLI reuse failed' }
    foreach ($case in 'network','missing','duplicate','checksum','version','tag') {
        $failure = $case
        $expectedError = switch ($case) {
            'network' { 'Download failed' }
            'version' { 'Unexpected Agent Mesh binary version' }
            'tag' { 'Invalid Agent Mesh release version' }
            'checksum' { '^Checksum mismatch for ' }
            default { '^Missing or duplicate checksum for ' }
        }
        if ($case -eq 'version') {
            $env:AGENT_MESH_INSTALL_VERSION = 'v99.99.99'
            $fixtureBase = $fixtureBase.Replace("v$fixtureVersion", 'v99.99.99')
        }
        if ($case -eq 'tag') { $env:AGENT_MESH_INSTALL_VERSION = '../bad' }
        try {
            & $online -CliOnly -SessionPathOnly
            $rejected = $false
        } catch {
            if ($_.Exception.Message -notmatch $expectedError) { throw }
            $rejected = $true
        }
        if (!$rejected) { throw "Accepted $case" }
        if ((Get-FileHash -LiteralPath $installed).Hash -ne $before) { throw "Changed CLI on $case" }
        $fixtureLog.Clear()
    }
    $fixtureBase = $fixtureBase.Replace('v99.99.99', "v$fixtureVersion")
    $env:Path = "$env:SystemRoot\System32"
    Move-Item -LiteralPath $installed -Destination (Join-Path $fixtureRoot 'agent-mesh.exe')
    $env:Path = "$fixtureRoot;$env:Path"
    if ((& $launcher --version) -ne "agent-mesh $fixtureVersion") { throw 'PATH reuse failed' }
    $env:Path = "$env:SystemRoot\System32"
    if ((& $launcher hook agy tool) -ne '{}' -or (& $launcher monitor)) { throw 'Non-start output' }
    Assert-Requests @()
    $failure = 'checksum'
    try {
        & $launcher hook codex start
        throw 'Accepted invalid bootstrap'
    } catch {
        if ($_.Exception.Message -notmatch 'Checksum mismatch') { throw }
    }
    Assert-Requests @("$fixtureBase/SHA256SUMS", "$fixtureBase/$fixtureName.exe")
    if (Test-Path -LiteralPath $installed) { throw 'Published before verification' }
    $failure = ''
    & $online -Bootstrap
    Assert-Requests @("$fixtureBase/SHA256SUMS", "$fixtureBase/$fixtureName.exe")
    if ((Get-FileHash -LiteralPath $installed).Hash -ne $before) { throw 'Retry failed' }
    Remove-Item -LiteralPath $installed
    $failure = 'race'
    & $online -Bootstrap
    if ([IO.File]::GetLastWriteTimeUtc($installed).Year -ne 2001) { throw 'Overwrote concurrent install' }
    if (Get-ChildItem -LiteralPath (Split-Path $installed) -Directory) { throw 'Unexpected plugin or staging directory' }
    Write-Host 'Online installer and bootstrap checks passed'
} finally {
    Pop-Location
    $env:LOCALAPPDATA, $env:Path, $env:AGENT_MESH_INSTALL_VERSION = $savedOnline
    [IO.Directory]::Delete($fixtureRoot, $true)
}
