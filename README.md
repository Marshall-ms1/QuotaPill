# QuotaPill · 额度胶囊

QuotaPill 把 Claude Code、Codex、Cursor、GitHub Copilot、OpenCode Go、DeepSeek 和 CodeBuddy 的剩余额度，
收进一条贴在屏幕边缘的圆环 HUD，并可在 GNOME 顶栏合并为一个胶囊；OpenCode Go 支持同时跟踪多个账号。

**Tauri 2 + Rust + React**，本地读取凭据，请求直达官方接口；没有账号体系，没有中转服务器，没有遥测。

> **更名说明**：项目原名为 AI Use（仓库 `AI-Use`），现更名为 **QuotaPill**（额度胶囊）。
> 为兼容已有安装，内部可执行文件 `ai-use-hud`、Debian 包名 `ai-use`、数据目录 `com.aiuse.hud`、
> 缓存目录 `com.aiuse.hud`、GNOME 扩展 UUID `ai-use-tray@aiuse.local` 和 `AI_USE_*` 环境变量保持不变；
> 界面、托盘、启动器、扩展显示名和文档统一使用 QuotaPill。

![QuotaPill HUD 毛玻璃桌面效果](docs/screenshots/desktop-detail.png)

> 上图是 v0.1.18 真实 Tauri HUD 窗口在 X11 测试合成器中的截图，背景为生成的示意桌面（左侧终端、右侧文档），
> 界面本身未做后期修饰。截图中的额度数字来自**演示模式**；GNOME 50 不提供应用窗口背景模糊，
> 因此玻璃会透出背景颜色，但不会模糊背后的内容。

## 界面与交互

- **屏幕边缘 HUD**：无边框、透明背景、始终置顶、不占任务栏。
  每个平台一个细圆环，悬停整条 HUD 会展开数值；在默认的 X11 / XWayland 路径下，点击任一圆环打开详情卡时，
  HUD 窗口保持固定尺寸与位置不变，详情卡直接在胶囊旁淡入，透明区域通过 X11 input shape 点击穿透；
  悬停展开期间会校验真实指针位置，鼠标离开后数值栏会可靠收起；
  窗口使用 DOCK / STICKY 状态，固定在所有桌面工作区，切换页面或工作区后仍然可见。
- **毛玻璃 HUD**：默认开启。胶囊与详情卡使用半透明深色玻璃底、冷色高光、细噪点纹理和内阴影，
  会透出背后的桌面颜色；在 设置 → HUD 与刷新 → 毛玻璃 HUD 可立即关闭并恢复实色背景。
  真实背景模糊由系统合成器决定；当前 GNOME 50 只透出不模糊，高对比度文字背景下可能有轻微透字。
- **侧边栏内容**：设置中可整体显示 / 隐藏侧边栏，也可逐平台屏蔽不想在 HUD 看到的平台；
  可设置默认只显示一个平台（自动取剩余额度最紧的平台，或指定某个平台），
  点击圆环或胶囊上的箭头展开完整一列，再点箭头、按 Esc 或切到其他窗口收起。
- **OpenCode Go 多账号**：除默认账号（自动读取本机 OpenCode 登录或手动令牌）外，
  可在 设置 → 平台凭据 → OpenCode Go 中添加最多 5 个额外账号并分别命名；
  每个账号有独立 API Key 与配色，在 HUD、总览、详情卡、任务栏和 GNOME 环形面板中
  都作为独立条目显示，历史趋势也按账号分开记录。
- **CodeBuddy 额度**：自动读取本机 CodeBuddy CLI 配置（`~/.codebuddy/settings.json` 的 API Key）、
  环境变量或 CodeBuddy IDE / CLI 登录态；企业账号显示月度积分总量 / 已用 / 剩余和重置时间，
  个人账号汇总资源包积分；支持在设置中粘贴 API Key 或 OAuth 访问令牌。当前支持 CodeBuddy 国内版。
- **详情卡**：展示剩余比例 / 余额、每个额度窗口、消耗速率、预计耗尽时间、
  重置倒计时和 24 小时趋势；支持直接刷新和跳到凭据设置。
- **拖到任意一边**：拖动 HUD 背景或顶部小握把，松手后自动吸附最近的左 / 右 / 上 / 下边缘；
  吸附后以整块显示器的中心为基准停靠在该边缘的中间位置，并尽量贴近边缘；
  横向停靠在顶部或底部时，圆环条自动变成横向。
  拖动由应用按真实光标位置移动窗口，不依赖窗口管理器的移动拖动。
- **总览窗口**：所有平台卡片、最低剩余、下一次重置、平均剩余、HUD 停靠位置和设置入口；
  顶部栏固定为独立行，只有下方内容区滚动，因此滚动时标题栏不会移动或抖动。
- **任务栏额度与模型选择**：可在 设置 → HUD 与刷新 → 在任务栏显示的模型 中勾选要显示在顶栏的模型；
  关闭某个平台不会影响总览和侧边 HUD。没有任何已选 / 已授权平台时会保留一个 `QuotaPill` 入口。
- **合并胶囊与环形额度面板**：启用随安装包提供的 GNOME 扩展 `QuotaPill Tray` 后（首次需注销并重新登录），
  所选模型默认合并为顶栏的一个胶囊（聚合显示各自的小圆环）；点击胶囊展开环形额度面板，
  每个模型是一圈进度圆环包住图标，下方显示剩余比例（余额类显示金额）与简称，读取异常显示“异常”。
  面板底部提供总览 / 刷新 / 隐藏或显示 HUD / 退出四个按钮，点击模型打开总览。
  未启用扩展、关闭“合并为一组”或非 GNOME 桌面时，自动退回每个平台一个独立托盘图标，
  点击图标仍打开包含所选平台的文字托盘菜单。
- **单实例**：关闭总览窗口后程序仍在后台维持 HUD 和托盘；再次点击启动器只会唤出已有实例的总览，
  不会再叠加一套 HUD、托盘图标或配额刷新。需要彻底退出时使用托盘菜单的“退出 QuotaPill”。
- **快速启动**：程序启动时先显示上一次保存的额度快照（`snapshot.json`），各平台刷新在后台进行；
  首次没有缓存时会显示明确的加载界面，而不是空白窗口，刷新完成后再自动填入。
- **演示模式**：一键切换到 7 个平台（其中 OpenCode Go 演示两个账号，CodeBuddy 演示企业月度积分）的模拟数据，不请求任何平台接口。

![托盘圆环图标（实际 Rust 渲染结果，放大预览）](docs/screenshots/tray-icons.png)

分组任务栏（GNOME 50 Shell 隔离测试 + 真实 Rust 图标；演示数据）：

![顶栏合并胶囊与环形额度面板](docs/screenshots/tray-grouped.png)

任务栏模型选择与合并开关：

![任务栏设置](docs/screenshots/settings-taskbar.png)

毛玻璃 HUD（左：深色终端背景；右：浅色文档背景）：

![毛玻璃 HUD](docs/screenshots/hud-glass.png)

默认只显示一个平台时，点击圆环或箭头展开完整一列：

![HUD 默认单个平台](docs/screenshots/hud-compact.png) ![HUD 展开完整一列](docs/screenshots/hud-expanded.png)

