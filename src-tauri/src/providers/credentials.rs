use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::Value;
use tokio::process::Command;
use tokio::time::timeout;

pub fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn xdg_config_home() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"))
}

pub fn xdg_data_home() -> PathBuf {
    env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local").join("share"))
}

pub fn app_data_dir() -> PathBuf {
    env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join("AppData").join("Roaming"))
}

pub fn expand_home(value: &str) -> PathBuf {
    if value == "~" {
        return home_dir();
    }
    if let Some(rest) = value.strip_prefix("~/").or_else(|| value.strip_prefix("~\\")) {
        return home_dir().join(rest);
    }
    PathBuf::from(value)
}

pub fn env_nonempty(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub fn read_text(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

pub fn read_json(path: &Path) -> Option<Value> {
    let text = read_text(path)?;
    serde_json::from_str(&text).ok()
}

pub fn first_existing(paths: &[PathBuf]) -> Option<PathBuf> {
    paths.iter().find(|path| path.is_file()).cloned()
}

pub fn write_private(path: &Path, contents: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(contents.as_bytes())?;
    }
    #[cfg(not(unix))]
    {
        fs::write(path, contents)?;
    }
    Ok(())
}

pub async fn run_command(program: &str, args: &[String], timeout_ms: u64) -> Option<String> {
    let future = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    match timeout(Duration::from_millis(timeout_ms), future).await {
        Ok(Ok(output)) if output.status.success() => {
            Some(String::from_utf8_lossy(&output.stdout).to_string())
        }
        _ => None,
    }
}

const PY_SECRET_SCRIPT: &str = r#"
import json, sys
try:
    import secretstorage
except Exception:
    sys.exit(0)
attrs_wanted = json.loads(sys.argv[1])
prefer = sys.argv[2] if len(sys.argv) > 2 else ''
try:
    bus = secretstorage.dbus_init()
    collections = []
    try:
        collections.append(secretstorage.get_default_collection(bus))
    except Exception:
        pass
    try:
        collections += list(secretstorage.get_all_collections(bus))
    except Exception:
        pass
    seen = set()
    candidates = []
    for collection in collections:
        if collection is None:
            continue
        try:
            if collection.is_locked():
                continue
            for item in collection.get_all_items():
                attrs = item.get_attributes()
                if any(str(attrs.get(key)) != str(value) for key, value in attrs_wanted.items()):
                    continue
                label = item.get_label() if hasattr(item, 'get_label') else ''
                key = (attrs.get('label', ''), label)
                if key in seen:
                    continue
                seen.add(key)
                candidates.append((0 if prefer and prefer in label else 1, item))
        except Exception:
            continue
    candidates.sort(key=lambda pair: pair[0])
    for _, item in candidates:
        try:
            secret = item.get_secret()
            sys.stdout.write(secret.decode('utf-8'))
            sys.exit(0)
        except Exception:
            continue
except Exception:
    pass
"#;

/// Reads an item from the freedesktop Secret Service without ever asking for
/// an unlock prompt. `secret-tool` is preferred; a Python secretstorage
/// fallback covers desktops where libsecret-tools is not installed.
pub async fn read_secret_service_secret(attributes: &[(&str, &str)], prefer_label: &str) -> Option<String> {
    if !cfg!(target_os = "linux") || attributes.is_empty() {
        return None;
    }

    let mut args = vec!["search".to_string()];
    for (key, value) in attributes {
        args.push((*key).to_string());
        args.push((*value).to_string());
    }
    if let Some(output) = run_command("secret-tool", &args, 2_500).await {
        if let Some(secret) = output
            .lines()
            .find_map(|line| line.strip_prefix("secret = "))
            .map(str::to_string)
        {
            return Some(secret);
        }
    }

    let attrs_json = serde_json::to_string(
        &attributes
            .iter()
            .map(|(key, value)| (*key, *value))
            .collect::<std::collections::BTreeMap<_, _>>(),
    )
    .ok()?;
    let python_args = vec![
        "-c".to_string(),
        PY_SECRET_SCRIPT.to_string(),
        attrs_json,
        prefer_label.to_string(),
    ];
    run_command("python3", &python_args, 4_000)
        .await
        .map(|secret| secret.trim_end_matches(['\r', '\n']).to_string())
        .filter(|secret| !secret.is_empty())
}

pub async fn read_cursor_keyring_password() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    for application in ["Cursor", "cursor"] {
        if let Some(secret) =
            read_secret_service_secret(&[("application", application)], "Safe Storage").await
        {
            return Some(secret);
        }
    }
    None
}
