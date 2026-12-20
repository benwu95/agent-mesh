use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};

pub fn discover(provider: &str, cwd: &str) -> Vec<String> {
    let Some(home) = env::home_dir() else {
        return vec![];
    };
    let config = |key, dir| {
        env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(dir))
    };
    let config = match provider {
        "claude" => config("CLAUDE_CONFIG_DIR", ".claude"),
        "codex" => config("CODEX_HOME", ".codex"),
        _ => home.clone(),
    };
    let mut names = scan(provider, Path::new(cwd), &home, &config);
    // Leave room for explicit skills and identity in the 128 KiB socket request.
    names.truncate(512);
    names
}

fn scan(provider: &str, cwd: &Path, home: &Path, config: &Path) -> Vec<String> {
    let Ok(cwd) = cwd.canonicalize() else {
        return vec![];
    };
    let root = cwd
        .ancestors()
        .find(|p| p.join(".git").exists() || (provider == "agy" && p.join(".jj").is_dir()))
        .unwrap_or(&cwd);
    let project: &[&str] = match provider {
        "claude" => &[".claude/skills"],
        "agy" => &[".agents/skills", ".agent/skills"],
        "copilot" => &[".github/skills", ".claude/skills", ".agents/skills"],
        _ => &[".agents/skills"],
    };
    let mut roots = BTreeSet::new();
    for dir in cwd.ancestors() {
        roots.extend(project.iter().map(|p| dir.join(p)));
        if dir == root {
            break;
        }
    }
    if provider != "claude" {
        roots.insert(home.join(".agents/skills"));
    }
    let mut rules = vec![];
    match provider {
        "claude" => {
            roots.insert(config.join("skills"));
            let mut enabled = BTreeMap::new();
            for file in [
                config.join("settings.json"),
                root.join(".claude/settings.json"),
                root.join(".claude/settings.local.json"),
            ] {
                if let Some(map) = settings(&file)["enabledPlugins"].as_object() {
                    enabled.extend(map.iter().map(|(k, v)| (k.clone(), v == true)));
                }
            }
            let installs = settings(&config.join("plugins/installed_plugins.json"));
            for (name, active) in enabled {
                if active && let Some(entries) = installs["plugins"][&name].as_array() {
                    for entry in entries {
                        if let Some(path) = entry["installPath"].as_str()
                            && Path::new(path).is_absolute()
                            && (entry["scope"] == "user"
                                || entry["projectPath"].as_str().map(Path::new) == Some(root))
                        {
                            roots.insert(Path::new(path).join("skills"));
                        }
                    }
                }
            }
        }
        "codex" => {
            roots.insert(config.join("skills"));
            roots.insert("/etc/codex/skills".into());
            let mut enabled = BTreeMap::new();
            let mut bundled = true;
            for file in [config.join("config.toml"), root.join(".codex/config.toml")] {
                let data = settings(&file);
                if let Some(items) = data["skills"]["config"].as_array() {
                    rules.extend_from_slice(items);
                }
                if let Some(value) = data["skills"]["bundled"]["enabled"].as_bool() {
                    bundled = value;
                }
                if let Some(map) = data["plugins"].as_object() {
                    enabled.extend(map.iter().map(|(k, v)| (k.clone(), v["enabled"] == true)));
                }
            }
            if bundled {
                roots.insert(config.join("skills/.system"));
            }
            for (key, active) in enabled {
                if active
                    && let Some((plugin, market)) = key.split_once('@')
                    && component(plugin)
                    && component(market)
                {
                    let cache = config.join("plugins/cache").join(market).join(plugin);
                    let mut versions = folders(&cache);
                    // A cache with multiple versions does not identify which one is loaded.
                    if let Some(version) = versions.next()
                        && versions.next().is_none()
                    {
                        roots.insert(version.join("skills"));
                    }
                }
            }
        }
        "agy" => {
            for path in ["config", "antigravity", "antigravity-cli", ""] {
                roots.insert(home.join(".gemini").join(path).join("skills"));
            }
            let dir = home.join(".gemini/config");
            let config = settings(&dir.join("config.json"));
            let imports = settings(&dir.join("import_manifest.json"));
            for entry in imports["imports"].as_array().into_iter().flatten() {
                if let Some(name) = entry["name"].as_str()
                    && component(name)
                    && config["plugins"][name]["enabled"] != false
                {
                    roots.insert(dir.join("plugins").join(name).join("skills"));
                }
            }
            if let Some(plugins) = config["plugins"].as_object() {
                for (name, entry) in plugins {
                    if component(name)
                        && (entry["enabled"] == true
                            || (entry.get("enabled").is_none()
                                && entry.get("installedFrom").is_some()))
                    {
                        roots.insert(dir.join("plugins").join(name).join("skills"));
                    }
                }
            }
        }
        "copilot" => {
            roots.insert(home.join(".copilot/skills"));
        }
        _ => {}
    }

    let mut names = BTreeSet::new();
    for dir in roots {
        for folder in folders(&dir) {
            let path = folder.join("SKILL.md");
            let Some(name) = skill_name(&path, provider) else {
                continue;
            };
            let disabled = rules
                .iter()
                .rev()
                .find(|rule| {
                    rule["name"] == name
                        || rule["path"].as_str().is_some_and(|p| Path::new(p) == path)
                })
                .is_some_and(|rule| rule["enabled"] == false);
            if !disabled {
                names.insert(name);
            }
        }
    }
    names.into_iter().collect()
}

fn component(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains('/')
}

