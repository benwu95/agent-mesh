:; exec sh ./bin/agent-mesh "$@"
@echo off
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -File "%~dp0agent-mesh.ps1" %*
exit /b %errorlevel%
