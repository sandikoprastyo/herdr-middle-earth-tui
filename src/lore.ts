// The data lives in lore.json, shared with the Rust menu.
// Who the sidebar's characters and realms are: the single source for names, icons and wiki text.
// Append only: icon code points and saved spaces follow the order. `reserved` heroes advise, so agents never take their names.

import type { Lang } from "./i18n.ts";
import data from "./lore.json" with { type: "json" };

// The wiki text of one entry in one language. Names are never translated.
export interface Text {
  title: string;
  facts: string[][]; // [label, value]
  story: string[];
}

export interface Entry extends Record<Lang, Text> {
  key: string;
  name: string;
  icon: string;
  rare?: string;
  reserved?: boolean;
}

const HEROES: Entry[] = data.heroes;
// Order matters: saved spaces remember their realm by position.
const REALMS: Entry[] = data.realms;

// The entry a sidebar label such as "🥔 Samwise the Gardener" refers to.
const heroNamed = (label: unknown) => HEROES.find((h) => [h.rare, h.name].some((n) => n && String(label ?? "").endsWith(n)));

export { HEROES, REALMS, heroNamed };
