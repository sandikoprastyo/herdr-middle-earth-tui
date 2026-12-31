//! Inbox and Files: notes, Gandalf's answers, attachments, delete and the VPN offer.
use super::*;
use crate::data::{self, config};
use std::path::Path;

/// The VPN area under an answer: asking to confirm, or saying what happened.
pub enum Vpn {
    Confirm,
    Message(String),
}

const VPN_MARK: &str = "[[VPN]]";

fn without_mark(text: &str) -> String {
    text.replace(VPN_MARK, "").trim().to_string()
}

impl Ui {
    fn connect_vpn(&mut self) {
        let script = config().vpn_script;
        self.vpn = Some(Vpn::Message(t!("vpn.waiting").into()));
        // The Windows admin prompt is a second confirmation.
        self.background(
            move || proc::run_elevated(&script),
            |ui, ok| {
                let message = if ok { t!("vpn.running") } else { t!("vpn.cancelled") };
                ui.vpn = Some(Vpn::Message(message.into()));
            },
        );
    }

    pub(super) fn vpn_lines(&self, width: usize) -> Vec<Line> {
        let script = config().vpn_script;
        if script.is_empty() {
            return Vec::new();
        }
        let mut out = vec![gap()];
        match &self.vpn {
            Some(Vpn::Message(message)) => {
                out.extend(wrapped(message, width, WARN));
                out.push(button(t!("common.close"), ACCENT, |ui| ui.vpn = None));
            }
            Some(Vpn::Confirm) => {
                out.extend(wrapped(&t!("vpn.confirm", script = script), width, WARN));
                out.push(button(t!("vpn.yes"), ACCENT, Ui::connect_vpn));
                out.push(button(t!("common.cancel"), DIM, |ui| ui.vpn = None));
            }
            // It is the last thing in the panel, so the question and both answers come into view.
            None => out.push(button(t!("vpn.connect"), ACCENT, |ui| {
                ui.vpn = Some(Vpn::Confirm);
                ui.scroll = usize::MAX;
            })),
        }
        out
    }

    /// Writes a new note and hands it to a background job; the Inbox opens on it.
    pub(super) fn start_note(&mut self, text: &str, job: &str) {
        match notes::create(text) {
            Ok(file) => {
                notes::ask(&file, job);
                self.open_note = Some(file);
            }
            Err(error) => self.say(error, BAD),
        }
        self.refresh_inbox();
    }

    pub(super) fn inbox_lines(&mut self, width: usize) -> Vec<Line> {
        if self.open_note.is_some() {
            return self.note_lines(width);
        }
        let mut out = vec![
            button(t!("note.new"), ACCENT, |ui| ui.start_input(t!("note.newLabel"), "", |ui, text| ui.start_note(text, "gandalf"))),
            button(t!("note.writeInEditor"), ACCENT, |ui| match notes::create("") {
                Ok(file) => {
                    ui.edit(&file);
                    ui.open_note = Some(file);
                }
                Err(error) => ui.say(error, BAD),
            }),
            gap(),
        ];
        if self.input.is_none() {
            out.extend(self.note_list(width, false, t!("note.none")));
        }
        out
    }

    fn note_list(&self, width: usize, with_files: bool, empty: &str) -> Vec<Line> {
        let found: Vec<_> = self.inbox.iter().filter(|n| n.attachments.is_empty() != with_files).collect();
        let mut out = if found.is_empty() { vec![line(empty, DIM)] } else { Vec::new() };
        for note in found {
            let file = note.file.clone();
            let open = move |ui: &mut Ui| {
                ui.open_note = Some(file.clone());
                ui.scroll = 0;
                ui.deleting = false;
            };
            let (mark, style, status) = if note.pending {
                ("…", WARN, t!("note.thinking"))
            } else if note.error.is_some() {
                ("!", BAD, t!("note.failed"))
            } else if note.unread {
                ("●", ACCENT, t!("note.newReply"))
            } else if note.answers > 0 {
                ("✓", DIM, t!("note.answered"))
            } else {
                ("○", DIM, t!("note.unsent"))
            };
            out.push(link(clip(&format!("{mark} {}", note.title), width), if note.unread { "1" } else { "0" }, open.clone()));
            out.push(link(clip(&format!("  {status}"), width), style, open));
            out.push(gap());
        }
        out
    }

    fn attach(&mut self, source: &str) {
        match notes::add_file(source) {
            Ok(file) => {
                notes::ask(&file, "gandalf");
                self.open_note = Some(file);
                self.scroll = 0;
            }
            Err(error) => self.say(error, BAD),
        }
        self.refresh_inbox();
    }

    fn pick_file(&mut self) {
        let types = notes::TYPES.map(|t| format!("*.{t}")).join(";");
        self.say(t!("notice.picker"), DIM);
        self.background(
            move || proc::pick(t!("file.dialog"), &format!("{}|{types}", t!("file.filter")), false),
            |ui, picked| match picked {
                Ok(source) => {
                    ui.notice = None;
                    if !source.is_empty() {
                        ui.attach(&source);
                    }
                }
                Err(error) => ui.say(error, BAD),
            },
        );
    }

