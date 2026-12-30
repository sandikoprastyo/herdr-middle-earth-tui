// /fellowship: pick a running Herdr agent from a list, without calling the model.
import type { ExtensionAPI } from "@oh-my-pi/pi-coding-agent";

interface Agent {
  pane_id: string;
  agent: string;
  agent_status: string;
  display_agent?: string;
  tokens?: Record<string, string>;
}

export default function (pi: ExtensionAPI) {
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
