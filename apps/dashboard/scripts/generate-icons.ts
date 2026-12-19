// Node 24, no dependencies. Deterministically renders the PWA icons into static/icons.
// `node scripts/generate-icons.ts --check` fails when committed bytes differ from the source.
// Design (DESIGN.md): amber primary tile, thin dark border, solid lower edge, warm off-white
// 2x2 workspace grid — the same mark as the sidebar "Overview" icon. No gradients.
import { crc32, deflateSync } from 'node:zlib';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

type RGBA = readonly [number, number, number, number];
const hex = (h: string): RGBA => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16)).concat(255) as unknown as RGBA;
const amber = hex('#EBA332');
const ink = hex('#242720');
const edge = hex('#79501A');
const surface = hex('#F7F6EE');

// Signed distance to a rounded rectangle in unit coordinates (0..1).
function roundRect(x: number, y: number, x0: number, y0: number, x1: number, y1: number, r: number) {
  const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
  const qx = Math.abs(x - cx) - ((x1 - x0) / 2 - r);
  const qy = Math.abs(y - cy) - ((y1 - y0) / 2 - r);
  return Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - r;
}

type Layer = { color: RGBA; inside: (x: number, y: number) => boolean };
const rect = (color: RGBA, x0: number, y0: number, x1: number, y1: number, r: number): Layer =>
  ({ color, inside: (x, y) => roundRect(x, y, x0, y0, x1, y1, r) <= 0 });

// The workspace mark: four tactile keys, each with ink outline and a lower edge.
function mark(cx: number, cy: number, size: number): Layer[] {
  const gap = size * 0.12, key = (size - gap) / 2, line = size * 0.05, lip = size * 0.07, r = size * 0.07;
  const layers: Layer[] = [];
  for (const [col, row] of [[0, 0], [1, 0], [0, 1], [1, 1]]) {
    const x0 = cx - size / 2 + col * (key + gap), y0 = cy - size / 2 + row * (key + gap);
    layers.push(rect(ink, x0, y0, x0 + key, y0 + key, r));
    layers.push(rect(surface, x0 + line, y0 + line, x0 + key - line, y0 + key - line - lip, Math.max(r - line, 0.001)));
  }
  return layers;
}

// "any": transparent corners, rounded tile with border and a solid bottom edge.
function anyIcon(): Layer[] {
  return [
    rect(ink, 0.06, 0.06, 0.94, 0.96, 0.2),
    rect(edge, 0.085, 0.085, 0.915, 0.935, 0.18),
    rect(amber, 0.085, 0.085, 0.915, 0.885, 0.18),
    ...mark(0.5, 0.485, 0.5)
  ];
}
// "maskable" and Apple touch: opaque full bleed; mark kept inside the 80% safe zone.
function fullBleed(markSize: number): Layer[] {
  return [rect(amber, -1, -1, 2, 2, 0), ...mark(0.5, 0.5, markSize)];
}

function render(size: number, layers: Layer[]) {
  const ss = 4, out = Buffer.alloc(size * (size * 4 + 1));
  for (let py = 0; py < size; py++) {
    out[py * (size * 4 + 1)] = 0; // filter: none
    for (let px = 0; px < size; px++) {
      let r = 0, g = 0, b = 0, a = 0;
      for (let sy = 0; sy < ss; sy++) for (let sx = 0; sx < ss; sx++) {
        const x = (px + (sx + 0.5) / ss) / size, y = (py + (sy + 0.5) / ss) / size;
        let c: RGBA | undefined;
        for (const layer of layers) if (layer.inside(x, y)) c = layer.color;
        if (c) { r += c[0]; g += c[1]; b += c[2]; a += 255; }
      }
      const n = ss * ss, o = py * (size * 4 + 1) + 1 + px * 4;
      // Store straight (unpremultiplied) colour; covered samples share colours at edges.
      const cover = a / 255;
      out[o] = cover ? Math.round(r / cover) : 0;
      out[o + 1] = cover ? Math.round(g / cover) : 0;
      out[o + 2] = cover ? Math.round(b / cover) : 0;
      out[o + 3] = Math.round(a / n);
    }
  }
  return png(size, out);
}

function chunk(type: string, data: Buffer) {
  const head = Buffer.alloc(4);
  head.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, 'latin1'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body) >>> 0);
  return Buffer.concat([head, body, crc]);
}
function png(size: number, raw: Buffer) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr.set([8, 6, 0, 0, 0], 8); // 8-bit RGBA, no interlace
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0))
  ]);
}

const icons: Record<string, () => Buffer> = {
  'icon-192.png': () => render(192, anyIcon()),
  'icon-512.png': () => render(512, anyIcon()),
  'maskable-192.png': () => render(192, fullBleed(0.42)),
  'maskable-512.png': () => render(512, fullBleed(0.42)),
  'apple-touch-icon.png': () => render(180, fullBleed(0.5)),
  'favicon-32.png': () => render(32, anyIcon())
};

const dir = join(dirname(fileURLToPath(import.meta.url)), '..', 'static', 'icons');
const check = process.argv.includes('--check');
let stale: string[] = [];
mkdirSync(dir, { recursive: true });
for (const [name, make] of Object.entries(icons)) {
  const bytes = make(), path = join(dir, name);
  if (check) {
    let current: Buffer | undefined;
    try { current = readFileSync(path); } catch { /* missing */ }
    if (!current?.equals(bytes)) stale.push(name);
  } else writeFileSync(path, bytes);
}
if (stale.length) {
  console.error('PWA icons differ from scripts/generate-icons.ts: ' + stale.join(', ') + ' (run npm run icons)');
  process.exit(1);
}
console.log(check ? 'PWA icons match generator' : 'Wrote ' + Object.keys(icons).length + ' icons to static/icons');