### 浏览器预览

没有启动 Tauri 时打开 Vite 页面会进入一个完全可交互的浏览器预览：
页面右下角漂浮着同一套 HUD 组件，可以悬停、点击、拖动吸边；总览和设置也都可以操作。
浏览器只展示演示数据，不能保存真实凭据。

![浏览器预览](docs/screenshots/dashboard.png)

![HUD 详情卡](docs/screenshots/hud-detail.png)

![凭据设置](docs/screenshots/settings-credentials.png)

OpenCode 额外账号（可命名、更换 Key、删除）与添加账号：

![OpenCode 额外账号](docs/screenshots/settings-opencode.png)

![添加 OpenCode 账号](docs/screenshots/settings-opencode-add.png)

CodeBuddy 额度与凭据（卡片中的“示例企业”为演示数据）：

![CodeBuddy 额度卡片](docs/screenshots/codebuddy-card.png)

![CodeBuddy 凭据设置](docs/screenshots/settings-codebuddy.png)

## 支持平台与数据来源

| 平台 | 自动读取本机登录 | 环境变量 | 手动令牌 | 读取的额度 |
| --- | --- | --- | --- | --- |
| Claude Code | `$CLAUDE_CONFIG_DIR/.credentials.json` 或 `~/.claude/.credentials.json`；macOS Keychain | `CLAUDE_CODE_OAUTH_TOKEN`、`ANTHROPIC_OAUTH_TOKEN` | 支持 | 5 小时、每周，以及接口返回的 Sonnet / Opus 周窗口 |
| Codex | `$CODEX_HOME/auth.json` 或 `~/.codex/auth.json` | `CODEX_ACCESS_TOKEN`（可选 `CODEX_ACCOUNT_ID`） | 支持 | 5 小时、每周、Credits 余额（如返回） |
| Cursor | `auth.json`；Linux 下 Cursor CLI 的 Secret Service 登录；Linux 下 `state.vscdb` 的加密令牌 | `CURSOR_AUTH_TOKEN`、`CURSOR_ACCESS_TOKEN` | 支持 | 月度总额度、Auto 模型、API 模型 |
| GitHub Copilot | GitHub Copilot App / CLI 的 Linux Secret Service 登录（`service=github-copilot-app`）；gh CLI 的 `hosts.yml` 或 `gh auth token`；`github-copilot/apps.json` 与 `hosts.json` | `COPILOT_GITHUB_TOKEN`、`GH_TOKEN`、`GITHUB_TOKEN` | 支持 | Premium 请求 / AI Credits、Chat、Completions |
| OpenCode Go | `$XDG_DATA_HOME/opencode/auth.json` 或 `~/.local/share/opencode/auth.json`，取 `opencode-go` 密钥（默认账号） | `OPENCODE_API_KEY`、`OPENCODE_AUTH_CONTENT` | 支持 | 5 小时、每周、月度；**支持多账号**：默认账号 + 最多 5 个额外账号（各自 API Key，可命名） |
| DeepSeek | — | `DEEPSEEK_API_KEY` | 支持 | 账户余额（充值 + 赠送） |
| CodeBuddy | `~/.codebuddy/settings.json` 的 `env.CODEBUDDY_API_KEY` / `CODEBUDDY_AUTH_TOKEN`；CodeBuddy IDE / CLI 登录态 `~/.local/share/CodeBuddyExtension/Data/Public/auth/Tencent-Cloud.coding-copilot.info`（或 `$CODEBUDDY_CLI_AUTH_FILE`） | `CODEBUDDY_API_KEY`、`CODEBUDDY_AUTH_TOKEN` | 支持 | 企业账号：月度积分总量 / 已用 / 剩余和重置时间；个人账号：资源包积分汇总 |

手动令牌优先于本机自动登录；在设置中“清除手动令牌”后会恢复使用本机凭据。

实际请求的接口只有这些：

| 平台 | 接口 |
| --- | --- |
| Claude Code | `GET https://api.anthropic.com/api/oauth/usage` |
| Codex | `GET https://chatgpt.com/backend-api/wham/usage` |
| Cursor | `POST https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage` |
| GitHub Copilot | `GET https://api.github.com/copilot_internal/user` |
| OpenCode Go | `GET https://opencode.ai/zen/go/v1/usage` |
| DeepSeek | `GET https://api.deepseek.com/user/balance` |
| CodeBuddy | `GET https://copilot.tencent.com/v2/accounts`；`POST https://www.codebuddy.cn/v2/billing/meter/get-enterprise-user-usage`（企业） / `POST https://www.codebuddy.cn/v2/billing/meter/get-user-resource`（个人） |

> CodeBuddy 的计费接口是控制台自用的私有接口（非公开文档），当前版本通过本机 CLI API Key 或 OAuth
> 访问令牌只读调用；若官方调整路径或字段，读取可能暂时失效。

> Cursor 在本机保存的登录令牌可能是 Electron safeStorage 密文。
> 在 Linux 上，程序会通过 Secret Service（优先 `secret-tool search`，其次 Python `secretstorage`）
> 读取 `application=Cursor` 的钥匙串密码，再用 Chromium OSCrypt 的 AES-128-CBC 参数在本机解开令牌。
> macOS / Windows 上自动解锁加密的 Cursor 令牌尚未实现，请使用环境变量或手动令牌
> （如果 Cursor 的 `auth.json` 是明文，仍然会自动读取）。

## 运行

要求：

- Node.js 20+（开发时使用 Node 24）
- Rust 1.92+（`rustup` 安装的 stable 即可）
- Linux 需要 WebKitGTK 4.1 / libsoup 3 / GTK 3 / AppIndicator 的运行库；
  自行编译还需要对应的 `-dev` 包，例如 Ubuntu 24.04：
  `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libsoup-3.0-dev libssl-dev build-essential`

```bash
npm install

# 桌面应用（Tauri 开发模式，会同时启动 Vite）
npm run app:dev

# 仅浏览器预览 + 测试
npm run dev:web

# 生产构建：前端 + Tauri 原生包（Linux 下产出 deb，见 src-tauri/tauri.conf.json）
npm run app:build
```

如果当前环境的 `~/.cargo` 是只读的（容器 / 沙箱），把 Cargo home 指到工作区即可：

```bash
CARGO_HOME="$PWD/.cargo" npm run app:dev
```

Linux 上没有系统托盘（例如未安装 AppIndicator 扩展的 GNOME）时，仍然可以使用 HUD 上的设置图标重新打开总览；
总览窗口的关闭按钮会关闭总览，但不会退出应用——HUD 和托盘继续运行，下次可以从 HUD 的设置图标或托盘菜单重新打开。
退出请用托盘菜单的“退出 QuotaPill”。总览窗口采用按需创建：开机自启动时只加载 HUD，第一次打开总览或设置时才创建总览 WebView。

在 Wayland 桌面上，原生 Wayland 不允许客户端自己设置窗口坐标，因此会禁用吸边定位。
如果同时存在 XWayland（GNOME / KDE 的常见情况），程序会默认使用 `GDK_BACKEND=x11`，
也就是说当前版本默认借助 XWayland 运行，并非纯原生 Wayland 客户端；
需要原生 Wayland 时设置 `AI_USE_NATIVE_WAYLAND=1`，或显式设置 `GDK_BACKEND=wayland`。

