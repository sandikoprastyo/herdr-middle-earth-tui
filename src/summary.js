// Numbers for the Ringkasan panel and the facts behind "Buat daily".
// `node summary.js <note.md>` writes the daily update as Gandalf's reply in that note.
"use strict";
const { execFile } = require("node:child_process");
const { promisify } = require("node:util");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { tracker } = require("./tracker");
const forge = require("./forge");
const config = require("./config");
const notes = require("./gandalf");

const run = promisify(execFile);
const SESSIONS = path.join(os.homedir(), ".omp", "agent", "sessions");
// A personal daily skill wins over the bundled format.
const SKILLS = [path.join(os.homedir(), ".omp", "agent", "skills", "daily", "SKILL.md"), path.join(__dirname, "daily.md")];
const WEEK_MS = 7 * 24 * 60 * 60_000;

const midnight = () => new Date().setHours(0, 0, 0, 0);
const git = async (repo, ...args) => (await run("git", ["-C", repo, ...args], { windowsHide: true, encoding: "utf8" })).stdout.trim();
const lines = (text) => (text ? text.split("\n") : []);

function scan(dir, depth) {
  if (fs.existsSync(path.join(dir, ".git"))) return [dir];
  if (!depth) return [];
  let entries = [];
  try { entries = fs.readdirSync(dir, { withFileTypes: true }); } catch { return []; }
  return entries.filter((e) => e.isDirectory() && !e.name.startsWith(".") && e.name !== "node_modules")
    .flatMap((e) => scan(path.join(dir, e.name), depth - 1));
}

const repos = () => scan(config.load().workspace, 2);
// Relative to the project folder; the folder itself may be the one repo.
const repoName = (repo) => path.relative(config.load().workspace, repo).replaceAll("\\", "/") || path.basename(repo);

async function repoToday(repo) {
  // --author may repeat: match either my name or my email as configured for this repo.
  const [name, email] = await Promise.all(["user.name", "user.email"].map((k) => git(repo, "config", k).catch(() => "")));
  const authors = [name, email].filter(Boolean).map((a) => `--author=${a}`);
  const [branch, log, status] = await Promise.all([
    git(repo, "branch", "--show-current"),
    authors.length ? git(repo, "log", "--all", "--no-merges", "--since=midnight", ...authors, "--pretty=%s") : "",
    git(repo, "status", "--porcelain"),
  ]);
  return { name: repoName(repo), branch, commits: lines(log), dirty: lines(status).length };
}

const gitToday = async () => (await Promise.allSettled(repos().map(repoToday))).filter((r) => r.status === "fulfilled").map((r) => r.value);

// Null when no board is configured; the panel then leaves the section out.
async function taskStats() {
  const source = tracker();
  if (!source) return null;
  const tasks = await source.client.myTasks();
  const today = midnight();
  const finished = (t) => t.status.type === "done" || t.status.type === "closed";
  const open = tasks.filter((t) => !finished(t));
  const statuses = new Map();
  for (const t of open) statuses.set(t.status.status.toUpperCase(), (statuses.get(t.status.status.toUpperCase()) ?? 0) + 1);
  return {
    source: source.name,
    statuses: [...statuses],
    dueSoon: open.filter((t) => t.due_date && Number(t.due_date) < today + WEEK_MS).length,
    doneToday: tasks.filter((t) => finished(t) && Number(t.date_done ?? t.date_closed) >= today).length,
    touched: tasks.filter((t) => Number(t.date_updated) >= today),
  };
}

const settle = async (job) => {
  try { return { value: await job() }; } catch (error) { return { error: error.message }; }
};

// Each source settles alone: an unreachable server still leaves tasks and commits.
async function collect() {
  const connected = () => (config.load().forge === "none" ? null : forge());
  const [todos, created, tasks, work] = await Promise.all([
    async () => connected()?.waiting() ?? null,
    async () => connected()?.createdSince(new Date(midnight())) ?? null,
    taskStats,
    gitToday,
  ].map(settle));
  const { forge: choice } = config.load();
  return { todos, created, tasks, work, pull: choice === "gh" ? "PR" : "MR" };
}

function sessionTitles() {
  let files = [];
  try { files = fs.readdirSync(SESSIONS, { recursive: true }).filter((f) => f.endsWith(".jsonl")); } catch {}
  const titles = new Set();
  for (const name of files) {
    const file = path.join(SESSIONS, name);
    if (fs.statSync(file).mtimeMs < midnight()) continue;
    const head = Buffer.alloc(2048);
    const fd = fs.openSync(file, "r");
    const size = fs.readSync(fd, head);
    fs.closeSync(fd);
    try {
      const { type, title } = JSON.parse(head.toString("utf8", 0, size).split("\n")[0]);
      if (type === "title" && title) titles.add(title);
    } catch {}
  }
  return [...titles];
}

// First lines of the vault notes named after the ticket keys, for real ticket titles.
function vaultNotes(keys) {
  const { notesDir } = config.load();
  if (!notesDir) return [];
  let files = [];
  try { files = fs.readdirSync(notesDir, { recursive: true }).filter((f) => f.endsWith(".md")); } catch {}
  return keys.flatMap((key) => files.filter((f) => f.toUpperCase().includes(key)).slice(0, 2).map((f) => {
    const head = fs.readFileSync(path.join(notesDir, f), "utf8").split("\n").filter((l) => l.trim()).slice(0, 6);
    return `${path.basename(f)}:\n${head.join("\n")}`;
  }));
}

async function facts() {
  const { created, tasks, work } = await collect();
  const active = (work.value ?? []).filter((r) => r.commits.length || r.dirty);
  const text = active.flatMap((r) => [r.branch, ...r.commits]).join(" ");
  const prefix = config.load().ticketPrefix.toUpperCase().replace(/[^A-Z0-9]/g, "");
  const keys = prefix ? [...new Set([...text.matchAll(new RegExp(`${prefix}[-_ ]?(\\d+)`, "gi"))].map((m) => `${prefix}-${m[1]}`))] : [];
  return JSON.stringify({
    tanggal: new Date().toLocaleDateString("id-ID", { day: "numeric", month: "short", year: "numeric" }),
    nama: (await run("git", ["config", "--global", "user.name"], { windowsHide: true }).catch(() => ({ stdout: "Saya" }))).stdout.trim(),
    repo_aktif: active,
    task_berubah_hari_ini: (tasks.value?.touched ?? []).map((t) => `${t.name} [${t.status.status}]`),
    mr_dibuat_hari_ini: (created.value ?? []).map((m) => `${m.ref} ${m.title} [${m.state}]`),
    judul_sesi_agent_hari_ini: sessionTitles(),
    catatan_vault: vaultNotes(keys),
    sumber_gagal: [created.error, tasks.error, work.error].filter(Boolean),
  }, null, 1);
}

async function daily(file) {
  let prompt = "";
  let system = "";
  try {
    system = `${fs.readFileSync(SKILLS.find((f) => fs.existsSync(f)), "utf8")}\n\nKamu tidak punya tool. Semua konteks sudah dikumpulkan di pesan pengguna; pakai hanya data itu dan jangan mengarang. Balas hanya teks daily-nya.`;
    prompt = `Data hari ini:\n${await facts()}`;
  } catch (error) {
    return notes.fail(file, error.message);
  }
  notes.omp(file, system, prompt);
}

module.exports = { collect, repos, repoName, git };
if (require.main === module) daily(process.argv[2]);
