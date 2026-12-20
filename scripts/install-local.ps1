param([switch]$CliOnly, [switch]$SessionPathOnly)
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT' -or $env:LOCALAPPDATA -notmatch '^[A-Za-z]:\\[^;]+$') {
    throw 'Expected Windows and an absolute LOCALAPPDATA directory'
}
$src = Join-Path $PSScriptRoot 'agent-mesh.exe'
$expected = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'SHA256SUMS')).Trim()
$hash = (Get-FileHash -LiteralPath $src -Algorithm SHA256).Hash
if ($expected -ne "$hash  agent-mesh.exe") { throw 'agent-mesh.exe checksum mismatch' }
$version = & $src --version
if ($LASTEXITCODE -or $version -notmatch '^agent-mesh (\d+\.\d+\.\d+)$') { throw 'Invalid agent-mesh version' }
$dir = Join-Path $env:LOCALAPPDATA 'Programs\agent-mesh'
$dest = Join-Path $dir 'agent-mesh.exe'
$plugin = Join-Path $dir "plugin-$($Matches[1])"
[IO.Directory]::CreateDirectory($dir) | Out-Null
if (Test-Path -LiteralPath $dest) {
    if ((Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash -ne $hash) {
        throw "Existing $dest differs. Back it up and move it before installing."
    }
} else {
    [IO.File]::Copy($src, $dest)
}
if (-not $SessionPathOnly) {
    # Preserve unexpanded references such as %USERPROFILE% and the registry value type.
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        $path = $key.GetValue('Path', $null, 'DoNotExpandEnvironmentNames')
        if ($null -eq $path) {
            $key.SetValue('Path', $dir, 'String')
        } elseif ($dir -notin ([Environment]::ExpandEnvironmentVariables($path) -split ';')) {
            $key.SetValue('Path', "$dir;$path", $key.GetValueKind('Path'))
        }
    } finally {
        $key.Dispose()
    }
    Write-Host 'PATH is updated for this shell and future logins. Sign out and back in if other apps still use the old PATH.'
}
if ($dir -notin ($env:Path -split ';')) { $env:Path = "$dir;$env:Path" }
if ($CliOnly) { return }

$source = Join-Path $PSScriptRoot 'plugin'
if (Test-Path -LiteralPath $plugin) {
    function Get-PluginFiles([string]$Folder) {
        Get-ChildItem -LiteralPath $Folder -File -Force -Recurse | ForEach-Object {
            $_.FullName.Substring($Folder.Length) + ':' + (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash
        }
    }
    if (Compare-Object @(Get-PluginFiles $source) @(Get-PluginFiles $plugin)) {
        throw "Existing $plugin differs. Back it up and move it before installing."
    }
} else {
    Copy-Item -LiteralPath $source -Destination $plugin -Recurse -Force
}
& $dest install --all --source $plugin --yes
if ($LASTEXITCODE) { throw 'Plugin installation failed. The CLI is installed.' }
