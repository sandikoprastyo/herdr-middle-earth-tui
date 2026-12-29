// Installs or updates Middle-earth for the Herdr TUI (Windows). Run again after `git pull`.
// Flags: --no-herdr leaves the Herdr server alone (only writes files).
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { pathToFileURL } from "node:url";

const fail = (message: string) => { console.error(`install: ${message}`); process.exit(1); };
if (process.platform !== "win32") fail("baru mendukung Windows.");
const [major, minor] = process.versions.node.split(".").map(Number);
if (major < 22 || (major === 22 && minor < 18)) fail("butuh Node 22.18 atau lebih baru.");

const HERDR_DIR = path.join(process.env.APPDATA!, "herdr");
const DATA = path.join(HERDR_DIR, "middle-earth");
const APP = path.join(DATA, "app");
const CONFIG = path.join(HERDR_DIR, "config.toml");
const withHerdr = !process.argv.includes("--no-herdr");

const run = (command: string, args: string[]) => execFileSync(command, args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
const herdr = (...args: string[]) => run("herdr", args);
const found = (command: string) => { try { run("where", [command]); return true; } catch { return false; } };
if (withHerdr && !found("herdr")) fail("Herdr belum terpasang: https://herdr.dev");
if (!found("git")) fail("git belum terpasang.");

// Code is overwritten in place: open menus hold the folder, so Windows won't let it be removed.
// Notes, settings and caches beside it are left alone.
const source = path.join(import.meta.dirname, "src");
fs.cpSync(source, APP, { recursive: true });
const shipped = new Set([...fs.readdirSync(source), "herdr-plugin.toml"]);
for (const name of fs.readdirSync(APP)) if (!shipped.has(name)) fs.rmSync(path.join(APP, name), { recursive: true, force: true });
// Earlier hand-made installs kept the code next to the data.
for (const old of ["clickup.js", "gitlab.js", "herdr-plugin.toml", "rail.js", "status.js", "gandalf.js", "summary.js", "changes.js"]) {
  fs.rmSync(path.join(DATA, old), { force: true });
}

const rail = path.join(APP, "rail.ts").replaceAll("\\", "/");
const command = (...args: string[]) => JSON.stringify(["node", rail, ...args]);
fs.writeFileSync(path.join(APP, "herdr-plugin.toml"), `id = "middle-earth"
name = "Middle-earth menu"
version = "1.0.0"
min_herdr_version = "0.9.3"
platforms = ["windows"]

[[panes]]
id = "rail"
title = "menu"
placement = "split"
command = ${command()}

[[panes]]
id = "wiki"
title = "wiki"
placement = "tab"
command = ${JSON.stringify(["node", path.join(APP, "wiki.ts").replaceAll("\\", "/")])}

[[actions]]
id = "toggle"
title = "Menu: toggle"
contexts = ["pane", "workspace"]
command = ${command("--toggle")}

[[events]]
on = "tab.created"
command = ${command("--ensure")}
`);

fs.copyFileSync(path.join(import.meta.dirname, "assets", "backdrop.png"), path.join(DATA, "backdrop.png"));
fs.mkdirSync(path.join(HERDR_DIR, "sounds"), { recursive: true });
for (const sound of ["done-alert.mp3", "needs-you.mp3"]) {
  fs.copyFileSync(path.join(import.meta.dirname, "assets", sound), path.join(HERDR_DIR, "sounds", sound));
}

// config.toml: replace the tables Middle-earth owns, keep every other one (keys, terminal, ...).
const OURS = /^(theme(\.custom.*)?|ui|ui\.sidebar.*|ui\.sound|ui\.toast.*)$/;
const current = fs.existsSync(CONFIG) ? fs.readFileSync(CONFIG, "utf8").replace(/\r\n/g, "\n") : "";
const blocks = current.split(/^(?=\[\[?[\w.-]+\]\]?[ \t]*(?:#.*)?$)/m);
let preamble = blocks[0]?.startsWith("[") ? "" : blocks.shift() ?? "";
preamble = preamble.replace(/^# Middle-earth[^\n]*\n/gm, "").trim();
if (!/^onboarding\s*=/m.test(preamble)) preamble = `onboarding = false\n${preamble}`.trim();
const kept = blocks.filter((block) => {
  const name = block.match(/^\[\[?([\w.-]+)/)![1];
  if (name === "keys.command") return !block.includes('"middle-earth.toggle"');
  return !OURS.test(name);
}).map((block) => block.replace(/\n# Middle-earth[^\n]*\n/g, "\n").trim());
const next = `${[preamble, ...kept, fs.readFileSync(path.join(import.meta.dirname, "assets", "config.toml"), "utf8").trim()].join("\n\n")}\n`;
if (next !== current) {
  if (current) fs.copyFileSync(CONFIG, `${CONFIG}.bak-${Date.now()}`);
  fs.writeFileSync(CONFIG, next);
}

// The pixel icon font, installed for this user only. A new name per content: a font in use can't be overwritten.
// Loaded from the installed copy, so they act on what Herdr will run.
const installed = <T>(name: string): Promise<T> => import(pathToFileURL(path.join(APP, name)).href);
const { build, FAMILY } = await installed<typeof import("./src/font.ts")>("font.ts");
const font = build();
const fonts = path.join(process.env.LOCALAPPDATA!, "Microsoft", "Windows", "Fonts");
const fontFile = path.join(fonts, `middle-earth-icons-${createHash("sha1").update(font).digest("hex").slice(0, 8)}.ttf`);
let fontReady = fs.existsSync(fontFile);
if (!fontReady) {
  fs.mkdirSync(fonts, { recursive: true });
  fs.writeFileSync(fontFile, font);
  fontReady = true;
}
if (withHerdr) {
  run("reg", ["add", "HKCU\\Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts", "/v", `${FAMILY} (TrueType)`, "/t", "REG_SZ", "/d", fontFile, "/f"]);
  // Tell running programs about the new font.
  run("powershell", ["-NoProfile", "-Command", `Add-Type -Name F -Namespace M -MemberDefinition '[DllImport("gdi32.dll")]public static extern int AddFontResourceW([MarshalAs(UnmanagedType.LPWStr)]string p);[DllImport("user32.dll")]public static extern bool PostMessage(System.IntPtr h,uint m,System.IntPtr w,System.IntPtr l);'; [void][M.F]::AddFontResourceW('${fontFile}'); [void][M.F]::PostMessage([IntPtr]0xffff, 0x1D, [IntPtr]::Zero, [IntPtr]::Zero)`]);
}

// A Windows Terminal profile with the backdrop, unless one exists already.
const local = process.env.LOCALAPPDATA!;
const settingsFiles = ["Microsoft.WindowsTerminal_8wekyb3d8bbwe", "Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe"]
  .map((p) => path.join(local, "Packages", p, "LocalState", "settings.json"));
// Name the icon font as a fallback behind each profile's own font, so every tab can draw it.
let fallbackSet = false;
for (const file of settingsFiles.filter((f) => fs.existsSync(f))) {
  const text = fs.readFileSync(file, "utf8");
  let settings;
  try { settings = JSON.parse(text); } catch {
    console.log(`Tambahkan sendiri di Windows Terminal: font face "Cascadia Mono, ${FAMILY}" (${file} tidak bisa dibaca otomatis).`);
    continue;
  }
  const profiles = settings.profiles ?? (settings.profiles = {});
  const withFallback = (profile: { font?: { face?: string } }) => {
    const face = profile.font?.face ?? "Cascadia Mono";
    if (!face.includes(FAMILY)) profile.font = { ...profile.font, face: `${face}, ${FAMILY}` };
  };
  withFallback(profiles.defaults ?? (profiles.defaults = {}));
  for (const profile of profiles.list ?? []) if (profile.font?.face) withFallback(profile);
  const next = `${JSON.stringify(settings, null, 4)}\n`;
  if (JSON.stringify(JSON.parse(text)) !== JSON.stringify(settings)) {
    fs.copyFileSync(file, `${file}.bak-${Date.now()}`);
    fs.writeFileSync(file, next);
  }
  fallbackSet = true;
}
(await installed<typeof import("./src/music.ts")>("music.ts")).build();

const config = await installed<typeof import("./src/config.ts")>("config.ts");
// Only the first time: a later choice of emoji in Setting stays.
if (fontReady && fallbackSet && config.readJson<Partial<import("./src/config.ts").Config>>(path.join(DATA, "config.json"), {}).pixelIcons === undefined) config.save({ pixelIcons: true });

const hasProfile = settingsFiles.some((f) => fs.existsSync(f) && fs.readFileSync(f, "utf8").includes('"Herdr Middle-earth"'));
if (!hasProfile) {
  const fragment = path.join(local, "Microsoft", "Windows Terminal", "Fragments", "MiddleEarth");
  const colors = ["#302823", "#d9502e", "#8fa05a", "#e0a640", "#7a8fb0", "#b07a9a", "#6aa8a0", "#d8cbb8",
    "#6e6058", "#f0663a", "#a8b86a", "#f5c255", "#93a8c8", "#c890b0", "#82c0b8", "#f4ead8"];
  const names = ["black", "red", "green", "yellow", "blue", "purple", "cyan", "white"];
  const scheme: Record<string, string> = { name: "Mordor", background: "#120e0d", foreground: "#e4d6c2", cursorColor: "#f07a3a", selectionBackground: "#38251b" };
  names.forEach((n, i) => {
    scheme[n] = colors[i];
    scheme[`bright${n[0].toUpperCase()}${n.slice(1)}`] = colors[i + 8];
  });
  fs.mkdirSync(fragment, { recursive: true });
  fs.writeFileSync(path.join(fragment, "middle-earth.json"), JSON.stringify({
    schemes: [scheme],
    profiles: [{
      guid: "{7d1f4c2a-9b3e-4f6a-8c51-2e0a6b9d4f13}", name: "Herdr Middle-earth",
      commandline: "%LOCALAPPDATA%\\Programs\\Herdr\\bin\\herdr.exe", startingDirectory: "%USERPROFILE%",
      colorScheme: "Mordor", font: { size: 10 }, padding: "6, 4", opacity: 90,
      backgroundImage: path.join(DATA, "backdrop.png"), backgroundImageOpacity: 0.15, backgroundImageStretchMode: "uniformToFill",
    }],
  }, null, 2));
  console.log("Profil Windows Terminal 'Herdr Middle-earth' dibuat. Restart Windows Terminal untuk melihatnya.");
}

if (withHerdr) {
  try { herdr("plugin", "unlink", "middle-earth"); } catch {}
  herdr("plugin", "link", APP);
  let panes: { pane_id: string; label?: string }[] | null = null;
  try {
    herdr("server", "reload-config");
    panes = JSON.parse(herdr("pane", "list")).result.panes;
  } catch {
    console.log("Herdr belum jalan: menu muncul di tab baru setelah dibuka.");
  }
  // Reopen menus so they run the new code. A pane may close on its own meanwhile.
  const attempt = (job: () => unknown) => { try { job(); } catch {} };
  for (const pane of panes?.filter((p) => p.label === "menu") ?? []) attempt(() => herdr("pane", "close", pane.pane_id));
  for (const pane of panes?.filter((p) => p.label !== "menu") ?? []) {
    attempt(() => execFileSync("node", [path.join(APP, "rail.ts"), "--ensure"], { env: { ...process.env, HERDR_PANE_ID: pane.pane_id }, stdio: "ignore" }));
  }
}

if (!found("omp")) console.log("Catatan: 'omp' tidak ditemukan. Inbox, Files, Buat daily, dan review butuh omp yang sudah login.");
console.log(`Terpasang di ${APP}\nBuka menu dengan Ctrl+Alt+M, lalu atur gh/glab dan folder project di menu Setting.`);
