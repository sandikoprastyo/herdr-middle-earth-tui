// Loaded only into an omp that `hme-tui faramir` starts: every tool call passes here first, and
// anything not listed is refused. ALLOWED is written above this text at each start.
// omp goes on without an extension that fails to load, so the start names the tool registered here
// in --tools: without this file omp refuses that name and does not start.
declare const ALLOWED: { read: string[]; reports: string; handoff: string };
import * as fs from "node:fs";
import * as path from "node:path";
import type { ExtensionAPI } from "@oh-my-pi/pi-coding-agent";

/** Where a path really leads: links followed in the part that exists. */
function real(file: string): string {
  let head = path.resolve(file);
  const tail: string[] = [];
  while (!fs.existsSync(head) && path.dirname(head) !== head) {
    tail.unshift(path.basename(head));
    head = path.dirname(head);
  }
  if (fs.existsSync(head)) head = fs.realpathSync.native(head);
  return path.join(head, ...tail).toLowerCase();
}

function inside(file: string, root: string): boolean {
  return root !== "" && (file === real(root) || file.startsWith(real(root) + path.sep));
}

/** The file behind one plain path, or null when it is anything else. */
function local(spec: string, cwd: string): string | null {
  const bare = spec.trim().replace(/(?::(?:raw|img|conflicts|-?\d[\d,+-]*))+$/i, "");
  // No "..", "~", "$VAR", a second path after a space or comma, or a ":" past the drive letter.
  if (/\.\.|^~|\$|[\s,](?:[a-z]:|[\\/~])/i.test(bare) || bare.indexOf(":", 2) !== -1) return null;
  return real(path.resolve(cwd, bare));
}

function mayRead(spec: string, cwd: string): boolean {
  if (/^https?:\/\//i.test(spec)) return true;
  if (/^(?:local:\/\/|skill:\/\/faramir-research(?=$|[/:]))/.test(spec)) return !spec.includes("..");
  return spec.split(";").every((part) => {
    const file = local(part, cwd);
    return file !== null && [cwd, ...ALLOWED.read].some((root) => inside(file, root));
  });
}

function mayWrite(spec: string, cwd: string): boolean {
  const file = /:\/\//.test(spec) ? null : local(spec, cwd);
  if (file === null || spec.trim() !== spec || /:[^\\/]*$/.test(spec.slice(2))) return false;
  if (file.endsWith(".result.md") && ALLOWED.handoff && path.dirname(file) === real(ALLOWED.handoff)) return true;
  return file.endsWith(".md") && inside(file, ALLOWED.reports);
}

function refusal(tool: string, input: Record<string, unknown>, cwd: string): string | undefined {
  const target = input.path === undefined ? "." : String(input.path);
  switch (tool) {
    case "web_search":
    case "faramir_guard":
      return;
    case "read":
    case "grep":
    case "glob":
      return mayRead(target, cwd) ? undefined : `reading "${target}" is outside what you may read`;
    case "write":
      return mayWrite(target, cwd) ? undefined : "you may write only a .md report in Research or a .result.md in handoff";
    default:
      return `the tool "${tool}" is not available to Faramir`;
  }
}

export default function faramirGuard(pi: ExtensionAPI): void {
  pi.registerTool({
    name: "faramir_guard",
    label: "Faramir's limits",
    description: "Says what Faramir may read and write.",
    parameters: pi.zod.object({}),
    async execute() {
      return { content: [{ type: "text", text: JSON.stringify(ALLOWED) }] };
    },
  });
  pi.on("tool_call", async (event, ctx) => {
    const why = refusal(event.toolName, event.input as Record<string, unknown>, ctx.cwd);
    if (why) return { block: true, reason: `Faramir: ${why}.` };
  });
}
