use anyhow::{Context, Result, ensure};
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

const MANAGE: &str = r#"
$ErrorActionPreference = 'Stop'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$sid = $identity.User.Value
$name = 'io.github.benwu95.agent-mesh.' + $sid
$marker = 'Agent Mesh login daemon managed by agent-mesh setup for ' + $sid
$shell = Join-Path $PSHOME 'powershell.exe'
$enable = $env:MESH_LOGIN_ENABLE -eq '1'
$service = New-Object -ComObject 'Schedule.Service'
$service.Connect()
$folder = $service.GetFolder('\')
$task = $folder.GetTasks(1) | Where-Object { $_.Name -eq $name }
if ($task) {
    $d = $task.Definition
    $owned = $d.RegistrationInfo.Description -ceq $marker -and
        $d.Principal.UserId -in @($sid, $identity.Name) -and
        $d.Principal.LogonType -eq 3 -and $d.Principal.RunLevel -eq 0 -and
        $d.Triggers.Count -eq 1 -and $d.Triggers.Item(1).Type -eq 9 -and
        $d.Triggers.Item(1).UserId -in @($sid, $identity.Name) -and
        $d.Actions.Count -eq 1 -and $d.Actions.Item(1).Type -eq 0 -and
        $d.Actions.Item(1).Path -eq $shell -and
        $d.Actions.Item(1).Arguments -ceq $env:MESH_LOGIN_ARGS
    if (!$owned) { throw ('Refusing to modify an unrelated login task: ' + $name) }
    if (!$enable) { $folder.DeleteTask($name, 0) }
    elseif (!$task.Enabled) { $task.Enabled = $true }
} elseif ($enable) {
    $d = $service.NewTask(0)
    $d.RegistrationInfo.Description = $marker
    $d.Principal.UserId = $sid
    $d.Principal.LogonType = 3
    $d.Principal.RunLevel = 0
    $d.Settings.DisallowStartIfOnBatteries = $false
    $d.Settings.StopIfGoingOnBatteries = $false
    $d.Settings.ExecutionTimeLimit = 'PT0S'
    $trigger = $d.Triggers.Create(9)
    $trigger.UserId = $sid
    $action = $d.Actions.Create(0)
    $action.Path = $shell
    $action.Arguments = $env:MESH_LOGIN_ARGS
    # TASK_CREATE prevents replacing a task added after the ownership check.
    $null = $folder.RegisterTaskDefinition($name, $d, 2, $sid, $null, 3)
}
"#;

fn literal(path: &Path) -> Result<String> {
    let raw = path.to_str().context("invalid Unicode in login path")?;
    let path = raw.strip_prefix(r"\\?\").unwrap_or(raw);
    // Task Scheduler expands environment references before PowerShell parses its arguments.
    ensure!(
        path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            && path.get(1..3) == Some(r":\")
            && !path.contains(char::is_control)
            && !path.contains(['%', '"', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'])
            && !path.contains("$("),
        "login startup requires local drive paths without expansion or smart quotes"
    );
    Ok(format!("'{}'", path.replace('\'', "''")))
}

fn arguments(exe: &Path, home: &Path) -> Result<String> {
    Ok(format!(
        r#"-NoLogo -NoProfile -NonInteractive -WindowStyle Hidden -Command "& {} --home {} daemon; exit $LASTEXITCODE""#,
        literal(exe)?,
        literal(home)?
    ))
}

fn powershell() -> Result<Command> {
    let windows = PathBuf::from(env::var_os("SystemRoot").context("SystemRoot is unset")?);
    ensure!(windows.is_absolute(), "invalid SystemRoot");
    let mut cmd = Command::new(windows.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    cmd.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]);
    Ok(cmd)
}

pub fn configure(enable: bool, home: &Path) -> Result<()> {
    let args = arguments(&env::current_exe()?, &home.canonicalize()?)?;
    let output = powershell()?
        .env("MESH_LOGIN_ENABLE", if enable { "1" } else { "0" })
        .env("MESH_LOGIN_ARGS", args)
        .arg(MANAGE)
        .output()
        .context("start Windows PowerShell to configure Task Scheduler")?;
    ensure!(
        output.status.success(),
        "Task Scheduler: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_paths_become_single_powershell_arguments() {
        let args = arguments(
            Path::new(r"C:\A & B\agent-mesh.exe"),
            Path::new(r"\\?\C:\使用者\O'Brien\$HOME"),
        )
        .unwrap();
        assert!(
            args.contains(r"& 'C:\A & B\agent-mesh.exe' --home 'C:\使用者\O''Brien\$HOME' daemon")
        );
    }

    #[test]
    fn rejects_expansions_and_nonlocal_paths() {
        for path in [
            r"C:\%USERPROFILE%",
            r"C:\$(Arg0)",
            r"\\server\home",
            r"\\?\UNC\server\dir",
            "C:\\bad\npath",
            "C:\\bad\"path",
            "C:\\O\u{2019}Brien",
            "relative",
        ] {
            assert!(literal(Path::new(path)).is_err(), "{path}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_powershell_can_parse_task_manager_without_running_it() {
        let status = powershell().unwrap().env("MESH_TEST_SCRIPT",MANAGE)
            .arg("$ErrorActionPreference = 'Stop'; $null = [ScriptBlock]::Create($env:MESH_TEST_SCRIPT)")
            .status().unwrap();
        assert!(status.success());
    }
}
