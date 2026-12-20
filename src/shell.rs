use clap::Subcommand;
use serde::Serialize;

const PROVIDERS: [&str; 4] = ["agy", "claude", "codex", "copilot"];

#[derive(Subcommand, Serialize)]
pub enum Shell {
    /// Print optional shell functions. Evaluate the output in your shell to enable them
    Init {
        #[arg(value_parser = ["zsh","bash","powershell"])]
        shell: String,
        /// Limit wrapping to one provider. By default wrap all four built-ins
        #[arg(long, value_parser = PROVIDERS)]
        provider: Option<String>,
    },
}

impl Shell {
    pub fn script(&self) -> String {
        let Self::Init { shell, provider } = self;
        let mut out = String::new();
        for name in PROVIDERS {
            if provider.as_deref().is_some_and(|p| p != name) {
                continue;
            }
            if shell == "powershell" {
                out.push_str(&format!(r#"function global:{name} {{
    if ($args.Count -eq 0) {{
        & (Get-Command agent-mesh -CommandType Application -ErrorAction Stop | Select-Object -First 1) start {name}
    }} else {{
        & (Get-Command {name} -CommandType Application -ErrorAction Stop | Select-Object -First 1) @args
    }}
}}
"#));
            } else {
                out.push_str(&format!(
                    r#"function {name} {{
    if [ "$#" -eq 0 ]; then
        command agent-mesh start {name}
    else
        command {name} "$@"
    fi
}}
"#
                ));
            }
        }
        out
    }
}
