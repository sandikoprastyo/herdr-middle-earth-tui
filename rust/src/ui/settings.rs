//! The Setting panel: every per-machine choice, checked before it is saved.
use super::*;
use crate::data::{self, config};
use crate::sources::{self, Fail, Tracker};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

static CHECKS: AtomicU64 = AtomicU64::new(0);

/// A choice waiting for confirmation.
struct Pending {
    id: u64,
    title: &'static str,
    patch: Value,
    status: String,
    ok: bool,
}

#[derive(Default)]
pub struct State {
    pending: Option<Pending>,
    error: Option<String>,
}

fn forge_name(choice: &str) -> &'static str {
    if choice == "gh" { "GitHub (gh)" } else { "GitLab (glab)" }
}

impl Ui {
    fn save_setting(&mut self, patch: Value) {
        data::save(patch);
        self.setting.pending = None;
    }

    /// Tests a connection first, then lets the person decide whether to keep the choice.
    fn confirm_choice(&mut self, title: &'static str, patch: Value, test: impl FnOnce() -> Result<String, Fail> + Send + 'static) {
        let id = CHECKS.fetch_add(1, Ordering::Relaxed);
        self.setting.pending = Some(Pending { id, title, patch, status: "Mengecek koneksi…".into(), ok: false });
        self.background(test, move |ui, result| {
            if let Some(check) = ui.setting.pending.as_mut().filter(|c| c.id == id) {
                check.ok = result.is_ok();
                check.status = match result {
                    Ok(who) => format!("Terhubung: {who}"),
                    Err(fail) => fail.message,
                };
            }
        });
    }

    fn choose_forge(&mut self, choice: &'static str) {
        if choice == "none" {
            return self.save_setting(json!({ "forge": choice }));
        }
        self.confirm_choice(forge_name(choice), json!({ "forge": choice }), move || sources::forge(choice)?.check());
    }

    fn test_tracker(&mut self, tracker: Tracker, choice: &str) {
        self.confirm_choice(tracker.name(), json!({ "kanban": choice }), move || tracker.whoami());
    }

    /// Jira needs an address first; only Cloud (atlassian.net) signs in with an email.
    fn ask_jira(&mut self) {
        self.start_input("URL Jira, mis. https://nama.atlassian.net", &config().jira_url, |ui, url| {
            data::save(json!({ "jiraUrl": url }));
            if !url.to_lowercase().contains(".atlassian.net") {
                data::save(json!({ "jiraEmail": "" }));
                return ui.test_tracker(Tracker::Jira, "jira");
            }
            ui.start_input("Email akun Jira", &config().jira_email, |ui, email| {
                data::save(json!({ "jiraEmail": email }));
                ui.test_tracker(Tracker::Jira, "jira");
            });
        });
    }

    fn choose_kanban(&mut self, choice: &'static str) {
        if choice == "none" {
            return self.save_setting(json!({ "kanban": choice }));
        }
        if choice == "jira" && config().jira_url.is_empty() {
            return self.ask_jira();
        }
        if let Some(tracker) = Tracker::named(choice) {
            self.test_tracker(tracker, choice);
        }
    }

    /// The Windows dialog for a path setting.
    fn pick_setting(&mut self, key: &'static str, title: &'static str, filter: &'static str, folder: bool) {
        self.setting.error = None;
        self.background(
            move || proc::pick(title, filter, folder),
            move |ui, picked| match picked {
                Ok(value) if value.is_empty() => {}
                Ok(value) => ui.save_setting(json!({ key: value })),
                Err(error) => ui.setting.error = Some(error),
            },
        );
    }

    fn type_setting(&mut self, label: &str, key: &'static str, current: &str) {
        self.start_input(label, current, move |ui, value| ui.save_setting(json!({ key: if value == "-" { "" } else { value } })));
    }

