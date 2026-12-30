//! The Setting panel: every per-machine choice, checked before it is saved.
use super::*;
use crate::brain::Brain;
use crate::data::{self, config};
use crate::sources::{self, Fail, Tracker};
use crate::text;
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
    /// Saves, or says on the panel why nothing was saved.
    fn store(&mut self, patch: Value) -> bool {
        self.setting.error = data::save(patch).err();
        self.setting.error.is_none()
    }

    fn save_setting(&mut self, patch: Value) {
        self.store(patch);
        self.setting.pending = None;
    }

    /// Tests a connection first, then lets the person decide whether to keep the choice.
    fn confirm_choice(&mut self, title: &'static str, patch: Value, test: impl FnOnce() -> Result<String, Fail> + Send + 'static) {
        let id = CHECKS.fetch_add(1, Ordering::Relaxed);
        self.setting.pending = Some(Pending { id, title, patch, status: t!("settings.checking").into(), ok: false });
        self.background(test, move |ui, result| {
            if let Some(check) = ui.setting.pending.as_mut().filter(|c| c.id == id) {
                check.ok = result.is_ok();
                check.status = match result {
                    Ok(who) => t!("settings.connected", who = who),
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

    fn choose_brain(&mut self, choice: &'static str) {
        let brain = Brain::named(choice);
        self.confirm_choice(brain.name(), json!({ "brain": choice }), move || brain.check());
    }

    fn test_tracker(&mut self, tracker: Tracker, choice: &str) {
        self.confirm_choice(tracker.name(), json!({ "kanban": choice }), move || tracker.whoami());
    }

    /// Jira needs an address first; only Cloud (atlassian.net) signs in with an email.
    fn ask_jira(&mut self) {
        self.start_input(t!("settings.jiraUrlLabel"), &config().jira_url, |ui, url| {
            if !ui.store(json!({ "jiraUrl": url })) {
                return;
            }
            if !url.to_lowercase().contains(".atlassian.net") {
                if ui.store(json!({ "jiraEmail": "" })) {
                    ui.test_tracker(Tracker::Jira, "jira");
                }
                return;
            }
            ui.start_input(t!("settings.jiraEmailLabel"), &config().jira_email, |ui, email| {
                if ui.store(json!({ "jiraEmail": email })) {
                    ui.test_tracker(Tracker::Jira, "jira");
                }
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
            out.push(button(if *ok { t!("common.save") } else { t!("settings.saveAnyway") }, if *ok { GOOD } else { WARN }, move |ui| ui.save_setting(patch.clone())));
            out.push(button(t!("common.cancel"), DIM, |ui| ui.setting.pending = None));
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
        let chosen = |list: &[(&str, &'static str)], value: &str| list.iter().find(|(v, _)| *v == value).map_or(t!("settings.notChosen"), |(_, l)| l);
        if let Some(error) = &self.setting.error {
            out.extend(wrapped(error, width, BAD));
            out.push(gap());
        }

        // Named in both languages, so anyone can find it.
        out.push(line("LANGUAGE / BAHASA", ACCENT));
        options(&mut out, &[("en", "EN · English"), ("id", "ID · Bahasa Indonesia")], if text::language() == 1 { "id" } else { "en" }, |ui, value| {
            ui.store(json!({ "language": value }));
        });

        let brain = Brain::named(&now.brain).name();
        section(&mut out, t!("set.brain"), brain);
        options(&mut out, &[("omp", "omp"), ("claude", "claude"), ("agy", "agy")], brain, Ui::choose_brain);
        if brain == "agy" {
            // Above the gap the options end with.
            out.splice(out.len() - 1..out.len() - 1, wrapped(t!("set.brainAgy"), width, WARN));
        }

        let forges: [(&str, &str); 3] = [("gh", "GitHub (gh)"), ("glab", "GitLab (glab)"), ("none", t!("settings.none"))];
        section(&mut out, "PR & ISSUE", chosen(&forges, &now.forge));
        options(&mut out, &forges, &now.forge, Ui::choose_forge);
        if now.forge == "glab" {
            section(&mut out, t!("settings.gitlabHost"), if now.gitlab_host.is_empty() { t!("settings.glabDefault") } else { &now.gitlab_host });
            let host = now.gitlab_host.clone();
            out.push(button(t!("settings.changeHost"), DIM, move |ui| ui.type_setting(t!("settings.hostLabel"), "gitlabHost", &host)));
            out.push(gap());
        }

        let boards: [(&str, &str); 4] = [("jira", "Jira"), ("clickup", "ClickUp"), ("trello", "Trello"), ("none", t!("settings.none"))];
        section(&mut out, "KANBAN", chosen(&boards, &now.kanban));
        options(&mut out, &boards, &now.kanban, Ui::choose_kanban);
        if now.kanban == "jira" || (!now.jira_url.is_empty() && now.kanban != "none") {
            let email = if now.jira_email.is_empty() { String::new() } else { format!(" · {}", now.jira_email) };
            let address = if now.jira_url.is_empty() { t!("settings.notFilled").into() } else { format!("{}{email}", now.jira_url) };
            section(&mut out, "Jira", &address);
            out.push(button(t!("settings.changeJira"), DIM, Ui::ask_jira));
            out.push(gap());
        }
        if now.kanban != "none" {
            section(&mut out, "Token", t!("settings.tokenHelp"));
            // Tokens are never typed into the panel, which would show them.
            out.push(button(t!("settings.openToken"), DIM, |_| {
                let file = data::env_file();
                let _ = std::fs::create_dir_all(data::dir());
                let _ = std::fs::OpenOptions::new().append(true).create(true).open(&file);
                inbox::edit(&file);
            }));
            out.push(gap());
        }

        section(&mut out, t!("settings.workspace"), &now.workspace);
        out.push(button(t!("settings.pickFolder"), ACCENT, |ui| ui.pick_setting("workspace", t!("settings.workspaceDialog"), "", true)));
        let workspace = now.workspace.clone();
        out.push(button(t!("settings.typePath"), DIM, move |ui| ui.type_setting(t!("settings.workspaceLabel"), "workspace", &workspace)));
        out.push(gap());

        section(&mut out, t!("settings.prefix"), if now.ticket_prefix.is_empty() { t!("settings.unused") } else { &now.ticket_prefix });
        let prefix = now.ticket_prefix.clone();
        out.push(button(t!("settings.change"), DIM, move |ui| ui.type_setting(t!("settings.prefixLabel"), "ticketPrefix", &prefix)));
        out.push(gap());

        section(&mut out, t!("settings.notesDir"), if now.notes_dir.is_empty() { t!("settings.unused") } else { &now.notes_dir });
        out.push(button(t!("settings.pickFolder"), ACCENT, |ui| ui.pick_setting("notesDir", t!("settings.notesDialog"), "", true)));
        if !now.notes_dir.is_empty() {
            out.push(button(t!("settings.clear"), DIM, |ui| ui.save_setting(json!({ "notesDir": "" }))));
        }
        out.push(gap());

        section(&mut out, t!("settings.vpn"), if now.vpn_script.is_empty() { t!("settings.unused") } else { &now.vpn_script });
        out.push(button(t!("settings.pickScript"), ACCENT, |ui| ui.pick_setting("vpnScript", t!("settings.vpnDialog"), "PowerShell|*.ps1", false)));
        if !now.vpn_script.is_empty() {
            out.push(button(t!("settings.clear"), DIM, |ui| ui.save_setting(json!({ "vpnScript": "" }))));
        }
        out.push(gap());

        section(&mut out, t!("settings.icons"), if now.pixel_icons { t!("settings.pixelIcons") } else { "Emoji" });
        let pixels = now.pixel_icons;
        out.push(button(if pixels { t!("settings.toEmoji") } else { t!("settings.toPixel") }, DIM, move |ui| ui.save_setting(json!({ "pixelIcons": !pixels }))));
        out.push(gap());

        let (notify, eye) = (now.notify, now.second_eye);
        section(&mut out, t!("set.notify"), if notify { t!("set.notifyOn") } else { t!("set.off") });
        out.push(button(if notify { t!("set.turnOff") } else { t!("set.turnOn") }, DIM, move |ui| ui.save_setting(json!({ "notify": !notify }))));
        out.push(gap());

        let report = now.auto_report;
        section(&mut out, t!("set.report"), if report { t!("set.reportOn") } else { t!("set.off") });
        out.push(button(if report { t!("set.turnOff") } else { t!("set.turnOn") }, DIM, move |ui| ui.save_setting(json!({ "autoReport": !report }))));
        out.push(gap());

        section(&mut out, t!("set.eye"), if eye { t!("set.eyeOn") } else { t!("set.off") });
        out.push(button(if eye { t!("set.turnOff") } else { t!("set.eyeTurnOn") }, DIM, move |ui| ui.save_setting(json!({ "secondEye": !eye }))));
        out.push(gap());

        section(&mut out, "EDITOR", &data::editor());
        out.push(button(t!("settings.pickProgram"), DIM, |ui| ui.pick_setting("editor", "Editor", "Program|*.exe", false)));
        out
    }
}