    pub(super) fn file_lines(&mut self, width: usize) -> Vec<Line> {
        if self.open_note.is_some() {
            return self.note_lines(width);
        }
        let mut out = vec![
            button(t!("file.pick"), ACCENT, Ui::pick_file),
            button(t!("file.drop"), ACCENT, |ui| ui.start_input(t!("file.dropLabel"), "", Ui::attach)),
            gap(),
        ];
        if self.input.is_some() {
            return out;
        }
        out.extend(wrapped(t!("file.warning"), width, DIM));
        out.push(gap());
        out.extend(self.note_list(width, true, t!("file.none")));
        out
    }

    fn note_lines(&mut self, width: usize) -> Vec<Line> {
        let file = self.open_note.clone().unwrap_or_default();
        let Ok(note) = notes::parse(&file) else {
            self.open_note = None;
            return if self.view() == "Files" { self.file_lines(width) } else { self.inbox_lines(width) };
        };
        if note.unread {
            notes::mark_read(&note);
            if let Some(seen) = self.inbox.iter_mut().find(|n| n.file == note.file) {
                seen.unread = false;
            }
        }
        let mut out = vec![
            button(t!("common.back"), DIM, |ui| {
                ui.open_note = None;
                ui.scroll = 0;
                ui.deleting = false;
            }),
            gap(),
        ];
        let mut wants_vpn = false;
        for turn in &note.turns {
            let gandalf = turn.who == "Gandalf";
            wants_vpn = gandalf && turn.text.contains(VPN_MARK);
            let name = if gandalf { format!("{} Gandalf", data::icon(&data::heroes()[0], false, data::pixel_icons())) } else { t!("note.you").into() };
            out.push(line(name, if gandalf { ACCENT } else { GOOD }));
            let said = without_mark(&turn.text);
            out.extend(wrapped(&if gandalf { panels::plain(&said) } else { said }, width, "0"));
            out.push(gap());
        }
        if note.pending {
            out.push(line(format!("{}…", t!("note.thinking")), WARN));
            return out;
        }
        if let Some(error) = &note.error {
            out.extend(wrapped(error, width, BAD));
        }
        if note.turns.last().is_some_and(|t| t.who == "Lu" && !t.text.is_empty()) {
            let file = file.clone();
            out.push(button(t!("note.send"), ACCENT, move |_| notes::ask(&file, notes::job_of(&file))));
        }
        if self.input.is_none() {
            out.extend(self.note_buttons(&note));
        }
        if wants_vpn {
            out.extend(self.vpn_lines(width));
        }
        out
    }

    fn note_buttons(&self, note: &notes::Note) -> Vec<Line> {
        let mut out = Vec::new();
        let file = note.file.clone();
        if let Some(last) = note.turns.iter().rfind(|t| t.who == "Gandalf") {
            let answer = without_mark(&last.text);
            out.push(button(t!("note.copy"), ACCENT, move |ui| ui.report(proc::copy(&answer), t!("notice.copied"))));
        }
        let reply_to = file.clone();
        out.push(button(t!("note.reply"), ACCENT, move |ui| {
            let file = reply_to.clone();
            ui.start_input(t!("note.replyLabel"), "", move |ui, text| match notes::append(&file, "Lu", text) {
                Ok(()) => notes::ask(&file, "gandalf"),
                Err(error) => ui.say(error, BAD),
            });
        }));
        let mine = note.turns.iter().rfind(|t| t.who == "Lu").map_or("", |t| t.text.as_str());
        // The attachment line stays put; only what I typed is editable.
        let (attached, typed): (Vec<&str>, Vec<&str>) = mine.split('\n').partition(|l| l.starts_with("File: "));
        let (attached, typed) = (attached.join("\n"), typed.join("\n").trim().to_string());
        if !typed.is_empty() {
            let file = file.clone();
            out.push(button(t!("note.edit"), ACCENT, move |ui| {
                let (file, attached) = (file.clone(), attached.clone());
                ui.start_input(t!("note.editLabel"), &typed, move |ui, text| {
                    let whole = if attached.is_empty() { text.to_string() } else { format!("{attached}\n{text}") };
                    match notes::rewrite(&file, &whole) {
                        Ok(()) => notes::ask(&file, notes::job_of(&file)),
                        Err(error) => ui.say(error, BAD),
                    }
                });
            }));
        }
        let to_edit = file.clone();
        out.push(button(t!("note.openInEditor"), DIM, move |ui| ui.edit(&to_edit)));
        if self.deleting {
            out.push(line(t!("note.deleteAsk"), BAD));
            out.push(button(t!("note.deleteYes"), BAD, move |ui| {
                if let Err(error) = notes::parse(&file).and_then(|note| notes::remove(&note)) {
                    ui.say(error, BAD);
                }
                ui.open_note = None;
                ui.deleting = false;
                ui.refresh_inbox();
            }));
            out.push(button(t!("common.cancel"), DIM, |ui| ui.deleting = false));
        } else {
            out.push(button(t!("note.delete"), BAD, |ui| {
                ui.deleting = true;
                ui.scroll = usize::MAX;
            }));
        }
        out
    }

    pub(super) fn edit(&mut self, file: &Path) {
        self.report(proc::launch(&data::editor(), &[&file.to_string_lossy()]), t!("notice.editor"));
    }
}
