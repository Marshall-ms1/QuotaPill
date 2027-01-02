import { useEffect, useRef, useState } from 'react'
import {
  Check,
  ChevronDown,
  CircleAlert,
  CircleCheck,
  Eye,
  EyeOff,
  KeyRound,
  LoaderCircle,
  Lock,
  PanelBottom,
  PanelLeft,
  PanelRight,
  PanelTop,
  Plus,
  Save,
  ShieldCheck,
  SlidersHorizontal,
  Trash2,
  TriangleAlert,
  X,
} from 'lucide-react'

import * as bridge from '../bridge'
import type { AiUseData } from '../hooks/useAiUseData'
import type { BaseProviderId, HudEdge, ProviderId, ProviderSnapshot } from '../types'
import {
  MAX_OPENCODE_ACCOUNTS,
  OPENCODE_BASE_ID,
  PROVIDER_CATALOG,
  opencodeAccountIndex,
  providerBaseId,
} from '../lib/catalog'
import { primaryMeter, resolveSeverity } from '../lib/format'
import { AppMark } from './AppMark'
import { BrandIcon } from './BrandIcon'

type Tab = 'credentials' | 'preferences' | 'about'

interface SettingsModalProps {
  data: AiUseData
  initialProviderId?: ProviderId | null
  onClose: () => void
}

interface Feedback {
  tone: 'ok' | 'error' | 'info'
  text: string
}

const EDGE_OPTIONS: Array<{ edge: HudEdge; label: string; icon: typeof PanelLeft }> = [
  { edge: 'left', label: '左侧', icon: PanelLeft },
  { edge: 'right', label: '右侧', icon: PanelRight },
  { edge: 'top', label: '顶部', icon: PanelTop },
  { edge: 'bottom', label: '底部', icon: PanelBottom },
]

const PROVIDER_SHORT_NAMES: Record<BaseProviderId, string> = {
  claude: 'Claude',
  codex: 'Codex',
  cursor: 'Cursor',
  copilot: 'Copilot',
  'opencode-go': 'OpenCode',
  deepseek: 'DeepSeek',
  codebuddy: 'CodeBuddy',
}

function errorText(error: unknown): string {
  if (typeof error === 'string') return error
  if (error instanceof Error) return error.message
  return String(error ?? '操作失败')
}

function statusLabel(provider: ProviderSnapshot): string {
  if (provider.status === 'ok') return '已连接'
  if (provider.status === 'error') return '读取异常'
  return '未连接'
}

function Toggle({
  checked,
  disabled = false,
  label,
  onChange,
}: {
  checked: boolean
  disabled?: boolean
  label: string
  onChange: (checked: boolean) => void
}) {
  return (
    <button
      aria-checked={checked}
      aria-label={label}
      className={`switch ${checked ? 'is-on' : ''}`}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      role="switch"
      type="button"
    >
      <span />
    </button>
  )
}

function FeedbackNote({ entry }: { entry?: Feedback }) {
  if (!entry) return null
  return (
    <div className={`field-feedback ${entry.tone}`} role="status">
      {entry.tone === 'ok' ? <CircleCheck size={14} /> : <CircleAlert size={14} />}
      <span>{entry.text}</span>
    </div>
  )
}

