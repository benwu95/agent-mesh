param([switch]$CrossBuild)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root = Split-Path -Parent $PSScriptRoot
$release = Join-Path $root 'target/release'
$out = Join-Path $release 'agent-mesh-x86_64-pc-windows-msvc.zip'
$exe = Join-Path $release 'agent-mesh.exe'
$runner = $exe
if ($CrossBuild) {
    $exe = Join-Path $root 'target/x86_64-pc-windows-msvc/release/agent-mesh.exe'
    $runner = Join-Path $release 'agent-mesh'
}
$version = & $runner --version
if ($LASTEXITCODE -or $version -notmatch '^agent-mesh (\d+\.\d+\.\d+)$') { throw 'Invalid agent-mesh version' }
$version = $Matches[1]
$pin = Get-Content -LiteralPath (Join-Path $root 'install.ps1')
if ($pin.Trim() -cnotcontains ("`$tag = 'v$version'")) { throw 'Windows bootstrap version mismatch' }

$files = @(
    '.agents/plugins/marketplace.json', '.claude-plugin/marketplace.json',
    '.claude-plugin/plugin.json', '.codex-plugin/plugin.json', '.antigravity-plugin/plugin.json',
    'skills/agent-communication/SKILL.md', 'LICENSE', 'RELEASE.md',
    'integrations/claude.json', 'integrations/codex.json', 'hooks.json',
    'examples/config.toml', 'examples/advanced.toml', 'src/wake-presets.toml'
)
foreach ($page in (Get-Content -LiteralPath (Join-Path $PSScriptRoot 'doc-pages.txt'))) {
    $files += "$page.md", "$page.zh-TW.md"
}
$stage = Join-Path $release ([guid]::NewGuid().ToString())
$plugin = Join-Path $stage 'plugin'
$utf8 = [Text.UTF8Encoding]::new($false)
[IO.Directory]::CreateDirectory($plugin) | Out-Null
try {
    Copy-Item -LiteralPath $exe -Destination (Join-Path $stage 'agent-mesh.exe')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'install-local.ps1') -Destination $stage
    foreach ($file in $files) {
        $src = Join-Path $root $file
        $dst = Join-Path $plugin $file
        [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dst)) | Out-Null
        if ($file -notlike '*.json') {
            Copy-Item -LiteralPath $src -Destination $dst
            continue
        }
        $json = [IO.File]::ReadAllText($src) | ConvertFrom-Json
        if ($file -like '*/plugin.json' -and $json.version -ne $version) { throw "Version mismatch in $file" }
        if ($file -eq '.claude-plugin/plugin.json') {
            $json.experimental.monitors[0].command = 'agent-mesh.exe monitor'
        }
        if ($file -eq 'hooks.json' -or $file -like 'integrations/*') {
            $events = if ($file -eq 'hooks.json') { $json.'agent-mesh' } else { $json.hooks }
            foreach ($event in $events.PSObject.Properties) {
                foreach ($entry in $event.Value) {
                    $handlers = if ($entry.hooks) { $entry.hooks } else { $entry }
                    foreach ($handler in $handlers) {
                        if ($handler.command -notmatch '^(?:sh ".+/bin/agent-mesh"|\. ".+/bin/claude\.ps1"; InvokeAgentMesh ".+"|"\./bin/agent-mesh\.cmd") (hook (claude|codex|agy) [a-z]+)$') {
                            throw "Unknown hook in $file"
                        }
                        $action = $Matches[1]
                        $handler.PSObject.Properties.Remove('commandWindows')
                        if ($Matches[2] -eq 'agy') {
                            $handler.command = '"%LOCALAPPDATA%\Programs\agent-mesh\agent-mesh.exe" ' + $action
                        } else {
                            if ($Matches[2] -eq 'claude') {
                                $handler | Add-Member -NotePropertyName shell -NotePropertyValue powershell
                            }
                            $handler.command = '& "$env:LOCALAPPDATA\Programs\agent-mesh\agent-mesh.exe" ' + $action
                        }
                    }
                }
            }
        }
        [IO.File]::WriteAllText($dst, ($json | ConvertTo-Json -Depth 20), $utf8)
    }
    $encoding = [Console]::OutputEncoding
    try {
        [Console]::OutputEncoding = $utf8
        $skill = & $runner --json skill | ConvertFrom-Json
        $source = [IO.File]::ReadAllText((Join-Path $plugin 'skills/agent-communication/SKILL.md'))
        if ($LASTEXITCODE -or $skill -cne $source) { throw 'Embedded Skill differs' }
        if ($CrossBuild) {
            $binary = $utf8.GetString([IO.File]::ReadAllBytes($exe))
            if (!$binary.StartsWith('MZ') -or !$binary.Contains($source) -or !$binary.Contains($version)) {
                throw 'Cross-built executable does not match the local version and Skill'
            }
        }
    } finally {
        [Console]::OutputEncoding = $encoding
    }
    $hash = (Get-FileHash -LiteralPath (Join-Path $stage 'agent-mesh.exe') -Algorithm SHA256).Hash
    [IO.File]::WriteAllText((Join-Path $stage 'SHA256SUMS'), "$hash  agent-mesh.exe`n", $utf8)
    if ([IO.File]::Exists($out)) { [IO.File]::Delete($out) }
    [IO.Compression.ZipFile]::CreateFromDirectory($stage, $out)
    Write-Output $out
} finally {
    [IO.Directory]::Delete($stage, $true)
}
