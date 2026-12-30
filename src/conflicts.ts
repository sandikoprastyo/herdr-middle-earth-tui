// Two agents changing one repository will step on each other. An agent is "in" a repo when its
// session log shows it wrote there lately; without a log, when it runs inside the repo.
// Worktrees are folders of their own, so agents in separate worktrees don't collide.
import type { Agent } from "./types.ts";
import type { Session } from "./sessions.ts";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import fs from "node:fs";
import path from "node:path";

const run = promisify(execFile);
const RECENT_MS = 12 * 60 * 60_000;

export function rootOf(dir: string): string {
  // A worktree has a .git file, a clone a .git folder.
  if (fs.existsSync(path.join(dir, ".git"))) return dir;
  const parent = path.dirname(dir);
  return parent === dir ? "" : rootOf(parent);
}

export interface Conflict {
  repo: string;
  names: string[];
}

export async function conflicts(agents: { agent: Agent; name: string; session: Session | null }[]): Promise<Conflict[]> {
  const repos = new Map<string, { root: string; names: string[] }>();
  for (const { agent, name, session } of agents) {
    const places = session
      ? [...session.edits].filter(([, at]) => at > Date.now() - RECENT_MS).map(([file]) => path.dirname(file))
      : agent.cwd ? [agent.cwd] : [];
    const roots = new Map(places.map((p) => rootOf(path.resolve(p))).filter(Boolean).map((root) => [root.toLowerCase(), root]));
    for (const [key, root] of roots) {
      const repo = repos.get(key) ?? { root, names: [] };
      repo.names.push(name);
      repos.set(key, repo);
    }
  }
  const shared = [...repos.values()].filter((r) => r.names.length > 1);
  // Once everything is committed there is nothing left to overwrite.
  const dirty = await Promise.all(shared.map(async ({ root }) => {
    try { return Boolean((await run("git", ["-C", root, "status", "--porcelain"], { windowsHide: true })).stdout.trim()); } catch { return false; }
  }));
  return shared.filter((_, i) => dirty[i]).map(({ root, names }) => ({ repo: path.basename(root), names }));
}
