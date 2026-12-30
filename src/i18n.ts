// Every string people see, in text.json, shared with the Rust menu. A key missing a language, or a
// key that doesn't exist, fails `pnpm typecheck`.
import TEXT from "./text.json" with { type: "json" };
import * as config from "./config.ts";

export type Lang = "en" | "id";
export type Key = keyof typeof TEXT;
TEXT satisfies Record<Key, Record<Lang, string>>;

// Read each time: a change in Setting, here or in another menu, shows at the next draw.
const language = (): Lang => (config.load().language === "id" ? "id" : "en");
// For toLocaleDateString and friends.
const locale = () => (language() === "id" ? "id-ID" : "en-GB");

// "{name}" in a text is replaced by params.name.
const t = (key: Key, params: Record<string, string | number> = {}) =>
  TEXT[key][language()].replace(/\{(\w+)\}/g, (whole, name: string) => String(params[name] ?? whole));

export { t, language, locale };
