// The task tracker behind Kanban and Ringkasan: Jira, ClickUp, or none.
"use strict";
const config = require("./config");

const TRACKERS = {
  jira: { name: "Jira", client: require("./jira") },
  clickup: { name: "ClickUp", client: require("./clickup") },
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
async function board({ client }) {
  const columns = new Map();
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

module.exports = { tracker, board, TRACKERS };
