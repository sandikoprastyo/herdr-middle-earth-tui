// Pull/merge requests and issues from GitHub (gh) or GitLab (glab), in one shape.
// Both use the CLI's own login; no token is read here.
"use strict";
const { execFile } = require("node:child_process");
const { promisify } = require("node:util");
const config = require("./config");

const run = promisify(execFile);
const LIMIT = 100;
const CLOSED_SHOWN = 15;

async function cli(command, args, loginHint) {
  try {
    const { stdout } = await run(command, args, {
      windowsHide: true, encoding: "utf8", timeout: 30_000, maxBuffer: 16 * 1024 * 1024,
      env: { ...process.env, GH_PROMPT_DISABLED: "1" },
    });
    return stdout;
  } catch (error) {
    if (error.code === "ENOENT") throw new Error(`${command} belum terpasang.`);
    const why = `${error.stderr ?? error.message}`;
    if (/no such host|dial tcp|timeout|ETIMEDOUT|error connecting/i.test(why) || error.killed) {
      throw Object.assign(new Error("Server tidak terjangkau. Cek jaringan atau VPN, lalu muat ulang."), { offline: true });
    }
    if (/401|not logged|auth login|authentication|GH_TOKEN/i.test(why)) throw new Error(`Belum login. Jalankan di terminal: ${loginHint}`);
    throw new Error(`${command} gagal: ${why.trim().split("\n").pop()}`);
  }
}

const unique = (lists) => [...new Map(lists.flat().map((i) => [i.url, i])).values()];

function gitlab() {
  const { gitlabHost: host } = config.load();
  const hostArgs = host ? ["--hostname", host] : [];
  const login = `glab auth login${host ? ` --hostname ${host}` : ""}`;
  const api = async (endpoint) => JSON.parse(await cli("glab", ["api", ...hostArgs, endpoint], login));
  const request = (m) => ({
    ref: m.references?.full?.split("/").at(-1) ?? `#${m.iid}`,
    title: m.title, url: m.web_url, draft: m.draft, state: m.state, labels: m.labels ?? [],
  });
  const list = async (kind, query, scopes) =>
    unique(await Promise.all(scopes.map(async (scope) => (await api(`${kind}?scope=${scope}&${query}`)).map(request))));
  const mine = ["assigned_to_me", "created_by_me"];
  return {
    name: "GitLab", pull: "MR",
    check: async () => (await api("user")).username,
    pulls: () => list("merge_requests", `state=opened&order_by=updated_at&per_page=${LIMIT}`, mine),
    issues: (state) => list("issues", `state=${state === "closed" ? "closed" : "opened"}&order_by=updated_at&per_page=${state === "closed" ? CLOSED_SHOWN : LIMIT}`, mine),
    createdSince: (date) => list("merge_requests", `state=all&created_after=${date.toISOString()}&per_page=${LIMIT}`, ["created_by_me"]),
    waiting: async () => (await api(`todos?state=pending&per_page=${LIMIT}`)).map((t) =>
      ({ kind: t.action_name, title: t.target?.title ?? t.body, url: t.target_url, project: t.project?.path ?? "" })),
  };
}

function github() {
  const login = "gh auth login";
  const search = async (kind, ...args) => JSON.parse(await cli("gh",
    ["search", kind, ...args, "--json", `number,title,url,repository,state,labels${kind === "prs" ? ",isDraft" : ""}`], login))
    .map((i) => ({
      ref: `${i.repository.name}#${i.number}`, project: i.repository.name, title: i.title, url: i.url,
      draft: i.isDraft, state: i.state, labels: (i.labels ?? []).map((l) => l.name),
    }));
  const mine = async (kind, ...args) => unique(await Promise.all(["--author=@me", "--assignee=@me"].map((who) => search(kind, who, ...args))));
  return {
    name: "GitHub", pull: "PR",
    check: async () => (await cli("gh", ["api", "user", "--jq", ".login"], login)).trim(),
    pulls: () => mine("prs", "--state=open", `--limit=${LIMIT}`),
    issues: (state) => mine("issues", `--state=${state === "closed" ? "closed" : "open"}`, `--limit=${state === "closed" ? CLOSED_SHOWN : LIMIT}`, "--sort=updated"),
    createdSince: (date) => search("prs", "--author=@me", `--created=>=${date.toISOString().slice(0, 19)}Z`, `--limit=${LIMIT}`),
    waiting: async () => (await search("prs", "--review-requested=@me", "--state=open", `--limit=${LIMIT}`)).map((p) =>
      ({ kind: "review_requested", title: p.title, url: p.url, project: p.project })),
  };
}

const ADAPTERS = { glab: gitlab, gh: github };

function forge(choice = config.load().forge) {
  if (!ADAPTERS[choice]) throw Object.assign(new Error("GitHub/GitLab belum dipilih. Atur di menu Setting."), { setup: true });
  return ADAPTERS[choice]();
}

module.exports = forge;
