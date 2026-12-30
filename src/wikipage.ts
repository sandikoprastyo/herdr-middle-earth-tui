// A wiki page as terminal lines: pixel art drawn with half blocks, facts, then the story.
import type { Pixels } from "./sprite.ts";
import { HEROES, REALMS } from "./lore.ts";
import { sprite } from "./sprite.ts";
import { icon } from "./icons.ts";
import { t, language } from "./i18n.ts";

const ESC = "\x1b[";
const paint = (code: string, text: string) => `${ESC}${code}m${text}${ESC}0m`;
const ACCENT = "1;38;2;224;102;46";
const DIM = "38;2;160;142;118";

// Two pixel rows per text row: the upper one is the glyph's colour, the lower its background.
function blocks(pixels: Pixels) {
  const lines: string[] = [];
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

function wrap(text: string, width: number) {
  const lines = [""];
  for (const word of text.split(" ")) {
    const last = lines.at(-1)!;
    if (last && [...last].length + [...word].length + 1 > width) lines.push(word);
    else lines[lines.length - 1] = last ? `${last} ${word}` : word;
  }
  return lines;
}

function page(key: string, rare: boolean, width: number): string[] {
  const hero = HEROES.find((h) => h.key === key);
  const entry = hero ?? REALMS.find((r) => r.key === key);
  if (!entry) return ["", `  ${t("wiki.notFound", { key })}`];
  const name = (hero && rare && hero.rare) || entry.name;
  const text = entry[language()];
  const art = blocks(sprite(hero ? (rare ? `${key}-rare` : key) : key));
  const artWidth = sprite(key).length;
  const beside = width >= artWidth + 40;
  const textWidth = Math.max(20, Math.min(76, width - 4 - (beside ? artWidth + 3 : 0)));
  const head = [paint(ACCENT, `${icon(entry, Boolean(hero) && rare)}  ${name.toUpperCase()}`), ...wrap(text.title, textWidth).map((l) => paint(DIM, l)), ""];
  for (const [label, value] of text.facts) {
    wrap(value, textWidth - 15).forEach((part, i) => head.push(`${paint(DIM, (i ? "" : label).padEnd(14))} ${part}`));
  }
  const top = beside
    ? Array.from({ length: Math.max(art.length, head.length) }, (_, i) => `  ${art[i] ?? " ".repeat(artWidth)}   ${head[i] ?? ""}`)
    : [...art.map((l) => `  ${l}`), "", ...head.map((l) => `  ${l}`)];
  const body = text.story.flatMap((paragraph) => ["", ...wrap(paragraph, Math.min(76, width - 4)).map((l) => `  ${l}`)]);
  if (hero?.rare && !rare) body.push("", `  ${paint(DIM, t("wiki.rareEdition", { name: hero.rare }))}`);
  return ["", ...top, "", `  ${paint(DIM, "─".repeat(Math.min(76, width - 4)))}`, ...body, ""];
}

export { page };
