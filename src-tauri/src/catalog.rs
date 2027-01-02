use std::collections::HashMap;

pub struct ProviderMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub accent: &'static str,
    pub hint: &'static str,
}

pub const OPENCODE_BASE_ID: &str = "opencode-go";
/// Total accounts per provider that supports multiple logins (default + extras).
pub const MAX_OPENCODE_ACCOUNTS: usize = 6;
const OPENCODE_EXTRA_ACCENTS: [&str; MAX_OPENCODE_ACCOUNTS] = [
    "#FFC35C",
    "#5AC8FA",
    "#C5A3FF",
    "#5EEAD4",
    "#F472B6",
    "#A3E635",
];

pub const PROVIDERS: [ProviderMeta; 7] = [
    ProviderMeta {
        id: "claude",
        name: "Claude Code",
        accent: "#E8875B",
        hint: "在本机登录 Claude Code，或在设置中粘贴 OAuth 令牌。",
    },
    ProviderMeta {
        id: "codex",
        name: "Codex",
        accent: "#42D3A5",
        hint: "在本机登录 Codex CLI，或设置 CODEX_ACCESS_TOKEN。",
    },
    ProviderMeta {
        id: "cursor",
        name: "Cursor",
        accent: "#C7D2FE",
        hint: "安装并登录 Cursor 桌面端，或在设置中粘贴访问令牌。",
    },
    ProviderMeta {
        id: "copilot",
        name: "GitHub Copilot",
        accent: "#C5A3FF",
        hint: "运行 gh auth login，或在设置中粘贴 GitHub 令牌。",
    },
    ProviderMeta {
        id: "opencode-go",
        name: "OpenCode Go",
        accent: "#FFC35C",
        hint: "登录 OpenCode Go，或在设置中粘贴 OpenCode Go API Key。",
    },
    ProviderMeta {
        id: "deepseek",
        name: "DeepSeek",
        accent: "#6C93FF",
        hint: "设置 DEEPSEEK_API_KEY，或在设置中粘贴 DeepSeek API Key。",
    },
    ProviderMeta {
        id: "codebuddy",
        name: "CodeBuddy",
        accent: "#7C6CFF",
        hint: "在本机登录 CodeBuddy CLI / IDE，或设置 CODEBUDDY_API_KEY。",
    },
];

/// Maps an OpenCode account instance id (`opencode-go`, `opencode-go-2`, …)
/// or a base provider id to the catalog entry. One-based account index for
/// extras: `opencode-go-2` is index 1, `opencode-go-3` is index 2.
pub fn opencode_account_index(id: &str) -> Option<usize> {
    if id == OPENCODE_BASE_ID {
        return Some(0);
    }
    let number: usize = id.strip_prefix("opencode-go-")?.parse().ok()?;
    if number < 2 || number > MAX_OPENCODE_ACCOUNTS {
        return None;
    }
    Some(number - 1)
}

pub fn opencode_account_id(index: usize) -> String {
    if index == 0 {
        OPENCODE_BASE_ID.to_string()
    } else {
        format!("{OPENCODE_BASE_ID}-{}", index + 1)
    }
}

pub fn base_provider_id(id: &str) -> &str {
    if opencode_account_index(id).is_some() {
        OPENCODE_BASE_ID
    } else {
        id
    }
}

pub fn meta(id: &str) -> Option<&'static ProviderMeta> {
    let base = base_provider_id(id);
    PROVIDERS.iter().find(|provider| provider.id == base)
}

pub fn is_provider_id(id: &str) -> bool {
    PROVIDERS.iter().any(|provider| provider.id == id)
}

/// Base provider ids plus every supported OpenCode account instance id.
pub fn is_provider_instance_id(id: &str) -> bool {
    is_provider_id(id) || opencode_account_index(id).is_some()
}

/// The default account plus every extra OpenCode account that has a token.
pub fn configured_provider_ids(credentials: &HashMap<String, String>) -> Vec<String> {
    let mut ids = Vec::new();
    for meta in &PROVIDERS {
        ids.push(meta.id.to_string());
        if meta.id == OPENCODE_BASE_ID {
            for index in 1..MAX_OPENCODE_ACCOUNTS {
                let id = opencode_account_id(index);
                let configured = credentials
                    .get(&id)
                    .map(|token| !token.trim().is_empty())
                    .unwrap_or(false);
                if configured {
                    ids.push(id);
                }
            }
        }
    }
    ids
}

