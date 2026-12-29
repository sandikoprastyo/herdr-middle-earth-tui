// A character's or realm's icon: two private-use characters drawn by our pixel font
// (left and right half of one square), or an emoji where the font isn't set up.
import type { Entry } from "./lore.ts";
import * as config from "./config.ts";
import { HEROES, REALMS } from "./lore.ts";

const HERO_BASE = 0xee00;
const REALM_BASE = 0xee80;

// Every drawing in the font: [sprite name, first code point].
const GLYPHS: [name: string, point: number][] = [
  ...HEROES.flatMap((h, i): [string, number][] => [[h.key, HERO_BASE + i * 4], ...(h.rare ? [[`${h.key}-rare`, HERO_BASE + i * 4 + 2] as [string, number]] : [])]),
  ...REALMS.map((r, i): [string, number] => [r.key, REALM_BASE + i * 2]),
];
const POINTS = new Map(GLYPHS);

function icon(entry: Entry, rare = false) {
  const point = POINTS.get(rare ? `${entry.key}-rare` : entry.key)!;
  return config.load().pixelIcons ? String.fromCodePoint(point, point + 1) : entry.icon;
}

export { icon, GLYPHS };
