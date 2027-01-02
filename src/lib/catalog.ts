import type { BaseProviderId, HudEdge, ProviderMeta, ProviderSnapshot } from '../types'

export const OPENCODE_BASE_ID: BaseProviderId = 'opencode-go'
export const MAX_OPENCODE_ACCOUNTS = 6
const OPENCODE_INSTANCE_RE = /^opencode-go-(\d+)$/
export const OPENCODE_ACCOUNT_ACCENTS = [
  '#FFC35C',
  '#5AC8FA',
  '#C5A3FF',
  '#5EEAD4',
  '#F472B6',
  '#A3E635',
] as const

export const PROVIDER_CATALOG: ProviderMeta[] = [
  {
    id: 'claude',
    name: 'Claude Code',
    accent: '#E8875B',
    hint: '在本机登录 Claude Code，或在设置中粘贴 OAuth 令牌。',
    envHint: 'CLAUDE_CODE_OAUTH_TOKEN',
    tokenHint: '自动读取 Claude Code 登录，也可粘贴 OAuth 令牌。',
    tokenPlaceholder: 'OAuth token / sk-ant-oat01-…',
  },
  {
    id: 'codex',
    name: 'Codex',
    accent: '#42D3A5',
    hint: '在本机登录 Codex CLI，或设置 CODEX_ACCESS_TOKEN。',
    envHint: 'CODEX_ACCESS_TOKEN',
    tokenHint: '自动读取 ~/.codex/auth.json；令牌过期时打开 Codex CLI 重新登录。',
    tokenPlaceholder: 'Codex access token（JWT）',
  },
  {
    id: 'cursor',
    name: 'Cursor',
    accent: '#C7D2FE',
    hint: '安装并登录 Cursor 桌面端，或在设置中粘贴访问令牌。',
    envHint: 'CURSOR_AUTH_TOKEN',
    tokenHint: '自动读取 Cursor 桌面端 / CLI 登录，Linux 会从系统钥匙串解锁；也可直接粘贴访问令牌。',
    tokenPlaceholder: 'Cursor access token（JWT）',
  },
  {
    id: 'copilot',
    name: 'GitHub Copilot',
    accent: '#C5A3FF',
    hint: '登录 GitHub Copilot App / Copilot CLI，或运行 gh auth login；也可粘贴 GitHub 令牌。',
    envHint: 'COPILOT_GITHUB_TOKEN',
    tokenHint:
      '自动读取 GitHub Copilot App/CLI（系统钥匙串）、GitHub CLI 与 Copilot 本机登录；手动令牌请用 OAuth 令牌，或带 Copilot Requests 权限的 fine-grained PAT。',
    tokenPlaceholder: 'gho_… / github_pat_…',
  },
  {
    id: 'opencode-go',
    name: 'OpenCode Go',
    accent: '#FFC35C',
    hint: '登录 OpenCode Go，或在设置中粘贴 OpenCode Go API Key。',
    envHint: 'OPENCODE_API_KEY',
    tokenHint: '自动读取 OpenCode auth.json 中的 opencode-go 密钥；注意不是 OpenCode Zen 密钥。',
    tokenPlaceholder: 'OpenCode Go API Key',
  },
  {
    id: 'deepseek',
    name: 'DeepSeek',
    accent: '#6C93FF',
    hint: '设置 DEEPSEEK_API_KEY，或在设置中粘贴 DeepSeek API Key。',
    envHint: 'DEEPSEEK_API_KEY',
    tokenHint: '读取 DEEPSEEK_API_KEY 或手动令牌，用余额接口显示账户可用金额。',
    tokenPlaceholder: 'sk-…',
  },
  {
    id: 'codebuddy',
    name: 'CodeBuddy',
    accent: '#7C6CFF',
    hint: '在本机登录 CodeBuddy CLI / IDE，或设置 CODEBUDDY_API_KEY。',
    envHint: 'CODEBUDDY_API_KEY / CODEBUDDY_AUTH_TOKEN',
    tokenHint:
      '自动读取 CodeBuddy CLI 配置和 CodeBuddy IDE 登录态；也可粘贴 API Key（ck_…）或 OAuth 访问令牌。',
    tokenPlaceholder: 'CodeBuddy API Key 或访问令牌',
  },
]

const catalogById = new Map(PROVIDER_CATALOG.map((meta) => [meta.id, meta]))

/** Maps an OpenCode account instance id (`opencode-go-2`, …) to its model id. */
export function providerBaseId(id: string): string {
  return id === OPENCODE_BASE_ID || OPENCODE_INSTANCE_RE.test(id) ? OPENCODE_BASE_ID : id
}

/** Zero-based account index for OpenCode instances; `null` for other providers. */
export function opencodeAccountIndex(id: string): number | null {
  if (id === OPENCODE_BASE_ID) return 0
  const match = OPENCODE_INSTANCE_RE.exec(id)
  if (!match) return null
  const number = Number(match[1])
  if (!Number.isFinite(number) || number < 2) return null
  return number - 1
}

export function opencodeAccountAccent(index: number): string {
  return OPENCODE_ACCOUNT_ACCENTS[index] ?? OPENCODE_ACCOUNT_ACCENTS[0]
}

export function providerMeta(id: string): ProviderMeta {
  const base = providerBaseId(id)
  return (
    catalogById.get(base as BaseProviderId) ?? {
      id: base as BaseProviderId,
      name: id,
      accent: '#9CA3AF',
      hint: '',
      envHint: '',
      tokenHint: '',
      tokenPlaceholder: '',
    }
  )
}

export function providerOrder(providers: ProviderSnapshot[]): ProviderSnapshot[] {
  const order = new Map<string, number>(PROVIDER_CATALOG.map((meta, index) => [meta.id, index]))
  const rank = (id: string) => {
    const base = providerBaseId(id)
    const modelIndex = order.get(base) ?? 99
    const accountIndex = opencodeAccountIndex(id) ?? 0
    return modelIndex * 100 + accountIndex
  }
  return [...providers].sort((left, right) => {
    return rank(left.id) - rank(right.id)
  })
}

export const EDGE_LABELS: Record<HudEdge, string> = {
  left: '左侧',
  right: '右侧',
  top: '顶部',
  bottom: '底部',
}
