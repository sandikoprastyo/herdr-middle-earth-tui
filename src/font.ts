// Builds a colour TrueType font (COLR/CPAL) from the pixel sprites.
// Each drawing is a 16x16 square spread over two monospace cells.
import type { Pixels } from "./sprite.ts";
import fs from "node:fs";
import path from "node:path";
import { GLYPHS } from "./icons.ts";
import { sprite } from "./sprite.ts";

const FAMILY = "Middle-earth Icons";
const GRID = 16;
const UNITS = 2048;
const ADVANCE = 1200; // one Cascadia Mono cell
// The line box, and an icon drawn a little smaller inside it so rows don't touch.
const LINE_TOP = 1930;
const LINE_BOTTOM = -470;
const PIXEL = 132; // 16 pixels, narrower than two cells
const BOTTOM = (LINE_TOP + LINE_BOTTOM) / 2 - (GRID / 2) * PIXEL;
const MARGIN = ADVANCE - (GRID / 2) * PIXEL; // outer side of each half

// The top square of the drawing, around its head: the part that tells characters apart.
function crop(pixels: Pixels): Pixels {
  const filled = pixels.flatMap((row, y) => row.flatMap((c, x): [number, number][] => (c ? [[x, y]] : [])));
  const top = Math.min(...filled.map(([, y]) => y));
  const head = filled.filter(([, y]) => y < top + GRID);
  const xs = head.map(([x]) => x);
  const left = Math.round((Math.min(...xs) + Math.max(...xs) + 1 - GRID) / 2);
  return Array.from({ length: GRID }, (_, y) => Array.from({ length: GRID }, (_, x) => pixels[top + y]?.[left + x] ?? null));
}

type Rectangle = [x: number, y: number, width: number];

const bytes = (size: number, write: (b: Buffer) => void) => { const b = Buffer.alloc(size); write(b); return b; };
const u16 = (...values: number[]) => bytes(values.length * 2, (b) => values.forEach((v, i) => b.writeUInt16BE(v & 0xffff, i * 2)));
const u32 = (...values: number[]) => bytes(values.length * 4, (b) => values.forEach((v, i) => b.writeUInt32BE(v >>> 0, i * 4)));
const pad = (b: Buffer) => (b.length % 4 ? Buffer.concat([b, Buffer.alloc(4 - (b.length % 4))]) : b);

// Rectangles [x, y, width] in grid pixels, one per horizontal run, as clockwise contours.
function outline(rects: Rectangle[], shift: number) {
  if (!rects.length) return Buffer.alloc(0);
  const points = rects.flatMap(([x, y, width]) => {
    const [x0, x1] = [shift + x * PIXEL, shift + (x + width) * PIXEL];
    const [y0, y1] = [BOTTOM + (GRID - 1 - y) * PIXEL, BOTTOM + (GRID - y) * PIXEL];
    return [[x0, y0], [x0, y1], [x1, y1], [x1, y0]];
  });
  const xs = points.map((p) => p[0]);
  const ys = points.map((p) => p[1]);
  const deltas = (axis: number) => u16(...points.map((p, i) => p[axis] - (i ? points[i - 1][axis] : 0)));
  return pad(Buffer.concat([
    u16(rects.length, Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)),
    u16(...rects.map((_, i) => i * 4 + 3), 0),
    Buffer.alloc(points.length, 1),
    deltas(0), deltas(1),
  ]));
}

function runs(half: Pixels, wanted: (color: string | null) => unknown) {
  const rects: Rectangle[] = [];
  half.forEach((row, y) => {
    for (let x = 0; x < row.length; x++) {
      if (!wanted(row[x])) continue;
      let width = 1;
      while (x + width < row.length && wanted(row[x + width])) width++;
      rects.push([x, y, width]);
      x += width - 1;
    }
  });
  return rects;
}

