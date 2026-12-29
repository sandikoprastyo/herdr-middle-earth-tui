// Clickable menu rail on the right of a tab. Clicking an item widens the rail into
// a panel; clicking it again folds it.
import type { Agent, Failure, ForgeItem, Layout, Line, Pane, Task, Waiting, Workspace } from "./types.ts";
import { execFile, spawn } from "node:child_process";
import { promisify } from "node:util";
import fs from "node:fs";
import * as config from "./config.ts";
import * as notes from "./gandalf.ts";
import forge from "./forge.ts";
import { tracker, board } from "./tracker.ts";
import * as summary from "./summary.ts";
import * as changes from "./changes.ts";
import settings from "./settings.ts";
import * as lore from "./lore.ts";
import * as music from "./music.ts";
import { icon } from "./icons.ts";
import { page } from "./wikipage.ts";
import path from "node:path";

const run = promisify(execFile);
const HERDR = process.env.HERDR_BIN_PATH || "herdr";
const herdr = async (...args: string[]) => (await run(HERDR, args, { windowsHide: true, encoding: "utf8" })).stdout;
const api = async (...args: string[]) => JSON.parse(await herdr(...args)).result;

const LABEL = "menu";
const ITEMS: [icon: string, name: string][] = [["◈", "Inbox"], ["⑂", "PR"], ["◎", "Issue"], ["▦", "Kanban"], ["▥", "Ringkasan"], ["▤", "Files"], ["±", "Changes"], ["☻", "Worker"], ["❖", "Wiki"], ["♪", "Musik"], ["⚙", "Setting"]];
const FOLDED = 16;
const OPEN_SHARE = 0.45;
const ESC = "\x1b[";
const paint = (code: string, text: string) => `${ESC}${code}m${text}${ESC}0m`;
const ACCENT = "1;38;2;224;102;46";
const DIM = "38;2;160;142;118";
const WARN = "38;2;224;166;64";
const BAD = "38;2;217;80;46";
const GOOD = "38;2;143;160;90";
const STATE: Record<string, [icon: string, color: string]> = { working: ["●", WARN], blocked: ["!", BAD], done: ["✓", GOOD] };

const layoutOf = async (pane?: string): Promise<Layout> => (await api("pane", "layout", ...(pane ? ["--pane", pane] : ["--current"]))).layout;

async function rails(tabId: string) {
  const { panes }: { panes: Pane[] } = await api("pane", "list");
  return panes.filter((p) => p.tab_id === tabId && p.label === LABEL);
}

async function openRail() {
  const layout = await layoutOf(process.env.HERDR_PANE_ID);
  if ((await rails(layout.tab_id)).length) return;
  const right = layout.panes.reduce((a, b) => {
    const [ea, eb] = [a.rect.x + a.rect.width, b.rect.x + b.rect.width];
    return eb > ea || (eb === ea && b.rect.height > a.rect.height) ? b : a;
  });
  const opened = await api("plugin", "pane", "open", "--plugin", "middle-earth", "--entrypoint", "rail",
    "--placement", "split", "--direction", "right", "--target-pane", right.pane_id, "--no-focus");
  await herdr("pane", "rename", opened.plugin_pane.pane.pane_id, LABEL);
}

async function toggle() {
  const { tab_id } = await layoutOf(process.env.HERDR_PANE_ID);
  const open = await rails(tab_id);
  if (open.length) for (const p of open) await herdr("pane", "close", p.pane_id);
  else await openRail();
}

// Word wrap by code points; keeps the note's own line breaks.
function wrap(text: unknown, width: number) {
  const out: string[] = [];
  for (const raw of String(text).replace(/[\x00-\x09\x0b-\x1f\x7f]/g, " ").split("\n")) {
    let line: string[] = [];
    for (const word of raw.split(" ")) {
      const chars = [...word];
      if (line.length && line.length + 1 + chars.length > width) {
        out.push(line.join(""));
        line = [];
      }
      if (line.length) line.push(" ");
      line.push(...chars);
      while (line.length > width) out.push(line.splice(0, width).join(""));
    }
    out.push(line.join(""));
  }
  return out;
}

const clip = (text: unknown, width: number) => {
  const chars = [...String(text ?? "").replace(/[\x00-\x1f\x7f]/g, " ")];
  return chars.length > width ? `${chars.slice(0, Math.max(0, width - 1)).join("")}…` : chars.join("");
};

