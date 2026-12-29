// The data lives in lore.json, shared with the Rust menu.
// Who the sidebar's characters and realms are: the single source for names, icons and wiki text.
// Append only: icon code points and saved spaces follow the order. `reserved` heroes advise, so agents never take their names.

import data from "./lore.json" with { type: "json" };

export interface Entry {
  key: string;
  name: string;
  icon: string;
  title: string;
  facts: [label: string, value: string][];
  story: string[];
  rare?: string;
  reserved?: boolean;
}

const HEROES = data.heroes as unknown as Entry[];
// Order matters: saved spaces remember their realm by position.
const REALMS = data.realms as unknown as Entry[];

// The entry a sidebar label such as "🥔 Samwise the Gardener" refers to.
const heroNamed = (label: unknown) => HEROES.find((h) => [h.rare, h.name].some((n) => n && String(label ?? "").endsWith(n)));

export { HEROES, REALMS, heroNamed };
