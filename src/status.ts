// Middle-earth for the Herdr TUI. Herdr runs this every few seconds (ui.tab_bar_right):
// it casts a hero on each agent, reports sidebar tokens and prints the status line.
// Casting and context/model parsing follow joaovitorwoliveira/herdr-middle-earth (MIT).
import type { Agent, Failure, Workspace } from "./types.ts";
import { execFile, execFileSync, spawn } from "node:child_process";
import { promisify } from "node:util";
import fs from "node:fs";
import path from "node:path";
import { DATA, readJson } from "./config.ts";
import * as lore from "./lore.ts";
import { icon } from "./icons.ts";

const STATE = path.join(DATA, "state.json");
const USAGE = path.join(DATA, "usage.json");
const HERDR = process.env.HERDR_BIN_PATH || "herdr";
const USAGE_EVERY_MS = 5 * 60_000;

// Gandalf answers the Inbox, so no ordinary agent takes his name.
const HEROES = Object.fromEntries(lore.HEROES.filter((h) => h.key !== "gandalf" && !h.reserved).map((h) => [h.name, h]));
const REALMS = lore.REALMS.map((r) => `${icon(r)} ${r.name}`);
const JOURNEY: [number, string][] = [[60, "Into Mordor"], [30, "Into the Wild"], [10, "Far from home"], [0, "On the road"]];
const STATUS: Record<string, string> = { idle: "Resting", blocked: "Awaits counsel", done: "Returned", unknown: "Lost" };

interface Member {
  hero: string;
  rare: boolean;
  status?: string;
  since?: number;
}

const writeJson = (file: string, data: unknown) => {
  fs.writeFileSync(`${file}.tmp`, JSON.stringify(data));
  fs.renameSync(`${file}.tmp`, file);
};

const run = promisify(execFile);
const herdr = async (...args: string[]) => (await run(HERDR, args, { windowsHide: true, encoding: "utf8" })).stdout;
const api = async (...args: string[]) => JSON.parse(await herdr(...args)).result;

function cast(used: string[]): Member {
  const count = (name: string) => used.filter((u) => u === name).length;
  const names = Object.keys(HEROES);
  const fewest = Math.min(...names.map(count));
  const free = names.filter((n) => count(n) === fewest);
  const hero = free[Math.floor(Math.random() * free.length)];
  return { hero, rare: Math.random() < 0.1 };
}

// Statuslines sit at the bottom, so only the last lines count, newest first.
function parseScreen(text: string) {
  const lines = text.split("\n").filter((l) => l.trim()).slice(-12).reverse();
  const first = (patterns: RegExp[]) => {
    for (const line of lines) {
      for (const p of patterns) {
        const m = line.match(p);
        if (m) return m[1];
      }
    }
    return null;
  };
  const left = first([/Context left until auto-compact:\s*(\d{1,3})%/i, /(\d{1,3})% context left/i]);
  const used = first([
    /▶[─╎┃]*(\d{1,3})%/, // omp
    /\bctx (\d{1,3})%/,
    /[▓█▒░]{3,}\s*(\d{1,3})%/,
    /(\d{1,3}(?:\.\d+)?)%\/\d+(?:\.\d+)?[kKmM]\b/, // pi
  ]);
  const ctx = used !== null ? Math.round(Number(used)) : left !== null ? 100 - Number(left) : null;
  const model = first([
    /\b(Gemini(?: [\w.]+){1,3}) (?:· (?:low|medium|high)\b|\((?:Low|Medium|High)\))/i, // agy
    /\([\w.-]+\)\s+(\S+)\s+•/,
    /\b((?:Opus|Sonnet|Haiku|Fable) \d+(?:\.\d+)?)\b/,
    /\b(gpt-[\w.-]+)/,
  ]);
  return { model, ctx: ctx === null ? null : Math.max(0, Math.min(100, ctx)) };
}

const bar = (pct: number) => {
  const full = Math.round(pct / 12.5);
  return `${"━".repeat(full)}${"─".repeat(8 - full)} ${pct}%`;
};