function ui() {
  const self = process.env.HERDR_PANE_ID;
  let active: number | null = null;
  let queue: Promise<unknown> = Promise.resolve();
  let scroll = 0;
  let step = 2;
  let rows = new Map<number, () => unknown>();
  let input: { label: string; text: string; submit: (value: string) => void } | null = null; // { label, text, submit }
  let openNote: string | null = null; // file path of the note being read
  let wiki: { entry: lore.Entry; rare: boolean } | null = null; // { entry, rare } of the page being read
  let deleting = false; // the open note awaits delete confirmation
  let fileError: string | null = null;
  let musicError: string | null = null;
  let openDiff: { name: string; file: string; lines: string[] | null } | null = null; // { name, file, lines } of the file being read in Changes
  let vpn: { confirm?: boolean; message?: string } | null = null; // { confirm } or { message }
  // Filled by LOADERS; each view knows the shape of its own entry.
  let data: Record<string, any> = {}; // per-view fetched data
  let inbox = notes.list();

  const later = (job: () => unknown) => { queue = queue.then(job).catch((error) => console.error((error as Failure).message)); };
  const view = () => (active === null ? "" : ITEMS[active][1]);

  // Each panel line is { text, style, act }; act runs on click.
  const line = (text: string, style?: string, act?: () => unknown): Line => ({ text, style, act });
  const button = (label: string, act: () => unknown, style = ACCENT) => line(`[ ${label} ]`, style, act);
  const gap = line("");

  const edit = (file: string) => config.launch(config.editor(), [file]);

  function connectVpn() {
    const { vpnScript } = config.load();
    // Start-Process -Verb RunAs raises the Windows admin prompt, a second confirmation.
    const args = `-NoExit -NoProfile -ExecutionPolicy Bypass -File "${vpnScript.replaceAll("'", "''")}"`;
    vpn = { message: "Menunggu izin Administrator…" };
    execFile("powershell", ["-NoProfile", "-Command", `Start-Process powershell -Verb RunAs -ArgumentList '${args}'`], { windowsHide: true }, (error) => {
      vpn = { message: error ? "Dibatalkan atau gagal dibuka." : "Skrip jalan di jendela baru. Setelah selesai, buka ulang menunya." };
      draw();
    });
  }

  function vpnLines(width: number): Line[] {
    const { vpnScript } = config.load();
    if (!vpnScript) return [];
    if (vpn?.message) return [gap, ...wrap(vpn.message, width).map((t) => line(t, WARN)), button("Tutup", () => { vpn = null; })];
    if (vpn?.confirm) {
      return [gap, ...wrap(`Jalankan sebagai Administrator, di jendela baru:\n${vpnScript}`, width).map((t) => line(t, WARN)),
        button("Ya, jalankan", connectVpn), button("Batal", () => { vpn = null; }, DIM)];
    }
    return [gap, button("Sambungkan VPN kantor", () => { vpn = { confirm: true }; })];
  }

  function startInput(label: string, submit: (value: string) => void, text = "") {
    input = { label, text, submit };
    scroll = Infinity;
  }

  function inboxLines(width: number): Line[] {
    if (openNote) return noteLines(width);
    const out = [
      button("+ Note baru", () => startInput("Note baru", (text) => { openNote = notes.create(text); notes.ask(openNote); })),
      button("+ Tulis panjang di editor", () => {
        const file = notes.create("");
        openNote = file;
        edit(file);
      }),
      gap,
    ];
    if (input) return out;
    return [...out, ...noteList(width, inbox.filter((n) => !n.attachments.length), "Belum ada note.")];
  }

  function noteList(width: number, found: notes.Note[], empty: string) {
    const out = found.length ? [] : [line(empty, DIM)];
    for (const note of found) {
      const open = () => { openNote = note.file; scroll = 0; deleting = false; };
      const [mark, style, status] = note.pending ? ["…", WARN, "Gandalf sedang mikir"]
        : note.error ? ["!", BAD, "gagal, buka untuk coba lagi"]
        : note.unread ? ["●", ACCENT, "jawaban baru"]
        : note.answers ? ["✓", DIM, "sudah dijawab"] : ["○", DIM, "belum dikirim"];
      out.push(line(clip(`${mark} ${note.title}`, width), note.unread ? "1" : "0", open), line(clip(`  ${status}`, width), style, open), gap);
    }
    return out;
  }

  function attach(source: string) {
    try {
      openNote = notes.addFile(source);
      notes.ask(openNote);
      fileError = null;
      scroll = 0;
    } catch (error) {
      fileError = (error as Failure).message;
    }
    inbox = notes.list();
  }

  function pickFile() {
    const types = notes.TYPES.map((t) => `*.${t}`).join(";");
    config.pick({ title: "Pilih file buat Gandalf", filter: `Dokumen dan gambar|${types}` })
      .then((source) => { if (source) attach(source); }, (error: Failure) => { fileError = error.message; })
      .then(draw);
  }

  function fileLines(width: number): Line[] {
    if (openNote) return noteLines(width);
    const out = [button("+ Pilih file", pickFile), button("+ Tarik file ke sini", () => startInput("Tarik file ke pane ini, lalu Enter", attach)), gap];
    if (fileError) out.push(...wrap(fileError, width).map((t) => line(t, BAD)), gap);
    if (input) return out;
    out.push(...wrap("Isi file dikirim ke model. Jangan unggah data rahasia atau kredensial.", width).map((t) => line(t, DIM)), gap);
    return [...out, ...noteList(width, inbox.filter((n) => n.attachments.length), "Belum ada file.")];
  }

  function noteLines(width: number): Line[] {
    let note;
    try { note = notes.parse(openNote!); } catch { openNote = null; return VIEWS[view()](width); }
    if (note.unread) notes.markRead(note);
    const out = [button("‹ Semua", () => { openNote = null; scroll = 0; deleting = false; }, DIM), gap];
    let wantsVpn = false;
    for (const turn of note.turns) {
      const gandalf = turn.who === "Gandalf";
      wantsVpn = gandalf && turn.text.includes("[[VPN]]");
      out.push(line(gandalf ? `${icon(lore.HEROES[0])} Gandalf` : "Lu", gandalf ? ACCENT : GOOD));
      out.push(...wrap(turn.text.replaceAll("[[VPN]]", "").trim(), width).map((t) => line(t, "0")), gap);
    }
    if (note.pending) return [...out, line("Gandalf sedang mikir…", WARN)];
    if (note.error) out.push(...wrap(note.error, width).map((t) => line(t, BAD)));
    if (note.turns.at(-1)?.who === "Lu" && note.turns.at(-1)!.text) out.push(button("Kirim ke Gandalf", () => notes.ask(note.file)));
    if (!input) {
      const last = note.turns.findLast((t) => t.who === "Gandalf");
      if (last) {
        out.push(button("Salin jawaban", () => config.copy(last.text.replaceAll("[[VPN]]", "").trim())));
      }
      out.push(button("Balas", () => startInput("Balasan", (text) => { notes.append(note.file, "Lu", text); notes.ask(note.file); })));
      const mine = note.turns.findLast((t) => t.who === "Lu");
      // The attachment line stays put; only what I typed is editable.
      const attached = mine?.text.split("\n").filter((l) => l.startsWith("File: ")) ?? [];
      const typed = mine?.text.split("\n").filter((l) => !l.startsWith("File: ")).join("\n").trim() ?? "";
      if (typed) {
        out.push(button("Edit pesan gua", () => startInput("Edit pesan (Gandalf jawab ulang)", (text) => {
          notes.rewrite(note.file, [...attached, text].join("\n"));
          notes.ask(note.file);
        }, typed)));
      }
      out.push(button("Buka di editor", () => edit(note.file), DIM));
      if (deleting) {
        out.push(line("Hapus note ini?", BAD), button("Ya, hapus", () => {
          notes.remove(note);
          openNote = null;
          deleting = false;
          inbox = notes.list();
        }, BAD), button("Batal", () => { deleting = false; }, DIM));
      } else out.push(button("Hapus", () => { deleting = true; scroll = Infinity; }, BAD));
    }
    if (wantsVpn) out.push(...vpnLines(width));
    return out;
  }

  function item(entry: { url: string; title?: string }, width: number, head: string) {
    const open = () => config.browse(entry.url);
    return [line(clip(head, width), "0", open), line(clip(`  ${entry.title}`, width), DIM, open)];
  }

  // Only the forge can be behind a VPN, so only its failures offer the button.
  function boardLines(name: string, width: number): Line[] {
    const loaded = data[name];
    if (!loaded) return [line("Memuat…", DIM)];
    if (loaded.error) {
      return [...wrap(loaded.error, width).map((t) => line(t, BAD)), ...(loaded.offline ? vpnLines(width) : []), gap,
        ...(loaded.setup ? [button("Buka Setting", () => show("Setting"))] : []), button("Muat ulang", () => load(name), DIM)];
    }
    const out: Line[] = [];
    for (const [title, entries, head] of loaded.sections as [string, any[], (entry: any) => string][]) {
      out.push(line(`${title} (${entries.length})`, ACCENT));
      if (!entries.length) out.push(line("  kosong", DIM));
      for (const entry of entries) out.push(...item(entry, width, head(entry)));
      out.push(gap);
    }
    if (!loaded.sections.length) out.push(line(loaded.empty ?? "Tidak ada yang di-assign ke lu.", DIM), gap);
    return [...out, button("Muat ulang", () => load(name), DIM)];
  }

  // Jump to another menu item, as if it had been clicked.
  function show(name: string) {
    active = ITEMS.findIndex(([, n]) => n === name);
    scroll = 0;
    input = openNote = openDiff = wiki = vpn = null;
    deleting = false;
    data = {};
    setting.reset();
    load(name);
  }

  function makeDaily() {
    const date = new Date().toLocaleDateString("id-ID", { day: "numeric", month: "short", year: "numeric" });
    const file = notes.create(`Buat daily ${date}`);
    notes.ask(file, path.join(import.meta.dirname, "summary.ts"));
    show("Inbox");
    openNote = file;
    inbox = notes.list();
  }

  function summaryLines(width: number): Line[] {
    const loaded: (Awaited<ReturnType<typeof summary.collect>> & { workers: Agent[]; usage: string; error?: string }) | undefined = data.Ringkasan;
    if (!loaded) return [line("Mengumpulkan data…", DIM)];
    if (loaded.error) return wrap(loaded.error, width).map((t) => line(t, BAD));
    const { todos, created, tasks, work, workers, usage, pull } = loaded;
    const row = (text: string, target?: string | null, style = "0") => line(clip(`  ${text}`, width), style, target ? () => show(target) : undefined);
    const failed = (source: { error?: string }) => wrap(source.error, width - 2).map((t) => line(`  ${t}`, BAD));
    const count = (s: string) => workers.filter((a) => a.agent_status === s).length;
    const unread = inbox.filter((n) => n.unread && !n.attachments.length).length;
    const reviews = todos.value?.filter((t) => t.kind === "review_requested").length;
    const out = [line("PERLU LU", ACCENT)];
    if (todos.error) out.push(...failed(todos));
    else if (todos.value) out.push(row(`${reviews} review ${pull} nunggu`, "PR", reviews ? WARN : DIM));
    out.push(row(`${unread} jawaban Gandalf belum dibaca`, "Inbox", unread ? WARN : DIM));
    out.push(row(`${count("blocked")} agent butuh input`, "Worker", count("blocked") ? BAD : DIM), gap);

    if (tasks.error) out.push(line("TASK", ACCENT), ...failed(tasks), gap);
    else if (tasks.value) {
      out.push(line(`TASK (${tasks.value.source})`, ACCENT));
      for (const [status, total] of tasks.value.statuses) out.push(row(`${total} ${status}`, "Kanban"));
      if (tasks.value.dueSoon !== undefined) out.push(row(`${tasks.value.dueSoon} jatuh tempo ≤7 hari`, "Kanban", tasks.value.dueSoon ? WARN : DIM));
      out.push(gap);
    }

    out.push(line("HARI INI", ACCENT));
    if (work.error) out.push(...failed(work));
    else {
      const committed = (work.value ?? []).filter((r) => r.commits.length);
      out.push(row(`${committed.reduce((n, r) => n + r.commits.length, 0)} commit di ${committed.length} repo`));
      for (const r of committed) out.push(row(`  ${r.name}: ${r.commits.length}`, null, DIM));
    }
    if (tasks.value?.doneToday !== undefined) out.push(row(`${tasks.value.doneToday} task selesai`));
    if (created.value) out.push(row(`${created.value.length} ${pull} dibuat`));

    out.push(gap, line("WORKER", ACCENT), row(`${count("working")} bekerja · ${count("idle") + count("done")} santai`, "Worker"));
    if (usage) out.push(row(usage, null, DIM));
    return [...out, gap, button("Buat daily", makeDaily), button("Muat ulang", () => load("Ringkasan"), DIM)];
  }

  function reviewRepo(repo: Extract<changes.Repo, { error?: undefined }>) {
    const file = notes.create(`Review ${repo.name} (${repo.branch})\nRepo: ${repo.repo}`);
    notes.ask(file, path.join(import.meta.dirname, "changes.ts"));
    show("Inbox");
    openNote = file;
    inbox = notes.list();
  }

  function diffLines(width: number): Line[] {
    const diff = openDiff!;
    const out = [button("‹ Semua perubahan", () => { openDiff = null; scroll = 0; }, DIM), gap,
      line(clip(diff.name, width), ACCENT), ...wrap(diff.file, width).map((t) => line(t, "1")), gap];
    if (!diff.lines) return [...out, line("Memuat diff…", DIM)];
    for (const text of diff.lines) {
      const style = text.startsWith("+") && !text.startsWith("+++") ? GOOD : text.startsWith("-") && !text.startsWith("---") ? BAD : text.startsWith("@@") ? WARN : DIM;
      out.push(line(clip(text.replaceAll("\t", "  "), width), style));
    }
    return out;
  }

  function changeLines(width: number): Line[] {
    if (openDiff) return diffLines(width);
    const repos: (changes.Repo[] & { error?: string }) | undefined = data.Changes;
    if (!repos) return [line("Memuat dari git…", DIM)];
    if (repos.error) return wrap(repos.error, width).map((t) => line(t, BAD));
    const out: Line[] = [];
    const clean: Extract<changes.Repo, { error?: undefined }>[] = [];
    for (const repo of repos) {
      if (repo.error !== undefined) {
        out.push(line(clip(repo.name, width), ACCENT), ...wrap(repo.error, width).map((t) => line(t, BAD)), gap);
        continue;
      }
      if (!repo.files.length && !repo.unpushed.length) {
        clean.push(repo);
        continue;
      }
      out.push(line(clip(repo.name, width), ACCENT), ...wrap(`branch sekarang: ${repo.branch}`, width).map((t) => line(t, WARN)));
      if (repo.files.length) out.push(line(`${repo.files.length} file belum di-commit:`, DIM));
      for (const f of repo.files) {
        const count = ` +${f.added} -${f.removed}`;
        const room = width - count.length - 2;
        // Keep the end of a long path: the file name matters most.
        const chars = [...f.file];
        const name = chars.length > room ? `…${chars.slice(-(room - 1)).join("")}` : f.file;
        out.push(line(`${f.code} ${name}${count}`, "0", () => {
          const opened: NonNullable<typeof openDiff> = { name: repo.name, file: f.file, lines: null };
          openDiff = opened;
          scroll = 0;
          changes.diff(repo.repo, f).then((lines) => { opened.lines = lines; }, (error: Failure) => { opened.lines = [error.message]; }).then(draw);
        }));
      }
      if (repo.unpushed.length) {
        out.push(line("commit belum di-push:", DIM));
        for (const b of repo.unpushed) out.push(...wrap(`  ${b.branch}: ${b.commits}`, width).map((t) => line(t, b.branch === repo.branch ? WARN : DIM)));
      }
      if (repo.files.length) out.push(button("Minta review", () => reviewRepo(repo)));
      out.push(gap);
    }
    if (clean.length) {
      out.push(line("BERSIH", ACCENT));
      for (const repo of clean) out.push(...wrap(`${repo.name} · ${repo.branch}`, width).map((t) => line(t, DIM)));
      out.push(gap);
    }
    return [...out, button("Muat ulang", () => load("Changes"), DIM)];
  }

  // Each page opens as its own tab next to the terminals.
  async function openWiki(entry: lore.Entry, rare: boolean) {
    const { workspace_id } = await layoutOf(self);
    const opened = await api("plugin", "pane", "open", "--plugin", "middle-earth", "--entrypoint", "wiki", "--placement", "tab",
      "--workspace", workspace_id, "--env", `HME_WIKI=${entry.key}`, "--env", `HME_RARE=${rare ? 1 : 0}`, "--focus");
    await herdr("tab", "rename", opened.plugin_pane.pane.tab_id, (rare && entry.rare) || entry.name);
  }

  const wikiLink = (entry: lore.Entry, label: string, rare = false, style = "0"): Line => line(label, style, () => {
    if (view() !== "Wiki") show("Wiki");
    wiki = { entry, rare };
    scroll = 0;
  });

  function wikiLines(width: number): Line[] {
    if (wiki) {
      const { entry, rare } = wiki;
      const openTab = () => {
        active = null;
        later(() => resize(false));
        later(() => openWiki(entry, rare));
        return "moved";
      };
      return [button("‹ Semua", () => { wiki = null; scroll = 0; }, DIM), button("Buka di tab", openTab, DIM),
        ...page(entry.key, rare, width).map((text) => line(text, "0"))];
    }
    const out: Line[] = [];
    const present = ((data.Wiki ?? []) as string[]).flatMap((label) => {
      const hero = lore.heroNamed(label);
      return hero ? [{ label, hero }] : [];
    });
    if (present.length) {
      out.push(line("AGENT KAMU", ACCENT));
      for (const { label, hero } of present) out.push(wikiLink(hero, clip(label, width), Boolean(hero.rare) && label.endsWith(hero.rare!), "1"));
      out.push(gap);
    }
    out.push(line("TOKOH", ACCENT));
    for (const hero of lore.HEROES) out.push(wikiLink(hero, clip(`${icon(hero)} ${hero.name}`, width)));
    out.push(gap, line("TEMPAT (nama space)", ACCENT));
    for (const realm of lore.REALMS) out.push(wikiLink(realm, clip(`${icon(realm)} ${realm.name}`, width)));
    return out;
  }

  function addSong() {
    const types = music.TYPES.map((t) => `*.${t}`).join(";");
    config.pick({ title: "Pilih lagu", filter: `Audio|${types}` })
      .then((source) => { if (source) music.set({ on: true, track: music.add(source) }); musicError = null; },
        (error: Failure) => { musicError = error.message; })
      .catch((error: Failure) => { musicError = error.message; })
      .then(draw);
  }

  function musicLines(width: number): Line[] {
    const { on, track, volume } = music.state();
    const louder = (step: number) => () => music.set({ volume: Math.max(0, Math.min(100, volume + step)) });
    const out = [button(on ? "■ Stop" : "▶ Putar", () => music.set({ on: !on }), on ? WARN : GOOD), gap, line("LAGU", ACCENT)];
    for (const song of music.tracks()) {
      const picked = song.file === track;
      out.push(button(clip(`${picked ? "●" : "○"} ${song.name}`, width - 4), () => music.set({ on: true, track: song.file }), picked ? GOOD : DIM));
    }
    out.push(gap, line(`VOLUME ${volume}%`, ACCENT), button("− Pelankan", louder(-10), DIM), button("+ Keraskan", louder(10), DIM),
      gap, button("+ Tambah lagu sendiri", addSong), button("Buka folder lagu", () => config.launch("explorer.exe", [music.DIR]), DIM));
    out.push(gap, line("LAGU FILM (browser)", ACCENT), ...wrap("Video resmi di YouTube. Musik di sini dimatikan; hentikan lagunya dari browser.", width).map((t) => line(t, DIM)));
    for (const [title, id] of music.FILM) {
      out.push(button(clip(`↗ ${title}`, width - 4), () => { music.set({ on: false }); config.browse(music.filmUrl(id)); }, DIM));
    }
    if (musicError) out.push(gap, ...wrap(musicError, width).map((t) => line(t, BAD)));
    return out;
  }

  function workerLines(width: number): Line[] {
    const workers: { pane: string; status: string; name: string; state: string; space: string; info: string; title?: string }[] | undefined = data.Worker;
    if (!workers) return [line("Memuat…", DIM)];
    if (!workers.length) return [line("Belum ada worker.", DIM)];
    return workers.flatMap((w) => {
      const hero = lore.heroNamed(w.name);
      const [icon, color] = STATE[w.status] ?? ["○", DIM];
      const jump = () => {
        // Focus moves to the worker, so this panel folds behind it.
        active = null;
        later(() => resize(false));
        later(() => herdr("agent", "focus", w.pane));
        return "moved";
      };
      return [
        line(clip(`${icon} ${w.name}`, width), color, jump),
        line(clip(`  ${w.state} · ${w.space}`, width), DIM, jump),
        line(clip(`  ${w.info}`, width), DIM, jump),
        line(clip(`  ${w.title}`, width), DIM, jump),
        ...(hero ? [wikiLink(hero, "  ❖ Siapa dia?", Boolean(hero.rare) && w.name.endsWith(hero.rare!), DIM)] : []),
        gap,
      ];
    });
  }

  const setting = settings({ line, button, gap, wrap, startInput, redraw: () => draw(), ACCENT, DIM, WARN, BAD, GOOD });
  const VIEWS: Record<string, (width: number) => Line[]> = {
    Inbox: inboxLines,
    PR: (w: number) => boardLines("PR", w),
    Issue: (w: number) => boardLines("Issue", w),
    Kanban: (w: number) => boardLines("Kanban", w),
    Ringkasan: summaryLines,
    Files: fileLines,
    Changes: changeLines,
    Worker: workerLines,
    Wiki: wikiLines,
    Musik: musicLines,
    Setting: (w: number) => setting.lines(w),
  };

  const LOADERS: Record<string, () => Promise<unknown>> = {
    async PR() {
      const host = forge();
      const [pulls, waiting] = await Promise.all([host.pulls(), host.waiting()]);
      return { sections: [
        [`${host.pull} terbuka`, pulls, (p: ForgeItem) => `${p.ref}${p.draft ? " · draft" : ""}`],
        ["Menunggu lu", waiting, (w: Waiting) => `${w.kind.replace(/_/g, " ")} · ${w.project}`],
      ] };
    },
    async Issue() {
      return { sections: [["Issue terbuka", await forge().issues(), (i: ForgeItem) => i.ref]] };
    },
    async Kanban() {
      const source = tracker();
      if (!source) return { sections: [], empty: "Kanban tidak dipakai. Ubah di menu Setting." };
      const head = (t: Task) => [t.list?.name, t.priority?.priority].filter(Boolean).join(" · ");
      return { sections: (await board(source)).map(([status, tasks]) => [status, tasks.map((t) => ({ ...t, title: t.name })), head]) };
    },
    async Ringkasan() {
      const [collected, { agents: workers }] = await Promise.all([summary.collect(), api("agent", "list")]);
      let usage = "";
      try { usage = JSON.parse(fs.readFileSync(path.join(config.DATA, "usage.json"), "utf8")).text; } catch {}
      return { ...collected, workers, usage };
    },
    Changes: () => changes.list(),
    async Wiki() {
      return ((await api("agent", "list")).agents as Agent[]).map((a) => a.display_agent).filter(Boolean);
    },
    async Worker() {
      const [{ agents }, { workspaces }]: [{ agents: Agent[] }, { workspaces: Workspace[] }] = await Promise.all([api("agent", "list"), api("workspace", "list")]);
      const spaces = new Map(workspaces.map((w) => [w.workspace_id, w.label]));
      return agents.map((a) => ({
        pane: a.pane_id,
        status: a.agent_status,
        name: a.display_agent ?? a.agent,
        state: a.tokens?.status ?? a.agent_status,
        space: spaces.get(a.workspace_id) ?? a.workspace_id,
        info: [a.agent, a.tokens?.model, a.tokens?.ctx].filter(Boolean).join(" · "),
        title: a.terminal_title_stripped ?? a.cwd,
      }));
    },
  };

  // Not queued: a slow GitLab must not hold up resizing and focus.
  function load(name: string) {
    if (!LOADERS[name]) return;
    LOADERS[name]().then((result) => { data[name] = result; }, (error: Failure) => { data[name] = { error: error.message, setup: error.setup, offline: error.offline }; }).then(draw);
  }

  function panel(width: number, height: number) {
    const body = VIEWS[view()]?.(width) ?? [line("Belum terhubung.", DIM)];
    if (input) {
      body.push(gap, line(`${input.label}  (Enter kirim, Esc batal)`, WARN), ...wrap(`${input.text}▌`, width).map((t) => line(t, "0")));
    }
    const head = [gap, line(view(), ACCENT), gap];
    const visible = Math.max(0, height - head.length);
    scroll = Math.max(0, Math.min(scroll, body.length - visible));
    return [...head, ...body.slice(scroll, scroll + visible)];
  }

  function draw() {
    const width = process.stdout.columns || FOLDED;
    const height = process.stdout.rows || 24;
    const unread: Record<string, number> = { Inbox: 0, Files: 0 };
    for (const note of inbox) if (note.unread) unread[note.attachments.length ? "Files" : "Inbox"]++;
    const menu = [""];
    step = height > ITEMS.length * 2 ? 2 : 1;
    for (const [i, [icon, name]] of ITEMS.entries()) {
      const label = `  ${icon}  ${name}${unread[name] ? ` •${unread[name]}` : ""}`;
      menu.push(i === active ? paint(`${ACCENT};48;2;46;28;19`, label.padEnd(FOLDED - 2)) : paint(DIM, label));
      if (step === 2) menu.push("");
    }
    const side = active !== null && width > FOLDED + 10 ? panel(width - FOLDED - 2, height) : null;
    rows = new Map();
    let out = "";
    for (let y = 0; y < height; y++) {
      out += `${ESC}${y + 1};1H${menu[y] ?? ""}${ESC}K`;
      if (!side) continue;
      const entry = side[y];
      if (entry?.act) rows.set(y + 1, entry.act);
      out += `${ESC}${y + 1};${FOLDED}H${paint(DIM, "│")} ${entry?.text ? paint(entry.style ?? "0", entry.text) : ""}`;
    }
    process.stdout.write(out);
  }

  // Herdr resizes by split ratio, so steer towards the target column count.
  const resize = async (open: boolean) => {
    // One resize can move less than asked, so repeat until the width is there.
    for (let attempt = 0; attempt < 4; attempt++) {
      const layout = await layoutOf(self);
      const rect = layout.panes.find((p) => p.pane_id === self)?.rect;
      if (!rect || layout.panes.length < 2) return;
      const target = open ? Math.round(layout.area.width * OPEN_SHARE) : FOLDED + 2;
      const split = layout.splits
        .filter((s) => s.direction === "right" && s.rect.x < rect.x && s.rect.x + s.rect.width >= rect.x + rect.width)
        .sort((a, b) => a.rect.width - b.rect.width)[0];
      if (!split) return;
      const delta = (rect.width - target) / split.rect.width;
      if (Math.abs(delta) * split.rect.width < 1) return;
      await herdr("pane", "resize", "--pane", self!, "--direction", delta > 0 ? "right" : "left", "--amount", Math.abs(delta).toFixed(4));
    }
  };

  // The click focused the rail; hand the keyboard back unless something is being typed.
  const release = () => { if (!input) later(() => herdr("pane", "focus", "--pane", self!, "--direction", "left")); };

  function click(x: number, y: number) {
    if (x > FOLDED) {
      const result = rows.get(y)?.();
      draw();
      if (result !== "moved") release();
      return;
    }
    const row = y - 2;
    if (x === FOLDED || row < 0 || row % step || row / step >= ITEMS.length) return release();
    active = active === row / step ? null : row / step;
    scroll = 0;
    input = openNote = openDiff = wiki = vpn = fileError = musicError = null;
    deleting = false;
    data = {};
    setting.reset();
    inbox = notes.list();
    draw();
    load(view());
    const open = active !== null;
    later(() => resize(open));
    release();
  }

  function type(text: string) {
    if (!input) return;
    const paste = text.match(/\x1b\[200~([\s\S]*?)\x1b\[201~/);
    if (paste) input.text += paste[1].replace(/\r\n?/g, "\n");
    else if (text === "\x1b") input = null;
    else if (text === "\r") {
      const { text: value, submit } = input;
      if (!value.trim()) return;
      input = null;
      submit(value.trim());
      inbox = notes.list();
    } else if (!text.startsWith("\x1b")) {
      // Held or fast keys arrive batched, so apply them one at a time.
      const chars = [...input.text];
      for (const char of text) {
        if (char === "\x7f" || char === "\b") chars.pop();
        else if (char >= " ") chars.push(char);
      }
      input.text = chars.join("");
    }
    scroll = Infinity;
    draw();
    release();
  }

  process.stdout.write(`${ESC}?1049h${ESC}?25l${ESC}?1000h${ESC}?1006h${ESC}?2004h`);
  process.stdin.setRawMode(true);
  process.stdin.setEncoding("utf8");
  process.stdin.on("data", (chunk: string) => {
    const mouse = [...chunk.matchAll(/\x1b\[<(\d+);(\d+);(\d+)([Mm])/g)];
    if (!mouse.length) {
      if (input) type(chunk);
      return;
    }
    for (const [, code, x, y, kind] of mouse) {
      if (code === "64" || code === "65") {
        scroll += code === "64" ? -3 : 3;
        draw();
      } else if (code === "0" && kind === "M") click(Number(x), Number(y));
    }
  });
  // Herdr keeps split ratios, so another window size squeezes or widens the rail: steer it back.
  let settle: NodeJS.Timeout | undefined;
  process.stdout.on("resize", () => {
    draw();
    clearTimeout(settle);
    settle = setTimeout(() => later(() => resize(active !== null)), 600);
  });
  draw();
  later(() => resize(false));
  music.start(); // resume after a reboot if it was left on
  setInterval(() => {
    inbox = notes.list();
    if (view() === "Worker") load("Worker");
    draw();
  }, 3000);
  // A rail left alone in its tab has nothing to sit beside.
  setInterval(() => later(async () => { if ((await layoutOf(self)).panes.length < 2) process.exit(0); }), 5000);
}

const mode = process.argv[2];
const fail = (error: Failure) => { console.error(error.message); process.exitCode = 1; };
if (mode === "--toggle") toggle().catch(fail);
else if (mode === "--ensure") openRail().catch(fail);
else ui();
