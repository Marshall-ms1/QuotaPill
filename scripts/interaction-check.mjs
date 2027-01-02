import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import path from 'node:path'
import process from 'node:process'
import { fileURLToPath } from 'node:url'

import { chromium } from 'playwright-core'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const port = 4173
const url = `http://127.0.0.1:${port}/`

async function waitForServer() {
  for (let attempt = 0; attempt < 80; attempt += 1) {
    try {
      const response = await fetch(url)
      if (response.ok) return
    } catch {
      // Still starting.
    }
    await new Promise((resolve) => setTimeout(resolve, 250))
  }
  throw new Error(`preview server did not start on ${url}`)
}

const server = spawn(
  path.join(root, 'node_modules', '.bin', 'vite'),
  ['preview', '--host', '127.0.0.1', '--port', String(port), '--strictPort'],
  { cwd: root, stdio: 'pipe' },
)

let browser
try {
  await waitForServer()
  browser = await chromium.launch({
    executablePath: process.env.CHROME_PATH || '/usr/bin/google-chrome',
    headless: true,
    args: ['--no-sandbox', '--disable-dev-shm-usage'],
  })
  const context = await browser.newContext({ viewport: { width: 1440, height: 1000 }, locale: 'zh-CN' })
  const page = await context.newPage()
  await page.goto(url, { waitUntil: 'networkidle' })
  await page.evaluate(() => window.localStorage.clear())
  await page.reload({ waitUntil: 'networkidle' })
  await page.waitForSelector('.hud-floating .hud-item')
  await page.waitForTimeout(500)

  assert.equal(
    await page.locator('.provider-card[data-provider="opencode-go"]').count(),
    1,
    'the dashboard should show the default OpenCode account',
  )
  assert.equal(
    await page.locator('.provider-card[data-provider="opencode-go-2"]').count(),
    1,
    'the dashboard should show the second OpenCode account as its own card',
  )
  assert.equal(
    await page.locator('.provider-card[data-provider="codebuddy"]').count(),
    1,
    'the dashboard should show the CodeBuddy card',
  )

  assert.equal(
    await page.locator('.hud-floating .hud-frame.is-glass').count(),
    1,
    'the HUD should use the glass treatment by default',
  )

  const capsuleBox = await page.locator('.hud-floating .hud-capsule').boundingBox()
  const ringBox = await page.locator('.hud-floating .hud-item .ring').first().boundingBox()
  assert(
    capsuleBox &&
      ringBox &&
      Math.abs(ringBox.x + ringBox.width / 2 - (capsuleBox.x + capsuleBox.width / 2)) < 1,
    'collapsed rings should be horizontally centered in the capsule',
  )

  const scrollTop = await page.locator('.dashboard-scroll').evaluate((node) => {
    node.scrollTo(0, 900)
    return node.scrollTop
  })
  assert(scrollTop > 0, 'the dashboard content should scroll inside its own viewport')
  await page.waitForTimeout(250)
  const titlebarTop = await page.locator('.titlebar').evaluate((node) => node.getBoundingClientRect().top)
  assert(Math.abs(titlebarTop) < 1, 'the title bar should stay pinned while the page scrolls')
  await page.locator('.dashboard-scroll').evaluate((node) => node.scrollTo(0, 0))
  await page.waitForTimeout(200)

  const firstItem = page.locator('.hud-floating .hud-item').first()
  await firstItem.hover()
  await page.waitForTimeout(350)
  assert.equal(
    await firstItem.locator('.hud-value').evaluate((node) => getComputedStyle(node).opacity),
    '1',
    'hovering a ring should reveal its value',
  )
  const expandedRadius = await page
    .locator('.hud-floating .hud-capsule')
    .evaluate((node) => parseFloat(getComputedStyle(node).borderTopLeftRadius))
  assert(
    expandedRadius <= 32,
    `expanded capsule should keep a compact corner radius (got ${expandedRadius}px)`,
  )

  await firstItem.click()
  await page.waitForSelector('.hud-detail')
  assert.equal(await page.locator('.hud-detail').count(), 1)
  await page.keyboard.press('Escape')
  await page.waitForTimeout(250)
  assert.equal(await page.locator('.hud-detail').count(), 0)

  const grip = await page.locator('.hud-floating .hud-grip').boundingBox()
  assert(grip, 'HUD grip should be visible')
  await page.mouse.move(grip.x + grip.width / 2, grip.y + grip.height / 2)
  await page.mouse.down()
  await page.mouse.move(64, 520, { steps: 14 })
  await page.mouse.up()
  await page.waitForTimeout(500)

  const settings = JSON.parse(
    await page.evaluate(() => window.localStorage.getItem('ai-use-local-settings-v1')),
  )
  assert.equal(settings.hudEdge, 'left', 'dragging the HUD to the left should snap and persist')
  assert.equal(await page.locator('.dock-current').textContent(), '左侧')
  const hudRect = await page.locator('.hud-floating .hud-frame').boundingBox()
  assert(hudRect && hudRect.x < 40, 'HUD should dock near the left edge after the drag')
  const hudCenterY = hudRect.y + hudRect.height / 2
  assert(
    Math.abs(hudCenterY - 500) < 2,
    `HUD should be vertically centered after snapping to the left edge (center y=${hudCenterY})`,
  )

  await page.locator('.provider-card[data-provider="cursor"]').click()
  await page.waitForSelector('.provider-drawer')
  assert(await page.locator('.provider-drawer').evaluate((node) => node.getBoundingClientRect().height < 900))
  await page.keyboard.press('Escape')
  await page.waitForTimeout(250)

  await page.locator('.provider-card[data-provider="codebuddy"]').click()
  await page.waitForSelector('.provider-drawer')
  const codebuddyDrawer = await page.locator('.provider-drawer').innerText()
  assert(codebuddyDrawer.includes('CodeBuddy'), 'the CodeBuddy detail drawer should show its name')
  assert(
    codebuddyDrawer.includes('月度积分'),
    'the CodeBuddy detail drawer should show its monthly credits window',
  )
  await page.keyboard.press('Escape')
  await page.waitForTimeout(250)

  await page.evaluate(() => {
    const key = 'ai-use-local-settings-v1'
    const stored = JSON.parse(window.localStorage.getItem(key))
    window.localStorage.setItem(
      key,
      JSON.stringify({
        ...stored,
        hudCompact: true,
        hudFocusProvider: 'cursor',
        hudHiddenProviders: ['claude', 'codex', 'copilot', 'deepseek', 'codebuddy'],
        showDisconnected: false,
        hudGlass: false,
      }),
    )
  })
  await page.reload({ waitUntil: 'networkidle' })
  await page.waitForSelector('.hud-floating .hud-item')
  await page.waitForTimeout(400)
  assert.equal(
    await page.locator('.hud-floating .hud-frame.is-glass').count(),
    0,
    'turning hudGlass off should remove the glass treatment',
  )
  assert.equal(
    await page.locator('.hud-floating .hud-item').count(),
    1,
    'masked and compact HUD should start with a single ring',
  )
  assert.equal(await page.locator('.hud-floating .hud-expand').count(), 1)

  await page.locator('.hud-floating .hud-item').first().click()
  await page.waitForTimeout(250)
  assert.equal(
    await page.locator('.hud-floating .hud-item').count(),
    3,
    'clicking the compact ring should reveal the full provider column',
  )
  assert.equal(await page.locator('.hud-detail').count(), 0)

  await page.locator('.hud-floating .hud-item').first().click()
  await page.waitForSelector('.hud-detail')
  await page.keyboard.press('Escape')
  await page.waitForTimeout(250)
  assert.equal(await page.locator('.hud-floating .hud-item').count(), 1)

  await page.locator('.hud-floating .hud-item').first().click()
  await page.waitForTimeout(200)
  await page.locator('.hud-floating .hud-expand').click()
  await page.waitForTimeout(200)
  assert.equal(
    await page.locator('.hud-floating .hud-item').count(),
    1,
    'the expand control should also collapse the column',
  )

  // Taskbar model selection and grouped-mode settings persist in the preview.
  await page.locator('.titlebar-tab', { hasText: '凭据与设置' }).click()
  await page.waitForSelector('.settings-modal')
  assert.equal(
    await page.locator('#cred-opencode-go-2').count(),
    1,
    'settings should list extra OpenCode accounts individually',
  )
  assert.equal(
    await page.locator('#cred-codebuddy').count(),
    1,
    'settings should list CodeBuddy credentials',
  )
  await page.locator('#cred-codebuddy .cred-summary').click()
  await page.waitForTimeout(250)
  assert.equal(
    await page.locator('#token-codebuddy').count(),
    1,
    'CodeBuddy credentials should expose a manual token field',
  )
  await page.locator('#cred-codebuddy .cred-summary').click()
  await page.waitForTimeout(150)
  await page.locator('#cred-opencode-go .cred-summary').click()
  await page.waitForTimeout(250)
  assert.equal(
    await page.locator('#cred-opencode-go-add').count(),
    1,
    'settings should offer an add-account panel for OpenCode',
  )
  await page.locator('#cred-opencode-go-2 .cred-summary').click()
  await page.waitForTimeout(250)
  assert.equal(
    await page.locator('#label-opencode-go-2').inputValue(),
    '备用账号',
    'the extra OpenCode account should expose its saved label',
  )
  await page.locator('#cred-opencode-go-2 .cred-summary').click()
  await page.waitForTimeout(150)
  await page.locator('.modal-tabs button').nth(1).click()
  await page.waitForTimeout(250)
  const trayRow = page.locator('.pref-row', { hasText: '在任务栏显示的模型' })
  assert.equal(
    await trayRow.locator('.provider-pills button').count(),
    7,
    'taskbar settings should list every model',
  )
  await trayRow.locator('button', { hasText: 'Copilot' }).click()
  await page.waitForTimeout(250)
  let storedTray = JSON.parse(
    await page.evaluate(() => window.localStorage.getItem('ai-use-local-settings-v1')),
  )
  assert.deepEqual(
    storedTray.trayHiddenProviders,
    ['copilot'],
    'hiding a model from the taskbar should persist',
  )

  const groupToggle = page
    .locator('.pref-row', { hasText: '合并为一组' })
    .getByRole('switch', { name: '合并为一组' })
  assert.equal(await groupToggle.getAttribute('aria-checked'), 'true')
  await groupToggle.click()
  await page.waitForTimeout(250)
  storedTray = JSON.parse(
    await page.evaluate(() => window.localStorage.getItem('ai-use-local-settings-v1')),
  )
  assert.equal(storedTray.trayGrouped, false, 'grouping should turn off and persist')
  await groupToggle.click()
  await page.waitForTimeout(250)
  storedTray = JSON.parse(
    await page.evaluate(() => window.localStorage.getItem('ai-use-local-settings-v1')),
  )
  assert.equal(storedTray.trayGrouped, true, 'grouping should turn back on')

  console.log(
    'interaction check passed: hover, detail, drag-snap center, drawer, compact column, provider mask, OpenCode accounts, CodeBuddy, taskbar settings',
  )
} catch (error) {
  console.error(error)
  process.exitCode = 1
} finally {
  await browser?.close()
  server.kill('SIGTERM')
}
