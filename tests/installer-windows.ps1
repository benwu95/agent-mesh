$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root = Split-Path -Parent $PSScriptRoot
$zip = Join-Path $root 'target/release/agent-mesh-x86_64-pc-windows-msvc.zip'
$work = Join-Path ([IO.Path]::GetTempPath()) "mesh test $([guid]::NewGuid())"
$stage = Join-Path $work 'package'
$saved = $env:LOCALAPPDATA, $env:Path, $env:AGENT_HOME, $env:USERPROFILE, $env:AGENT_ID, $env:AGENT_MESH_WAKE
function Test-StartHook($command, $name) {
    $info = [Diagnostics.ProcessStartInfo]::new()
    $info.UseShellExecute = $false
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.WorkingDirectory = $work
    if ($name -eq 'agy') {
        $info.FileName = "$env:SystemRoot\System32\cmd.exe"
        $info.Arguments = '/d /s /c "' + $command + '"'
    } else {
        $info.FileName = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
        foreach ($arg in @('-NoProfile', '-NonInteractive', '-Command', $command)) {
            $info.ArgumentList.Add($arg)
        }
    }
    $child = [Diagnostics.Process]::Start($info)
    $child.StandardInput.WriteLine((@{cwd=$work;session_id='one';conversationId='one'} | ConvertTo-Json -Compress))
    $child.StandardInput.Close()
    $reply = $child.StandardOutput.ReadToEnd()
    $child.WaitForExit()
    if ($child.ExitCode -or !$reply.Contains("--as $name-one")) { throw "$name hook failed $reply" }
}
try {
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $stage)
    $installer = Join-Path $stage 'install-local.ps1'
    $env:LOCALAPPDATA = Join-Path $work 'Local AppData'
    $env:AGENT_HOME = Join-Path $work 'home'
    $dir = Join-Path $env:LOCALAPPDATA 'Programs\agent-mesh'
    $exe = Join-Path $dir 'agent-mesh.exe'
    $checker = Join-Path $stage 'SHA256SUMS'
    $good = [IO.File]::ReadAllText($checker)
    [IO.File]::WriteAllText($checker, 'bad')
    try {
        & $installer -SessionPathOnly -CliOnly
        throw 'Invalid checksum accepted'
    } catch {
        if ($_.Exception.Message -notlike '*checksum mismatch*') { throw }
    }
    if (Test-Path -LiteralPath $dir) { throw 'Installer wrote before verifying checksum' }
    [IO.File]::WriteAllText($checker, $good)
    & $installer -SessionPathOnly -CliOnly
    if (!(Test-Path -LiteralPath $exe) -or (Get-ChildItem -LiteralPath $dir -Directory)) { throw 'CLI-only failed' }
    if ($dir -notin ($env:Path -split ';')) { throw 'Missing PATH entry' }

    $stub = Join-Path $work 'stub.rs'
    [IO.File]::WriteAllText($stub, 'fn main() { assert_eq!(std::env::args().nth(1).unwrap(), "plugin"); }')
    $stubExe = Join-Path $work 'codex.exe'
    & rustc $stub -o $stubExe
    if ($LASTEXITCODE) { throw 'Failed to build test provider' }
    Copy-Item -LiteralPath $stubExe -Destination (Join-Path $work 'claude.exe')
    Copy-Item -LiteralPath $stubExe -Destination (Join-Path $work 'agy.exe')
    $env:Path = "$work;$dir;$env:SystemRoot\System32"
    & $installer -SessionPathOnly
    & $installer -SessionPathOnly
    $preview = & $exe --json install --all | ConvertFrom-Json
    if ($LASTEXITCODE -or $preview.providers.Count -ne 3 -or $preview.applied) { throw 'Windows provider preview failed' }
    $plugin = (Get-ChildItem -LiteralPath $dir -Directory -Filter 'plugin-*').FullName
    foreach ($file in @('hooks.json', 'integrations/claude.json', 'integrations/codex.json', '.claude-plugin/plugin.json')) {
        $json = [IO.File]::ReadAllText((Join-Path $plugin $file))
        $null = $json | ConvertFrom-Json
        if ($json -match '"command"\s*:\s*"sh ' -or $json -notmatch 'agent-mesh\.exe') { throw "Unexpected command in $file" }
    }
    $env:USERPROFILE = $work
    $env:AGENT_ID = $null
    $env:AGENT_MESH_WAKE = $null
    try {
        & $exe setup --notifications passive --yes
        if ($LASTEXITCODE) { throw 'Native setup failed' }
        foreach ($name in 'claude', 'codex') {
            $hooks = Get-Content -Raw -LiteralPath (Join-Path $plugin "integrations/$name.json") | ConvertFrom-Json
            Test-StartHook $hooks.hooks.SessionStart[0].hooks[0].command $name
        }
        $hooks = Get-Content -Raw -LiteralPath (Join-Path $plugin 'hooks.json') | ConvertFrom-Json
        Test-StartHook $hooks.'agent-mesh'.SessionStart[0].command 'agy'
        if ((& $exe --json list | ConvertFrom-Json).Count -ne 3) { throw 'Missing sessions' }
        & $exe --as claude-one send codex-one 'native message'
        if ($LASTEXITCODE -or !((& $exe --as codex-one --json inbox) -match 'native message')) { throw 'IPC failed' }
    } finally {
        & $exe --no-start stop
        for ($i = 0; $i -lt 50 -and (Get-Process agent-mesh -ErrorAction SilentlyContinue | Where-Object Path -eq $exe); $i++) {
            Start-Sleep -Milliseconds 100
        }
    }
    [IO.File]::WriteAllText($exe, 'existing user file')
    try {
        & $installer -SessionPathOnly -CliOnly
        throw 'Replaced a different binary'
    } catch {
        if ($_.Exception.Message -notlike 'Existing * differs.*') { throw }
    }
} finally {
    $env:LOCALAPPDATA, $env:Path, $env:AGENT_HOME, $env:USERPROFILE, $env:AGENT_ID, $env:AGENT_MESH_WAKE = $saved
    if ([IO.Directory]::Exists($work)) { [IO.Directory]::Delete($work, $true) }
}