### 分组任务栏（GNOME）

Debian 安装包会把 `ai-use-tray@aiuse.local` 安装到 `/usr/share/gnome-shell/extensions/`。
GNOME 50（Wayland）无法在不重启 Shell 的情况下加载新扩展，因此首次启用需要：

```bash
# 安装 0.1.22 后，确认扩展已被启用；已经启用过可跳过
gnome-extensions enable ai-use-tray@aiuse.local
# 注销并重新登录一次，让 GNOME Shell 加载扩展；随后启动 QuotaPill
```

如果登录前执行 `gnome-extensions enable` 提示未找到扩展，可以先注销并重新登录，
再在“扩展”应用中打开 **QuotaPill Tray**（或再次执行上面的命令）。
扩展启用后会读取应用写入本地缓存的状态文件并显示合并胶囊；应用检测到扩展后会自动隐藏自己的独立托盘图标，
写入状态文件与托盘扩展的 IPC 均只在本机、当前用户范围内。扩展只显示额度与触发动作，不读取任何令牌。
非 GNOME 桌面或关闭“合并为一组”时保持原来的独立托盘图标；任务栏模型选择仍然生效。

## 轻量

当前 Linux x86_64 的 release 实测：

| 项目 | 大小 / 占用 |
| --- | --- |
| Rust 可执行文件 | **7.69 MiB**（8,068,336 字节） |
| Debian 安装包（`release/QuotaPill_0.1.22_amd64.deb`） | **4.06 MiB**（4,259,462 字节，dpkg 安装后约 8.0 MiB） |
| 前端资源（含字体） | 约 1.18 MiB（JS 314 KiB / gzip 98 KiB，CSS 50 KiB / gzip 11 KiB） |
| 仅 HUD 常驻（`--autostart`，总览尚未创建） | 全部进程 **PSS 合计约 157 MiB** |
| HUD + 总览同时打开 | 全部进程 **PSS 合计约 301 MiB** |
| 空闲 CPU（HUD + 总览，WebKitGTK 软件渲染） | 初始化完成后约 **0–5%**（修复前约 107%，一个 WebKit 进程持续约 99%） |

