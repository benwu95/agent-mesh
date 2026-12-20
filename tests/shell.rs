use std::process::Command;

fn init(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_agent-mesh"))
        .args(["shell", "init"])
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn shell_init_limits_generated_names_to_supported_providers() {
    let out = init(&["powershell", "--provider", "agy"]);
    assert!(out.status.success());
    let script = String::from_utf8(out.stdout).unwrap();
    assert!(script.contains("function global:agy"));
    assert!(script.contains("start agy"));
    assert!(!script.contains("codex"));
    assert!(!init(&["bash", "--provider", "agy;echo"]).status.success());
    assert!(!init(&["unsupported"]).status.success());
}

#[cfg(unix)]
#[test]
fn shell_functions_wrap_bare_commands_and_preserve_native_arguments() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    for exe in ["agent-mesh", "agy", "codex", "claude", "copilot"] {
        let path = root.path().join(exe);
        fs::write(&path, "#!/bin/sh\nprintf '%s' \"${0##*/}\"\nfor arg do printf ' <%s>' \"$arg\"; done\nprintf '\\n'\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    for shell in ["bash", "zsh"] {
        if shell == "zsh" && !std::path::Path::new("/bin/zsh").exists() {
            continue;
        }
        let out = init(&[shell]);
        assert!(out.status.success());
        let script = String::from_utf8(out.stdout).unwrap();
        let output = Command::new(format!("/bin/{shell}"))
            .env_clear()
            .env("HOME", root.path())
            .env("PATH", root.path())
            .args(["-f", "-c", &format!("{script}\nagy\nclaude\ncodex\ncopilot\nagy -p 'hello world' ''\ncommand agy\ncodex plugin list")])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            concat!(
                "agent-mesh <start> <agy>\nagent-mesh <start> <claude>\n",
                "agent-mesh <start> <codex>\nagent-mesh <start> <copilot>\n",
                "agy <-p> <hello world> <>\nagy\ncodex <plugin> <list>\n"
            )
        );
    }
}
