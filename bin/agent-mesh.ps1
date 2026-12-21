$ErrorActionPreference = 'Stop'
$exe = Join-Path $env:LOCALAPPDATA 'Programs\agent-mesh\agent-mesh.exe'
if (![IO.File]::Exists($exe)) {
    $found = Get-Command agent-mesh.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($found) {
        $exe = $found.Source
    } elseif ($args[0] -eq 'hook' -and $args[2] -eq 'start') {
        # A provider launched by pwsh can pass its incompatible module path to Windows PowerShell.
        if ($PSVersionTable.PSEdition -eq 'Desktop') {
            Import-Module "$PSHOME\Modules\Microsoft.PowerShell.Utility\Microsoft.PowerShell.Utility.psd1" -Scope Local
        }
        & (Join-Path $PSScriptRoot '..\install.ps1') -Bootstrap
    } else {
        if ($args[0] -eq 'hook') { '{}' }
        exit 0
    }
}
& $exe @args
exit $LASTEXITCODE