> 内存测量环境：Linux X11 / XWayland、WebKitGTK 2.52、软件合成、演示模式、启动 9 秒后；
> PSS 合计包含主进程、WebKit WebProcess 和 NetworkProcess，共享内存页只计一次。
> 硬件合成、显示器数量、窗口大小和桌面环境都会影响结果。
>
> 作为参照，之前测试 Electron 45 时，下载的 Electron 二进制单独就约 225 MB。
> 所以 Tauri + Rust 的轻量主要体现在**安装体积和原生数据层**；
> WebKitGTK 的常驻内存仍在 150–300 MiB 这个量级，并不是几十 MB。
> 开机自启动时只加载 HUD，总览窗口会在第一次打开时按需创建；关闭总览后下次同样按需创建。
>
> AppImage 由 Tauri bundler 在构建时从 GitHub 下载 `linuxdeploy` / `AppRun`。
> 当前环境访问 GitHub 超时，所以 Linux 默认只产出 deb；网络允许时可以手动执行
> `npm run app:build -- --bundles appimage`。
>
> **v0.1.1 的性能修复**：v0.1.0 总览页里有一个无限循环的脉冲动画，并在多处使用了
> `backdrop-filter` 模糊、SVG 噪点和模糊光晕。在没有硬件 GPU 的环境（例如本机的 llvmpipe 软件渲染）下，
> 这些效果会让 WebKitGTK 的 WebProcess 持续重绘，空闲时也占满一个 CPU 核。
> v0.1.1 移除了循环动画和高开销模糊，改用纯色 / 渐变背景；并让总览窗口在关闭时真正销毁、下次打开再创建。
>
> **v0.1.2 的界面修复**：修复了总览页滚动时顶部栏一起消失的问题（根因是外层容器的
> `overflow: hidden` 截断了 `position: sticky`）；把 HUD 窗口切换为 X11 的 DOCK 类型并移除围绕
> 整个窗口的边框/阴影；HUD 拖动改为应用自己按光标坐标移动并吸附；新增托盘额度标签、菜单和进度环图标；
> HUD 通过 DOCK + STICKY 状态固定在所有工作区。
>
> **v0.1.3 的界面与托盘修复**：移除了 HUD 胶囊和详情卡的 CSS 阴影，配合 DOCK 窗口后周围不再有外圈阴影；
> 托盘图标改为带数字的圆形额度徽标（直接显示当前最紧平台的剩余百分比），因为 GNOME 顶栏通常不渲染
> AppIndicator 的文字标签；支持文字的桌面仍会显示完整额度标签，托盘菜单也保留所有已配置平台。
>
> **v0.1.4 的位置修复**：HUD 吸附到任意一边时都会停在该边的中间，不再沿用松手时的纵向/横向位置；
> 打开或关闭详情卡时在同一个布局提交中立即重新测量并收紧窗口，避免窗口失去焦点后仍保留详情卡的大尺寸，
> 造成圆环条看起来偏到屏幕上方。
>
> **v0.1.5 的托盘外观**：托盘图标改为当前最紧平台的迷你 HUD 圆环（状态色进度弧 + 平台 Logo，
> 未连接时显示 `AI`、读取全部异常时显示 `!`），并移除 `XAyatanaLabel` 文字；
> GNOME 顶栏只保留圆形小图标，不再挤出一长串“Cursor 36% · OpenCode 98% · …”标签。
> 完整额度仍在托盘菜单中逐项显示。
>
> **v0.1.6 的多平台与侧边栏控制**：GNOME/托盘改为**每个已授权平台一个圆环图标**，不再只显示最紧的平台；
> 侧边栏支持整体显示 / 隐藏、逐平台屏蔽和“默认只显示一个平台 / 完整一列”的切换（默认完整一列），
> 默认单个时点击圆环或箭头展开，失焦、Esc、再次点击箭头收起；HUD 改为相对整块显示器居中，
> 贴边留白从 12px 缩小到 3px（窗口外侧间距从约 14px 降到 4px）。
>
> **v0.1.7 的单实例保护**：接入 Tauri 单实例插件（Linux 通过会话 D-Bus 锁）。关闭总览窗口后再点启动器，
> 会复用已有实例并打开总览，不再新增 HUD、托盘图标或后台进程。旧版本实例不认识这个锁，
> 从旧版本升级时先执行一次 `pkill -x ai-use-hud` 再启动新版本。
>
> **v0.1.8 的启动体验**：窗口首屏不再等待所有平台网络请求结束。启动时先展示上次快照
> （`snapshot.json`，权限 600，不包含令牌），后台刷新完成后再更新界面和托盘图标；
> 首次没有缓存时显示“正在刷新各平台额度…”的加载界面，避免长时间只看到深色空窗。
>
> **v0.1.9 的标题栏修复**：总览窗口改为“固定标题栏 + 独立滚动内容区”，不再依赖 WebKit 的
> `position: sticky` 实现；标题栏、导航和窗口按钮不再跟随页面滚动或出现抖动。
>
> **v0.1.10 的 HUD 横向居中**：收起状态下的数值虽然不可见，但仍在每个圆环右侧占着 7px 的 flex
> `gap`，导致圆环列整体偏左、胶囊右侧留白比左侧大。现在只有悬停或打开详情时才启用该间距，
> 收起时圆环会在胶囊内左右居中；整窗的整屏居中逻辑保持不变。
>
> **v0.1.11 的胶囊圆角**：`border-radius: 999px` 在数值展开、胶囊变宽时会把圆角半径撑到约半个宽度，
> 底部圆环会被圆角切掉；现在固定为 28px，收起时仍是胶囊圆头，展开后可完整包住圆环和数值。
>
> **v0.1.12 的详情过渡**：此前点击圆环打开详情卡时，应用先移动窗口、再修改高度，GTK 会发出两次
> 窗口配置事件；居中的 HUD 会先以旧高度跳到新位置、再恢复，形成明显的上下弹跳。现在 X11 下通过
> GDK 的原子 `move_resize` 一次性完成移动和缩放，并给详情卡加上 160ms 的淡入过渡。
>
> **v0.1.13 的详情切换**：录屏逐帧发现，v0.1.12 虽然只触发一次 X11 窗口配置，但 WebKit 在新窗口
> 位置重绘前仍会短暂显示旧尺寸内容（打开时胶囊先上移约 125px 再回落，关闭时旧详情向下错位）。
> 现在打开、关闭或切换详情时，先让 HUD 画面淡出，在不可见状态完成移动与缩放，等窗口尺寸稳定后
> 再让新胶囊与详情卡淡入。真实 GNOME 录屏随后发现，仅靠 CSS 淡出仍会在 X11 resize 瞬间露出
> 未绘制的黑色矩形和旧帧，这个问题由 v0.1.14 进一步修复。
>
> **v0.1.14 的整窗过渡遮罩**：X11 resize 时，新窗口区域在 WebKit 重绘前可能整块呈纯黑；如果旧帧
> 还在淡出，还会看到旧胶囊错位。现在切换时先通过 X11 合成器透明度把整个 HUD 窗口隐藏
> （`_NET_WM_WINDOW_OPACITY`），等窗口移动 / 缩放和 WebKit 重绘完成后再恢复透明度并淡入新布局；
> Rust 侧还有 2 秒超时兜底，避免窗口因异常一直不可见。但遮罩期间 HUD 会整体消失一段时间，
> 点击后需要等待详情才出现，因此 v0.1.15 改为固定窗口方案。
>
> **v0.1.15 的固定窗口与点击穿透**：桌面端（X11 / XWayland）HUD 窗口改为固定 664×640 逻辑像素，
> 悬停展开、打开详情、关闭详情和切换平台都不再移动或缩放窗口。窗口内用 flex 把胶囊固定在屏幕边缘与
> 垂直中心，详情卡在胶囊旁直接淡入；渲染器把可见 `.hud-frame` 的矩形通过 `hud_frame_rect` 报告给 Rust，
> Rust 用 X11 input shape（`gdk_window_input_shape_combine_region`）把输入区域限制在该矩形内，透明区域
> 的鼠标事件直接穿透到下层桌面。这样既没有 WebKit 重绘造成的旧帧 / 黑块，也没有整窗消失和等待。
> 拖动、吸边、Esc / 失焦关闭保持正常；非 X11 后端保留自动尺寸 + 遮罩回退路径。
>
> **v0.1.16 的悬停收起兜底**：固定窗口改用 XShape 输入区域后，个别情况下鼠标离开胶囊时 WebKit 没有
> 派发 DOM `mouseleave`，导致悬停展开的数值栏一直保留。现在悬停期间每 60ms 通过原生窗口指针坐标校验
> 指针是否仍在胶囊矩形内（`hud_cursor_over_capsule`），不在则强制收起；窗口失焦与 HUD 整体 mouseleave
> 也会清空悬停。详情卡仍由选中状态控制，不受影响。
>
> **v0.1.17 的 GitHub Copilot 自动登录**：此前 Copilot 只读取 `github-copilot` 旧版 JSON、`gh` CLI 和
> 环境变量，但 GitHub Copilot App / Copilot CLI 在 Linux 上把 OAuth 令牌保存在系统钥匙串
> （Secret Service，属性 `service=github-copilot-app`），因此已登录 Copilot App 的桌面会显示未连接。
> 现在在原有来源之后读取该钥匙串条目并校验令牌格式，再调用官方额度接口；旧来源与手动令牌回退保持不变。
> 若仍无法自动读取，可安装并登录 `gh` CLI（`gh auth login --web`），或在设置中粘贴 OAuth 令牌 /
> 带 Copilot Requests 权限的 fine-grained PAT。
>
> **v0.1.18 的毛玻璃 HUD**：胶囊与详情卡新增可选毛玻璃质感（默认开启），由半透明深色玻璃底、
> 冷色高光、细噪点与内阴影组成；在 设置 → HUD 与刷新 → 毛玻璃 HUD 可立即关闭并恢复实色。
> 玻璃效果只改变 HUD 视觉，不改变固定窗口尺寸、输入区域或悬停 / 点击行为。
> 需要说明的是，GNOME 50 的 Mutter 不提供应用窗口背景模糊，因此玻璃会透出桌面颜色但不会模糊背景；
> 高对比度文字背景下会有轻微透字。KDE KWin 等提供背景模糊的合成器尚未接入原生模糊区域，
> 后续版本可评估。
>
> **v0.1.19 的分组任务栏与任务栏模型选择**：新增设置“在任务栏显示的模型”和“合并为一组”，
> 默认合并。随安装包新增 GNOME Shell 扩展 `QuotaPill Tray`：在顶栏把所选模型合并为一个胶囊，
> 点击展开环形额度面板（每个模型一圈进度环包住图标，下方显示百分比或余额金额与简称，
> 底部提供总览 / 刷新 / 隐藏 HUD / 退出按钮）。扩展通过本地状态文件与用户私有 Unix socket
> 与主程序同步；未启用扩展或关闭合并时自动回退到原来的独立托盘图标与文字菜单。
> 首次安装扩展后需注销并重新登录一次，GNOME 50 的 Wayland 会话无法热加载新扩展。
>
> **v0.1.20 的品牌更名**：项目由 AI Use 更名为 **QuotaPill**（额度胶囊），GitHub 仓库更名为
> `Marshall-ms1/QuotaPill`；更新 README、界面品牌、托盘提示与菜单、窗口标题、应用启动器显示名
> （`Name=QuotaPill`）以及 GNOME 扩展显示名（`QuotaPill Tray`）。为兼容已有安装，内部可执行文件
> `ai-use-hud`、Debian 包名 `ai-use`、数据目录 `com.aiuse.hud` 与扩展 UUID `ai-use-tray@aiuse.local`
> 保持不变；功能、配置和升级路径不变。界面截图已重新生成，34 个 Rust 测试、`npm run interaction`
> 与 `npm run visual` 全部通过。
>
> **v0.1.21 的 OpenCode Go 多账号**：支持同时跟踪多个 OpenCode Go 账号。默认账号仍自动读取
> `auth.json` / 环境变量或使用手动令牌；额外账号在 设置 → 平台凭据 → OpenCode Go 中逐个添加
> 并命名（最多 5 个额外账号，合计 6 个），每个账号保存独立 API Key、独立历史与独立配色。
> HUD、总览卡片、详情卡、独立托盘图标、GNOME 合并胶囊 / 环形面板都会把每个账号作为
> 独立条目显示。OpenCode 用量接口不返回账号身份，因此额外账号的区分依赖用户设置的名称；
> 同一个 Key 重复添加不会被自动识别。账号隐藏 / 任务栏选择仍按模型生效（隐藏 OpenCode 会
> 同时隐藏它的所有账号）。
>
> **v0.1.22 的 CodeBuddy 支持**：新增 CodeBuddy 平台，自动读取本机 CodeBuddy CLI 配置
> （`~/.codebuddy/settings.json` 的 API Key）、环境变量与 CodeBuddy IDE / CLI 登录态；企业账号读取
> 月度积分（总量 / 已用 / 剩余和重置时间），个人账号汇总资源包积分。支持在设置中粘贴 API Key 或
> OAuth 访问令牌；当前支持 CodeBuddy 国内版。额度接口是 CodeBuddy 控制台私有计费接口（非公开文档），
> 读取为只读，不刷新 OAuth 令牌，也不切换账号。HUD、总览、详情卡、任务栏与 GNOME 环形面板均支持
> CodeBuddy；演示模式、任务栏模型选择与隐藏平台设置同步纳入该平台。

