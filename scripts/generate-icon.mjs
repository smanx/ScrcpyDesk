/** 生成 512x512 PNG 图标源（无第三方依赖），供 `tauri icon` 使用。 */
import { deflateSync } from 'node:zlib'
import { mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..')
const W = 512
const H = 512
const raw = Buffer.alloc((W * 4 + 1) * H)

for (let y = 0; y < H; y++) {
  const row = y * (W * 4 + 1)
  raw[row] = 0
  for (let x = 0; x < W; x++) {
    const p = row + 1 + x * 4
    let r = 30, g = 41, b = 59
    const outer = x >= 88 && x <= 424 && y >= 112 && y <= 376
    const inner = x >= 112 && x <= 400 && y >= 136 && y <= 352
    const accent = (v) => { r = v[0]; g = v[1]; b = v[2] }
    if (outer && !inner) accent([129, 140, 248])
    const cx = 256, cy = 326
    const d = Math.hypot(x - cx, y - cy)
    if (y > 296 && d >= 16 && d <= 22) accent([129, 140, 248])
    if (y > 296 && d >= 48 && d <= 54) accent([129, 140, 248])
    if (Math.abs(x - cx) <= 7 && y >= 296 && y <= 326) accent([129, 140, 248])
    raw[p] = r; raw[p + 1] = g; raw[p + 2] = b; raw[p + 3] = 255
  }
}

const CRC_TABLE = (() => {
  const t = new Uint32Array(256)
  for (let n = 0; n < 256; n++) {
    let c = n
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
    t[n] = c >>> 0
  }
  return t
})()

function crc32(buf) {
  let c = 0xffffffff
  for (const byte of buf) c = CRC_TABLE[(c ^ byte) & 0xff] ^ (c >>> 8)
  return (c ^ 0xffffffff) >>> 0
}

function chunk(type, data) {
  const len = Buffer.alloc(4)
  len.writeUInt32BE(data.length)
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data])
  const crc = Buffer.alloc(4)
  crc.writeUInt32BE(crc32(body))
  return Buffer.concat([len, body, crc])
}

const ihdr = Buffer.alloc(13)
ihdr.writeUInt32BE(W, 0)
ihdr.writeUInt32BE(H, 4)
ihdr[8] = 8
ihdr[9] = 6

const png = Buffer.concat([
  Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
  chunk('IHDR', ihdr),
  chunk('IDAT', deflateSync(raw)),
  chunk('IEND', Buffer.alloc(0)),
])

mkdirSync(join(ROOT, 'assets'), { recursive: true })
writeFileSync(join(ROOT, 'assets', 'icon.png'), png)
console.log('已生成 assets/icon.png')
