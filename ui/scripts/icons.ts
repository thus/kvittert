// Draws the logo, and writes it as the icons in public/. Run it again after a
// change, from the root of the repository, in the container of the end-to-end
// tests, which has a browser:
//
//   E2E_UID=$(id -u) E2E_GID=$(id -g) docker compose -f compose.test.yaml \
//     run --rm --no-deps e2e node scripts/icons.ts
//
// It is a column of amounts, with the double line in yellow that accounts are
// summed up with, in the colours of arkitektur's.
import { writeFileSync } from 'node:fs'

import { chromium } from '@playwright/test'

/** The amounts, by how far each reaches from the right. */
const AMOUNTS = [
  { top: 6.5, width: 9 },
  { top: 12, width: 14 },
]

const bar = (x: number, y: number, width: number, height: number, colour: string) =>
  `<rect x="${String(x)}" y="${String(y)}" width="${String(width)}" height="${String(height)}" rx="1" fill="${colour}"/>`

function logo(corner: number): string {
  const [left, right] = [7, 25]
  return [
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">',
    `<rect width="32" height="32" rx="${String(corner)}" fill="#1d4e9e"/>`,
    ...AMOUNTS.map(({ top, width }) => bar(right - width, top, width, 3, '#fff')),
    bar(left, 18.5, right - left, 2.5, '#f5b83d'),
    bar(left, 23, right - left, 2.5, '#f5b83d'),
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
