// "Sepasang mata": when an agent finishes a turn that changed files, a second run checks its
// report against the diff and leaves the verdict in the Inbox. Off unless chosen: it spends quota.
// `node eye.ts <note.md>` writes the review for the session named in that note.
import type { Agent, Failure } from "./types.ts";
import fs from "node:fs";
import path from "node:path";
import * as config from "./config.ts";
import * as notes from "./gandalf.ts";
import * as sessions from "./sessions.ts";
import { rootOf } from "./conflicts.ts";
import { changedFiles, diff, SECRET } from "./changes.ts";
import { git } from "./summary.ts";
import { t } from "./i18n.ts";

const DIR = path.join(config.DATA, "review");
const MAX_CHARS = 120_000;

const editedSince = (session: sessions.Session) => [...session.edits].filter(([, at]) => at >= session.asked).map(([file]) => file);

// Called by the status line; returns the turn it asked a review for.
export function request(agent: Agent, who: string, reviewed?: number) {
  const session = sessions.read(agent);
  if (!session?.asked || session.asked === reviewed || !editedSince(session).length) return reviewed;
  notes.ask(notes.create(`${t("eye.title", { who, task: session.title.slice(0, 80) })}\nSession: ${sessions.fileOf(agent)}`), import.meta.filename);
  return session.asked;
}

// What the turn changed, per repo: what is still uncommitted and what it committed.
async function changes(session: sessions.Session) {
  const repos = new Map<string, Set<string>>();
  for (const file of editedSince(session)) {
    const root = rootOf(path.dirname(file));
    const relative = root && path.relative(root, file).replaceAll("\\", "/");
    if (!root || SECRET.test(relative)) continue;
    repos.set(root, (repos.get(root) ?? new Set()).add(relative));
  }
  const parts: string[] = [];
  for (const [root, files] of repos) {
    parts.push(`### Repo ${path.basename(root)}`);
    const since = `--since=@${Math.floor(session.asked / 1000)}`;
    const committed = await git(root, "log", since, "-p", "--no-renames", "--pretty=commit %h %s", "--", ...files);
    if (committed) parts.push(committed);
    for (const f of await changedFiles(root)) {
      if (files.has(f.file)) parts.push(`=== uncommitted: ${f.code} ${f.file}\n${(await diff(root, f)).join("\n")}`);
    }
  }
  return parts.join("\n\n");
}

async function review(noteFile: string) {
  try {
    const file = notes.parse(noteFile).turns[0].text.match(/^Session: (.+)$/m)![1].trim();
    const session = sessions.read({ agent_session: { agent: "", kind: "path", value: file } } as Agent)!;
    let body = await changes(session);
    if (body.length > MAX_CHARS) body = `${body.slice(0, MAX_CHARS)}\n\n${t("eye.truncated")}`;
    fs.mkdirSync(DIR, { recursive: true });
    const attachment = path.join(DIR, `${path.basename(noteFile, ".md")}.diff.txt`);
    fs.writeFileSync(attachment, body || t("eye.noDiff"));
    notes.omp(noteFile, t("prompt.eye"), t("prompt.eyeTask", { task: session.title, report: session.report || t("eye.noReport") }), [attachment]);
  } catch (error) {
    notes.fail(noteFile, (error as Failure).message);
  }
}

if (process.argv[1] === import.meta.filename) review(process.argv[2]);
