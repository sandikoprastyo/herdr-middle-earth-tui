// ClickUp tasks assigned to me. The personal token (pk_...) is read on every load.
import type { Task } from "./types.ts";
import * as config from "./config.ts";

const MAX_PAGES = 5;

function token() {
  const value = config.secret("CLICKUP_API_KEY");
  if (!value?.startsWith("pk_")) throw new Error(`Token ClickUp belum ada. Isi CLICKUP_API_KEY=pk_... di ${config.ENV_FILE}`);
  return value;
}

async function get(endpoint: string, key: string): Promise<any> {
  let response: Response;
  try {
    response = await fetch(`https://api.clickup.com/api/v2${endpoint}`, { headers: { Authorization: key }, signal: AbortSignal.timeout(20_000) });
  } catch {
    throw new Error("ClickUp tidak terjangkau. Cek koneksi internet.");
  }
  if (response.status === 401) throw new Error(`Token ClickUp ditolak. Buat token baru di ClickUp (Settings > Apps), lalu ganti CLICKUP_API_KEY di ${config.ENV_FILE}`);
  if (!response.ok) throw new Error(`ClickUp gagal: HTTP ${response.status}`);
  return response.json();
}

async function myTasks(): Promise<Task[]> {
  const key = token();
  const [{ user }, { teams }] = await Promise.all([get("/user", key), get("/team", key)]);
  const perTeam = await Promise.all(teams.map(async (team: { id: string }) => {
    const tasks: Task[] = [];
    for (let page = 0; page < MAX_PAGES; page++) {
      const reply = await get(`/team/${team.id}/task?assignees[]=${user.id}&subtasks=true&include_closed=true&order_by=updated&page=${page}`, key);
      tasks.push(...reply.tasks);
      if (reply.last_page !== false) break;
    }
    return tasks;
  }));
  return perTeam.flat();
}

const whoami = async (): Promise<string> => (await get("/user", token())).user.username;

export { myTasks, whoami };