    pub(super) fn setting_lines(&self, width: usize) -> Vec<Line> {
        if let Some(Pending { title, patch, status, ok, .. }) = &self.setting.pending {
            let mut out = vec![line(*title, ACCENT)];
            out.extend(wrapped(status, width, if *ok { GOOD } else { WARN }));
            let patch = patch.clone();
            out.push(gap());
            out.push(button(if *ok { "Simpan" } else { "Tetap simpan" }, if *ok { GOOD } else { WARN }, move |ui| ui.save_setting(patch.clone())));
            out.push(button("Batal", DIM, |ui| ui.setting.pending = None));
            return out;
        }
        let now = config();
        let mut out = Vec::new();
        let section = |out: &mut Vec<Line>, title: &str, value: &str| {
            out.push(line(title, ACCENT));
            out.extend(wrapped(value, width, "1"));
        };
        let options = |out: &mut Vec<Line>, list: &[(&'static str, &'static str)], current: &str, act: fn(&mut Ui, &'static str)| {
            for &(value, label) in list {
                let (mark, style) = if current == value { ("●", GOOD) } else { ("○", DIM) };
                out.push(button(format!("{mark} {label}"), style, move |ui| act(ui, value)));
            }
            out.push(gap());
        };
        let chosen = |list: &[(&str, &'static str)], value: &str| list.iter().find(|(v, _)| *v == value).map_or("belum dipilih", |(_, l)| l);
        if let Some(error) = &self.setting.error {
            out.extend(wrapped(error, width, BAD));
            out.push(gap());
        }

        const FORGES: [(&str, &str); 3] = [("gh", "GitHub (gh)"), ("glab", "GitLab (glab)"), ("none", "Tidak dipakai")];
        section(&mut out, "PR & ISSUE", chosen(&FORGES, &now.forge));
        options(&mut out, &FORGES, &now.forge, Ui::choose_forge);
        if now.forge == "glab" {
            section(&mut out, "Host GitLab", if now.gitlab_host.is_empty() { "(bawaan glab)" } else { &now.gitlab_host });
            let host = now.gitlab_host.clone();
            out.push(button("Ubah host", DIM, move |ui| ui.type_setting("Host GitLab, '-' untuk bawaan", "gitlabHost", &host)));
            out.push(gap());
        }

        const BOARDS: [(&str, &str); 3] = [("jira", "Jira"), ("clickup", "ClickUp"), ("none", "Tidak dipakai")];
        section(&mut out, "KANBAN", chosen(&BOARDS, &now.kanban));
        options(&mut out, &BOARDS, &now.kanban, Ui::choose_kanban);
        if now.kanban == "jira" || (!now.jira_url.is_empty() && now.kanban != "none") {
            let email = if now.jira_email.is_empty() { String::new() } else { format!(" · {}", now.jira_email) };
            let address = if now.jira_url.is_empty() { "(belum diisi)".into() } else { format!("{}{email}", now.jira_url) };
            section(&mut out, "Jira", &address);
            out.push(button("Ubah URL / email", DIM, Ui::ask_jira));
            out.push(gap());
        }
        if now.kanban != "none" {
            section(&mut out, "Token", "CLICKUP_API_KEY atau JIRA_API_TOKEN, disimpan di file .env");
            // Tokens are never typed into the panel, which would show them.
            out.push(button("Buka file token", DIM, |_| {
                let file = data::env_file();
                let _ = std::fs::create_dir_all(data::dir());
                let _ = std::fs::OpenOptions::new().append(true).create(true).open(&file);
                inbox::edit(&file);
            }));
            out.push(gap());
        }

        section(&mut out, "FOLDER PROJECT", &now.workspace);
        out.push(button("Pilih folder", ACCENT, |ui| ui.pick_setting("workspace", "Folder berisi repo git", "", true)));
        let workspace = now.workspace.clone();
        out.push(button("Ketik path", DIM, move |ui| ui.type_setting("Folder project", "workspace", &workspace)));
        out.push(gap());

        section(&mut out, "AWALAN TIKET", if now.ticket_prefix.is_empty() { "(tidak dipakai)" } else { &now.ticket_prefix });
        let prefix = now.ticket_prefix.clone();
        out.push(button("Ubah", DIM, move |ui| ui.type_setting("Awalan tiket, mis. SCRUM ('-' kosongkan)", "ticketPrefix", &prefix)));
        out.push(gap());

        section(&mut out, "FOLDER CATATAN", if now.notes_dir.is_empty() { "(tidak dipakai)" } else { &now.notes_dir });
        out.push(button("Pilih folder", ACCENT, |ui| ui.pick_setting("notesDir", "Folder catatan markdown", "", true)));
        if !now.notes_dir.is_empty() {
            out.push(button("Kosongkan", DIM, |ui| ui.save_setting(json!({ "notesDir": "" }))));
        }
        out.push(gap());

        section(&mut out, "SKRIP VPN", if now.vpn_script.is_empty() { "(tidak dipakai)" } else { &now.vpn_script });
        out.push(button("Pilih skrip", ACCENT, |ui| ui.pick_setting("vpnScript", "Skrip PowerShell buat konek VPN", "PowerShell|*.ps1", false)));
        if !now.vpn_script.is_empty() {
            out.push(button("Kosongkan", DIM, |ui| ui.save_setting(json!({ "vpnScript": "" }))));
        }
        out.push(gap());

        section(&mut out, "IKON TOKOH", if now.pixel_icons { "Pixel (perlu font, hanya di Windows Terminal)" } else { "Emoji" });
        let pixels = now.pixel_icons;
        out.push(button(if pixels { "Ganti ke emoji" } else { "Ganti ke pixel" }, DIM, move |ui| ui.save_setting(json!({ "pixelIcons": !pixels }))));
        out.push(gap());

        section(&mut out, "EDITOR", &data::editor());
        out.push(button("Pilih program", DIM, |ui| ui.pick_setting("editor", "Editor", "Program|*.exe", false)));
        out
    }
}