export function SettingsModal({ data, initialProviderId, onClose }: SettingsModalProps) {
  const [tab, setTab] = useState<Tab>('credentials')
  const [expanded, setExpanded] = useState<string | null>(initialProviderId ?? null)
  const [tokenInputs, setTokenInputs] = useState<Record<string, string>>({})
  const [showToken, setShowToken] = useState<Record<string, boolean>>({})
  const [busyProvider, setBusyProvider] = useState<string | null>(null)
  const [feedback, setFeedback] = useState<Record<string, Feedback>>({})
  const [accountLabels, setAccountLabels] = useState<Record<string, string>>({})
  const [newAccountLabel, setNewAccountLabel] = useState('')
  const [newAccountToken, setNewAccountToken] = useState('')
  const [showNewAccountToken, setShowNewAccountToken] = useState(false)
  const [addAccountBusy, setAddAccountBusy] = useState(false)
  const modalRef = useRef<HTMLDivElement>(null)
  const lastInitial = useRef<ProviderId | null>(initialProviderId ?? null)

  const desktop = bridge.isTauri
  const canManageTokens = desktop && !data.settings.demoMode
  const busy = data.settingsBusy

  useEffect(() => {
    if (initialProviderId && initialProviderId !== lastInitial.current) {
      setTab('credentials')
      setExpanded(initialProviderId)
      lastInitial.current = initialProviderId
    }
  }, [initialProviderId])

  useEffect(() => {
    const previousOverflow = document.body.style.overflow
    document.body.style.overflow = 'hidden'
    modalRef.current?.focus()
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => {
      document.body.style.overflow = previousOverflow
      window.removeEventListener('keydown', onKeyDown)
    }
  }, [onClose])

  useEffect(() => {
    if (!expanded || tab !== 'credentials') return
    const timer = window.setTimeout(() => {
      document.getElementById(`cred-${expanded}`)?.scrollIntoView({ block: 'nearest' })
    }, 60)
    return () => window.clearTimeout(timer)
  }, [expanded, tab])

  const saveProviderToken = async (providerId: ProviderId) => {
    const token = (tokenInputs[providerId] ?? '').trim()
    if (!token) {
      setFeedback((current) => ({
        ...current,
        [providerId]: { tone: 'error', text: '请先粘贴令牌。' },
      }))
      return
    }
    setBusyProvider(providerId)
    setFeedback((current) => {
      const next = { ...current }
      delete next[providerId]
      return next
    })
    try {
      const provider = await data.saveToken(providerId, token)
      if (provider?.status === 'ok') {
        setFeedback((current) => ({
          ...current,
          [providerId]: {
            tone: 'ok',
            text: `验证通过${provider.plan ? ` · ${provider.plan}` : ''}，已开始使用该令牌。`,
          },
        }))
        setTokenInputs((current) => ({ ...current, [providerId]: '' }))
      } else {
        setFeedback((current) => ({
          ...current,
          [providerId]: {
            tone: 'error',
            text: provider?.error ?? '令牌验证失败，请检查它是否拥有读取额度的权限。',
          },
        }))
      }
    } catch (caught) {
      setFeedback((current) => ({
        ...current,
        [providerId]: { tone: 'error', text: errorText(caught) },
      }))
    } finally {
      setBusyProvider(null)
    }
  }

  const clearProviderToken = async (providerId: ProviderId) => {
    setBusyProvider(providerId)
    setFeedback((current) => {
      const next = { ...current }
      delete next[providerId]
      return next
    })
    try {
      const provider = await data.clearToken(providerId)
      if (provider?.status === 'ok') {
        setFeedback((current) => ({
          ...current,
          [providerId]: { tone: 'ok', text: '已清除手动令牌，恢复使用本机登录凭据。' },
        }))
        setTokenInputs((current) => ({ ...current, [providerId]: '' }))
      } else if (provider?.status === 'unconfigured') {
        setFeedback((current) => ({
          ...current,
          [providerId]: { tone: 'info', text: '已清除手动令牌，目前没有检测到本机登录。' },
        }))
      } else {
        setFeedback((current) => ({
          ...current,
          [providerId]: {
            tone: 'error',
            text: provider?.error ?? '已清除手动令牌，但读取本机凭据时失败。',
          },
        }))
      }
    } catch (caught) {
      setFeedback((current) => ({
        ...current,
        [providerId]: { tone: 'error', text: errorText(caught) },
      }))
    } finally {
      setBusyProvider(null)
    }
  }

  const credentialBanner = !desktop
    ? '浏览器预览只展示演示数据，不会保存真实凭据。运行 Tauri 桌面版后，这里可以直接管理令牌。'
    : data.settings.demoMode
      ? '演示模式已开启：当前显示的连接状态与额度为模拟数据。关闭演示模式后即可保存并验证真实令牌。'
      : null

  const tabs: Array<{ id: Tab; label: string; icon: typeof KeyRound }> = [
    { id: 'credentials', label: '平台凭据', icon: KeyRound },
    { id: 'preferences', label: 'HUD 与刷新', icon: SlidersHorizontal },
    { id: 'about', label: '关于与隐私', icon: ShieldCheck },
  ]

  const opencodeAccountsCount = data.providers.filter(
    (provider) => providerBaseId(provider.id) === OPENCODE_BASE_ID,
  ).length
  const opencodeLimitReached = opencodeAccountsCount >= MAX_OPENCODE_ACCOUNTS
  const opencodeExtraAccounts = data.providers
    .filter(
      (provider) =>
        provider.id !== OPENCODE_BASE_ID && providerBaseId(provider.id) === OPENCODE_BASE_ID,
    )
    .sort(
      (left, right) =>
        (opencodeAccountIndex(left.id) ?? 0) - (opencodeAccountIndex(right.id) ?? 0),
    )

  const addOpenCodeAccount = async () => {
    const addKey = 'opencode-go:add'
    const token = newAccountToken.trim()
    if (!token) {
      setFeedback((current) => ({
        ...current,
        [addKey]: { tone: 'error', text: '请先填写 OpenCode Go API Key。' },
      }))
      return
    }
    setAddAccountBusy(true)
    setFeedback((current) => {
      const next = { ...current }
      delete next[addKey]
      return next
    })
    try {
      const provider = await data.saveOpenCodeAccount(null, newAccountLabel, token)
      if (!provider) throw new Error('账号已保存，但没有返回账号信息。')
      setAccountLabels((current) => ({ ...current, [provider.id]: newAccountLabel.trim() }))
      setFeedback((current) => ({
        ...current,
        [provider.id]:
          provider.status === 'ok'
            ? { tone: 'ok', text: '验证通过，已添加账号。' }
            : {
                tone: 'error',
                text: provider.error ?? '账号已保存，但读取额度失败，请检查 API Key。',
              },
      }))
      setExpanded(provider.id)
      setNewAccountToken('')
      setNewAccountLabel('')
    } catch (caught) {
      setFeedback((current) => ({
        ...current,
        [addKey]: { tone: 'error', text: errorText(caught) },
      }))
    } finally {
      setAddAccountBusy(false)
    }
  }

  const updateOpenCodeAccount = async (provider: ProviderSnapshot) => {
    const id = provider.id
    const label = accountLabels[id] ?? provider.account ?? ''
    const token = (tokenInputs[id] ?? '').trim()
    setBusyProvider(id)
    setFeedback((current) => {
      const next = { ...current }
      delete next[id]
      return next
    })
    try {
      const updated = await data.saveOpenCodeAccount(id, label, token)
      if (!updated) throw new Error('没有返回账号信息。')
      setAccountLabels((current) => ({ ...current, [id]: label.trim() }))
      setTokenInputs((current) => ({ ...current, [id]: '' }))
      setFeedback((current) => ({
        ...current,
        [id]:
          updated.status === 'ok'
            ? { tone: 'ok', text: token ? '验证通过，已更新 API Key。' : '已保存账号名称。' }
            : { tone: 'error', text: updated.error ?? '读取额度失败，请检查 API Key。' },
      }))
    } catch (caught) {
      setFeedback((current) => ({
        ...current,
        [id]: { tone: 'error', text: errorText(caught) },
      }))
    } finally {
      setBusyProvider(null)
    }
  }

  const removeOpenCodeAccount = async (accountId: string) => {
    setBusyProvider(accountId)
    try {
      await data.removeOpenCodeAccount(accountId)
      setFeedback((current) => {
        const next = { ...current }
        delete next[accountId]
        return next
      })
      setAccountLabels((current) => {
        const next = { ...current }
        delete next[accountId]
        return next
      })
      setTokenInputs((current) => {
        const next = { ...current }
        delete next[accountId]
        return next
      })
      setExpanded((current) => (current === accountId ? null : current))
    } catch (caught) {
      setFeedback((current) => ({
        ...current,
        [accountId]: { tone: 'error', text: errorText(caught) },
      }))
    } finally {
      setBusyProvider(null)
    }
  }

  const renderOpenCodeAccount = (provider: ProviderSnapshot) => {
    const id = provider.id
    const open = expanded === id
    const rowBusy = busyProvider === id
    const labelValue = accountLabels[id] ?? provider.account ?? ''
    const labelId = `label-${id}`
    const tokenId = `token-${id}`
    const severity = resolveSeverity(provider, primaryMeter(provider))
    const tone =
      provider.status === 'ok'
        ? severity?.key ?? 'healthy'
        : provider.status === 'error'
          ? 'error'
          : 'offline'
    const status = statusLabel(provider)
    const sub =
      provider.status === 'error' && provider.error
        ? provider.error
        : provider.source ?? '手动令牌'
    return (
      <div
        className={`cred-item cred-account-item ${open ? 'is-open' : ''}`}
        id={`cred-${id}`}
        key={id}
      >
        <button
          aria-controls={`cred-panel-${id}`}
          aria-expanded={open}
          className="cred-summary"
          onClick={() => setExpanded((current) => (current === id ? null : id))}
          type="button"
        >
          <span
            className="cred-badge"
            style={{
              color: provider.accent,
              background: `linear-gradient(145deg, ${provider.accent}26, rgba(255,255,255,.02))`,
              borderColor: `${provider.accent}33`,
            }}
          >
            <BrandIcon id={id} size={19} />
          </span>
          <span className="cred-summary-copy">
            <span className="cred-name-row">
              <span className="cred-name">{provider.name}</span>
              <span className="cred-tag">额外账号</span>
            </span>
            <span className="cred-sub">{sub}</span>
          </span>
          <span className={`cred-status tone-${tone}`}>
            <i />
            {status}
          </span>
          <ChevronDown className="cred-chevron" size={16} />
        </button>
        {open ? (
          <div className="cred-body" id={`cred-panel-${id}`}>
            <div className="cred-source-row">
              <span>当前来源</span>
              <strong>{provider.source ?? '手动令牌'}</strong>
            </div>
            {provider.error ? (
              <div className="cred-error">
                <TriangleAlert size={14} />
                <span>{provider.error}</span>
              </div>
            ) : null}
            <label className="field-label" htmlFor={labelId}>
              账号名称
            </label>
            <div className="text-input-row">
              <input
                autoComplete="off"
                disabled={!canManageTokens || rowBusy}
                id={labelId}
                maxLength={24}
                onChange={(event) =>
                  setAccountLabels((current) => ({
                    ...current,
                    [id]: event.target.value,
                  }))
                }
                placeholder="例如：备用账号"
                spellCheck={false}
                value={labelValue}
              />
            </div>
            <label className="field-label" htmlFor={tokenId}>
              更换 API Key（可选）
            </label>
            <div className="token-input-row">
              <input
                autoComplete="off"
                disabled={!canManageTokens || rowBusy}
                id={tokenId}
                onChange={(event) =>
                  setTokenInputs((current) => ({
                    ...current,
                    [id]: event.target.value,
                  }))
                }
                placeholder="留空则保留当前 API Key"
                spellCheck={false}
                type={showToken[id] ? 'text' : 'password'}
                value={tokenInputs[id] ?? ''}
              />
              <button
                aria-label={showToken[id] ? '隐藏令牌' : '显示令牌'}
                className="icon-button input-eye"
                disabled={!tokenInputs[id]}
                onClick={() =>
                  setShowToken((current) => ({ ...current, [id]: !current[id] }))
                }
                title={showToken[id] ? '隐藏令牌' : '显示令牌'}
                type="button"
              >
                {showToken[id] ? <EyeOff size={16} /> : <Eye size={16} />}
              </button>
            </div>
            <p className="field-help">
              该账号的额度会作为独立圆环显示在 HUD、总览和任务栏；账号名称只保存在本机。
            </p>
            <div className="cred-actions">
              <button
                className="button primary small"
                disabled={!canManageTokens || rowBusy}
                onClick={() => void updateOpenCodeAccount(provider)}
                type="button"
              >
                {rowBusy ? <LoaderCircle className="spin" size={14} /> : <Save size={14} />}
                保存账号
              </button>
              <button
                className="button ghost small danger"
                disabled={!canManageTokens || rowBusy}
                onClick={() => void removeOpenCodeAccount(id)}
                type="button"
              >
                <Trash2 size={14} />
                删除账号
              </button>
            </div>
            <FeedbackNote entry={feedback[id]} />
          </div>
        ) : null}
      </div>
    )
  }

  const renderOpenCodeAddPanel = () => (
    <div className="cred-item cred-add-item" id="cred-opencode-go-add" key="opencode-add">
      <div className="cred-body cred-add-body">
        <div className="cred-add-head">
          <span>添加 OpenCode 账号</span>
          <span className="cred-add-count">
            {opencodeAccountsCount} / {MAX_OPENCODE_ACCOUNTS}
          </span>
        </div>
        <p className="field-help">
          默认账号读取本机 OpenCode 登录或上面的手动令牌；额外账号使用各自的 API Key，
          会作为独立圆环显示。OpenCode 用量接口不返回账号身份，因此请用名称区分。
        </p>
        <label className="field-label" htmlFor="opencode-new-label">
          账号名称（可选）
        </label>
        <div className="text-input-row">
          <input
            autoComplete="off"
            disabled={!canManageTokens || addAccountBusy || opencodeLimitReached}
            id="opencode-new-label"
            maxLength={24}
            onChange={(event) => setNewAccountLabel(event.target.value)}
            placeholder="例如：备用账号"
            spellCheck={false}
            value={newAccountLabel}
          />
        </div>
        <label className="field-label" htmlFor="opencode-new-token">
          API Key
        </label>
        <div className="token-input-row">
          <input
            autoComplete="off"
            disabled={!canManageTokens || addAccountBusy || opencodeLimitReached}
            id="opencode-new-token"
            onChange={(event) => setNewAccountToken(event.target.value)}
            placeholder="oc_sk_…"
            spellCheck={false}
            type={showNewAccountToken ? 'text' : 'password'}
            value={newAccountToken}
          />
          <button
            aria-label={showNewAccountToken ? '隐藏令牌' : '显示令牌'}
            className="icon-button input-eye"
            disabled={!newAccountToken}
            onClick={() => setShowNewAccountToken((current) => !current)}
            title={showNewAccountToken ? '隐藏令牌' : '显示令牌'}
            type="button"
          >
            {showNewAccountToken ? <EyeOff size={16} /> : <Eye size={16} />}
          </button>
        </div>
        <div className="cred-actions">
          <button
            className="button primary small"
            disabled={!canManageTokens || addAccountBusy || opencodeLimitReached}
            onClick={() => void addOpenCodeAccount()}
            type="button"
          >
            {addAccountBusy ? (
              <LoaderCircle className="spin" size={14} />
            ) : (
              <Plus size={14} />
            )}
            {opencodeLimitReached ? '账号数量已达上限' : '添加并验证'}
          </button>
        </div>
        <FeedbackNote entry={feedback['opencode-go:add']} />
        {!canManageTokens ? (
          <div className="cred-env-hint">
            浏览器预览只展示演示数据；在 Tauri 桌面版中可以添加和管理额外账号。
          </div>
        ) : null}
      </div>
    </div>
  )

  return (
    <div
      aria-label="凭据与设置"
      aria-modal="true"
      className="modal-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose()
      }}
      role="dialog"
    >
      <div className="settings-modal" ref={modalRef} tabIndex={-1}>
        <div className="modal-head">
          <div>
            <div className="eyebrow">SETTINGS</div>
            <h2>连接与偏好</h2>
            <p>凭据只保存在这台电脑上，页面永远不会拿到完整的令牌。</p>
          </div>
          <button aria-label="关闭设置" className="icon-button modal-close" onClick={onClose} type="button">
            <X size={18} />
          </button>
        </div>

        <div aria-label="设置分区" className="modal-tabs" role="tablist">
          {tabs.map(({ id, label, icon: Icon }) => (
            <button
              aria-selected={tab === id}
              className={tab === id ? 'is-active' : ''}
              key={id}
              onClick={() => setTab(id)}
              role="tab"
              type="button"
            >
              <Icon size={15} />
              {label}
            </button>
          ))}
        </div>

        <div className="modal-body">
          {data.error ? (
            <div className="inline-banner error">
              <CircleAlert size={16} />
              <span>{data.error}</span>
              <button aria-label="关闭错误提示" onClick={data.dismissError} type="button">
                <X size={14} />
              </button>
            </div>
          ) : null}

          {tab === 'credentials' ? (
            <div className="tab-panel">
              {credentialBanner ? (
                <div className={`inline-banner ${desktop ? 'warning' : 'info'}`}>
                  <CircleAlert size={16} />
                  <span>{credentialBanner}</span>
                </div>
              ) : (
                <div className="inline-banner subtle">
                  <ShieldCheck size={16} />
                  <span>
                    自动读取本机登录；读取失败时再粘贴令牌。凭据写入本机应用目录，仅用于直连官方接口。
                  </span>
                </div>
              )}

              <div className="cred-list">
                {PROVIDER_CATALOG.map((meta) => {
                  const id = meta.id
                  const provider = data.providers.find((entry) => entry.id === id)
                  const open = expanded === id
                  const inputId = `token-${id}`
                  const manual = data.manualTokens.includes(id)
                  const rowBusy = busyProvider === id
                  const rowFeedback = feedback[id]
                  const status = provider ? statusLabel(provider) : '未连接'
                  const severity = provider ? resolveSeverity(provider, primaryMeter(provider)) : null
                  const tone =
                    provider?.status === 'ok'
                      ? severity?.key ?? 'healthy'
                      : provider?.status === 'error'
                        ? 'error'
                        : 'offline'
                  const planLine = provider
                    ? [provider.plan, provider.account].filter(Boolean).join(' · ') || provider.source || '等待刷新'
                    : '等待刷新'
                  return (
                    <div className={`cred-item ${open ? 'is-open' : ''}`} id={`cred-${id}`} key={id}>
                      <button
                        aria-controls={`cred-panel-${id}`}
                        aria-expanded={open}
                        className="cred-summary"
                        onClick={() => setExpanded((current) => (current === id ? null : id))}
                        type="button"
                      >
                        <span
                          className="cred-badge"
                          style={{
                            color: provider?.status === 'unconfigured' ? 'rgba(255,255,255,.4)' : meta.accent,
                            background: `linear-gradient(145deg, ${meta.accent}22, rgba(255,255,255,.02))`,
                            borderColor: `${meta.accent}30`,
                          }}
                        >
                          <BrandIcon id={id} size={19} />
                        </span>
                        <span className="cred-summary-copy">
                          <span className="cred-name-row">
                            <span className="cred-name">{meta.name}</span>
                            {manual ? <span className="cred-tag">手动令牌</span> : null}
                          </span>
                          <span className="cred-sub">{planLine}</span>
                        </span>
                        <span className={`cred-status tone-${tone}`}>
                          <i />
                          {status}
                        </span>
                        <ChevronDown className="cred-chevron" size={16} />
                      </button>
                      {open ? (
                        <div className="cred-body" id={`cred-panel-${id}`}>
                          <div className="cred-source-row">
                            <span>当前来源</span>
                            <strong>
                              {manual
                                ? '手动令牌'
                                : provider?.status === 'unconfigured'
                                  ? '未检测到本机登录'
                                  : provider?.source ?? '本机凭据'}
                            </strong>
                          </div>
                          {provider?.status === 'error' && provider.error ? (
                            <div className="cred-error">
                              <TriangleAlert size={14} />
                              <span>{provider.error}</span>
                            </div>
                          ) : null}
                          <label className="field-label" htmlFor={inputId}>
                            手动令牌（可选）
                          </label>
                          <div className="token-input-row">
                            <input
                              autoComplete="off"
                              disabled={!canManageTokens || rowBusy}
                              id={inputId}
                              onChange={(event) =>
                                setTokenInputs((current) => ({ ...current, [id]: event.target.value }))
                              }
                              placeholder={meta.tokenPlaceholder}
                              spellCheck={false}
                              type={showToken[id] ? 'text' : 'password'}
                              value={tokenInputs[id] ?? ''}
                            />
                            <button
                              aria-label={showToken[id] ? '隐藏令牌' : '显示令牌'}
                              className="icon-button input-eye"
                              disabled={!canManageTokens || !tokenInputs[id]}
                              onClick={() =>
                                setShowToken((current) => ({ ...current, [id]: !current[id] }))
                              }
                              title={showToken[id] ? '隐藏令牌' : '显示令牌'}
                              type="button"
                            >
                              {showToken[id] ? <EyeOff size={16} /> : <Eye size={16} />}
                            </button>
                          </div>
                          <p className="field-help">{meta.tokenHint}</p>
                          <div className="cred-actions">
                            <button
                              className="button primary small"
                              disabled={!canManageTokens || rowBusy || !(tokenInputs[id] ?? '').trim()}
                              onClick={() => void saveProviderToken(id)}
                              type="button"
                            >
                              {rowBusy ? <LoaderCircle className="spin" size={14} /> : <Save size={14} />}
                              保存并验证
                            </button>
                            {manual ? (
                              <button
                                className="button ghost small danger"
                                disabled={!canManageTokens || rowBusy}
                                onClick={() => void clearProviderToken(id)}
                                type="button"
                              >
                                <Trash2 size={14} />
                                清除手动令牌
                              </button>
                            ) : null}
                          </div>
                          {rowFeedback ? (
                            <div className={`field-feedback ${rowFeedback.tone}`} role="status">
                              {rowFeedback.tone === 'ok' ? (
                                <CircleCheck size={14} />
                              ) : rowFeedback.tone === 'error' ? (
                                <CircleAlert size={14} />
                              ) : (
                                <CircleAlert size={14} />
                              )}
                              <span>{rowFeedback.text}</span>
                            </div>
                          ) : null}
                          <div className="cred-env-hint">
                            也可以设置环境变量 <code>{meta.envHint}</code> 提供凭据。
                          </div>
                          {id === OPENCODE_BASE_ID ? (
                            <div className="cred-env-hint">
                              OpenCode 支持多个账号：上面的凭据用于默认账号；额外账号在列表底部的
                              “添加 OpenCode 账号”中管理，当前共 {opencodeAccountsCount} 个。
                            </div>
                          ) : null}
                        </div>
                      ) : null}
                    </div>
                  )
                })}
                {opencodeExtraAccounts.map((provider) => renderOpenCodeAccount(provider))}
                {renderOpenCodeAddPanel()}
              </div>
            </div>
          ) : null}

          {tab === 'preferences' ? (
            <div className="tab-panel">
              <section className="settings-section">
                <div className="settings-section-head">
                  <div>
                    <h3>HUD 位置与刷新</h3>
                    <p>窗口会吸附在所选屏幕边缘，并保持圆环始终在当前显示器内。</p>
                  </div>
                </div>
                <div className="pref-row">
                  <div className="pref-copy">
                    <div className="pref-title">停靠边缘</div>
                    <div className="pref-desc">拖动 HUD 背景或顶部小握把也会自动吸附。</div>
                  </div>
                  <div aria-label="HUD 停靠边缘" className="edge-pills" role="group">
                    {EDGE_OPTIONS.map(({ edge, label, icon: Icon }) => (
                      <button
                        aria-pressed={data.settings.hudEdge === edge}
                        className={data.settings.hudEdge === edge ? 'is-active' : ''}
                        disabled={busy}
                        key={edge}
                        onClick={() => void data.updateSettings({ hudEdge: edge })}
                        type="button"
                      >
                        <Icon size={14} />
                        {label}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="pref-row">
                  <div className="pref-copy">
                    <div className="pref-title">自动刷新</div>
                    <div className="pref-desc">演示模式下只会在手动刷新时变化；真实模式会同时按此间隔轮询。</div>
                  </div>
                  <div aria-label="自动刷新间隔" className="interval-pills" role="group">
                    {[1, 5, 15, 30, 60].map((minutes) => (
                      <button
                        aria-pressed={data.settings.refreshMinutes === minutes}
                        className={data.settings.refreshMinutes === minutes ? 'is-active' : ''}
                        disabled={busy}
                        key={minutes}
                        onClick={() => void data.updateSettings({ refreshMinutes: minutes })}
                        type="button"
                      >
                        {minutes}
                        <small>分钟</small>
                      </button>
                    ))}
                  </div>
                </div>
              </section>

              <section className="settings-section">
                <div className="settings-section-head">
                  <div>
                    <h3>显示与行为</h3>
                    <p>所有更改立即生效。带“仅桌面版”的开关只在 Tauri 应用内可用。</p>
                  </div>
                </div>
                <div className="pref-list">
                  <div className="pref-row">
                    <div className="pref-copy">
                      <div className="pref-title">显示桌面侧边 HUD</div>
                      <div className="pref-desc">关闭后整个侧边栏隐藏，仍可从托盘菜单或这里重新显示。</div>
                    </div>
                    <Toggle
                      checked={!data.settings.hudHidden}
                      disabled={busy}
                      label="显示桌面侧边 HUD"
                      onChange={(checked) => void data.updateSettings({ hudHidden: !checked })}
                    />
                  </div>
                  <div className="pref-row">
                    <div className="pref-copy">
                      <div className="pref-title">毛玻璃 HUD</div>
                      <div className="pref-desc">
                        半透明玻璃与高光质感，会透出背后的桌面颜色；关闭后恢复实色背景。
                      </div>
                    </div>
                    <Toggle
                      checked={data.settings.hudGlass}
                      disabled={busy}
                      label="毛玻璃 HUD"
                      onChange={(checked) => void data.updateSettings({ hudGlass: checked })}
                    />
                  </div>
                  <div className="pref-row">
                    <div className="pref-copy">
                      <div className="pref-title">在 HUD 中显示的平台</div>
                      <div className="pref-desc">
                        关闭某个平台可从侧边 HUD 屏蔽它；托盘图标和总览不受影响。
                      </div>
                    </div>
                    <div
                      aria-label="在 HUD 中显示的平台"
                      className="provider-pills provider-filter"
                      role="group"
                    >
                      {PROVIDER_CATALOG.map((meta) => {
                        const shown = !data.settings.hudHiddenProviders.includes(meta.id)
                        return (
                          <button
                            aria-pressed={shown}
                            className={shown ? 'is-active' : 'is-hidden'}
                            disabled={busy}
                            key={meta.id}
                            onClick={() => {
                              const nextHidden = shown
                                ? [...data.settings.hudHiddenProviders, meta.id]
                                : data.settings.hudHiddenProviders.filter((id) => id !== meta.id)
                              const nextFocus =
                                !shown && data.settings.hudFocusProvider === meta.id
                                  ? null
                                  : data.settings.hudFocusProvider
                              void data.updateSettings({
                                hudHiddenProviders: nextHidden,
                                hudFocusProvider: nextFocus,
                              })
                            }}
                            type="button"
                          >
                            {shown ? <Eye size={13} /> : <EyeOff size={13} />}
                            {PROVIDER_SHORT_NAMES[meta.id]}
                          </button>
                        )
                      })}
                    </div>
                  </div>
                  <div className="pref-row">
                    <div className="pref-copy">
                      <div className="pref-title">在任务栏显示的模型</div>
                      <div className="pref-desc">
                        关闭后该平台不在任务栏与托盘面板显示；总览和侧边 HUD 不受影响。
                        全部关闭时保留一个 QuotaPill 入口。
                      </div>
                    </div>
                    <div
                      aria-label="在任务栏显示的模型"
                      className="provider-pills provider-filter"
                      role="group"
                    >
                      {PROVIDER_CATALOG.map((meta) => {
                        const shown = !data.settings.trayHiddenProviders.includes(meta.id)
                        return (
                          <button
                            aria-pressed={shown}
                            className={shown ? 'is-active' : 'is-hidden'}
                            disabled={busy}
                            key={meta.id}
                            onClick={() => {
                              const nextHidden = shown
                                ? [...data.settings.trayHiddenProviders, meta.id]
                                : data.settings.trayHiddenProviders.filter((id) => id !== meta.id)
                              void data.updateSettings({ trayHiddenProviders: nextHidden })
                            }}
                            type="button"
                          >
                            {shown ? <Eye size={13} /> : <EyeOff size={13} />}
                            {PROVIDER_SHORT_NAMES[meta.id]}
                          </button>
                        )
                      })}
                    </div>
                  </div>
                  <div className="pref-row">
                    <div className="pref-copy">
                      <div className="pref-title">
                        合并为一组
                        {desktop && data.settings.trayGrouped ? (
                          data.trayExtensionActive ? (
                            <span className="pref-badge">扩展已启用</span>
                          ) : (
                            <span className="pref-badge amber">扩展未启用</span>
                          )
                        ) : null}
                      </div>
                      <div className="pref-desc">
                        开启后把所选模型合并成顶栏一个胶囊，点击展开环形额度面板。需要随安装包提供的
                        QuotaPill Tray（GNOME）扩展，首次启用后需注销并重新登录；未启用时自动退回分别显示。
                      </div>
                    </div>
                    <Toggle
                      checked={data.settings.trayGrouped}
                      disabled={busy}
                      label="合并为一组"
                      onChange={(checked) => void data.updateSettings({ trayGrouped: checked })}
                    />
                  </div>
                  <div className="pref-row">
                    <div className="pref-copy">
                      <div className="pref-title">默认只显示一个平台</div>
                      <div className="pref-desc">
                        开启后侧边 HUD 默认收起；点击圆环或箭头展开整列，再点箭头、按 Esc
                        或切到其他窗口会收起。
                      </div>
                    </div>
                    <Toggle
                      checked={data.settings.hudCompact}
                      disabled={busy}
                      label="默认只显示一个平台"
                      onChange={(checked) => void data.updateSettings({ hudCompact: checked })}
                    />
                  </div>
                  {data.settings.hudCompact ? (
                    <div className="pref-row">
                      <div className="pref-copy">
                        <div className="pref-title">默认显示的平台</div>
                        <div className="pref-desc">
                          选择“自动”时会显示当前剩余额度最紧的平台。
                        </div>
                      </div>
                      <div
                        aria-label="默认显示的平台"
                        className="provider-pills provider-focus"
                        role="group"
                      >
                        <button
                          aria-pressed={data.settings.hudFocusProvider === null}
                          className={data.settings.hudFocusProvider === null ? 'is-active' : ''}
                          disabled={busy}
                          onClick={() => void data.updateSettings({ hudFocusProvider: null })}
                          type="button"
                        >
                          自动
                        </button>
                        {PROVIDER_CATALOG.map((meta) => {
                          const hidden = data.settings.hudHiddenProviders.includes(meta.id)
                          return (
                            <button
                              aria-pressed={data.settings.hudFocusProvider === meta.id}
                              className={data.settings.hudFocusProvider === meta.id ? 'is-active' : ''}
                              disabled={busy || hidden}
                              key={meta.id}
                              onClick={() =>
                                void data.updateSettings({ hudFocusProvider: meta.id })
                              }
                              type="button"
                            >
                              <BrandIcon id={meta.id} size={13} />
                              {PROVIDER_SHORT_NAMES[meta.id]}
                            </button>
                          )
                        })}
                      </div>
                    </div>
                  ) : null}
                  <div className="pref-row">
                    <div className="pref-copy">
                      <div className="pref-title">
                        始终置顶
                        {!desktop ? <span className="pref-badge">仅桌面版</span> : null}
                      </div>
                      <div className="pref-desc">让 HUD 浮在其他窗口上方，切换桌面时仍然可见。</div>
                    </div>
                    <Toggle
                      checked={data.settings.alwaysOnTop}
                      disabled={!desktop || busy}
                      label="始终置顶"
                      onChange={(checked) => void data.updateSettings({ alwaysOnTop: checked })}
                    />
                  </div>
                  <div className="pref-row">
                    <div className="pref-copy">
                      <div className="pref-title">
                        开机自动启动
                        {!desktop ? <span className="pref-badge">仅桌面版</span> : null}
                      </div>
                      <div className="pref-desc">登录后在后台启动 HUD，不弹出总览窗口。</div>
                    </div>
                    <Toggle
                      checked={data.settings.launchAtLogin}
                      disabled={!desktop || busy}
                      label="开机自动启动"
                      onChange={(checked) => void data.updateSettings({ launchAtLogin: checked })}
                    />
                  </div>
                  <div className="pref-row">
                    <div className="pref-copy">
                      <div className="pref-title">在 HUD 中显示未连接平台</div>
                      <div className="pref-desc">保留灰色虚线圆环，方便直接点击并配置凭据。</div>
                    </div>
                    <Toggle
                      checked={data.settings.showDisconnected}
                      disabled={busy}
                      label="在 HUD 中显示未连接平台"
                      onChange={(checked) => void data.updateSettings({ showDisconnected: checked })}
                    />
                  </div>
                  <div className="pref-row">
                    <div className="pref-copy">
                      <div className="pref-title">
                        演示模式
                        {!desktop ? <span className="pref-badge">浏览器固定</span> : null}
                        {desktop && data.settings.demoMode ? (
                          <span className="pref-badge amber">使用中</span>
                        ) : null}
                      </div>
                      <div className="pref-desc">
                        用模拟数据体验界面，不会请求任何平台接口；关闭后恢复真实额度。
                      </div>
                    </div>
                    <Toggle
                      checked={data.settings.demoMode}
                      disabled={!desktop || busy}
                      label="演示模式"
                      onChange={(checked) => void data.updateSettings({ demoMode: checked })}
                    />
                  </div>
                </div>
              </section>
            </div>
          ) : null}

          {tab === 'about' ? (
            <div className="tab-panel">
              <section className="about-card">
                <div className="about-brand">
                  <AppMark size={54} />
                  <div>
                    <div className="about-name">QuotaPill</div>
                    <div className="about-desc">Quota HUD · 版本 {data.appVersion}</div>
                  </div>
                </div>
                <div className="about-meta">
                  <div>
                    <span>运行平台</span>
                    <strong>{desktop ? `Tauri · ${data.platform}` : '浏览器预览'}</strong>
                  </div>
                  <div>
                    <span>数据目录</span>
                    <strong title={data.dataDir}>{data.dataDir}</strong>
                  </div>
                </div>
              </section>
              <section className="settings-section">
                <div className="settings-section-head">
                  <div>
                    <h3>本地优先</h3>
                    <p>这是一个常驻后台的小工具，不是云服务。没有账号体系，也没有中转服务器。</p>
                  </div>
                </div>
                <ul className="privacy-list">
                  <li>
                    <Lock size={15} />
                    <div>
                      <strong>额度请求直达官方接口</strong>
                      <span>所有 HTTP 请求由 Rust 后端在 Tauri 主进程发出，不经过任何第三方。</span>
                    </div>
                  </li>
                  <li>
                    <KeyRound size={15} />
                    <div>
                      <strong>手动令牌只保存在本机</strong>
                      <span>
                        写入应用配置目录的 <code>credentials.json</code>（Unix 权限 600）；
                        界面只能知道哪些平台用了手动令牌，拿不到明文。
                      </span>
                    </div>
                  </li>
                  <li>
                    <ShieldCheck size={15} />
                    <div>
                      <strong>自动读取本机已有登录</strong>
                      <span>
                        Claude Code、Codex、Cursor、GitHub CLI、OpenCode Go、CodeBuddy
                        的登录文件（或 CLI 配置）只在本机以只读方式解析。
                      </span>
                    </div>
                  </li>
                  <li>
                    <SlidersHorizontal size={15} />
                    <div>
                      <strong>没有遥测，没有账号绑定</strong>
                      <span>历史趋势只保存最近 7 天，用于计算消耗速率和 24 小时图表。</span>
                    </div>
                  </li>
                </ul>
              </section>
              <section className="about-shortcuts">
                <div>
                  <kbd>Esc</kbd>
                  <span>关闭 HUD 详情卡或当前弹层</span>
                </div>
                <div>
                  <kbd>托盘菜单</kbd>
                  <span>显示 / 隐藏 HUD · 打开总览 · 立即刷新 · 退出</span>
                </div>
                <div>
                  <span className="shortcut-ready">
                    <Check size={14} />
                    数据刷新于本机
                  </span>
                </div>
              </section>
            </div>
          ) : null}
        </div>

        <div className="modal-foot">
          <span className="modal-foot-note">
            {desktop ? '更改立即生效 · 凭据不会离开本机' : '这是可交互的浏览器预览'}
          </span>
          <button className="button primary" onClick={onClose} type="button">
            完成
          </button>
        </div>
      </div>
    </div>
  )
}
