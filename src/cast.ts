// Who plays which hero. A name belongs to the agent's session, so it survives a new terminal;
// a program that reports no session keeps it for as long as its terminal lives.
import type { Agent } from "./types.ts";

export interface Member {
  hero: string;
  rare: boolean;
  status?: string;
  since?: number;
  terminal?: string; // where it was last seen
  seen?: number;
  restored?: number; // when its session came back in another terminal
  reviewed?: number; // the turn the second pair of eyes last looked at
}

// Sessions that are gone are remembered, newest first, so they keep their name when resumed.
const REMEMBERED = 200;

const keyOf = (agent: Agent) => agent.agent_session?.value || agent.terminal_id;

export function castMember(cast: Record<string, Member>, agent: Agent, agents: Agent[], heroes: string[]) {
  const key = keyOf(agent);
  const terminal = agent.terminal_id;
  const alive = new Set(agents.map(keyOf));
  let member = cast[key];
  if (!member) {
    // The session showed up late, or the pane started a new one: the terminal keeps its hero.
    const [old, previous] = Object.entries(cast).filter(([k, m]) => !alive.has(k) && (k === terminal || m.terminal === terminal))
      .sort((a, b) => (b[1].seen ?? 0) - (a[1].seen ?? 0))[0] ?? [];
    if (previous) {
      member = { ...previous, restored: undefined };
      if (old === terminal) delete cast[terminal];
    }
  } else if (member.terminal && member.terminal !== terminal) member.restored = Date.now();
  if (!member || !heroes.includes(member.hero)) {
    // Fewest first, counting only the agents here now.
    const used = [...alive].map((k) => cast[k]?.hero);
    const count = (name: string) => used.filter((u) => u === name).length;
    const fewest = Math.min(...heroes.map(count));
    const free = heroes.filter((n) => count(n) === fewest);
    member = { hero: free[Math.floor(Math.random() * free.length)], rare: Math.random() < 0.1 };
  }
  member.terminal = terminal;
  member.seen = Date.now();
  cast[key] = member;
  const gone = Object.entries(cast).filter(([k]) => !alive.has(k)).sort((a, b) => (b[1].seen ?? 0) - (a[1].seen ?? 0));
  for (const [k] of gone.slice(REMEMBERED)) delete cast[k];
  return member;
}

export { keyOf };
