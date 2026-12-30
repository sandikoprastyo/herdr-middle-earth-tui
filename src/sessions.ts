// What an agent has been doing, read from the session log its program writes (omp and claude).
// Read only. A log is parsed once and then only for what was appended to it.
import type { Agent } from "./types.ts";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const CLAUDE = path.join(os.homedir(), ".claude", "projects");

export interface Session {
  title: string; // the program's own title, else my first request
  asked: number; // when my last request arrived
  last: number; // when the agent or I last said something
  report: string; // the agent's last answer
  edits: Map<string, number>; // absolute path -> when it was last written
}

interface Log extends Session {
  offset: number;
  tail: Buffer;
  cwd: string;
  named: boolean;
}

const logs = new Map<string, Log>();
const claudeFiles = new Map<string, string>();

const fresh = (): Log => ({ title: "", asked: 0, last: 0, report: "", edits: new Map(), offset: 0, tail: Buffer.alloc(0), cwd: "", named: false });

// The log behind an agent, or "" when its program keeps none we can read.
function fileOf(agent: Agent) {
  const session = agent.agent_session;
  if (!session?.value) return "";
  if (session.kind === "path") return session.value;
  if (session.agent !== "claude") return "";
  const known = claudeFiles.get(session.value);
  if (known) return known;
  let projects: string[] = [];
  try { projects = fs.readdirSync(CLAUDE); } catch {}
  const file = projects.map((p) => path.join(CLAUDE, p, `${session.value}.jsonl`)).find((f) => fs.existsSync(f));
  if (file) claudeFiles.set(session.value, file);
  return file ?? "";
}

const textOf = (content: unknown) =>
  typeof content === "string" ? content
    : Array.isArray(content) ? content.filter((c) => c?.type === "text").map((c) => c.text).join("\n")
    : "";

function written(log: Log, file: unknown, at: number) {
  // Internal addresses such as local:// are not files of a project.
  if (typeof file !== "string" || !file || /^[a-z][a-z0-9+.-]+:\/\//i.test(file)) return;
  log.edits.set(path.resolve(log.cwd || ".", file), at);
}

function tool(log: Log, name: string, args: Record<string, unknown> | undefined, at: number) {
  if (/^(write|edit|multiedit|notebookedit|ast_edit)$/i.test(name)) {
    written(log, args?.file_path ?? args?.path ?? args?.notebook_path, at);
    for (const [, file] of String(args?.input ?? "").matchAll(/^@@:open (.+)$/gm)) written(log, file.trim(), at);
  }
}

// One line of a log; `own` is false for a subagent's log, of which only the writes count.
function feed(log: Log, line: string, own: boolean) {
  let entry;
  try { entry = JSON.parse(line); } catch { return; }
  if (entry.cwd) log.cwd = entry.cwd;
  if ((entry.type === "title" || entry.type === "title_change") && entry.title && own) {
    log.title = entry.title;
    log.named = true;
  }
  if (entry.type === "ai-title" && entry.aiTitle && own) {
    log.title = entry.aiTitle;
    log.named = true;
  }
  // omp writes "message" entries, claude "user" and "assistant" ones.
  const message = entry.message;
  const role = message?.role;
  if (!message || (role !== "user" && role !== "assistant")) return;
  const at = Date.parse(entry.timestamp) || 0;
  const content = Array.isArray(message.content) ? message.content : [];
  for (const part of content) {
    if (part?.type === "toolCall") tool(log, part.name, part.arguments, at);
    if (part?.type === "tool_use") tool(log, part.name, part.input, at);
  }
  if (!own || entry.isSidechain || entry.isMeta) return;
  const text = textOf(message.content).trim();
  if (role === "assistant") {
    log.last = at;
    if (text) log.report = text;
  } else if (text && !text.startsWith("<") && !content.some((c: { type?: string }) => c?.type === "tool_result")) {
    log.asked = log.last = at;
    if (!log.named && !log.title) log.title = text.split("\n")[0];
  }
}

function follow(file: string, log: Log, own: boolean) {
  const { size } = fs.statSync(file);
  // A shorter file was rewritten: start over.
  if (size < log.offset) Object.assign(log, fresh());
  if (size === log.offset) return;
  const added = Buffer.alloc(size - log.offset);
  const fd = fs.openSync(file, "r");
  const got = fs.readSync(fd, added, 0, added.length, log.offset);
  fs.closeSync(fd);
  log.offset += got;
  const all = Buffer.concat([log.tail, added.subarray(0, got)]);
  const end = all.lastIndexOf(10) + 1;
  log.tail = all.subarray(end);
  for (const line of all.toString("utf8", 0, end).split("\n")) if (line) feed(log, line, own);
}

function open(file: string, own: boolean) {
  let log = logs.get(file);
  if (!log) logs.set(file, log = fresh());
  follow(file, log, own);
  return log;
}

function read(agent: Agent): Session | null {
  const file = fileOf(agent);
  if (!file) return null;
  let main: Log;
  try { main = open(file, true); } catch { return null; }
  const edits = new Map(main.edits);
  // Subagents write their own logs beside the session: omp in <session>/, claude in <session>/subagents/.
  const beside = file.replace(/\.jsonl$/, "");
  for (const dir of [beside, path.join(beside, "subagents")]) {
    let names: string[] = [];
    try { names = fs.readdirSync(dir).filter((n) => n.endsWith(".jsonl")); } catch {}
    for (const name of names) {
      try {
        for (const [edited, at] of open(path.join(dir, name), false).edits) if (at > (edits.get(edited) ?? 0)) edits.set(edited, at);
      } catch {}
    }
  }
  const { title, asked, last, report } = main;
  return { title, asked, last, report, edits };
}

export { read, fileOf };
