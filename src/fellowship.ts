// The Fellowship board (what each agent is on, for how long, and what it last said) and
// "Lanjutkan semalam": asking agents that stopped overnight, or before a restart, to go on.
import type { Agent } from "./types.ts";
import type { Member } from "./cast.ts";
import type { Session } from "./sessions.ts";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import path from "node:path";
import { DATA, readJson } from "./config.ts";
import { keyOf } from "./cast.ts";

const run = promisify(execFile);
const HERDR = process.env.HERDR_BIN_PATH || "herdr";
const herdr = async (...args: string[]) => (await run(HERDR, args, { windowsHide: true, encoding: "utf8" })).stdout;

const HOUR = 60 * 60_000;
const OVERNIGHT_MS = 6 * HOUR;
// Older than this is history, not last night.
const STALE_MS = 72 * HOUR;
// A question on screen that only I may answer: folder trust, permission, yes or no.
const ASKING = /trust (this|the|these)|trust the files|do you (trust|want to)|\(y\/n\)|\[y\/n\]|❯\s*1\.\s*yes|allow (once|always)|requires? (your )?(approval|permission)|press enter to (confirm|continue)/i;
const GO_ON = "Lanjutkan tugas terakhirmu yang belum selesai. Jangan ulangi yang sudah dikerjakan. Kalau sudah selesai semua, cukup laporkan hasilnya.";

const span = (ms: number) => {
  const minutes = Math.max(0, Math.floor(ms / 60_000));
  if (minutes < 60) return `${minutes}m`;
  return minutes < 48 * 60 ? `${Math.floor(minutes / 60)}j ${minutes % 60}m` : `${Math.floor(minutes / 1440)} hari`;
};

export interface Card {
  task: string;
  time: string;
  report: string;
  behind: boolean; // stopped overnight or before a restart, and not continued since
}

// status.ts keeps the casting record this reads.
export const members = () => readJson<{ cast?: Record<string, Member> }>(path.join(DATA, "state.json"), {}).cast ?? {};

export function card(agent: Agent, session: Session | null, member: Member | undefined, now = Date.now()): Card {
  const running = agent.agent_status === "working" || agent.agent_status === "blocked";
  let time = member?.since ? `⏱ ${span(now - member.since)}` : "";
  if (session?.asked) {
    time = running ? `⏱ jalan ${span(now - session.asked)}` : `⏱ ${span(session.last - session.asked)}, selesai ${span(now - session.last)} lalu`;
  }
  const age = now - (session?.last ?? 0);
  const restored = Boolean(member?.restored && session && session.last < member.restored);
  const overnight = Boolean(session && session.last < new Date(now).setHours(0, 0, 0, 0) && age > OVERNIGHT_MS);
  return {
    task: session?.title || agent.terminal_title_stripped || agent.cwd || "",
    time,
    report: session?.report ?? "",
    behind: agent.agent_status !== "working" && Boolean(session?.asked) && age < STALE_MS && (restored || overnight),
  };
}

export const memberOf = (cast: Record<string, Member>, agent: Agent) => cast[keyOf(agent)];

// Asks one agent to go on, unless it is waiting on a question: that one is mine to answer.
// Returns why it was left alone, or "" when the message went in.
export async function resume(pane: string) {
  const { agents }: { agents: Agent[] } = JSON.parse(await herdr("agent", "list")).result;
  const agent = agents.find((a) => a.pane_id === pane);
  if (!agent) return "sudah tidak ada";
  if (agent.agent_status === "working") return "sudah jalan";
  if (agent.agent_status !== "idle" && agent.agent_status !== "done") return "menunggu jawaban lu, jawab sendiri";
  const screen = (await herdr("pane", "read", pane, "--source", "visible")).split("\n").filter((l) => l.trim()).slice(-20).join("\n");
  if (ASKING.test(screen)) return "layarnya sedang bertanya (trust/izin), jawab sendiri";
  // Herdr refuses this too when it knows the agent is blocked.
  await herdr("agent", "prompt", pane, GO_ON);
  return "";
}
