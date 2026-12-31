//! The Setting panel: every per-machine choice, checked before it is saved.
use super::*;
use crate::brain::{self, Brain};
use crate::data::{self, config};
use crate::sources::{self, Fail, Tracker};
use crate::text;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

static CHECKS: AtomicU64 = AtomicU64::new(0);

/// The efforts claude, omp and agy all take; empty leaves it to the agent.
const EFFORTS: [&str; 6] = ["", "low", "medium", "high", "xhigh", "max"];

/// A choice waiting for confirmation.
struct Pending {
    id: u64,
    title: &'static str,
    patch: Value,
    status: String,
    ok: bool,
    /// Where the panel was, to return there.
    scroll: usize,
}

/// The list a model is picked from, shown in place of the panel.
struct Picker {
    id: u64,
    title: &'static str,
    key: &'static str,
    current: String,
    /// `None` while the CLIs are still being asked.
    groups: Option<Vec<brain::Models>>,
    /// Where the panel was, to return there.
    scroll: usize,
}

#[derive(Default)]
pub struct State {
    pending: Option<Pending>,
    picker: Option<Picker>,
}

fn forge_name(choice: &str) -> &'static str {
    if choice == "gh" { "GitHub (gh)" } else { "GitLab (glab)" }
}

impl Ui {
    /// Saves, or says on the panel why nothing was saved.
    fn store(&mut self, patch: Value) -> bool {
        match data::save(patch) {
            Ok(()) => true,
            Err(error) => {
                self.say(error, BAD);
                false
            }
        }
    }

    fn save_setting(&mut self, patch: Value) {
        self.store(patch);
        self.close_pending();
    }

    fn close_pending(&mut self) {
        if let Some(pending) = self.setting.pending.take() {
            self.scroll = pending.scroll;
        }
    }

