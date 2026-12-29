// One wiki page in its own tab: pixel art drawn with half blocks, then the story.
// `node wiki.js <key> [rare]`, or HME_WIKI=<key> and HME_RARE=1.
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const { HEROES, REALMS } = require("./lore");

const key = process.argv[2] ?? process.env.HME_WIKI;
const rare = process.argv[3] === "rare" || process.env.HME_RARE === "1";
const hero = HEROES.find((h) => h.key === key);
const entry = hero ?? REALMS.find((r) => r.key === key);

const ESC = "\x1b[";
const paint = (code, text) => `${ESC}${code}m${text}${ESC}0m`;
const ACCENT = "1;38;2;224;102;46";
const DIM = "38;2;160;142;118";

// The sprites are SVGs made only of 1-unit-high <rect>s on a square grid.
function sprite(name) {
  const svg = fs.readFileSync(path.join(__dirname, "sprites", `${name}.svg`), "utf8");
  const size = Number(svg.match(/viewBox="0 0 (\d+)/)[1]);
  const pixels = Array.from({ length: size }, () => Array(size).fill(null));
  for (const [rect] of svg.matchAll(/<rect [^>]*>/g)) {
    const at = (attr, fallback) => rect.match(new RegExp(`\\s${attr}="([^"]*)"`))?.[1] ?? fallback;
    const [x, y, w, h] = ["x", "y", "width", "height"].map((a) => Number(at(a, 0)));
    const fill = at("fill", "");
    if (!/^#[0-9a-f]{6}$/i.test(fill)) continue;
    const color = [1, 3, 5].map((i) => parseInt(fill.slice(i, i + 2), 16)).join(";");
    for (let row = y; row < Math.min(size, y + h); row++) pixels[row].fill(color, x, Math.min(size, x + w));
  }
  return pixels;
}

// Two pixel rows per text row: the upper one is the glyph's colour, the lower its background.
function blocks(pixels) {
  const lines = [];
  for (let y = 0; y < pixels.length; y += 2) {
    lines.push(pixels[y].map((top, x) => {
      const bottom = pixels[y + 1]?.[x] ?? null;
      if (top && bottom) return paint(`38;2;${top};48;2;${bottom}`, "▀");
      if (top) return paint(`38;2;${top}`, "▀");
      return bottom ? paint(`38;2;${bottom}`, "▄") : " ";
    }).join(""));
  }
  return lines;
}

function wrap(text, width) {
  const lines = [""];
  for (const word of text.split(" ")) {
    const last = lines.at(-1);
    if (last && [...last].length + [...word].length + 1 > width) lines.push(word);
    else lines[lines.length - 1] = last ? `${last} ${word}` : word;
  }
  return lines;
}

function page(width) {
  if (!entry) return ["", `  Halaman wiki tidak ditemukan: ${key}`];
  const name = hero && rare ? hero.rare : entry.name;
  const art = blocks(sprite(hero ? (rare ? `${key}-rare` : key) : key));
  const artWidth = hero ? 24 : 16;
  const beside = width >= artWidth + 40;
  const textWidth = Math.max(20, Math.min(76, width - 4 - (beside ? artWidth + 3 : 0)));
  const head = [paint(ACCENT, `${entry.icon}  ${name.toUpperCase()}`), paint(DIM, entry.title), ""];
  for (const [label, value] of entry.facts) {
    wrap(value, textWidth - 15).forEach((part, i) => head.push(`${paint(DIM, (i ? "" : label).padEnd(14))} ${part}`));
  }
  const top = beside
    ? Array.from({ length: Math.max(art.length, head.length) }, (_, i) => `  ${art[i] ?? " ".repeat(artWidth)}   ${head[i] ?? ""}`)
    : [...art.map((l) => `  ${l}`), "", ...head.map((l) => `  ${l}`)];
  const body = entry.story.flatMap((paragraph) => ["", ...wrap(paragraph, Math.min(76, width - 4)).map((l) => `  ${l}`)]);
  if (hero && !rare) body.push("", `  ${paint(DIM, `Edisi langka: ${hero.rare}`)}`);
  return ["", ...top, "", `  ${paint(DIM, "─".repeat(Math.min(76, width - 4)))}`, ...body, ""];
}

let scroll = 0;
function draw() {
  const width = process.stdout.columns || 80;
  const height = process.stdout.rows || 24;
  const lines = page(width);
  scroll = Math.max(0, Math.min(scroll, lines.length - (height - 1)));
  const visible = lines.slice(scroll, scroll + height - 1);
  while (visible.length < height - 1) visible.push("");
  visible.push(paint(DIM, "  [ Tutup ]   q tutup · scroll / ↑↓ geser".slice(0, width - 1)));
  process.stdout.write(`${ESC}H${visible.map((l) => `${l}${ESC}K`).join("\r\n")}`);
}

function quit() {
  process.stdout.write(`${ESC}?1006l${ESC}?1000l${ESC}?25h${ESC}?1049l`);
  process.exit(0);
}

const move = (step) => { scroll += step; draw(); };

process.stdout.write(`${ESC}?1049h${ESC}?25l${ESC}?1000h${ESC}?1006h`);
process.stdin.setRawMode(true);
process.stdin.setEncoding("utf8");
process.stdin.on("data", (data) => {
  const mouse = [...data.matchAll(/\x1b\[<(\d+);(\d+);(\d+)([Mm])/g)];
  if (mouse.length) {
    for (const [, code, x, y, kind] of mouse) {
      if (code === "64") move(-3);
      else if (code === "65") move(3);
      else if (code === "0" && kind === "M" && Number(y) === process.stdout.rows && Number(x) <= 12) quit();
    }
  } else if (data === "q" || data === "\x1b" || data === "\x03") quit();
  else if (data === "\x1b[A" || data === "k") move(-1);
  else if (data === "\x1b[B" || data === "j") move(1);
  else if (data === "\x1b[5~") move(-10);
  else if (data === "\x1b[6~" || data === " ") move(10);
});
process.stdout.on("resize", draw);
draw();
