import { spawn } from 'node:child_process'
import { mkdir } from 'node:fs/promises'
import path from 'node:path'
import process from 'node:process'
import { fileURLToPath } from 'node:url'

import { chromium } from 'playwright-core'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const outDir = path.join(root, 'docs', 'screenshots')
const port = 4173
const url = `http://127.0.0.1:${port}/`

async function waitForServer() {
  for (let attempt = 0; attempt < 80; attempt += 1) {
    try {
      const response = await fetch(url)
      if (response.ok) return
    } catch {
      // Vite is still starting.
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
server.stderr.on('data', (chunk) => process.stderr.write(chunk))

let browser
try {
  await mkdir(outDir, { recursive: true })
  await waitForServer()

  browser = await chromium.launch({
    executablePath: process.env.CHROME_PATH || '/usr/bin/google-chrome',
    headless: true,
    args: ['--no-sandbox', '--disable-dev-shm-usage', '--force-color-profile=srgb'],
  })
  const context = await browser.newContext({
    viewport: { width: 1440, height: 1000 },
    deviceScaleFactor: 1,
    colorScheme: 'dark',
    locale: 'zh-CN',
  })
  const page = await context.newPage()
  const problems = []
  page.on('pageerror', (error) => problems.push(`pageerror: ${error.message}`))
  page.on('console', (message) => {
    if (message.type() === 'error') problems.push(`console: ${message.text()}`)
  })

  await page.goto(url, { waitUntil: 'networkidle' })
  await page.waitForSelector('.provider-card')
  await page.evaluate(() => window.localStorage.clear())
  await page.reload({ waitUntil: 'networkidle' })
  await page.waitForSelector('.hud-floating .hud-item')
  await page.waitForTimeout(650)

  await page.screenshot({ path: path.join(outDir, 'dashboard.png') })
  await page.evaluate(() => document.querySelector('.dashboard-shell')?.classList.add('is-exporting'))
  await page.screenshot({ path: path.join(outDir, 'dashboard-full.png'), fullPage: true })
  await page.evaluate(() => document.querySelector('.dashboard-shell')?.classList.remove('is-exporting'))

  const codebuddyCard = page.locator('.provider-card[data-provider="codebuddy"]')
  await codebuddyCard.scrollIntoViewIfNeeded()
  await page.waitForTimeout(300)
  await codebuddyCard.screenshot({ path: path.join(outDir, 'codebuddy-card.png') })
  await page.locator('.dashboard-scroll').evaluate((node) => node.scrollTo(0, 0))
  await page.waitForTimeout(250)

  const hudItems = page.locator('.hud-floating .hud-item')
  await hudItems.nth(0).hover()
  await page.waitForTimeout(450)
  await page.screenshot({ path: path.join(outDir, 'hud-hover.png') })

  await hudItems.nth(0).click()
  await page.waitForSelector('.hud-detail')
  await page.waitForTimeout(500)
  await page.screenshot({ path: path.join(outDir, 'hud-detail.png') })
  await page.keyboard.press('Escape')
  await page.waitForTimeout(300)

  await page.locator('.dock-segment button').nth(2).click()
  await page.waitForTimeout(450)
  await page.screenshot({ path: path.join(outDir, 'hud-top.png') })

  await page.locator('.dock-segment button').nth(1).click()
  await page.waitForTimeout(350)
  await page.locator('.provider-card[data-provider="cursor"]').click()
  await page.waitForSelector('.provider-drawer')
  await page.waitForTimeout(550)
  await page.screenshot({ path: path.join(outDir, 'provider-drawer.png') })
  await page.keyboard.press('Escape')
  await page.waitForTimeout(300)

  await page.locator('.titlebar-tab', { hasText: '凭据与设置' }).click()
  await page.waitForSelector('.settings-modal')
  await page.waitForTimeout(350)
  await page.screenshot({ path: path.join(outDir, 'settings-credentials.png') })

  await page.locator('#cred-codebuddy .cred-summary').click()
  await page.waitForTimeout(300)
  await page.locator('#cred-codebuddy').scrollIntoViewIfNeeded()
  await page.waitForTimeout(250)
  await page.screenshot({ path: path.join(outDir, 'settings-codebuddy.png') })
  await page.locator('#cred-codebuddy .cred-summary').click()
  await page.locator('.modal-body').evaluate((node) => node.scrollTo(0, 0))
  await page.waitForTimeout(200)

  await page.locator('#cred-codex .cred-summary').click()
  await page.waitForTimeout(300)
  await page.screenshot({ path: path.join(outDir, 'settings-codex.png') })
  await page.locator('#cred-codex .cred-summary').click()
  await page.locator('#cred-opencode-go .cred-summary').click()
  await page.waitForTimeout(300)
  await page.locator('#cred-opencode-go-2 .cred-summary').click()
  await page.waitForTimeout(250)
  await page.locator('#cred-opencode-go-2').scrollIntoViewIfNeeded()
  await page.waitForTimeout(250)
  await page.screenshot({ path: path.join(outDir, 'settings-opencode.png') })
  await page.locator('#cred-opencode-go-add').scrollIntoViewIfNeeded()
  await page.waitForTimeout(250)
  await page.screenshot({ path: path.join(outDir, 'settings-opencode-add.png') })
  await page.locator('#cred-opencode-go-2 .cred-summary').click()
  await page.locator('#cred-opencode-go .cred-summary').click()

  await page.locator('.modal-tabs button').nth(1).click()
  await page.waitForTimeout(300)
  await page.screenshot({ path: path.join(outDir, 'settings-preferences.png') })
  await page.locator('.modal-body').evaluate((node) => node.scrollTo(0, 320))
  await page.waitForTimeout(250)
  await page.screenshot({ path: path.join(outDir, 'settings-taskbar.png') })
  await page.locator('.modal-body').evaluate((node) => node.scrollTo(0, 0))

  await page.locator('.modal-tabs button').nth(2).click()
  await page.waitForTimeout(250)
  await page.screenshot({ path: path.join(outDir, 'settings-about.png') })

  await page.evaluate(() => {
    const key = 'ai-use-local-settings-v1'
    const stored = JSON.parse(window.localStorage.getItem(key) || '{}')
    window.localStorage.setItem(
      key,
      JSON.stringify({
        ...stored,
        hudCompact: true,
        hudFocusProvider: 'cursor',
        hudHiddenProviders: ['claude', 'copilot', 'deepseek'],
      }),
    )
  })
  await page.reload({ waitUntil: 'networkidle' })
  await page.waitForSelector('.hud-floating .hud-item')
  await page.waitForTimeout(450)
  await page.locator('.hud-floating .hud-frame').screenshot({ path: path.join(outDir, 'hud-compact.png') })
  await page.locator('.hud-floating .hud-item').first().click()
  await page.waitForTimeout(300)
  await page.locator('.hud-floating .hud-frame').screenshot({ path: path.join(outDir, 'hud-expanded.png') })
  await page.locator('.hud-floating .hud-expand').click()
  await page.waitForTimeout(200)

  await page.locator('.titlebar-tab', { hasText: '凭据与设置' }).click()
  await page.waitForSelector('.settings-modal')
  await page.locator('.modal-tabs button').nth(1).click()
  await page.waitForTimeout(250)
  const compactFocusRows = await page.locator('.pref-row', { hasText: '默认显示的平台' }).count()
  if (compactFocusRows !== 1)
    problems.push(`compact focus row missing (found ${compactFocusRows})`)
  await page
    .locator('.pref-row', { hasText: '默认显示的平台' })
    .scrollIntoViewIfNeeded()
  await page.waitForTimeout(200)
  await page.screenshot({ path: path.join(outDir, 'settings-compact.png') })

  if (problems.length > 0) {
    console.error(problems.join('\n'))
    process.exitCode = 1
  } else {
    console.log(`screenshots written to ${outDir}`)
  }
} catch (error) {
  console.error(error)
  process.exitCode = 1
} finally {
  await browser?.close()
  server.kill('SIGTERM')
}
