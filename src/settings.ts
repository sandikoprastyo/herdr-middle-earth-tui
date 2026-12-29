// The Setting panel: every per-machine choice, checked before it is saved.
import type { Failure, Line } from "./types.ts";
import * as config from "./config.ts";
import forge from "./forge.ts";
import { TRACKERS } from "./tracker.ts";

// The drawing helpers and colours the menu lends this panel.
export interface Ui {
  line(text: string, style?: string, act?: () => unknown): Line;
  button(label: string, act: () => unknown, style?: string): Line;
  gap: Line;
  wrap(text: string, width: number): string[];
  startInput(label: string, submit: (value: string) => void, text?: string): void;
  redraw(): void;
  ACCENT: string;
  DIM: string;
  WARN: string;
  BAD: string;
  GOOD: string;
}

type Choice = [value: string, label: string];
type Key = "workspace" | "gitlabHost" | "ticketPrefix" | "notesDir" | "vpnScript" | "editor";
export default function settings(ui: Ui) {
  const { line, button, gap, wrap, startInput, redraw, ACCENT, DIM, WARN, BAD, GOOD } = ui;
  let pending: { title: string; patch: Partial<config.Config>; status: string; ok?: boolean } | null = null; // { title, patch, status, ok } — a choice waiting for confirmation
  let error: string | null = null;

  const save = (patch: Partial<config.Config>) => {
    config.save(patch);
    pending = null;
  };

  // Test a connection first, then let the person decide whether to keep the choice.
  function confirm(title: string, patch: Partial<config.Config>, test: () => Promise<string>) {
    const check: NonNullable<typeof pending> = { title, patch, status: "Mengecek koneksi…" };
    pending = check;
    test().then((who) => { check.status = `Terhubung: ${who}`; check.ok = true; },
      (failure) => { check.status = failure.message; })
      .then(redraw);
  }

  const chooseForge = (choice: string, label: string) => {
    if (choice === "none") return save({ forge: choice });
    confirm(label, { forge: choice }, () => forge(choice).check());
  };

  const testTracker = (choice: string) => confirm(TRACKERS[choice].name, { kanban: choice }, () => TRACKERS[choice].client.whoami());

  // Jira needs an address first; only Cloud (atlassian.net) signs in with an email.
  const askJira = () => startInput("URL Jira, mis. https://nama.atlassian.net", (url) => {
    config.save({ jiraUrl: url });
    if (!/\.atlassian\.net/i.test(url)) {
      config.save({ jiraEmail: "" });
      return testTracker("jira");
    }
    startInput("Email akun Jira", (email) => { config.save({ jiraEmail: email }); testTracker("jira"); }, config.load().jiraEmail);
  }, config.load().jiraUrl);

  const chooseKanban = (choice: string) => {
    if (choice === "none") return save({ kanban: choice });
    if (choice === "jira" && !config.load().jiraUrl) return askJira();
    testTracker(choice);
  };

  const choose = (key: Key, options: Parameters<typeof config.pick>[0]) => {
    error = null;
    pick(options).then((value) => { if (value) save({ [key]: value }); }, (failure) => { error = failure.message; }).then(redraw);
  };
  const pick = (options: Parameters<typeof config.pick>[0]) => config.pick(options);

  const type = (label: string, key: Key, current: string) => startInput(label, (value) => save({ [key]: value === "-" ? "" : value }), current);

  return {
    reset() { pending = null; error = null; },
    lines(width: number): Line[] {
      if (pending) {
        const { title, patch, status, ok } = pending;
        return [line(title, ACCENT), ...wrap(status, width).map((t) => line(t, ok ? GOOD : WARN)), gap,
          button(ok ? "Simpan" : "Tetap simpan", () => save(patch), ok ? GOOD : WARN),
          button("Batal", () => { pending = null; }, DIM)];
      }
      const now = config.load();
      const out: Line[] = [];
      const section = (title: string, value: string) => {
        out.push(line(title, ACCENT));
        out.push(...wrap(value, width).map((t) => line(t, "1")));
      };
      const options = (list: Choice[], current: string, act: (value: string, label: string) => unknown) => {
        for (const [value, label] of list) out.push(button(`${current === value ? "●" : "○"} ${label}`, () => act(value, label), current === value ? GOOD : DIM));
        out.push(gap);
      };
      if (error) out.push(...wrap(error, width).map((t) => line(t, BAD)), gap);

      const forges: Choice[] = [["gh", "GitHub (gh)"], ["glab", "GitLab (glab)"], ["none", "Tidak dipakai"]];
      section("PR & ISSUE", forges.find(([v]) => v === now.forge)?.[1] ?? "belum dipilih");
      options(forges, now.forge, chooseForge);
      if (now.forge === "glab") {
        section("Host GitLab", now.gitlabHost || "(bawaan glab)");
        out.push(button("Ubah host", () => type("Host GitLab, '-' untuk bawaan", "gitlabHost", now.gitlabHost), DIM), gap);
      }

      const boards: Choice[] = [["jira", "Jira"], ["clickup", "ClickUp"], ["none", "Tidak dipakai"]];
      section("KANBAN", boards.find(([v]) => v === now.kanban)?.[1] ?? "belum dipilih");
      options(boards, now.kanban, chooseKanban);
      if (now.kanban === "jira" || (now.jiraUrl && now.kanban !== "none")) {
        section("Jira", now.jiraUrl ? `${now.jiraUrl}${now.jiraEmail ? ` · ${now.jiraEmail}` : ""}` : "(belum diisi)");
        out.push(button("Ubah URL / email", askJira, DIM), gap);
      }
      if (now.kanban !== "none") {
        section("Token", "CLICKUP_API_KEY atau JIRA_API_TOKEN, disimpan di file .env");
        out.push(button("Buka file token", config.openEnv, DIM), gap);
      }

      section("FOLDER PROJECT", now.workspace);
      out.push(button("Pilih folder", () => choose("workspace", { folder: true, title: "Folder berisi repo git" })),
        button("Ketik path", () => type("Folder project", "workspace", now.workspace), DIM), gap);

      section("AWALAN TIKET", now.ticketPrefix || "(tidak dipakai)");
      out.push(button("Ubah", () => type("Awalan tiket, mis. SCRUM ('-' kosongkan)", "ticketPrefix", now.ticketPrefix), DIM), gap);

      section("FOLDER CATATAN", now.notesDir || "(tidak dipakai)");
      out.push(button("Pilih folder", () => choose("notesDir", { folder: true, title: "Folder catatan markdown" })));
      if (now.notesDir) out.push(button("Kosongkan", () => save({ notesDir: "" }), DIM));
      out.push(gap);

      section("SKRIP VPN", now.vpnScript || "(tidak dipakai)");
      out.push(button("Pilih skrip", () => choose("vpnScript", { title: "Skrip PowerShell buat konek VPN", filter: "PowerShell|*.ps1" })));
      if (now.vpnScript) out.push(button("Kosongkan", () => save({ vpnScript: "" }), DIM));
      out.push(gap);

      section("IKON TOKOH", now.pixelIcons ? "Pixel (perlu font, hanya di Windows Terminal)" : "Emoji");
      out.push(button(now.pixelIcons ? "Ganti ke emoji" : "Ganti ke pixel", () => save({ pixelIcons: !now.pixelIcons }), DIM), gap);

      section("EDITOR", config.editor());
      out.push(button("Pilih program", () => choose("editor", { title: "Editor", filter: "Program|*.exe" }), DIM));
      return out;
    },
  };
};