fn folders(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .take(1024)
        .filter(|entry| !entry.file_name().as_encoded_bytes().starts_with(b"."))
        .map(|entry| entry.path())
        .filter(|p| p.is_dir())
}

fn settings(path: &Path) -> Value {
    if !path
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 1024 * 1024)
    {
        return Value::Null;
    }
    let Ok(contents) = fs::read_to_string(path) else {
        return Value::Null;
    };
    if path.extension().is_some_and(|ext| ext == "toml") {
        toml::from_str(&contents).unwrap_or_default()
    } else {
        serde_json::from_str(&contents).unwrap_or_default()
    }
}

fn skill_name(path: &Path, provider: &str) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    let folder = path.parent()?.file_name()?.to_str()?;
    let mut lines = BufReader::new(fs::File::open(path).ok()?.take(8192)).lines();
    let mut name = None;
    let first = lines.next()?.ok()?;
    if first.trim_start_matches('\u{feff}').trim_end() == "---" {
        loop {
            let line = lines.next()?.ok()?;
            if line.trim_end() == "---" {
                break;
            }
            if let Some(value) = line.strip_prefix("name:") {
                if name.is_some() {
                    return None;
                }
                let value = value.split(" #").next()?.trim();
                let value = if value.starts_with(['\'', '"']) {
                    value.get(1..)?.strip_suffix(value.chars().next()?)?
                } else {
                    value
                };
                name = Some(value.to_string());
            }
        }
    } else if provider != "claude" {
        return None;
    }
    let name = name.as_deref().unwrap_or(folder);
    (name.len() <= 128
        && component(name)
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || "-_.:".contains(c)))
    .then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, file: &str, value: &str) {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, value).unwrap();
    }

    #[test]
    fn repo_scope_metadata_symlinks_and_malformed_skills() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        put(home, "repo/.git", "");
        put(
            home,
            "repo/.agents/skills/server/SKILL.md",
            "---\nname: 'custom-name' # note\n---\nname: leaked",
        );
        put(
            home,
            "repo/sub/.agents/skills/bad/SKILL.md",
            "---\nname: unfinished",
        );
        put(
            home,
            "repo/sub/.agents/skills/other/SKILL.md",
            "---\nname: [bad]\n---",
        );
        put(home, "repo/.claude/skills/claude/SKILL.md", "some markdown");
        put(
            home,
            "repo/.agent/skills/legacy/SKILL.md",
            "---\ndescription: legacy\n---",
        );
        put(home, "shared/user/SKILL.md", "---\nname: cross-tool\n---");
        fs::create_dir(home.join(".agents")).unwrap();
        #[cfg(windows)]
        fs::rename(home.join("shared"), home.join(".agents/skills")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(home.join("shared"), home.join(".agents/skills")).unwrap();
        let skills = |p| scan(p, &home.join("repo/sub"), home, home);
        assert_eq!(skills("manual"), ["cross-tool", "custom-name"]);
        assert_eq!(skills("claude"), ["claude"]);
        assert_eq!(skills("agy"), ["cross-tool", "custom-name", "legacy"]);
    }

    #[test]
    fn provider_enablement_and_codex_skill_exclusions() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let config = home.join("config");
        let file = "---\nname: active\n---";
        put(
            &config,
            "plugins/cache/example/plug/1/skills/demo/SKILL.md",
            file,
        );
        put(
            &config,
            "plugins/cache/example/off/1/skills/off/SKILL.md",
            "---\nname: inactive\n---",
        );
        put(
            &config,
            "config.toml",
            "[plugins.'plug@example']\nenabled = true\n[[skills.config]]\nname='hidden'\nenabled=false",
        );
        put(&config, "skills/hidden/SKILL.md", "---\nname: hidden\n---");
        let skills = |p| scan(p, home, home, &config);
        let visible = |name: &str| skills("codex").iter().any(|s| s == name);
        assert!(visible("active") && !visible("hidden") && !visible("inactive"));
        put(
            &config,
            "plugins/cache/example/plug/2/skills/two/SKILL.md",
            file,
        );
        assert!(!visible("active"));
        let install = serde_json::json!({"scope":"user","installPath":config.join("plugins/cache/example/plug/1")});
        let plugins = serde_json::json!({"plugins":{"plug@example":[install]}});
        put(
            &config,
            "plugins/installed_plugins.json",
            &plugins.to_string(),
        );
        assert_eq!(skills("claude"), ["hidden"]);
        put(
            &config,
            "settings.json",
            r#"{"enabledPlugins":{"plug@example":true}}"#,
        );
        assert_eq!(skills("claude"), ["active", "hidden"]);
        put(
            home,
            ".gemini/config/config.json",
            r#"{"plugins":{"enabled":{"enabled":true},"disabled":{"enabled":false}}}"#,
        );
        put(
            home,
            ".gemini/config/plugins/enabled/skills/demo/SKILL.md",
            file,
        );
        put(
            home,
            ".gemini/config/plugins/disabled/skills/demo/SKILL.md",
            "---\nname: inactive\n---",
        );
        assert_eq!(skills("agy"), ["active"]);
        put(
            home,
            ".gemini/config/import_manifest.json",
            r#"{"imports":[{"name":"disabled"},{"name":"fresh"}]}"#,
        );
        put(
            home,
            ".gemini/config/plugins/fresh/skills/demo/SKILL.md",
            "---\nname: local\n---",
        );
        assert_eq!(skills("agy"), ["active", "local"]);
    }
}
