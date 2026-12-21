# Claude sources this file in sh or PowerShell. Backticks hide the PowerShell
# block comment opener from sh. Return before sh reads the PowerShell function.
echo `# <#` >/dev/null
InvokeAgentMesh() {
    root=$1
    shift
    exec sh "$root/bin/agent-mesh" "$@"
}
return 0
#> > $null
function InvokeAgentMesh($root) {
    & "$root/bin/agent-mesh.ps1" @args
    exit $LASTEXITCODE
}
