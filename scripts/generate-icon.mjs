// Genera build/icon.png (1024x1024) sin dependencias: degradado + grafo de commits estilizado.
import { deflateSync } from 'node:zlib';
import { writeFileSync, mkdirSync } from 'node:fs';

const S = 1024;
const SS = 3; // supersampling
const px = new Float32Array(S * S * 4);

const lerp = (a, b, t) => a + (b - a) * t;
const hex = (h) => [parseInt(h.slice(1, 3), 16), parseInt(h.slice(3, 5), 16), parseInt(h.slice(5, 7), 16)];
const C1 = hex('#1a1f2e');
const C2 = hex('#0b0e14');
const BLUE = hex('#7aa2f7');
const GREEN = hex('#9ece6a');
const PURPLE = hex('#bb9af7');

function insideRounded(x, y, r, m) {
  const min = m;
  const max = S - m;
  if (x < min || y < min || x > max || y > max) return false;
  const cx = Math.min(Math.max(x, min + r), max - r);
  const cy = Math.min(Math.max(y, min + r), max - r);
  return (x - cx) ** 2 + (y - cy) ** 2 <= r * r;
}
const distSeg = (x, y, x1, y1, x2, y2) => {
  const dx = x2 - x1;
  const dy = y2 - y1;
  const t = Math.max(0, Math.min(1, ((x - x1) * dx + (y - y1) * dy) / (dx * dx + dy * dy)));
  return Math.hypot(x - (x1 + t * dx), y - (y1 + t * dy));
};
// curva: muestreada como polilínea
function bezier(p0, p1, p2, p3, n = 40) {
  const pts = [];
  for (let i = 0; i <= n; i++) {
    const t = i / n;
    const u = 1 - t;
    pts.push([u ** 3 * p0[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t ** 3 * p3[0], u ** 3 * p0[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t ** 3 * p3[1]]);
  }
  return pts;
}
const L = 400; // carril principal
const R = 640; // carril de rama
const lines = [
  { color: BLUE, pts: [[L, 230], [L, 800]] },
  { color: GREEN, pts: bezier([L, 330], [L, 430], [R, 400], [R, 500]) },
  { color: GREEN, pts: [[R, 500], [R, 560]] },
  { color: GREEN, pts: bezier([R, 560], [R, 660], [L, 630], [L, 720]) },
];
const nodes = [
  { x: L, y: 250, c: BLUE },
  { x: L, y: 520, c: BLUE },
  { x: R, y: 530, c: GREEN },
  { x: L, y: 790, c: PURPLE },
];

function sample(x, y) {
  if (!insideRounded(x, y, 210, 40)) return null;
  const t = (x + y) / (2 * S);
  let col = [lerp(C1[0], C2[0], t), lerp(C1[1], C2[1], t), lerp(C1[2], C2[2], t)];
  for (const l of lines) {
    for (let i = 0; i < l.pts.length - 1; i++) {
      if (distSeg(x, y, ...l.pts[i], ...l.pts[i + 1]) < 26) col = l.color;
    }
  }
  for (const n of nodes) {
    const d = Math.hypot(x - n.x, y - n.y);
    if (d < 74) col = n.c;
    if (d < 74 && d > 46 && n.c === PURPLE) col = n.c;
    if (d <= 46 && n.c === PURPLE) col = C2;
  }
  return col;
}

for (let y = 0; y < S; y++) {
  for (let x = 0; x < S; x++) {
    let r = 0, g = 0, b = 0, a = 0;
    for (let sy = 0; sy < SS; sy++) {
      for (let sx = 0; sx < SS; sx++) {
        const c = sample(x + (sx + 0.5) / SS, y + (sy + 0.5) / SS);
        if (c) {
          r += c[0];
          g += c[1];
          b += c[2];
          a += 1;
        }
      }
    }
    const i = (y * S + x) * 4;
    const n = SS * SS;
    px[i] = a ? r / a : 0;
    px[i + 1] = a ? g / a : 0;
    px[i + 2] = a ? b / a : 0;
    px[i + 3] = (a / n) * 255;
  }
}

const raw = Buffer.alloc((S * 4 + 1) * S);
for (let y = 0; y < S; y++) {
  raw[y * (S * 4 + 1)] = 0;
  for (let x = 0; x < S * 4; x++) raw[y * (S * 4 + 1) + 1 + x] = Math.round(px[y * S * 4 + x]);
}
const crcTable = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
const crc = (buf) => {
  let c = 0xffffffff;
  for (const b of buf) c = crcTable[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
};
const chunk = (type, data) => {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type), data]);
  const c = Buffer.alloc(4);
  c.writeUInt32BE(crc(td));
  return Buffer.concat([len, td, c]);
};
const ihdr = Buffer.alloc(13);
ihdr.writeUInt32BE(S, 0);
ihdr.writeUInt32BE(S, 4);
ihdr[8] = 8;
ihdr[9] = 6;
mkdirSync('build', { recursive: true });
writeFileSync('build/icon.png', Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(raw, { level: 9 })), chunk('IEND', Buffer.alloc(0))]));
console.log('build/icon.png generado');
