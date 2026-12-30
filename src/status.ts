// Middle-earth for the Herdr TUI. Herdr runs this every few seconds (ui.tab_bar_right):
// it casts a hero on each agent, reports sidebar tokens and prints the status line.
// Casting and context/model parsing follow joaovitorwoliveira/herdr-middle-earth (MIT).
import type { Agent, Failure, Workspace } from "./types.ts";
import { execFile, execFileSync, spawn } from "node:child_process";
import { promisify } from "node:util";
import fs from "node:fs";
import path from "node:path";
import { DATA, load, readJson } from "./config.ts";
import { toast } from "./toast.ts";
import * as lore from "./lore.ts";
import { icon } from "./icons.ts";
import { t, type Key } from "./i18n.ts";
import { castMember, type Member } from "./cast.ts";
import * as eye from "./eye.ts";

const STATE = path.join(DATA, "state.json");
const USAGE = path.join(DATA, "usage.json");
const HERDR = process.env.HERDR_BIN_PATH || "herdr";
const USAGE_EVERY_MS = 5 * 60_000;

// Gandalf answers the Inbox, so no ordinary agent takes his name.
const HEROES = Object.fromEntries(lore.HEROES.filter((h) => h.key !== "gandalf" && !h.reserved).map((h) => [h.name, h]));
const REALMS = lore.REALMS.map((r) => `${icon(r)} ${r.name}`);
const JOURNEY: [number, Key][] = [[60, "status.mordor"], [30, "status.wild"], [10, "status.far"], [0, "status.road"]];
const STATUS: Record<string, Key> = { idle: "status.idle", blocked: "status.blocked", done: "status.done", unknown: "status.unknown" };

const writeJson = (file: string, data: unknown) => {
  fs.writeFileSync(`${file}.tmp`, JSON.stringify(data));
  fs.renameSync(`${file}.tmp`, file);
};

const run = promisify(execFile);
const herdr = async (...args: string[]) => (await run(HERDR, args, { windowsHide: true, encoding: "utf8" })).stdout;
const api = async (...args: string[]) => JSON.parse(await herdr(...args)).result;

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

// A terminal title that is only a folder or a program name says nothing about the task.
const NOT_A_TASK = /^([a-z]:[\\/]|[\\/~])|\\|\.(exe|cmd|bat|com|ps1)$|^(windows powershell|powershell|pwsh|cmd|bash|zsh|node|omp|claude)$/i;

const bar = (pct: number) => {
  const full = Math.round(pct / 12.5);
  return `${"━".repeat(full)}${"─".repeat(8 - full)} ${pct}%`;
};

const nameOf = (member: Member) => {
  const hero = HEROES[member.hero];
  const rare = member.rare && Boolean(hero.rare);
  return `${icon(hero, rare)} ${rare ? hero.rare : member.hero}`;
};

async function updateAgent(agent: Agent, member: Member, since: number, place: string) {
  const name = nameOf(member);
  const minutes = (Date.now() - since) / 60_000;
  const status = t(agent.agent_status === "working"
    ? JOURNEY.find(([from]) => minutes >= from)![1]
    : STATUS[agent.agent_status] ?? STATUS.unknown);
  const { model, ctx } = parseScreen(await herdr("pane", "read", agent.pane_id, "--source", "visible"));

  // The program running the hero: omp, claude, codex, ...
  const want: Record<string, string> = { status, app: agent.agent, place };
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

  const { notify, secondEye } = load();
  const jobs: Promise<unknown>[] = [];
  const realmOf = (id: string) => REALMS[(state.realms[id] ??= Object.keys(state.realms).length % REALMS.length)];
  // Spaces take their realms in listing order, before any agent asks for one.
  for (const ws of workspaces) realmOf(ws.workspace_id);
  for (const agent of agents) {
    const member = castMember(state.cast, agent, agents, Object.keys(HEROES));
    const before = member.status;
    if (before !== agent.agent_status) {
      member.status = agent.agent_status;
      member.since = Date.now();
    }
    jobs.push(updateAgent(agent, member, member.since!, realmOf(agent.workspace_id)));

    // Nothing is announced for an agent seen for the first time.
    const blocked = agent.agent_status === "blocked" && before !== undefined && before !== "blocked";
    // "idle" after blocked means I answered it myself; "done" means it finished unseen.
    const finished = (before === "working" && (agent.agent_status === "done" || agent.agent_status === "idle"))
      || (before === "blocked" && agent.agent_status === "done");
    if (notify && (blocked || finished)) {
      const who = nameOf(member).replace(/^\S+ /, "");
      // The realm without its icon, then the task; never a path, which a toast would show to anyone.
      const task = agent.terminal_title_stripped?.trim() ?? "";
      const body = [realmOf(agent.workspace_id).replace(/^\S+ /, ""), NOT_A_TASK.test(task) ? "" : task].filter(Boolean).join(" · ");
      jobs.push(toast(t(blocked ? "toast.blocked" : "toast.done", { who }), body));
    }
    if (secondEye && finished) {
      try { member.reviewed = eye.request(agent, nameOf(member).replace(/^\S+ /, ""), member.reviewed); } catch (error) { console.error((error as Failure).message); }
    }
  }
  for (const ws of workspaces) {
    const realm = realmOf(ws.workspace_id);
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
  const parts = (["blocked", "done", "working", "idle"] as const)
    .flatMap((s) => (count(s) ? [t(`line.${s}`, { count: count(s) })] : []));
  console.log([parts.join(" · ") || t("line.quiet"), usage.text].filter(Boolean).join("  |  "));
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
