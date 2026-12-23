// ZIP files, of what is mostly pictures and PDFs: compressed already, so all is stored as it is.

export interface Zipped {
  /** With `/` between directories. */
  path: string
  content: Blob
}

/** What the sizes and places in a ZIP file have room for, without its extension for larger ones. */
export const MAX_BYTES = 0xffff_ffff
const MAX_FILES = 0xffff

const TABLE = Uint32Array.from({ length: 256 }, (_, byte) => {
  let value = byte
  for (let bit = 0; bit < 8; bit++) value = value & 1 ? 0xedb8_8320 ^ (value >>> 1) : value >>> 1
  return value
})

export function crc32(bytes: Uint8Array): number {
  let crc = 0xffff_ffff
  for (const byte of bytes) crc = (TABLE[(crc ^ byte) & 0xff] ?? 0) ^ (crc >>> 8)
  return (crc ^ 0xffff_ffff) >>> 0
}

/** Numbers of two or four bytes, the lowest first. */
function packed(...fields: [bytes: 2 | 4, value: number][]): Uint8Array<ArrayBuffer> {
  const view = new DataView(new ArrayBuffer(fields.reduce((sum, [bytes]) => sum + bytes, 0)))
  let at = 0
  for (const [bytes, value] of fields) {
    if (bytes === 2) view.setUint16(at, value, true)
    else view.setUint32(at, value, true)
    at += bytes
  }
  return new Uint8Array(view.buffer)
}

/** `files` in one, all from `now`. They are read one at a time, for little to be held at once. */
export async function zip(files: Zipped[], now: Date): Promise<Blob> {
  const time = (now.getHours() << 11) | (now.getMinutes() << 5) | (now.getSeconds() >> 1)
  const date = ((now.getFullYear() - 1980) << 9) | ((now.getMonth() + 1) << 5) | now.getDate()
  const parts: BlobPart[] = []
  const directory: BlobPart[] = []
  let [offset, length] = [0, 0]
  for (const { path, content } of files) {
    const name = new TextEncoder().encode(path)
    const crc = crc32(new Uint8Array(await content.arrayBuffer()))
    // Version 2.0, a name in UTF-8, and stored.
    const about = packed(
      [2, 20],
      [2, 0x0800],
      [2, 0],
      [2, time],
      [2, date],
      [4, crc],
      [4, content.size],
      [4, content.size],
      [2, name.length],
      [2, 0],
    )
    parts.push(packed([4, 0x0403_4b50]), about, name, content)
    const rest = packed([2, 0], [2, 0], [2, 0], [4, 0], [4, offset])
    directory.push(packed([4, 0x0201_4b50], [2, 20]), about, rest, name)
    offset += 4 + about.length + name.length + content.size
    length += 6 + about.length + rest.length + name.length
  }
  if (files.length >= MAX_FILES || offset + length >= MAX_BYTES) throw new Error('Too much to zip')
  const end = packed(
    [4, 0x0605_4b50],
    [2, 0],
    [2, 0],
    [2, files.length],
    [2, files.length],
    [4, length],
    [4, offset],
    [2, 0],
  )
  return new Blob([...parts, ...directory, end], { type: 'application/zip' })
}
