pub struct ProviderMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub accent: &'static str,
    pub hint: &'static str,
}

pub const PROVIDERS: [ProviderMeta; 6] = [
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
];

pub fn meta(id: &str) -> Option<&'static ProviderMeta> {
    PROVIDERS.iter().find(|provider| provider.id == id)
}

pub fn is_provider_id(id: &str) -> bool {
    PROVIDERS.iter().any(|provider| provider.id == id)
}