    /// Tests a connection first, then lets the person decide whether to keep the choice.
    fn confirm_choice(&mut self, title: &'static str, patch: Value, test: impl FnOnce() -> Result<String, Fail> + Send + 'static) {
        let id = CHECKS.fetch_add(1, Ordering::Relaxed);
        self.setting.pending = Some(Pending { id, title, patch, status: t!("settings.checking").into(), ok: false, scroll: self.scroll });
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

    /// The .env file in the editor, made first if it is not there.
    pub(super) fn open_token(&mut self) {
        let file = data::env_file();
        let _ = std::fs::create_dir_all(data::dir());
        let _ = std::fs::OpenOptions::new().append(true).create(true).open(&file);
        self.edit(&file);
    }

    /// The Windows dialog for a path setting.
    fn pick_setting(&mut self, key: &'static str, title: &'static str, filter: &'static str, folder: bool) {
        self.say(t!("notice.picker"), DIM);
        self.background(
            move || proc::pick(title, filter, folder),
            move |ui, picked| match picked {
                Ok(value) => {
                    ui.notice = None;
                    if !value.is_empty() {
                        ui.save_setting(json!({ key: value }));
                    }
                }
                Err(error) => ui.say(error, BAD),
            },
        );
    }

    fn type_setting(&mut self, label: &str, key: &'static str, current: &str) {
        self.start_input(label, current, move |ui, value| ui.save_setting(json!({ key: if value == "-" { "" } else { value } })));
    }

    fn pick_model(&mut self, title: &'static str, key: &'static str, current: &str) {
        let id = CHECKS.fetch_add(1, Ordering::Relaxed);
        self.setting.picker = Some(Picker { id, title, key, current: current.into(), groups: None, scroll: self.scroll });
        self.scroll = 0;
        self.background(brain::models, move |ui, groups| {
            if let Some(picker) = ui.setting.picker.as_mut().filter(|p| p.id == id) {
                picker.groups = Some(groups);
            }
        });
    }

    fn close_picker(&mut self) {
        if let Some(picker) = self.setting.picker.take() {
            self.scroll = picker.scroll;
        }
    }

    fn picker_lines(picker: &Picker, width: usize) -> Vec<Line> {
        let key = picker.key;
        let choice = |label: &str, value: &str| {
            let (mark, style) = if picker.current == value { ("●", GOOD) } else { ("○", DIM) };
            let value = value.to_string();
            button(format!("{mark} {label}"), style, move |ui| {
                ui.close_picker();
                ui.save_setting(json!({ key: value }));
            })
        };
        let mut out = vec![
            line(picker.title, ACCENT),
            button(t!("common.cancel"), DIM, Ui::close_picker),
            choice(t!("set.agentDefault"), ""),
        ];
        // A saved name stays as it is; it is only marked when no list has it.
        let saved = &picker.current;
        let listed = picker.groups.iter().flatten().any(|g| g.models.iter().any(|(_, value)| value == saved));
        if !saved.is_empty() && !listed {
            let mark = if picker.groups.is_some() { t!("set.modelMissing") } else { "" };
            out.extend(wrapped(&format!("● {saved} {mark}"), width, WARN));
        }
        let Some(groups) = &picker.groups else {
            out.push(line(t!("common.loading"), DIM));
            return out;
        };
        if groups.is_empty() {
            out.extend(wrapped(t!("set.modelNoCli"), width, WARN));
            return out;
        }
        out.extend(wrapped(t!("set.modelOwn"), width, DIM));
        for group in groups {
            out.push(gap());
            out.push(line(group.title.clone(), ACCENT));
            if group.title == "claude" {
                out.extend(wrapped(t!("set.modelFixed"), width, DIM));
            }
            if group.models.is_empty() {
                out.extend(wrapped(t!("set.modelNone"), width, WARN));
            }
            out.extend(group.models.iter().map(|(label, value)| choice(label, value)));
        }
        out
    }

    pub(super) fn setting_lines(&self, width: usize) -> Vec<Line> {
        if let Some(picker) = &self.setting.picker {
            return Ui::picker_lines(picker, width);
        }
        if let Some(Pending { title, patch, status, ok, .. }) = &self.setting.pending {
            let mut out = vec![line(*title, ACCENT)];
            out.extend(wrapped(status, width, if *ok { GOOD } else { WARN }));
            let patch = patch.clone();
            out.push(gap());
            out.push(button(if *ok { t!("common.save") } else { t!("settings.saveAnyway") }, if *ok { GOOD } else { WARN }, move |ui| ui.save_setting(patch.clone())));
            out.push(button(t!("common.cancel"), DIM, Ui::close_pending));
            return out;
        }
        let now = config();
        let mut out = Vec::new();
        let section = |out: &mut Vec<Line>, title: &str, value: &str| {
            out.extend(wrapped(title, width, ACCENT));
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
        // Named in both languages, so anyone can find it.
        out.push(line("LANGUAGE / BAHASA", ACCENT));
        options(&mut out, &[("en", "EN · English"), ("id", "ID · Bahasa Indonesia")], if text::language() == 1 { "id" } else { "en" }, |ui, value| {
            ui.store(json!({ "language": value }));
        });

        out.extend(self.update_lines(width));

        let brain = Brain::named(&now.brain).name();
        section(&mut out, t!("set.brain"), brain);
        options(&mut out, &[("omp", "omp"), ("claude", "claude"), ("agy", "agy")], brain, Ui::choose_brain);
        if brain == "agy" {
            // Above the gap the options end with.
            out.splice(out.len() - 1..out.len() - 1, wrapped(t!("set.brainAgy"), width, WARN));
        }

        out.push(line(t!("set.models"), ACCENT));
        for (title, model_key, model, effort_key, effort) in [
            (t!("set.light"), "lightModel", &now.light_model, "lightEffort", &now.light_effort),
            (t!("set.heavy"), "heavyModel", &now.heavy_model, "heavyEffort", &now.heavy_effort),
        ] {
            let or_default = |value: &str| if value.is_empty() { t!("set.agentDefault").to_string() } else { value.to_string() };
            section(&mut out, title, &or_default(model));
            let current = model.clone();
            out.push(button(t!("set.modelPick"), ACCENT, move |ui| ui.pick_model(title, model_key, &current)));
            // One button that steps through them: six rows each would bury the panel.
            let next = EFFORTS[EFFORTS.iter().position(|e| e == effort).map_or(0, |i| (i + 1) % EFFORTS.len())];
            out.push(button(t!("set.effort", effort = or_default(effort)), DIM, move |ui| ui.save_setting(json!({ effort_key: next }))));
            out.push(gap());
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
            out.push(button(t!("settings.openToken"), DIM, Ui::open_token));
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

        let buddy = now.buddy;
        section(&mut out, "BUDDY", if buddy { t!("set.buddyOn") } else { t!("set.off") });
        out.push(button(if buddy { t!("set.turnOff") } else { t!("set.turnOn") }, DIM, move |ui| ui.save_setting(json!({ "buddy": !buddy }))));
        if buddy {
            let (window, sound) = (now.buddy_window, now.buddy_sound);
            out.extend(wrapped(if window { t!("set.buddyWindow") } else { t!("set.buddyMenu") }, width, "1"));
            out.push(button(if window { t!("set.toMenu") } else { t!("set.toWindow") }, DIM, move |ui| ui.save_setting(json!({ "buddyWindow": !window }))));
            out.push(button(if sound { t!("set.soundOff") } else { t!("set.soundOn") }, DIM, move |ui| ui.save_setting(json!({ "buddySound": !sound }))));
            if window {
                let walk = now.buddy_walk;
                out.push(button(if walk { t!("set.walkOff") } else { t!("set.walkOn") }, DIM, move |ui| ui.save_setting(json!({ "buddyWalk": !walk }))));
                let den = now.buddy_den;
                out.push(button(if den { t!("set.denOff") } else { t!("set.denOn") }, DIM, move |ui| ui.save_setting(json!({ "buddyDen": !den }))));
            }
            out.push(button(t!("buddy.chat"), ACCENT, Ui::toggle_chat));
            let mode = if now.buddy_mode == "gollum" { "gollum" } else { "smeagol" };
            options(&mut out, &[("smeagol", "Sméagol"), ("gollum", "Gollum")], mode, |ui, value| ui.save_setting(json!({ "buddyMode": value })));
        } else {
            out.push(gap());
        }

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
