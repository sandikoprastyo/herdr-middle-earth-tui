// /fellowship: pick a running Herdr agent from a list, without calling the model.
// Also gives the coordinator session its name "gandalf" back after Herdr drops it.
import { readFile, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import type { ExtensionAPI, ExtensionContext } from "@oh-my-pi/pi-coding-agent";

interface Agent {
  pane_id: string;
  name?: string;
  agent_session?: { value: string };
  agent: string;
  agent_status: string;
  display_agent?: string;
  tokens?: Record<string, string>;
}

export default function (pi: ExtensionAPI) {
  const pane = process.env.HERDR_PANE_ID;
  // The id of the omp session that last held the name. One file for all sessions, so a newer
  // coordinator replaces the older one; /new has another id, and `!cd` and resume keep theirs.
  const mark = join(process.env.APPDATA ?? "", "herdr", "middle-earth", "coordinator");

  async function keepName(ctx: ExtensionContext, tries: number) {
    if (!pane || ctx.agent.kind === "sub") return;
    let agents: Agent[], own: Agent | undefined, id: string;
    for (;;) {
      const result = await pi.exec("herdr", ["agent", "list"]);
      if (result.code !== 0) return;
      agents = JSON.parse(result.stdout).result.agents;
      own = agents.find((a) => a.pane_id === pane);
      id = ctx.sessionManager.getSessionId();
      // Only act once Herdr knows this session: a report of a new one arriving later drops the
      // name again, and a name not yet dropped belongs to the previous session.
      const known = own?.agent_session?.value;
      if (known && (known === ctx.sessionManager.getSessionFile() || known === id)) break;
      if (--tries <= 0) return;
      await Bun.sleep(1000);
    }

    if (own!.name === "gandalf") return writeFile(mark, id);
    if ((await readFile(mark, "utf8").catch(() => "")) !== id) return;
    // Someone else is Gandalf now: this session does not take the name back later.
    if (agents.some((a) => a.name === "gandalf")) return rm(mark, { force: true });
    if (!own!.name) await pi.exec("herdr", ["agent", "rename", pane, "gandalf"]);
  }

  const keep = (ctx: ExtensionContext, tries: number) =>
    keepName(ctx, tries).catch((error) => pi.logger.warn(`fellowship: ${error}`));

  // Not awaited: at start Herdr may need a few seconds to see this session.
  pi.on("session_start", (_event, ctx) => void keep(ctx, 15));
  pi.on("session_switch", (_event, ctx) => void keep(ctx, 15));
  pi.on("agent_end", (_event, ctx) => keep(ctx, 3));

  pi.registerCommand("fellowship", {
    description: "List the agents in Herdr, then jump to one or hand it a task",
    handler: async (_args, ctx) => {
      const result = await pi.exec("herdr", ["agent", "list"]);
      if (result.code !== 0) return ctx.ui.notify("Herdr is not reachable", "error");

      const agents: Agent[] = JSON.parse(result.stdout).result.agents;
      // The sidebar icons are private-use glyphs; the dialog only needs the text.
      const plain = (text = "") => text.replace(/[\uE000-\uF8FF]/g, "").trim();
      const labels = agents.map((a) => {
        const self = a.pane_id === process.env.HERDR_PANE_ID ? " (this session)" : "";
        const { status, place, model } = a.tokens ?? {};
        const details = [a.agent, a.agent_status, plain(status), plain(place), model].filter(Boolean).join(" · ");
        return `${plain(a.display_agent) || a.agent}${self} — ${details} [${a.pane_id}]`;
      });

      const picked = await ctx.ui.select("Agents", labels);
      if (!picked) return;
      const agent = agents[labels.indexOf(picked)];
      const name = plain(agent.display_agent) || agent.agent;

      const action = await ctx.ui.select(name, ["Open its pane", "Give it a task (via /gandalf)"]);
      if (action === "Open its pane") await pi.exec("herdr", ["agent", "focus", agent.pane_id]);
      else if (action) ctx.ui.setEditorText(`/gandalf , to ${name}`);
    },
  });
}
