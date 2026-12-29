import fs from "node:fs";
import path from "node:path";

// The sprites are SVGs made only of 1-unit-high <rect>s on a square grid.
// Rows of "r;g;b" colours; null is transparent.
export type Pixels = (string | null)[][];

function sprite(name: string): Pixels {
  const svg = fs.readFileSync(path.join(import.meta.dirname, "sprites", `${name}.svg`), "utf8");
  const size = Number(svg.match(/viewBox="0 0 (\d+)/)![1]);
  const pixels: Pixels = Array.from({ length: size }, () => Array<string | null>(size).fill(null));
  for (const [rect] of svg.matchAll(/<rect [^>]*>/g)) {
    const at = (attr: string, fallback: string | number) => rect.match(new RegExp(`\\s${attr}="([^"]*)"`))?.[1] ?? fallback;
    const [x, y, w, h] = ["x", "y", "width", "height"].map((a) => Number(at(a, 0)));
    const fill = String(at("fill", ""));
    if (!/^#[0-9a-f]{6}$/i.test(fill)) continue;
    const color = [1, 3, 5].map((i) => parseInt(fill.slice(i, i + 2), 16)).join(";");
    for (let row = y; row < Math.min(size, y + h); row++) pixels[row].fill(color, x, Math.min(size, x + w));
  }
  return pixels;
}

export { sprite };
