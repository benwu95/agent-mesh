$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root = Split-Path -Parent $PSScriptRoot
$zip = Join-Path $root 'target/release/agent-mesh-x86_64-pc-windows-msvc.zip'
$work = Join-Path ([IO.Path]::GetTempPath()) "mesh test $([guid]::NewGuid())"
$stage = Join-Path $work 'package'
$saved = $env:LOCALAPPDATA, $env:Path, $env:AGENT_HOME, $env:USERPROFILE, $env:AGENT_ID, $env:AGENT_MESH_WAKE, $env:CLAUDE_CONFIG_DIR, $env:CODEX_HOME
function Test-StartHook($command, $name, $marketplace = $null) {
    $info = [Diagnostics.ProcessStartInfo]::new()
    $info.UseShellExecute = $false
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.WorkingDirectory = $work
    if ($marketplace) {
        $info.WorkingDirectory = $marketplace
        $info.Environment['LOCALAPPDATA'] = Join-Path $work "first $name"
        $info.Environment['PATH'] = "$env:SystemRoot\System32"
        $info.Environment['CLAUDE_PLUGIN_ROOT'] = $marketplace
        $info.Environment['PLUGIN_ROOT'] = $marketplace
        $info.Environment['FIXTURE_EXE'] = Join-Path $stage 'agent-mesh.exe'
        $info.Environment['FIXTURE_ZIP'] = $zip
        $info.Environment['AGENT_MESH_INSTALL_VERSION'] = 'v99.99.99'
        $command = $command.Replace('${CLAUDE_PLUGIN_ROOT}', '${env:CLAUDE_PLUGIN_ROOT}')
    }
    if ($name -eq 'agy') {
        $info.FileName = "$env:SystemRoot\System32\cmd.exe"
        $info.Arguments = '/d /s /c "' + $command + '"'
    } else {
        $info.FileName = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
        foreach ($arg in @('-NoProfile', '-NonInteractive', '-Command', $command)) {
            $info.ArgumentList.Add($arg)
        }
    }
    Write-Host "Testing $name SessionStart"
    $child = [Diagnostics.Process]::Start($info)
    try {
        $output = $child.StandardOutput.ReadToEndAsync()
        $child.StandardInput.WriteLine((@{cwd=$work;session_id='one';conversationId='one'} | ConvertTo-Json -Compress))
        $child.StandardInput.Close()
        if (!$child.WaitForExit(30000)) {
            $child.Kill($true)
            throw "$name hook did not exit within 30 seconds"
        }
        if (!$output.Wait(5000)) { throw "$name hook exited but its output pipe remained open" }
        if ($child.ExitCode -or !$output.Result.Contains("--as $name-one")) {
            throw "$name hook failed $($output.Result)"
        }
        Write-Host "$name SessionStart passed"
    } finally {
        $child.Dispose()
    }
}
try {
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $stage)
    $installer = Join-Path $stage 'install-local.ps1'
    $env:LOCALAPPDATA = Join-Path $work 'Local AppData'
    $env:AGENT_HOME = Join-Path $work 'home'
    $env:CLAUDE_CONFIG_DIR = Join-Path $work 'claude config'
    $env:CODEX_HOME = Join-Path $work 'codex config'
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
    Write-Host "Testing CLI installation and marketplace migration"
    & $installer -SessionPathOnly -CliOnly
    if (!(Test-Path -LiteralPath $exe) -or (Get-ChildItem -LiteralPath $dir -Directory)) { throw 'CLI-only failed' }
    if ($dir -notin ($env:Path -split ';')) { throw 'Missing PATH entry' }

    $buildPath = $env:Path
    $env:Path = "$env:SystemRoot\System32"
    Remove-Item -LiteralPath $exe
    & $installer -SessionPathOnly
    if (!(Test-Path -LiteralPath $exe) -or (Test-Path -LiteralPath (Join-Path $dir 'marketplace')) -or $dir -notin ($env:Path -split ';')) {
        throw 'Default archive installation without providers failed'
    }
    $env:Path = $buildPath

    $stub = Join-Path $work 'stub.rs'
    [IO.File]::WriteAllText($stub, @'
fn main() {
    let args: Vec<_> = std::env::args().collect();
    std::fs::write(std::env::current_exe().unwrap().with_extension("called"), b"").unwrap();
    assert_eq!(args[1], "plugin");
    assert!(!args.iter().any(|v| v=="remove" || v=="uninstall"));
    let legacy = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
        .join("Programs/agent-mesh/plugin-0.4.0");
    let codex=args[0].ends_with("codex.exe");
    let file=if codex {std::path::PathBuf::from(std::env::var_os("CODEX_HOME").unwrap()).join("config.toml")}
        else {std::path::PathBuf::from(std::env::var_os("CLAUDE_CONFIG_DIR").unwrap()).join("plugins/known_marketplaces.json")};
    let settings=std::fs::read_to_string(file).unwrap_or_default();
    let current=if settings.contains("plugin-0.4.0"){legacy.clone()}else{legacy.with_file_name("marketplace")};
    let path=current.to_string_lossy().replace('\\', "/");
    if args[2] == "marketplace" && args[3] == "list" {
        match (codex, !settings.is_empty()) {
            (true,true) => println!(r#"{{"marketplaces":[{{"name":"agent-mesh","marketplaceSource":{{"sourceType":"local","source":"{path}"}}}}]}}"#),
            (true,false) => println!("{{\"marketplaces\":[]}}"),
            (false,true) => println!(r#"[{{"name":"agent-mesh","source":"directory","path":"{path}"}}]"#),
            (false,false) => println!("[]"),
        }
    } else if args[2]=="list" {
        println!(r#"[{{"id":"agent-mesh@agent-mesh","scope":"user"}}]"#);
    } else if legacy.exists() && args[2]=="marketplace" {
        assert_ne!(args[3],"add");
    }
}
'@)
    $stubExe = Join-Path $work 'codex.exe'
    & rustc $stub -o $stubExe
    if ($LASTEXITCODE) { throw 'Failed to build test provider' }
    Copy-Item -LiteralPath $stubExe -Destination (Join-Path $work 'claude.exe')
    Copy-Item -LiteralPath $stubExe -Destination (Join-Path $work 'agy.exe')
    $env:Path = "$work;$dir;$env:SystemRoot\System32"
    $onlineTest = Join-Path $PSScriptRoot 'online-windows.ps1'
    if ((Get-Command $onlineTest).Parameters.ContainsKey('Full')) { throw 'Unisolated test mode available' }
    $prior = (Get-FileHash -LiteralPath $exe).Hash
    & $onlineTest -ProviderStub $stubExe
    if ((Get-FileHash -LiteralPath $exe).Hash -ne $prior -or (Test-Path (Join-Path $dir 'marketplace'))) {
        throw 'Pipeline escaped fixture isolation'
    }
    & $installer -SessionPathOnly
    $legacy = Join-Path $dir 'plugin-0.4.0'
    Move-Item -LiteralPath (Join-Path $dir 'marketplace') -Destination $legacy
    $legacyPath = $legacy.Replace('\', '/')
    $known = Join-Path $env:CLAUDE_CONFIG_DIR 'plugins/known_marketplaces.json'
    $config = Join-Path $env:CODEX_HOME 'config.toml'
    [IO.Directory]::CreateDirectory((Split-Path -Parent $known)) | Out-Null
    [IO.Directory]::CreateDirectory($env:CODEX_HOME) | Out-Null
    [IO.File]::WriteAllText($known, (@{'agent-mesh'=@{source=@{source='directory';path=$legacyPath};installLocation=$legacyPath}} | ConvertTo-Json -Depth 4))
    [IO.File]::WriteAllText($config, "[marketplaces.agent-mesh]`nsource_type='local'`nsource='$legacyPath'`n")
    [IO.File]::AppendAllText($exe, 'previous build')
    & $installer -SessionPathOnly
    if ((Get-FileHash -LiteralPath $exe).Hash -ne (Get-FileHash -LiteralPath (Join-Path $stage 'agent-mesh.exe')).Hash) { throw 'Upgrade failed' }
    if (Test-Path -LiteralPath $legacy) { throw 'Legacy marketplace was not cleaned up' }
    foreach ($registration in $known, $config) {
        if ([IO.File]::ReadAllText($registration).Contains('plugin-0.4.0')) { throw 'Legacy registration still active' }
    }
    Write-Host "Testing shell integration and packaged files"
    $shellTest = @'
$ErrorActionPreference = 'Stop'
agent-mesh shell init powershell --provider agy | Out-String | Invoke-Expression
if ((Get-Command agy).CommandType -ne 'Function') { throw 'Missing agy function' }
if ((Get-Command codex).CommandType -ne 'Application') { throw 'Unexpected codex wrapper' }
$result = agy plugin list | ConvertFrom-Json
if ($LASTEXITCODE -or $result.id -ne 'agent-mesh@agent-mesh') { throw 'Native arguments not forwarded' }
'@
    & "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -Command $shellTest
    if ($LASTEXITCODE) { throw 'PowerShell integration failed' }
    $preview = & $exe --json install --all | ConvertFrom-Json
    if ($LASTEXITCODE -or $preview.providers.Count -ne 3 -or $preview.applied) { throw 'Windows provider preview failed' }
    $plugin = Join-Path $dir 'marketplace'
    if ((Get-FileHash (Join-Path $plugin 'LICENSE')).Hash -ne (Get-FileHash (Join-Path $root 'LICENSE')).Hash) {
        throw 'License mismatch'
    }
    foreach ($page in (Get-Content -LiteralPath (Join-Path $root 'scripts/doc-pages.txt'))) {
        foreach ($file in @("$page.md", "$page.zh-TW.md")) {
            $expected = Get-FileHash -LiteralPath (Join-Path $root $file)
            $installed = Get-FileHash -LiteralPath (Join-Path $plugin $file)
            if ($expected.Hash -ne $installed.Hash) { throw "Documentation mismatch in $file" }
        }
    }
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
        Write-Host "Testing repository SessionStart hooks from clean profiles"
        $source = Join-Path $work 'Git plugin'
        [IO.Directory]::CreateDirectory($source) | Out-Null
        Copy-Item -LiteralPath (Join-Path $root 'bin') -Destination $source -Recurse
        Copy-Item -LiteralPath (Join-Path $root 'install.ps1') -Destination (Join-Path $source 'online.ps1')
        $wrapper = @'
param([switch]$Bootstrap)
function Invoke-WebRequest([switch]$UseBasicParsing, $Uri, $OutFile, $TimeoutSec) {
    $asset = 'agent-mesh-x86_64-pc-windows-msvc.zip'
    $tag = 'v' + ((& $env:FIXTURE_EXE --version) -split ' ')[1]
    $url = "https://github.com/benwu95/agent-mesh/releases/download/$tag"
    if ($Uri -eq "$url/SHA256SUMS") {
        [IO.File]::WriteAllText($OutFile, "$( (Get-FileHash $env:FIXTURE_ZIP).Hash )  $asset")
    } elseif ($Uri -eq "$url/$asset") {
        [IO.File]::Copy($env:FIXTURE_ZIP, $OutFile)
    } else { throw "Unexpected hook request $Uri" }
}
& "$PSScriptRoot/online.ps1" -Bootstrap:$Bootstrap
'@
        [IO.File]::WriteAllText((Join-Path $source 'install.ps1'), $wrapper)
        foreach ($name in 'claude', 'codex', 'agy') {
            if ($name -eq 'agy') {
                $cmd = (Get-Content -Raw (Join-Path $root 'hooks.json') | ConvertFrom-Json).'agent-mesh'.SessionStart[0].command
            } else {
                $handler = (Get-Content -Raw (Join-Path $root "integrations/$name.json") | ConvertFrom-Json).hooks.SessionStart[0].hooks[0]
                $cmd = if ($name -eq 'codex') { $handler.commandWindows } else { $handler.command }
            }
            Test-StartHook $cmd $name $source
            $first = Join-Path $work "first $name/Programs/agent-mesh"
            if (!(Test-Path (Join-Path $first 'agent-mesh.exe')) -or (Test-Path (Join-Path $first 'marketplace'))) {
                throw "Invalid first installation for $name"
            }
        }
        Write-Host "Testing session registration and IPC"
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
        if ($_.Exception.Message -notlike 'Agent Mesh installation failed*') { throw }
    }
    if ([IO.File]::ReadAllText($exe) -ne 'existing user file') { throw 'Unrelated file was changed' }
} finally {
    $env:LOCALAPPDATA, $env:Path, $env:AGENT_HOME, $env:USERPROFILE, $env:AGENT_ID, $env:AGENT_MESH_WAKE, $env:CLAUDE_CONFIG_DIR, $env:CODEX_HOME = $saved
    if ([IO.Directory]::Exists($work)) { [IO.Directory]::Delete($work, $true) }
}
Write-Host 'Windows installer checks passed'
# The final negative test intentionally runs a native command that fails.
exit 0