/// Every possible instance id, used when clearing stale tray icons.
pub fn all_provider_instance_ids() -> Vec<String> {
    let mut ids: Vec<String> = PROVIDERS.iter().map(|meta| meta.id.to_string()).collect();
    for index in 1..MAX_OPENCODE_ACCOUNTS {
        ids.push(opencode_account_id(index));
    }
    ids
}

fn truncate_label(label: &str, max_chars: usize) -> String {
    let count = label.chars().count();
    if count <= max_chars {
        return label.to_string();
    }
    let mut short: String = label.chars().take(max_chars.saturating_sub(1)).collect();
    short.push('…');
    short
}

fn normalized_label(label: Option<&str>) -> Option<&str> {
    label.map(str::trim).filter(|value| !value.is_empty())
}

/// Full display name used by cards, tooltips and tray menus.
pub fn opencode_account_name(index: usize, label: Option<&str>) -> String {
    if index == 0 {
        return "OpenCode Go".into();
    }
    match normalized_label(label) {
        Some(label) => format!("OpenCode Go · {label}"),
        None => format!("OpenCode Go · 账号 {}", index + 1),
    }
}

/// Compact label shown under a ring in the grouped GNOME tray panel.
pub fn opencode_account_short_name(index: usize, label: Option<&str>) -> String {
    if index == 0 {
        return "OpenCode".into();
    }
    match normalized_label(label) {
        Some(label) => truncate_label(label, 8),
        None => format!("OpenCode {}", index + 1),
    }
}

/// A slightly different accent per account makes two rings distinguishable at
/// a glance while keeping the product color for the default account.
pub fn opencode_account_accent(index: usize) -> &'static str {
    OPENCODE_EXTRA_ACCENTS
        .get(index)
        .copied()
        .unwrap_or(OPENCODE_EXTRA_ACCENTS[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opencode_accounts_map_between_ids_and_indexes() {
        assert_eq!(opencode_account_index("opencode-go"), Some(0));
        assert_eq!(opencode_account_index("opencode-go-2"), Some(1));
        assert_eq!(opencode_account_index("opencode-go-6"), Some(5));
        assert_eq!(opencode_account_index("opencode-go-7"), None);
        assert_eq!(opencode_account_index("opencode-go-1"), None);
        assert_eq!(opencode_account_index("opencode-go-x"), None);
        assert_eq!(opencode_account_index("cursor"), None);
        assert_eq!(opencode_account_id(0), "opencode-go");
        assert_eq!(opencode_account_id(1), "opencode-go-2");
        assert_eq!(opencode_account_id(5), "opencode-go-6");
        assert_eq!(base_provider_id("opencode-go-3"), "opencode-go");
        assert_eq!(base_provider_id("cursor"), "cursor");
        assert!(is_provider_instance_id("opencode-go-2"));
        assert!(is_provider_instance_id("cursor"));
        assert!(!is_provider_instance_id("opencode-go-7"));
        assert_eq!(meta("opencode-go-2").map(|meta| meta.id), Some("opencode-go"));
        assert!(meta("opencode-go-7").is_none());
    }

    #[test]
    fn opencode_account_labels_and_accents_are_stable() {
        assert_eq!(opencode_account_name(0, None), "OpenCode Go");
        assert_eq!(opencode_account_name(1, None), "OpenCode Go · 账号 2");
        assert_eq!(
            opencode_account_name(1, Some("  备用账号  ")),
            "OpenCode Go · 备用账号"
        );
        assert_eq!(opencode_account_short_name(0, None), "OpenCode");
        assert_eq!(opencode_account_short_name(1, Some("备用账号")), "备用账号");
        assert_eq!(opencode_account_short_name(1, Some("一个很长的账号名称")), "一个很长的账号…");
        assert_eq!(opencode_account_short_name(2, None), "OpenCode 3");
        assert_eq!(opencode_account_accent(0), "#FFC35C");
        assert_ne!(opencode_account_accent(1), opencode_account_accent(0));
    }

    #[test]
    fn configured_ids_append_only_token_backed_extras_in_order() {
        let mut credentials = HashMap::new();
        credentials.insert("opencode-go-3".to_string(), "key-3".to_string());
        credentials.insert("opencode-go-2".to_string(), "key-2".to_string());
        credentials.insert("opencode-go-4".to_string(), "   ".to_string());
        let ids = configured_provider_ids(&credentials);
        assert_eq!(
            ids,
            vec![
                "claude",
                "codex",
                "cursor",
                "copilot",
                "opencode-go",
                "opencode-go-2",
                "opencode-go-3",
                "deepseek",
                "codebuddy"
            ]
        );
        assert_eq!(all_provider_instance_ids().len(), PROVIDERS.len() + MAX_OPENCODE_ACCOUNTS - 1);
    }
}