## 隐私与安全

- **数据不出本机**：所有额度 HTTP 请求由 Rust 后端直接发往上表中的官方接口，不经过任何中转服务器。
- **凭据去向**：
  - 自动读取的登录文件与系统钥匙串只读，不写回原应用；
  - CodeBuddy 读取 `~/.codebuddy/settings.json`、环境变量或 CodeBuddy 登录态；令牌只会发送到
    `copilot.tencent.com` 与登录文件声明的 CN 计费域名，不会发送到国际站；
  - 手动令牌只写入应用配置目录的 `credentials.json`（Unix 权限 `600`），不会返回给 WebView，
    只会回传“哪些平台使用了手动令牌”的列表；
  - 页面只拿到额度快照、历史序列和设置，拿不到任何完整令牌。
- **手动令牌文件未额外加密**：安全边界是操作系统账户权限和 `600` 文件权限。
  如果你不希望令牌以明文落盘，请不要使用“手动令牌”，改用环境变量或本机自动登录。
- **历史数据**：仅保存最近 7 天的额度采样，用于消耗速率与 24 小时趋势；全部保存在本机。
- **本地快照**：保存最近一次平台额度、账号显示名和刷新时间到 `snapshot.json`（Unix 权限 `600`），
  仅用于启动时立即显示；不包含任何完整令牌或 API Key。
- **任务栏扩展与本地 IPC**：GNOME 扩展只读取应用写入的 `tray-state.json`（额度、简短标签与图标，不含令牌）
  和 `~/.cache/com.aiuse.hud` 下的启用标记；应用在 `$XDG_RUNTIME_DIR/com.aiuse.hud/ipc.sock`
  （权限 `600`）接收“打开总览 / 刷新 / 切换 HUD / 退出 / 重新同步”命令。扩展不访问网络，也不写回凭据。
- **没有遥测、没有登录、没有云同步**。

数据目录（可用环境变量 `AI_USE_HOME` 覆盖）：

- Linux：`$XDG_CONFIG_HOME/com.aiuse.hud` 或 `~/.config/com.aiuse.hud`
- macOS：`~/Library/Application Support/com.aiuse.hud`
- Windows：`%APPDATA%\com.aiuse.hud`

目录中有四个文件：`config.json`（设置）、`credentials.json`（手动令牌与额外 OpenCode 账号的 API Key、
账号名称）、`history.json`（采样历史）、`snapshot.json`（最近一次额度快照）。
额外 OpenCode 账号的 Key 与手动令牌保存在同一个权限 `600` 的 `credentials.json` 中，不会返回给页面。

任务栏扩展使用的临时状态在 `$XDG_CACHE_HOME/com.aiuse.hud/`（默认 `~/.cache/com.aiuse.hud/`）：
`tray-state.json`（额度与图标的本地状态，权限 `600`，不含令牌）与 `tray-extension.json`（扩展启用标记）。

## 开发

```bash
npm run build       # tsc 类型检查 + Vite 生产构建
npm test            # Rust 单元测试（解析器、Cursor 令牌解密等）
npm run interaction # 浏览器端交互测试：悬停、详情、拖拽吸边、抽屉
npm run visual      # 用系统 Chrome 跑浏览器预览并重拍 docs/screenshots
npm run app:build   # 生产包
node scripts/make-tray-masks.mjs # 从 src/brandPaths.ts 重新生成托盘 Logo 遮罩
```

结构：

```text
src/                         React 19 + Vite 前端（HUD / 总览 / 设置 / 演示数据）
src-tauri/src/
  providers/                 Rust 数据层：凭据读取、接口请求、响应归一化
  state.rs                  设置、凭据表、快照和历史的内存 / 文件状态
  refresh.rs                刷新调度与并发去重
  hud.rs                    HUD 尺寸、定位、拖拽后吸边
  tray.rs                   托盘菜单、多平台圆环图标、扩展状态与图标 PNG 生成
  ipc.rs                    给 GNOME 托盘扩展用的本机 Unix socket 命令接口
  history.rs                7 天采样历史
  lib.rs                    Tauri 命令、窗口、托盘事件与平台窗口配置
  main.rs                   入口（含 Linux XWayland 默认策略）
gnome-extension/            GNOME Shell 扩展源码（合并胶囊 + 环形额度面板）
  ai-use-tray@aiuse.local/  打包进 deb 到 /usr/share/gnome-shell/extensions/
src-tauri/tauri.conf.json   窗口、CSP、打包配置（含扩展文件安装映射）
docs/screenshots/           浏览器预览和真实 Tauri HUD / GNOME 顶栏截图
```

### 额度计算说明

- 主要窗口用于圆环：Claude 取 5 小时，Codex 取 primary，Cursor 取 Included，Copilot 优先 Premium 请求，
  OpenCode Go 取 5 小时 rolling，DeepSeek 显示余额，CodeBuddy 显示月度积分 / 资源包积分。
  CodeBuddy 企业账号的 `credit` 是已用量，`limitNum` 是月度总量，剩余 = 总量 - 已用；
  个人账号汇总各资源包的周期剩余与总量。
- 消耗速率来自最近最多 6 小时的历史采样；遇到额度重置（已用值下降）或余额充值（余额上升）会切断区间。
  刚装好、历史不足时显示“速率积累中”，不会用猜测值填充。
- “预计耗尽”会把 ETA 与重置时间比较；ETA 晚于重置时间时显示“重置前不会耗尽”。
- 余额类接口没有百分比，因此圆环显示为满环，悬停和详情卡显示货币金额。

### 测试与验证