function build() {
  const colors: string[] = [];
  const colorId = (c: string) => (colors.includes(c) ? colors.indexOf(c) : colors.push(c) - 1);
  const glyphs: Buffer[] = [Buffer.alloc(0)]; // .notdef
  const mapped: [number, number][] = []; // [code point, glyph id]
  const halves: { id: number; half: Pixels; shift: number }[] = [];
  for (const [name, point] of GLYPHS) {
    const square = crop(sprite(name));
    for (const side of [0, 1]) {
      const half = square.map((row) => row.slice((side * GRID) / 2, ((side + 1) * GRID) / 2));
      const shift = side ? 0 : MARGIN;
      const id = glyphs.push(outline(runs(half, Boolean), shift)) - 1;
      mapped.push([point + side, id]);
      halves.push({ id, half, shift });
    }
  }
  // Colour layers come after the mapped glyphs: one glyph per colour per half.
  const bases: [number, number, number][] = [];
  const layers: [number, number][] = [];
  for (const { id, half, shift } of halves) {
    const used = [...new Set(half.flat().filter((c): c is string => Boolean(c)))];
    if (!used.length) continue;
    bases.push([id, layers.length, used.length]);
    for (const color of used) layers.push([glyphs.push(outline(runs(half, (c) => c === color), shift)) - 1, colorId(color)]);
  }

  const offsets = [0];
  for (const g of glyphs) offsets.push(offsets.at(-1)! + g.length);
  const points = glyphs.map((g) => (g.length ? g.readInt16BE(0) * 4 : 0));
  const [top, bottom] = [LINE_TOP, LINE_BOTTOM];

  // cmap format 4: one segment per run of consecutive code points and glyph ids, then the end marker.
  const segments: { start: number; end: number; delta: number }[] = [];
  for (const [code, id] of mapped) {
    const last = segments.at(-1);
    if (last && code === last.end + 1 && id - code === last.delta) last.end = code;
    else segments.push({ start: code, end: code, delta: id - code });
  }
  segments.push({ start: 0xffff, end: 0xffff, delta: 1 });
  const count = segments.length;
  const range = 2 * 2 ** Math.floor(Math.log2(count));
  const format4 = Buffer.concat([
    u16(4, 16 + count * 8, 0, count * 2, range, Math.log2(range / 2), count * 2 - range),
    u16(...segments.map((s) => s.end), 0), u16(...segments.map((s) => s.start)),
    u16(...segments.map((s) => s.delta)), u16(...segments.map(() => 0)),
  ]);

  const names = [[1, FAMILY], [2, "Regular"], [3, `${FAMILY} 1.0`], [4, FAMILY], [5, "Version 1.0"], [6, "MiddleEarthIcons"]]
    .map(([id, text]) => [id, Buffer.from(String(text), "utf16le").swap16()] as [number, Buffer]);
  let at = 0;
  const records = names.map(([id, text]) => {
    const record = u16(3, 1, 0x409, id, text.length, at);
    at += text.length;
    return record;
  });

  const os2 = Buffer.concat([
    u16(4, ADVANCE, 400, 5, 0, 650, 600, 0, 75, 650, 600, 0, 350, 50, 260, 0),
    Buffer.alloc(10), u32(0, 0x10000000, 0, 0), Buffer.from("MEAR"),
    u16(0x40, mapped[0][0], mapped.at(-1)![0], top, bottom, 0, top, -bottom), u32(1, 0),
    u16(1062, 1434, 0, 32, 1),
  ]);

  const tables: Record<string, Buffer> = {
    COLR: Buffer.concat([
      u16(0, bases.length), u32(14, 14 + bases.length * 6), u16(layers.length),
      ...bases.map((b) => u16(...b)), ...layers.map((l) => u16(...l)),
    ]),
    CPAL: Buffer.concat([
      u16(0, colors.length, 1, colors.length), u32(14), u16(0),
      ...colors.map((c) => { const [r, g, b] = c.split(";").map(Number); return Buffer.from([b, g, r, 255]); }),
    ]),
    "OS/2": os2,
    cmap: Buffer.concat([u16(0, 1, 3, 1), u32(12), format4]),
    glyf: Buffer.concat(glyphs),
    head: Buffer.concat([
      u32(0x00010000, 0x00010000, 0, 0x5f0f3cf5), u16(0x000b, UNITS), u32(0, 0, 0, 0),
      u16(0, bottom, ADVANCE, top, 0, 8, 2, 1, 0),
    ]),
    hhea: Buffer.concat([u32(0x00010000), u16(top, bottom, 0, ADVANCE, 0, 0, ADVANCE, 1, 0, 0, 0, 0, 0, 0, 0, glyphs.length)]),
    hmtx: Buffer.concat(glyphs.map((g) => u16(ADVANCE, g.length ? g.readInt16BE(2) : 0))),
    loca: u32(...offsets),
    maxp: Buffer.concat([u32(0x00010000), u16(glyphs.length, Math.max(...points), Math.max(...points) / 4, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0)]),
    name: Buffer.concat([u16(0, records.length, 6 + records.length * 12), ...records, ...names.map((n) => n[1])]),
    post: u32(0x00030000, 0, 0, 1, 0, 0, 0, 0),
  };

  const checksum = (b: Buffer) => { const p = pad(b); let sum = 0; for (let i = 0; i < p.length; i += 4) sum = (sum + p.readUInt32BE(i)) >>> 0; return sum; };
  const tags = Object.keys(tables).sort();
  const searchRange = 2 ** Math.floor(Math.log2(tags.length)) * 16;
  let offset = 12 + tags.length * 16;
  const directory = tags.map((tag) => {
    const entry = Buffer.concat([Buffer.from(tag), u32(checksum(tables[tag]), offset, tables[tag].length)]);
    offset += pad(tables[tag]).length;
    return entry;
  });
  const font = Buffer.concat([
    u32(0x00010000), u16(tags.length, searchRange, Math.log2(searchRange / 16), tags.length * 16 - searchRange),
    ...directory, ...tags.map((tag) => pad(tables[tag])),
  ]);
  const headAt = font.readUInt32BE(12 + tags.indexOf("head") * 16 + 8);
  font.writeUInt32BE((0xb1b0afba - checksum(font)) >>> 0, headAt + 8);
  return font;
}

export { build, FAMILY };
if (process.argv[1] === import.meta.filename) fs.writeFileSync(path.resolve(process.argv[2]), build());
