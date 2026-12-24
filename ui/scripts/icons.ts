// Draws the logo, and writes it as the icons in public/. Run it again after a
// change, from the root of the repository, in the container of the end-to-end
// tests, which has a browser:
//
//   E2E_UID=$(id -u) E2E_GID=$(id -g) docker compose -f compose.test.yaml \
//     run --rm --no-deps e2e node scripts/icons.ts
//
// It is a receipt, torn off at the foot, and a coin. The green sets it apart from
// the blue of Årshjul's at a glance; the yellow is the same.
import { writeFileSync } from 'node:fs'

import { chromium } from '@playwright/test'

const GREEN = '#17694a'

/** From the upper left corner down the right side, and back along the torn foot. */
const RECEIPT =
  'M5.5 7A1.5 1.5 0 0 1 7 5.5H19A1.5 1.5 0 0 1 20.5 7V26.5' + 'l-1.875-2-1.875 2'.repeat(4) + 'z'

function logo(corner: number): string {
  return [
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">',
    `<rect width="32" height="32" rx="${String(corner)}" fill="${GREEN}"/>`,
    `<path fill="#fff" d="${RECEIPT}"/>`,
    `<path stroke="${GREEN}" stroke-width="2.25" stroke-linecap="round" d="M9.5 10.5h7M9.5 15h3.5"/>`,
    // Its edge keeps the coin apart from the receipt, and covers the end of the foot.
    `<circle cx="20.5" cy="20.5" r="6.75" fill="#f5b83d" stroke="${GREEN}" stroke-width="1.5"/>`,
    '</svg>',
  ].join('')
}

const browser = await chromium.launch()

async function png(svg: string, size: number): Promise<Buffer> {
  const page = await browser.newPage({ viewport: { width: size, height: size } })
  const sized = svg.replace('<svg', `<svg width="${String(size)}" height="${String(size)}"`)
  await page.setContent(`<body style="margin:0">${sized}</body>`)
  const image = await page.screenshot({ omitBackground: true })
  await page.close()
  return image
}

/** An .ico of PNG images, as every browser reads. */
function ico(images: { size: number; data: Buffer }[]): Buffer {
  const head = Buffer.alloc(6 + 16 * images.length)
  head.writeUInt16LE(1, 2)
  head.writeUInt16LE(images.length, 4)
  let offset = head.length
  images.forEach(({ size, data }, index) => {
    const entry = 6 + 16 * index
    head.writeUInt8(size, entry)
    head.writeUInt8(size, entry + 1)
    head.writeUInt16LE(1, entry + 4)
    head.writeUInt16LE(32, entry + 6)
    head.writeUInt32LE(data.length, entry + 8)
    head.writeUInt32LE(offset, entry + 12)
    offset += data.length
  })
  return Buffer.concat([head, ...images.map((image) => image.data)])
}

try {
  const rounded = logo(7)
  writeFileSync('public/favicon.svg', `<!-- Written by scripts/icons.ts. -->\n${rounded}\n`)
  const images = [16, 32, 48].map(async (size) => ({ size, data: await png(rounded, size) }))
  writeFileSync('public/favicon.ico', ico(await Promise.all(images)))
  // iOS rounds the corners itself, and would show black through ours.
  writeFileSync('public/apple-touch-icon.png', await png(logo(0), 180))
} finally {
  await browser.close()
}