- `cargo test`：49 个 Rust 单元测试，覆盖各平台响应解析、GitHub 令牌格式识别、Cursor 加密存储解密，
  任务栏模型筛选、分组状态与 PNG 图标编码、扩展标记校验，OpenCode 账号 ID 映射 / 标签与配色、
  账号凭据持久化、数量上限、默认账号保护、历史清理与多账号托盘状态，以及 CodeBuddy 企业 / 个人
  额度解析、UTC+8 重置时间、登录态读取与令牌类型识别。
- `npm run build`：TypeScript 严格检查 + Vite 生产构建。
- 浏览器端通过 Playwright（系统 Chrome）实际渲染并截图，覆盖 HUD 悬停、详情卡、总览、详情抽屉和设置各页；
  `npm run interaction` 还会断言顶部栏滚动后仍固定在视口顶部、悬停亮出数值、点击打开详情、
  拖到左侧自动吸附并垂直居中、详情抽屉高度、平台屏蔽、默认单个平台时点击展开 / 收起，
  多 OpenCode 账号卡片、设置中的额外账号与添加面板、CodeBuddy 卡片与凭据设置，以及任务栏模型屏蔽与
  “合并为一组”开关的持久化等交互。
  交互测试还会把 `.dashboard-scroll` 滚动 900px 后断言标题栏仍在窗口顶部。
  同时断言收起状态下圆环中心与 HUD 胶囊中心对齐。
- 桌面端在 Linux X11 / XWayland 下实机验证了真实 Tauri 窗口：透明 HUD、悬停展开、点击详情、
  窗口自适应尺寸、移动到顶部自动吸附并切换横向布局。
- v0.1.2 在虚拟 X11 显示环境中通过真实指针事件复测了 HUD 悬停、详情开合、拖动吸附；
  通过窗口属性确认 HUD 为 `_NET_WM_WINDOW_TYPE_DOCK` 且带 `_NET_WM_STATE_STICKY`；
  通过 D-Bus StatusNotifierItem 确认托盘标签实时显示已配置平台的额度。
- v0.1.3 重新捕获 HUD 的透明窗口缓冲区并合成到背景，确认胶囊外没有残留阴影；
  通过生成的托盘图标文件与 D-Bus 属性确认数字徽标和额度标签都在更新。
- v0.1.4 在虚拟 X11 显示环境中把 HUD 拖到屏幕边缘，确认窗口吸附后位于工作区几何中心；
  并在详情卡打开、焦点切到其他窗口后查询窗口尺寸，确认失焦关闭详情时大窗口会立即收紧为胶囊尺寸。
- v0.1.5 用同一套 Rust 图标代码导出六种平台 Logo、进度弧以及异常 / 演示 / 未连接回退并逐一检查；
  同时在真实 GNOME 会话中短暂启动一个隐藏 HUD 的临时实例，确认托盘项仍注册、
  `XAyatanaLabel` 为空（顶栏只显示图标），并检查运行时生成的 64×64 PNG 图标。
- v0.1.6 在真实 GNOME 会话中用临时实例确认：已授权的 Codex、Cursor、OpenCode 分别注册了独立托盘图标
  （都保持 `XAyatanaLabel` 为空），旧的单个占位图标自动退出显示；同时确认新 HUD 窗口在这台
  3120×2080 显示器上位于 y=742、高 596，垂直中心为 1040（整屏中心），左侧贴边空隙为 8 个物理像素。
- v0.1.7 用真实 D-Bus 会话验证单实例：首个隐藏 HUD 的实例启动后只有一组托盘项；第二次启动的进程
  自动退出，并由首个实例打开总览窗口，托盘项数量不增加；带 `--autostart` 的重复启动也不会弹出总览窗口。
- v0.1.8 用虚拟 X11 验证首屏：存在 `snapshot.json` 时，窗口在 2.5 秒内直接显示缓存中的 Cursor / OpenCode
  额度并继续后台刷新；没有缓存时显示加载界面，不再出现全黑空窗。`snapshot.json` 的读写往返也有单元测试覆盖。
- v0.1.9 在真实 Tauri X11 窗口中用滚轮把总览内容滚动约 20 次：顶部栏区域的截图像素与滚动前完全一致，
  而下方内容区发生滚动；浏览器交互测试也断言 `.dashboard-scroll` 滚动后标题栏仍固定在窗口顶部。
- v0.1.10 在虚拟 X11 中捕获真实 Tauri HUD：收起态窗口为 62×298（2 倍屏下 124×596），圆环水平中心与
  胶囊中心一致；修改前窗口宽 69、圆环列偏左 3.5 逻辑像素。
- v0.1.11 在浏览器测试中打开悬停/数值展开状态，确认胶囊圆角保持 28px、圆环不再被底部圆角切掉；
  测试同时覆盖收起态的水平居中和展开态的圆角半径。
- v0.1.12 在虚拟 X11 中用 `xev` 监听真实 Tauri HUD 的窗口结构事件：修改前打开详情会收到两次
  `ConfigureNotify`（先带着旧高度移到新位置，再改变尺寸），修改后打开与关闭都只收到一次最终几何事件。
  1 倍屏下开关分别为 `(1,226) 503×549` / `(1,351) 121×298`，2 倍屏下为 `(2,152) 1006×1098` /
  `(2,402) 242×596`；前后截图中胶囊的屏幕纵向位置只差约 1 个物理像素。同步复测了拖动吸附与横向布局切换。
- v0.1.13 逐帧复核了用户 60fps 录屏（141 帧）：打开时 1.24s 的帧胶囊上移、1.28s 被裁切、1.32s 详情
  仍在半透明淡入；关闭时 7.61s 的帧旧内容向下错位。X11 只收到一次 `ConfigureNotify`，说明问题来自
  WebKit 旧缓冲区滞后于窗口尺寸变化。在 Xvfb + xcompmgr 合成器下以 60fps 重录：旧画面在几何变化前
  已完全淡出，移动期间画面为空；但该虚拟环境没有复现真实 GNOME 在 X11 resize 时的黑色未绘制区域。
- v0.1.14 逐帧复核了用户 16:06:50 的 60fps 录屏（74 帧）：0.48–0.52s 在新窗口区域出现纯黑矩形，
  2.23s 仍有一帧旧胶囊出现在新窗口顶部。现在几何变化前先调用 `gdk_window_set_opacity(0)` 隐藏整窗，
  resize 后等待 WebKit 重绘再恢复透明度并淡入；在 Xvfb + xcompmgr 60fps 抓帧中，切换期间只出现
  旧画面淡出 → 整窗透明（移动缩放） → 新布局淡入，未出现黑块或错位胶囊；Esc 关闭后
  `_NET_WM_WINDOW_OPACITY` 已清除、HUD 正常恢复。窗口透明度命令另外用独立 GTK 窗口在 xcompmgr 下
  验证：透明度 0 时整窗完全消失，设为 1 后恢复。
  该方案随后被用户反馈点击后整窗会消失约 1 秒，v0.1.15 已改为固定窗口。
