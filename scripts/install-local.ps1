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
$option = if ($CliOnly) { '--cli-only' } else { '--all' }
& $src install-bundle $option
if ($LASTEXITCODE) { throw "Agent Mesh installation failed ($LASTEXITCODE)" }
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
