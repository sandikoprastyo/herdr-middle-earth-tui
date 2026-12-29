"use strict";
const fs = require("node:fs");
const path = require("node:path");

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

module.exports = { sprite };
