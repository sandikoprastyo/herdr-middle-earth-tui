// Jira issues assigned to me, in the task shape tracker.ts reads.
// Cloud (email + API token) and Server/Data Center (personal access token, no email).
import type { Task } from "./types.ts";
import * as config from "./config.ts";
import { t } from "./i18n.ts";

const MAX_PAGES = 5;
const FIELDS = "summary,status,priority,project,duedate,resolutiondate,updated";
// Finished work older than this never reaches the board.
const JQL = "assignee = currentUser() AND (statusCategory != Done OR resolved >= -30d) ORDER BY updated DESC";
const TYPES: Record<string, string> = { new: "open", indeterminate: "custom", done: "done" };

function connection() {
  const { jiraUrl, jiraEmail } = config.load();
  const base = jiraUrl.replace(/\/+$/, "");
  if (!base) throw Object.assign(new Error(t("jira.noUrl")), { setup: true });
  // The token travels in a header, so never send it over plain HTTP.
  if (!/^https:\/\//i.test(base)) throw Object.assign(new Error(t("jira.https")), { setup: true });
  const token = config.secret("JIRA_API_TOKEN");
  if (!token) throw new Error(t("jira.noToken", { file: config.ENV_FILE }));
  return {
    base,
    cloud: Boolean(jiraEmail),
    authorization: jiraEmail ? `Basic ${Buffer.from(`${jiraEmail}:${token}`).toString("base64")}` : `Bearer ${token}`,
  };
}

async function get({ base, authorization }: ReturnType<typeof connection>, endpoint: string): Promise<any> {
  let response: Response;
  try {
    response = await fetch(`${base}${endpoint}`, { headers: { Authorization: authorization, Accept: "application/json" }, signal: AbortSignal.timeout(20_000) });
  } catch {
    throw Object.assign(new Error(t("jira.unreachable")), { offline: true });
  }
  if (response.status === 401 || response.status === 403) {
    throw new Error(t("jira.denied", { status: response.status, file: config.ENV_FILE }));
  }
  if (!response.ok) throw new Error(t("jira.failed", { status: response.status }));
  return response.json();
}

async function whoami(): Promise<string> {
  const jira = connection();
  return (await get(jira, `/rest/api/${jira.cloud ? 3 : 2}/myself`)).displayName;
}

async function search(jira: ReturnType<typeof connection>) {
  const query = `jql=${encodeURIComponent(JQL)}&fields=${FIELDS}&maxResults=100`;
  const issues: any[] = [];
  let cursor = "";
  for (let page = 0; page < MAX_PAGES; page++) {
    // Cloud pages by token; Server still pages by offset.
    const reply = await get(jira, jira.cloud ? `/rest/api/3/search/jql?${query}${cursor}` : `/rest/api/2/search?${query}&startAt=${issues.length}`);
    issues.push(...reply.issues);
    if (jira.cloud ? !reply.nextPageToken : issues.length >= reply.total || !reply.issues.length) break;
    if (jira.cloud) cursor = `&nextPageToken=${encodeURIComponent(reply.nextPageToken)}`;
  }
  return issues;
}

const time = (value?: string) => (value ? String(Date.parse(value)) : null);

async function myTasks(): Promise<Task[]> {
  const jira = connection();
  return (await search(jira)).map(({ key, fields }) => ({
    name: `${key} ${fields.summary}`,
    url: `${jira.base}/browse/${key}`,
    list: { name: fields.project?.name },
    priority: fields.priority ? { priority: fields.priority.name } : null,
    status: { status: fields.status.name, type: TYPES[fields.status.statusCategory?.key] ?? "custom", orderindex: 0 },
    due_date: time(fields.duedate),
    date_done: time(fields.resolutiondate),
    date_updated: time(fields.updated),
  }));
}

export { myTasks, whoami };
