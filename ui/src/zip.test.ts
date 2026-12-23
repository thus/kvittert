import { expect, it } from 'vitest'

import { crc32, zip } from './zip'

const bytesOf = (text: string) => new TextEncoder().encode(text)

it('sums up as others do', () => {
  // What every CRC-32 is told by.
  expect(crc32(bytesOf('123456789'))).toBe(0xcbf4_3926)
  expect(crc32(new Uint8Array())).toBe(0)
})

it('has each file where its directory says', async () => {
  const files = [
    { path: 'Journal.csv', text: 'a;b' },
    { path: 'Kvitteringer/FAU-1 Pølser.pdf', text: '%PDF-' },
  ]
  const zipped = files.map(({ path, text }) => ({ path, content: new Blob([text]) }))
  const made = await (await zip(zipped, new Date(2026, 11, 23, 9, 30, 10))).arrayBuffer()
  const view = new DataView(made)
  const [two, four] = [
    (at: number) => view.getUint16(at, true),
    (at: number) => view.getUint32(at, true),
  ]
  const textAt = (at: number, length: number) =>
    new TextDecoder().decode(new Uint8Array(made, at, length))
  const end = made.byteLength - 22
  expect(four(end)).toBe(0x0605_4b50)
  expect(two(end + 10)).toBe(2)
  let at = four(end + 16)
  expect(at + four(end + 12)).toBe(end)
  for (const { path, text } of files) {
    expect(four(at)).toBe(0x0201_4b50)
    const [crc, size, name, file] = [four(at + 16), four(at + 24), two(at + 28), four(at + 42)]
    expect(textAt(at + 46, name)).toBe(path)
    expect(four(file)).toBe(0x0403_4b50)
    expect(textAt(file + 30 + name, size)).toBe(text)
    expect(crc).toBe(crc32(bytesOf(text)))
    at += 46 + name
  }
  expect(at).toBe(end)
})
