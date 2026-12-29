// The task tracker behind Kanban and Ringkasan: Jira, ClickUp, or none.
import type { Task, TaskSource } from "./types.ts";
import * as jira from "./jira.ts";
import * as clickup from "./clickup.ts";
import * as config from "./config.ts";

const TRACKERS: Record<string, TaskSource> = {
  jira: { name: "Jira", client: jira },
  clickup: { name: "ClickUp", client: clickup },
};
const DONE_SHOWN = 10;

// Null when the person chose not to use one.
function tracker() {
  const { kanban } = config.load();
  if (kanban === "none") return null;
  if (!TRACKERS[kanban]) throw Object.assign(new Error("Sumber Kanban belum dipilih. Atur di menu Setting."), { setup: true });
  return TRACKERS[kanban];
}

// [[status, tasks]] in workflow order: open first, done and closed last and cut to the newest few.
async function board({ client }: TaskSource): Promise<[string, Task[]][]> {
  const columns = new Map<string, { name: string; rank: number; finished: boolean; tasks: Task[] }>();
  for (const task of await client.myTasks()) {
    const name = task.status.status.toUpperCase();
    const finished = task.status.type === "done" || task.status.type === "closed";
    const rank = (finished ? 1000 : task.status.type === "open" ? 0 : 500) + Number(task.status.orderindex);
    const column = columns.get(name) ?? { name, rank, finished, tasks: [] };
    column.tasks.push(task);
    columns.set(name, column);
  }
  return [...columns.values()]
    .sort((a, b) => a.rank - b.rank)
    .map((c) => [c.name, c.finished ? c.tasks.slice(0, DONE_SHOWN) : c.tasks]);
}

export { tracker, board, TRACKERS };
