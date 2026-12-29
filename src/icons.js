// A character's or realm's icon: two private-use characters drawn by our pixel font
// (left and right half of one square), or an emoji where the font isn't set up.
"use strict";
const config = require("./config");
const { HEROES, REALMS } = require("./lore");

const HERO_BASE = 0xee00;
const REALM_BASE = 0xee80;

// Every drawing in the font: [sprite name, first code point].
const GLYPHS = [
  ...HEROES.flatMap((h, i) => [[h.key, HERO_BASE + i * 4], ...(h.rare ? [[`${h.key}-rare`, HERO_BASE + i * 4 + 2]] : [])]),
  ...REALMS.map((r, i) => [r.key, REALM_BASE + i * 2]),
];
const POINTS = new Map(GLYPHS);

function icon(entry, rare = false) {
  const point = POINTS.get(rare ? `${entry.key}-rare` : entry.key);
  return config.load().pixelIcons ? String.fromCodePoint(point, point + 1) : entry.icon;
}

module.exports = { icon, GLYPHS };