async function updateAgent(agent: Agent, member: Member, since: number) {
  const hero = HEROES[member.hero];
  const rare = member.rare && Boolean(hero.rare);
  const name = `${icon(hero, rare)} ${rare ? hero.rare : member.hero}`;
  const minutes = (Date.now() - since) / 60_000;
  const status = agent.agent_status === "working"
    ? JOURNEY.find(([from]) => minutes >= from)![1]
    : STATUS[agent.agent_status] ?? STATUS.unknown;
  const { model, ctx } = parseScreen(await herdr("pane", "read", agent.pane_id, "--source", "visible"));

  // The program running the hero: omp, claude, codex, ...
  const want: Record<string, string> = { status, app: agent.agent };
  // Keep the last reading while the statusline is scrolled away or covered.
  if (model) want.model = model;
  if (ctx !== null) want.ctx = bar(ctx);

  const have = agent.tokens ?? {};
  const args: string[] = [];
  // Another program took over the pane: its predecessor's readings are not its own.
  if (have.app !== agent.agent) {
    for (const key of ["model", "ctx"]) if (key in have && !(key in want)) args.push("--clear-token", key);
  }
  for (const [key, value] of Object.entries(want)) {
    if (have[key] !== value) args.push("--token", `${key}=${value}`);
  }
  if (agent.display_agent !== name) args.push("--agent", agent.agent, "--display-agent", name);
  if (args.length) await herdr("pane", "report-metadata", agent.pane_id, "--source", "middle-earth", ...args);
}

async function main() {
  fs.mkdirSync(DATA, { recursive: true });
  const [{ agents }, { workspaces }]: [{ agents: Agent[] }, { workspaces: Workspace[] }] = await Promise.all([api("agent", "list"), api("workspace", "list")]);
  const state = readJson<{ cast: Record<string, Member>; realms: Record<string, number> }>(STATE, { cast: {}, realms: {} });

  const alive = new Set(agents.map((a) => a.terminal_id));
  for (const id of Object.keys(state.cast)) if (!alive.has(id)) delete state.cast[id];

  const jobs: Promise<unknown>[] = [];
  for (const agent of agents) {
    if (!HEROES[state.cast[agent.terminal_id]?.hero]) state.cast[agent.terminal_id] = cast(Object.values(state.cast).map((c) => c.hero));
    const member = state.cast[agent.terminal_id];
    if (member.status !== agent.agent_status) {
      member.status = agent.agent_status;
      member.since = Date.now();
    }
    jobs.push(updateAgent(agent, member, member.since!));
  }
  for (const ws of workspaces) {
    state.realms[ws.workspace_id] ??= Object.keys(state.realms).length % REALMS.length;
    const realm = REALMS[state.realms[ws.workspace_id]];
    if (ws.tokens?.realm !== realm) {
      jobs.push(herdr("workspace", "report-metadata", ws.workspace_id, "--source", "middle-earth", "--token", `realm=${realm}`));
    }
  }
  // A pane can close between the listing and the report; the rest must still go through.
  for (const result of await Promise.allSettled(jobs)) {
    if (result.status === "rejected") console.error((result.reason as Failure).message);
  }
  writeJson(STATE, state);

  const usage = readJson(USAGE, { at: 0, text: "" });
  if (Date.now() - usage.at > USAGE_EVERY_MS) {
    writeJson(USAGE, { ...usage, at: Date.now() });
    spawn(process.execPath, [import.meta.filename, "--usage"], { detached: true, stdio: "ignore", windowsHide: true }).unref();
  }

  const count = (s: string) => agents.filter((a) => a.agent_status === s).length;
  const parts = ([
    [count("blocked"), "awaiting counsel"],
    [count("done"), "returned"],
    [count("working"), "on the road"],
    [count("idle"), "resting"],
  ] as [number, string][]).filter(([n]) => n).map(([n, label]) => `${n} ${label}`);
  console.log([parts.join(" · ") || "The road is quiet", usage.text].filter(Boolean).join("  |  "));
}

function refreshUsage() {
  const out = execFileSync("claude", ["-p", "/usage", "--safe-mode", "--no-session-persistence", "--output-format", "json"],
    { encoding: "utf8", windowsHide: true, timeout: 60_000 });
  const text = JSON.parse(out).result ?? "";
  const used = (label: string) => text.split("\n").find((l: string) => l.startsWith(label))?.match(/: (\d+)% used/)?.[1];
  const session = used("Current session");
  const week = used("Current week (all models)");
  writeJson(USAGE, { at: Date.now(), text: session && week ? `Claude ${session}% · 7d ${week}%` : "" });
}

if (process.argv[2] === "--usage") refreshUsage();
else main();
