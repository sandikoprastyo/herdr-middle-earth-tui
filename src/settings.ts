// The Setting panel: every per-machine choice, checked before it is saved.
import type { Failure, Line } from "./types.ts";
import * as config from "./config.ts";
import { t, language } from "./i18n.ts";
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
    const check: NonNullable<typeof pending> = { title, patch, status: t("settings.checking") };
    pending = check;
    test().then((who) => { check.status = t("settings.connected", { who }); check.ok = true; },
      (failure) => { check.status = failure.message; })
      .then(redraw);
  }

  const chooseForge = (choice: string, label: string) => {
    if (choice === "none") return save({ forge: choice });
    confirm(label, { forge: choice }, () => forge(choice).check());
  };

  const testTracker = (choice: string) => confirm(TRACKERS[choice].name, { kanban: choice }, () => TRACKERS[choice].client.whoami());

  // Jira needs an address first; only Cloud (atlassian.net) signs in with an email.
  const askJira = () => startInput(t("settings.jiraUrlLabel"), (url) => {
    config.save({ jiraUrl: url });
    if (!/\.atlassian\.net/i.test(url)) {
      config.save({ jiraEmail: "" });
      return testTracker("jira");
    }
    startInput(t("settings.jiraEmailLabel"), (email) => { config.save({ jiraEmail: email }); testTracker("jira"); }, config.load().jiraEmail);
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
        return [line(title, ACCENT), ...wrap(status, width).map((row) => line(row, ok ? GOOD : WARN)), gap,
          button(t(ok ? "common.save" : "settings.saveAnyway"), () => save(patch), ok ? GOOD : WARN),
          button(t("common.cancel"), () => { pending = null; }, DIM)];
      }
      const now = config.load();
      const out: Line[] = [];
      const section = (title: string, value: string) => {
        out.push(line(title, ACCENT));
        out.push(...wrap(value, width).map((row) => line(row, "1")));
      };
      const options = (list: Choice[], current: string, act: (value: string, label: string) => unknown) => {
        for (const [value, label] of list) out.push(button(`${current === value ? "●" : "○"} ${label}`, () => act(value, label), current === value ? GOOD : DIM));
        out.push(gap);
      };
      if (error) out.push(...wrap(error, width).map((row) => line(row, BAD)), gap);

      // Named in both languages, so anyone can find it.
      out.push(line("LANGUAGE / BAHASA", ACCENT));
      options([["en", "EN · English"], ["id", "ID · Bahasa Indonesia"]], language(), (value) => { error = null; config.save({ language: value }); });

      const forges: Choice[] = [["gh", "GitHub (gh)"], ["glab", "GitLab (glab)"], ["none", t("settings.none")]];
      section("PR & ISSUE", forges.find(([v]) => v === now.forge)?.[1] ?? t("settings.notChosen"));
      options(forges, now.forge, chooseForge);
      if (now.forge === "glab") {
        section(t("settings.gitlabHost"), now.gitlabHost || t("settings.glabDefault"));
        out.push(button(t("settings.changeHost"), () => type(t("settings.hostLabel"), "gitlabHost", now.gitlabHost), DIM), gap);
      }

      const boards: Choice[] = [["jira", "Jira"], ["clickup", "ClickUp"], ["none", t("settings.none")]];
      section("KANBAN", boards.find(([v]) => v === now.kanban)?.[1] ?? t("settings.notChosen"));
      options(boards, now.kanban, chooseKanban);
      if (now.kanban === "jira" || (now.jiraUrl && now.kanban !== "none")) {
        section("Jira", now.jiraUrl ? `${now.jiraUrl}${now.jiraEmail ? ` · ${now.jiraEmail}` : ""}` : t("settings.notFilled"));
        out.push(button(t("settings.changeJira"), askJira, DIM), gap);
      }
      if (now.kanban !== "none") {
        section("Token", t("settings.tokenHelp"));
        out.push(button(t("settings.openToken"), config.openEnv, DIM), gap);
      }

      section(t("settings.workspace"), now.workspace);
      out.push(button(t("settings.pickFolder"), () => choose("workspace", { folder: true, title: t("settings.workspaceDialog") })),
        button(t("settings.typePath"), () => type(t("settings.workspaceLabel"), "workspace", now.workspace), DIM), gap);

      section(t("settings.prefix"), now.ticketPrefix || t("settings.unused"));
      out.push(button(t("settings.change"), () => type(t("settings.prefixLabel"), "ticketPrefix", now.ticketPrefix), DIM), gap);

      section(t("settings.notesDir"), now.notesDir || t("settings.unused"));
      out.push(button(t("settings.pickFolder"), () => choose("notesDir", { folder: true, title: t("settings.notesDialog") })));
      if (now.notesDir) out.push(button(t("settings.clear"), () => save({ notesDir: "" }), DIM));
      out.push(gap);

      section(t("settings.vpn"), now.vpnScript || t("settings.unused"));
      out.push(button(t("settings.pickScript"), () => choose("vpnScript", { title: t("settings.vpnDialog"), filter: "PowerShell|*.ps1" })));
      if (now.vpnScript) out.push(button(t("settings.clear"), () => save({ vpnScript: "" }), DIM));
      out.push(gap);

      section(t("settings.icons"), now.pixelIcons ? t("settings.pixelIcons") : "Emoji");
      out.push(button(t(now.pixelIcons ? "settings.toEmoji" : "settings.toPixel"), () => save({ pixelIcons: !now.pixelIcons }), DIM), gap);

      section("NOTIFIKASI WINDOWS", now.notify ? "Saat agent selesai atau butuh jawaban" : "Mati");
      out.push(button(now.notify ? "Matikan" : "Nyalakan", () => save({ notify: !now.notify }), DIM), gap);

      section("SEPASANG MATA", now.secondEye ? "Hasil agent direview run lain, masuk ke Inbox. Boros kuota." : "Mati");
      out.push(button(now.secondEye ? "Matikan" : "Nyalakan (boros kuota)", () => save({ secondEye: !now.secondEye }), DIM), gap);

      section("EDITOR", config.editor());
      out.push(button(t("settings.pickProgram"), () => choose("editor", { title: "Editor", filter: "Program|*.exe" }), DIM));
      return out;
    },
  };
};