- v0.1.15 在 Xvfb + xcompmgr 下用真实 Tauri 窗口验证固定窗口方案（1x 与 `GDK_SCALE=2`）：
  点击圆环、打开或关闭详情期间窗口几何始终保持 `664×640`（2x 下为 `1328×1280`），位置不变；
  60fps 逐帧抓取中胶囊始终可见，详情在固定窗口内淡入，没有空白帧、黑块或旧帧错位。
  透明区点击会穿透到下层测试窗口，详情打开后点击详情区域由 HUD 接收；聚焦 HUD 后点击透明区可失焦关闭详情，
  Esc 关闭正常。固定窗口下拖动到顶部后吸附为 `(468,1,664,640)` 并切换横向布局，透明区穿透仍然正常；
  2x 下透明区点击、详情区点击和输入区域坐标也全部通过。`npm run interaction`、`npm run visual` 与
  29 个 Rust 测试全部通过。
- v0.1.16 在 Xvfb + xcompmgr 下验证 1x 与 `GDK_SCALE=2` 的悬停收起：指针停在圆环或展开后的值区域时，
  原生指针探测持续返回 `inside=true`，胶囊保持展开、不会误收起；指针移到胶囊右侧透明区或远处后，
  数值栏立即收起。1x 下记录到指针探测返回 `inside=false` 并触发收起，说明 DOM `mouseleave` 缺失时
  兜底路径有效；`npm run interaction`、`npm run visual` 与 29 个 Rust 测试全部通过。
- v0.1.17 在本机用应用自身的 `copilot::fetch` 做端到端验证：自动从系统钥匙串读取 Copilot App / CLI 的
  GitHub OAuth 令牌，请求 `GET https://api.github.com/copilot_internal/user` 返回 HTTP 200，来源显示
  “GitHub Copilot 本机登录”，并解析出 Premium 额度（1500 次中剩余 20.2%）；原始响应还包含 `chat` 与
  `completions`，当前账号为不限量所以界面不单列。30 个 Rust 测试、`npm run interaction` 与
  `npm run visual` 全部通过；测试过程未输出或保存令牌。
- v0.1.18 在 Xvfb 下用最小 X11 合成管理器运行真实 Tauri 窗口，验证毛玻璃 HUD：分别在深色终端和浅色文档
  背景上检查透明胶囊、悬停展开与详情卡；窗口几何保持 `664×640`，玻璃开关关闭后恢复实色，旧配置缺少
  `hudGlass` 时默认开启。`npm run interaction` 新增了默认毛玻璃与关闭毛玻璃的断言，`npm run visual` 与
  30 个 Rust 测试全部通过。测试截图见上方「毛玻璃 HUD」。
- v0.1.19 在隔离的 headless GNOME 50 Shell 中加载真实的 `ai-use-tray@aiuse.local` 扩展并截屏验证：
  6 个模型在顶栏合并为一个胶囊，展开后为 3×2 环形额度面板；另验证了 3 个模型（含读取异常）、
  全部隐藏时的 `QuotaPill` 兜底、深色 / 浅色两种主题，以及扩展启用 / 停用时通过本地 socket 发送
  `tray-sync`；运行中原子更新状态文件后面板数值即时刷新（9% → 55%），把 `grouped` 改为
  `false` 后胶囊与面板自动隐藏。真实 Tauri 进程验证了扩展标记识别、`tray-state.json` 生成（`600` 权限）与
  `open / refresh / toggle-hud / tray-sync / quit` 的 IPC 行为；交互测试新增任务栏设置断言。
  34 个 Rust 测试、`npm run interaction` 与 `npm run visual` 全部通过。
- v0.1.21 用真实的 OpenCode Go 接口验证多账号：默认账号自动读取本机 `auth.json`，额外账号使用
  手动 API Key；第二个账号成功读取三段额度并独立显示名称（`OpenCode Go · 备用账号` / 重命名后的
  `OpenCode Go · 工作号`），无效 Key 账号显示 401 读取异常，删除后配置与历史一起清理，重启后状态正确恢复。
  真实 Tauri 窗口中验证了多账号仪表盘、设置页“添加并验证 / 保存账号 / 删除账号”以及独立托盘图标与
  分组状态文件；浏览器交互测试新增多 OpenCode 账号卡片、设置账号列表与添加面板断言。
  42 个 Rust 测试、`npm run interaction` 与 `npm run visual` 全部通过；测试过程未输出或保存令牌。
- v0.1.22 用本机 CodeBuddy CLI 的真实凭据验证：自动从 `~/.codebuddy/settings.json` 读取 API Key，
  `GET https://copilot.tencent.com/v2/accounts` 识别当前活跃的企业账号，再调用
  `POST https://www.codebuddy.cn/v2/billing/meter/get-enterprise-user-usage`；接口返回的
  `credit`（已用）、`limitNum`（总量）与 `cycleResetTime` 被正确映射为剩余比例、已用 / 总量和
  重置倒计时，且与直接调用接口的计算结果一致。真实 Tauri 进程（隔离的 Xvfb + 私有 D-Bus
  会话）中验证了 CodeBuddy 总览卡片（企业版、已用 / 总量 credits 与剩余百分比）、侧边 HUD 圆环、
  `snapshot.json`，以及分组托盘状态文件中的 `shortName=CodeBuddy`、正确百分比与紫色托盘
  图标；浏览器交互测试新增 CodeBuddy 卡片、详情抽屉与凭据设置断言，并生成 CodeBuddy 卡片与
  设置截图。企业额度接口为真实请求验证；个人资源包路径按控制台字段实现并
  由单元测试覆盖（本机当前活跃账号为企业账号，未做真实个人账号请求）。本机 CodeBuddy CLI 当前使用
  API Key，因此真机验证覆盖的是 API Key 路径；OAuth 访问令牌路径按官方客户端请求头实现，
  未在本机单独真机验证。
  49 个 Rust 测试、`npm run interaction` 与 `npm run visual` 全部通过；测试过程未输出或保存令牌。

## 已知限制

- **只读登录，不刷新令牌**：本工具不会替你调用 OAuth 刷新流程，也不会写回 Claude Code / Codex / Cursor /
  CodeBuddy 的登录文件。令牌过期时，打开对应 CLI 重新登录即可。
- **网络可达性**：Codex 的 `chatgpt.com` 与 Claude 的用量接口在部分网络环境不可达。
  从终端启动时可以通过 `HTTPS_PROXY` / `HTTP_PROXY` 为 Rust 请求配置代理。
- **速率是估计值**：依赖本机历史；历史不足、长时间未运行或额度刚重置时会显示“积累中 / 不耗尽”。
- **Copilot 登录与令牌**：自动读取 GitHub Copilot App / CLI（Linux 系统钥匙串）、GitHub CLI 与旧版
  `github-copilot` 登录；`copilot_internal/user` 需要对应 GitHub 账号的 Copilot 权限。手动令牌请用
  OAuth 令牌或带 **Copilot Requests** 权限的 fine-grained PAT；classic PAT（`ghp_`）可能被 Copilot
  接口拒绝。没有权限时卡片会给出读取异常提示，而不是伪造数据。
- **OpenCode Go 多账号**：默认账号继续读取本机 `auth.json` / 环境变量或手动令牌；额外账号必须手动
  填写各自的 API Key，最多 5 个（合计 6 个）。OpenCode 用量接口不返回账号身份信息，无法自动识别
  同一账号重复添加；HUD / 任务栏的“隐藏平台 / 显示模型”按模型生效，隐藏 OpenCode 会隐藏全部账号。
  删除额外账号会同时删除该账号的本地历史，重新添加同一编号账号不会恢复旧曲线。
