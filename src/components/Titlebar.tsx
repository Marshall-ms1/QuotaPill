import { useState } from 'react'
import { Copy, Minus, RefreshCw, Settings2, Square, X } from 'lucide-react'

import * as bridge from '../bridge'
import type { AiUseData } from '../hooks/useAiUseData'
import { AppMark } from './AppMark'

interface TitlebarProps {
  data: AiUseData
  onOpenSettings: () => void
}

export function Titlebar({ data, onOpenSettings }: TitlebarProps) {
  const [maximized, setMaximized] = useState(false)
  const desktop = bridge.isTauri
  const windowed = desktop && data.view === 'dashboard'

  const toggleMaximize = async () => {
    try {
      setMaximized(await bridge.windowToggleMaximize())
    } catch {
      // Ignore window-manager errors on unsupported Linux sessions.
    }
  }

  return (
    <header className="titlebar" data-tauri-drag-region="">
      <div className="titlebar-left">
        <div className="brand" data-tauri-drag-region="">
          <AppMark size={25} />
          <span className="brand-word" data-tauri-drag-region="">
            QuotaPill
          </span>
          <span className="brand-tag" data-tauri-drag-region="">
            QUOTA HUD
          </span>
        </div>
        <nav aria-label="主导航" className="titlebar-tabs">
          <span className="titlebar-tab is-active">总览</span>
          <button className="titlebar-tab" onClick={onOpenSettings} type="button">
            凭据与设置
          </button>
        </nav>
      </div>
      <div className="titlebar-right">
        {!desktop ? (
          <span className="titlebar-chip neutral">浏览器预览</span>
        ) : data.isDemo ? (
          <span className="titlebar-chip amber">
            <i />
            演示模式
          </span>
        ) : (
          <span className="titlebar-chip">
            <i />
            本地直连
          </span>
        )}
        <button
          aria-label="刷新全部额度"
          className="icon-button titlebar-action"
          disabled={data.refreshing}
          onClick={() => void data.refresh()}
          title="刷新全部额度"
          type="button"
        >
          <RefreshCw className={data.refreshing ? 'spin' : undefined} size={16} />
        </button>
        <button
          aria-label="打开设置"
          className="icon-button titlebar-action"
          onClick={onOpenSettings}
          title="打开设置"
          type="button"
        >
          <Settings2 size={16} />
        </button>
        {windowed ? (
          <div aria-label="窗口控制" className="window-controls">
            <button aria-label="最小化" onClick={() => void bridge.windowMinimize()} title="最小化" type="button">
              <Minus size={15} />
            </button>
            <button
              aria-label={maximized ? '还原窗口' : '最大化'}
              onClick={() => void toggleMaximize()}
              title={maximized ? '还原窗口' : '最大化'}
              type="button"
            >
              {maximized ? <Copy size={13} /> : <Square size={13} />}
            </button>
            <button
              aria-label="关闭总览"
              className="close"
              onClick={() => void bridge.windowClose()}
              title="关闭总览（HUD 与托盘继续运行）"
              type="button"
            >
              <X size={16} />
            </button>
          </div>
        ) : null}
      </div>
    </header>
  )
}
