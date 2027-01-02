import fs from 'node:fs'
import path from 'node:path'
import { chromium } from 'playwright-core'

const root = process.cwd()
const source = fs.readFileSync(path.join(root, 'src/brandPaths.ts'), 'utf8')
const branches = {}
for (const match of source.matchAll(/^\s*"([a-z0-9-]+)":\s*"([^"]+)",$/gm)) {
  branches[match[1]] = match[2]
}
const wanted = ['claude', 'codex', 'cursor', 'copilot', 'opencode-go', 'deepseek', 'codebuddy']
const evenOdd = new Set(['codebuddy'])
const outDir = path.join(root, 'src-tauri/icons/tray')
fs.mkdirSync(outDir, { recursive: true })

const browser = await chromium.launch({
  executablePath: process.env.CHROME_PATH || '/usr/bin/google-chrome',
  headless: true,
  args: ['--no-sandbox', '--disable-dev-shm-usage'],
})
const page = await browser.newPage()
for (const id of wanted) {
  const pathData = branches[id]
  if (!pathData) throw new Error(`missing brand path: ${id}`)
  const bytes = await page.evaluate(({ d, fillRule }) => {
    const canvas = document.createElement('canvas')
    canvas.width = 64
    canvas.height = 64
    const ctx = canvas.getContext('2d')
    ctx.clearRect(0, 0, 64, 64)
    const box = 28
    const scale = box / 24
    ctx.save()
    ctx.translate((64 - box) / 2, (64 - box) / 2)
    ctx.scale(scale, scale)
    ctx.fillStyle = '#ffffff'
    ctx.fill(new Path2D(d), fillRule)
    ctx.restore()
    const data = ctx.getImageData(0, 0, 64, 64).data
    const alpha = []
    for (let i = 3; i < data.length; i += 4) alpha.push(data[i])
    return alpha
  }, { d: pathData, fillRule: evenOdd.has(id) ? 'evenodd' : 'nonzero' })
  const buffer = Buffer.from(bytes)
  if (buffer.length !== 64 * 64) throw new Error(`unexpected mask length for ${id}`)
  fs.writeFileSync(path.join(outDir, `${id}.mask`), buffer)
  const nonzero = buffer.reduce((sum, value) => sum + (value > 0 ? 1 : 0), 0)
  console.log(id, buffer.length, 'nonzero', nonzero)
}

for (const { id, text, size, weight } of [
  { id: 'ai', text: 'AI', size: 26, weight: 700 },
]) {
  const bytes = await page.evaluate(({ text, size, weight }) => {
    const canvas = document.createElement('canvas')
    canvas.width = 64
    canvas.height = 64
    const ctx = canvas.getContext('2d')
    ctx.clearRect(0, 0, 64, 64)
    ctx.fillStyle = '#ffffff'
    ctx.font = `${weight} ${size}px "DejaVu Sans", "Inter", sans-serif`
    ctx.textAlign = 'center'
    ctx.textBaseline = 'middle'
    ctx.fillText(text, 32, 33)
    const data = ctx.getImageData(0, 0, 64, 64).data
    const alpha = []
    for (let i = 3; i < data.length; i += 4) alpha.push(data[i])
    return alpha
  }, { text, size, weight })
  const buffer = Buffer.from(bytes)
  if (buffer.length !== 64 * 64) throw new Error(`unexpected mask length for ${id}`)
  fs.writeFileSync(path.join(outDir, `${id}.mask`), buffer)
  console.log(id, buffer.length, 'nonzero', buffer.reduce((sum, value) => sum + (value > 0 ? 1 : 0), 0))
}
await browser.close()