- **CodeBuddy**：当前支持 CodeBuddy 国内版（`codebuddy.cn` / `copilot.tencent.com`）。自动读取本机
  CodeBuddy CLI 配置、环境变量或 CLI / IDE 登录态；企业账号显示当前活跃的企业月度积分，个人账号
  汇总资源包积分。企业接口的 `credit` 是已用量，剩余 = `limitNum - credit`。额度接口为控制台私有
  计费接口，非公开文档，可能随官方客户端更新而变化；读取为只读，不刷新 OAuth 访问令牌，也不切换
  CodeBuddy 账号。同一账号同时存在企业版与个人版时，只显示 `lastLogin` 指定的当前活跃账号。
  国际版 WorkBuddy（`workbuddy.ai` / `codebuddy.ai`）暂不支持；自动读取的登录态若声明了非国内域名会被跳过。
  手动粘贴的令牌无法判断所属站点，会发往国内接口，请勿粘贴国际站令牌。
- **macOS / Windows**：核心逻辑按跨平台方式编写，但本次只在 Linux 上完成了构建与实机验证；
  Cursor 加密令牌的自动解锁仅 Linux 支持。其余平台如遇路径或打包问题，欢迎提 issue。
- **Wayland 原生会话**：若没有 XWayland，窗口绝对定位和吸边可能被合成器忽略。
- **HUD 固定窗口**：Linux 默认的 X11 / XWayland 路径使用固定 664×640 窗口与 X11 input shape 点击穿透；
  显式启用 `AI_USE_NATIVE_WAYLAND=1` 等非 X11 后端时回退到自动尺寸 + 遮罩过渡路径。
- **毛玻璃与背景模糊**：毛玻璃 HUD 使用半透明深色玻璃底、高光、细噪点和内阴影，透出桌面颜色；
  GNOME 50 的 Mutter 不提供应用窗口背景模糊，因此透出的背景不会模糊，高对比度文字背景下可能有
  轻微透字。可在 设置 → HUD 与刷新 → 毛玻璃 HUD 关闭并恢复实色。KDE KWin 等合成器的原生模糊区域
  尚未接入。
- **GNOME 托盘**：独立托盘图标需要 AppIndicator / StatusNotifier 支持（通常是一个 GNOME 扩展）；
  分组胶囊与环形面板需要随包提供的 `QuotaPill Tray` 扩展（GNOME 48–50，已在 GNOME 50.1 验证）。
  首次安装后需注销并重新登录一次，否则会自动回退到独立托盘图标；扩展不适用于 KDE 等其他桌面。
  分组只合并 QuotaPill 自己的模型图标，其他应用的托盘图标仍由各自应用显示。
  如果日志中出现 `Failed to acquire org.kde.StatusNotifierWatcher`，说明旧的
  `indicator-application` 服务正在和 GNOME 的 AppIndicator 扩展争抢同一个托盘总线名；
  新注册的托盘图标（包括本应用）可能不会出现在顶栏。可以先确认：

  ```bash
  journalctl --user -b --grep='Failed to acquire org.kde.StatusNotifierWatcher'
  ```

  如有输出，让旧服务在下次登录时不再启动，并让当前会话切回 GNOME 的托盘扩展，然后重新启动应用：

  ```bash
  mkdir -p ~/.config/autostart
  cp /etc/xdg/autostart/indicator-application.desktop ~/.config/autostart/
  printf '\nHidden=true\nX-GNOME-Autostart-enabled=false\n' >> ~/.config/autostart/indicator-application.desktop
  pkill -f '^/usr/lib/x86_64-linux-gnu/indicator-application/indicator-application-service' || true
  gnome-extensions disable ubuntu-appindicators@ubuntu.com
  sleep 1
  gnome-extensions enable ubuntu-appindicators@ubuntu.com
  ```

  不需要卸载任何系统包；这只影响旧的 `indicator-application` 托盘服务。若不想立即重载扩展，
  也可以在执行前三行后注销并重新登录。
- 这是 v0.1.22：新增 **CodeBuddy** 平台（自动读取本机 CLI / IDE 登录，显示企业月度积分或个人资源包积分，
  支持手动 API Key / 访问令牌）。目前 Claude Code / Codex / Cursor / GitHub Copilot / DeepSeek / CodeBuddy
  各支持一个账号；**OpenCode Go 支持多账号**（默认账号 + 最多 5 个额外账号，各自 API Key 与名称），
  每个账号在 HUD、总览、详情卡、任务栏与 GNOME 环形面板中独立显示。本版新增 CodeBuddy 品牌图标、
  托盘遮罩、真实额度读取、演示数据、凭据设置、交互断言与截图。
  同时保留 v0.1.21 的 OpenCode 账号管理界面、账号级凭据与历史隔离，以及 v0.1.20 的 QuotaPill 品牌与启动器、
  v0.1.19 的任务栏模型选择、合并胶囊与环形额度面板、v0.1.18 的毛玻璃 HUD、v0.1.17 的 Copilot
  系统钥匙串自动登录与令牌回退、v0.1.16 的悬停收起兜底、v0.1.15 的固定窗口与点击穿透
  （点击打开、关闭或切换详情不再移动、缩放或隐藏窗口）、v0.1.12 的原子窗口几何、v0.1.11 的胶囊圆角、
  v0.1.10 的圆环水平居中和 v0.1.13–14 的回退过渡修复。固定标题栏 + 独立滚动区、启动快照、单实例保护、
  多平台托盘、侧边栏显示控制、单平台 / 整列模式、整屏居中和 v0.1.1 的软件渲染性能修复继续保留。

## 参考与许可

- 视觉方向参考了用户提供的 [Agent HUD 小红书视频](https://xhslink.com/o/6d3VdYHFMOd) 及其开源项目
  [jazzenchen/agent-hud-open](https://github.com/jazzenchen/agent-hud-open)：屏幕边缘圆环条、悬停展开数值、点击查看详情。
  本项目为独立实现，未复制该项目代码。
- 除 CodeBuddy 外，平台品牌图形来自 [Simple Icons](https://simpleicons.org/)（CC0 1.0）；OpenAI 图形取自 Simple Icons 11.15.0。
- CodeBuddy 图形取自 CodeBuddy 官方客户端资源（`@tencent-ai/codebuddy-code` 的 PWA 图标），仅用于标识对应平台。
- CodeBuddy 额度接口与字段参考了社区公开研究：[ClaudeBar](https://github.com/tddworks/ClaudeBar/blob/main/docs/providers/codebuddy/design.md)、[modelmux](https://github.com/bluechonk/modelmux/blob/main/docs/channels/codebuddycn/PROTOCOL.md)；该接口是腾讯控制台私有计费接口，并非官方公开 API。
- 界面字体为 [Inter](https://rsms.me/inter/)（SIL Open Font License 1.1），通过 `@fontsource-variable/inter` 打包。
- 图标由 `scripts/make-icon.py` 使用 Pillow 生成。
