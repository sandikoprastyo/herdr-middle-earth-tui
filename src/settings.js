// The Setting panel: every per-machine choice, checked before it is saved.
"use strict";
const config = require("./config");
const forge = require("./forge");
const { TRACKERS } = require("./tracker");

// ui: { line, button, gap, wrap, startInput, redraw, ACCENT, DIM, WARN, BAD, GOOD }
module.exports = function settings(ui) {
  const { line, button, gap, wrap, startInput, redraw, ACCENT, DIM, WARN, BAD, GOOD } = ui;
  let pending = null; // { title, patch, status, ok } — a choice waiting for confirmation
  let error = null;

  const save = (patch) => {
    config.save(patch);
    pending = null;
  };

  // Test a connection first, then let the person decide whether to keep the choice.
  function confirm(title, patch, test) {
    const check = { title, patch, status: "Mengecek koneksi…" };
    pending = check;
    test().then((who) => { check.status = `Terhubung: ${who}`; check.ok = true; },
      (failure) => { check.status = failure.message; })
      .then(redraw);
  }

  const chooseForge = (choice, label) => {
    if (choice === "none") return save({ forge: choice });
    confirm(label, { forge: choice }, () => forge(choice).check());
  };

  const testTracker = (choice) => confirm(TRACKERS[choice].name, { kanban: choice }, () => TRACKERS[choice].client.whoami());

  // Jira needs an address first; only Cloud (atlassian.net) signs in with an email.
  const askJira = () => startInput("URL Jira, mis. https://nama.atlassian.net", (url) => {
    config.save({ jiraUrl: url });
    if (!/\.atlassian\.net/i.test(url)) {
      config.save({ jiraEmail: "" });
      return testTracker("jira");
    }
    startInput("Email akun Jira", (email) => { config.save({ jiraEmail: email }); testTracker("jira"); }, config.load().jiraEmail);
  }, config.load().jiraUrl);

  const chooseKanban = (choice) => {
    if (choice === "none") return save({ kanban: choice });
    if (choice === "jira" && !config.load().jiraUrl) return askJira();
    testTracker(choice);
  };

  const choose = (key, options) => {
    error = null;
    pick(options).then((value) => { if (value) save({ [key]: value }); }, (failure) => { error = failure.message; }).then(redraw);
  };
  const pick = (options) => config.pick(options);

  const type = (label, key, current) => startInput(label, (value) => save({ [key]: value === "-" ? "" : value }), current);

  return {
    reset() { pending = null; error = null; },
    lines(width) {
      if (pending) {
        return [line(pending.title, ACCENT), ...wrap(pending.status, width).map((t) => line(t, pending.ok ? GOOD : WARN)), gap,
          button(pending.ok ? "Simpan" : "Tetap simpan", () => save(pending.patch), pending.ok ? GOOD : WARN),
          button("Batal", () => { pending = null; }, DIM)];
      }
      const now = config.load();
      const out = [];
      const section = (title, value) => {
        out.push(line(title, ACCENT));
        out.push(...wrap(value, width).map((t) => line(t, "1")));
      };
      const options = (list, current, act) => {
        for (const [value, label] of list) out.push(button(`${current === value ? "●" : "○"} ${label}`, () => act(value, label), current === value ? GOOD : DIM));
        out.push(gap);
      };
      if (error) out.push(...wrap(error, width).map((t) => line(t, BAD)), gap);

      const forges = [["gh", "GitHub (gh)"], ["glab", "GitLab (glab)"], ["none", "Tidak dipakai"]];
      section("PR & ISSUE", forges.find(([v]) => v === now.forge)?.[1] ?? "belum dipilih");
      options(forges, now.forge, chooseForge);
      if (now.forge === "glab") {
        section("Host GitLab", now.gitlabHost || "(bawaan glab)");
        out.push(button("Ubah host", () => type("Host GitLab, '-' untuk bawaan", "gitlabHost", now.gitlabHost), DIM), gap);
      }

      const boards = [["jira", "Jira"], ["clickup", "ClickUp"], ["none", "Tidak dipakai"]];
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
