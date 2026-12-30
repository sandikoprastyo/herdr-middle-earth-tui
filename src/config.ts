// Per-machine settings and data. Code is replaceable; everything in DATA survives updates.
import { execFile, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { t } from "./i18n.ts";

const DATA = path.join(process.env.APPDATA!, "herdr", "middle-earth");
const FILE = path.join(DATA, "config.json");
const ENV_FILE = path.join(DATA, ".env");
// Tokens: our own file first, then where omp keeps them, then the environment.
const ENV_FILES = [ENV_FILE, path.join(os.homedir(), ".omp", "agent", ".env")];
const ZED = path.join(process.env.LOCALAPPDATA ?? "", "Programs", "Zed", "bin", "zed.exe");

const DEFAULTS = {
  language: "en", // "en" | "id"
  workspace: path.join(os.homedir(), "Documents"), // scanned for git repos
  forge: "", // "gh" | "glab" | "none"; empty until chosen
  gitlabHost: "", // empty = glab's default host
  kanban: "", // "jira" | "clickup" | "none"
  jiraUrl: "", // https://<site>.atlassian.net, or a Server address
  jiraEmail: "", // Cloud only; empty sends the token as a personal access token
  ticketPrefix: "", // e.g. "SCRUM": ticket keys read from branches and commits
  notesDir: "", // markdown notes searched for ticket titles
  vpnScript: "", // PowerShell script run as Administrator, on confirmation only
  editor: "", // empty = Zed when installed, else Notepad
  pixelIcons: false, // the installer turns this on once the icon font is in place
  notify: true, // Windows notification when an agent finishes or needs an answer
  secondEye: false, // another run reviews what an agent changed; spends model quota
};

const readJson = <T = any>(file: string, fallback: T): T => {
  try { return JSON.parse(fs.readFileSync(file, "utf8")); } catch { return fallback; }
};
export type Config = typeof DEFAULTS;
const load = (): Config => ({ ...DEFAULTS, ...readJson(FILE, {}) });
function save(patch: Partial<Config>) {
  fs.mkdirSync(DATA, { recursive: true });
  fs.writeFileSync(FILE, `${JSON.stringify({ ...load(), ...patch }, null, 2)}\n`);
}

function secret(name: string) {
  const line = new RegExp(`^\\s*(?:export\\s+)?${name}\\s*=\\s*["']?([^\\s"']+)`, "m");
  for (const file of ENV_FILES) {
    try {
      const value = fs.readFileSync(file, "utf8").match(line)?.[1];
      if (value) return value;
    } catch {}
  }
  return process.env[name];
}

// Open the token file for editing; tokens are never typed into the panel, which would show them.
function openEnv() {
  fs.mkdirSync(DATA, { recursive: true });
  fs.writeFileSync(ENV_FILE, "", { flag: "a" });
  launch(editor(), [ENV_FILE]);
}

const editor = () => load().editor || (fs.existsSync(ZED) ? ZED : "notepad.exe");

// A missing program must not take the menu down with it.
function launch(command: string, args: string[]) {
  const child = spawn(command, args, { detached: true, stdio: "ignore" });
  child.on("error", (error) => console.error(error.message));
  child.unref();
}

const browse = (url: string) => { if (/^https?:\/\//.test(url)) launch("rundll32", ["url.dll,FileProtocolHandler", url]); };

function copy(text: string) {
  // clip.exe reads UTF-16LE with a BOM; anything else mangles non-ASCII.
  const child = execFile("clip", { windowsHide: true }, () => {});
  child.stdin!.end(Buffer.from(`\ufeff${text}`, "utf16le"));
}

// The Windows file or folder dialog; resolves to "" when cancelled.
function pick({ title, filter = "", folder = false }: { title: string; filter?: string; folder?: boolean }): Promise<string> {
  const quote = (s: string) => `'${s.replaceAll("'", "''")}'`;
  const dialog = folder
    ? `$d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description = ${quote(title)}; $path = 'SelectedPath'`
    : `$d = New-Object System.Windows.Forms.OpenFileDialog; $d.Title = ${quote(title)}; $d.Filter = ${quote(filter)}; $path = 'FileName'`;
  const script = `Add-Type -AssemblyName System.Windows.Forms; ${dialog}; $top = New-Object System.Windows.Forms.Form -Property @{ TopMost = $true }; if ($d.ShowDialog($top) -eq 'OK') { [Console]::OutputEncoding = [Text.Encoding]::UTF8; $d.$path }`;
  return new Promise((resolve, reject) => {
    execFile("powershell", ["-NoProfile", "-STA", "-Command", script], { encoding: "utf8" },
      (error, stdout) => (error ? reject(new Error(t("common.dialogFailed"))) : resolve(stdout.trim())));
  });
}

export { DATA, ENV_FILE, load, save, readJson, secret, openEnv, editor, launch, browse, copy, pick };
