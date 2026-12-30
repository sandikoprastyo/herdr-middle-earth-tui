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
        self.vpn = Some(Vpn::Message("Menunggu izin Administrator…".into()));
        // The Windows admin prompt is a second confirmation.
        self.background(
            move || proc::run_elevated(&script),
            |ui, ok| {
                let message = if ok { "Skrip jalan di jendela baru. Setelah selesai, buka ulang menunya." } else { "Dibatalkan atau gagal dibuka." };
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
                out.push(button("Tutup", ACCENT, |ui| ui.vpn = None));
            }
            Some(Vpn::Confirm) => {
                out.extend(wrapped(&format!("Jalankan sebagai Administrator, di jendela baru:\n{script}"), width, WARN));
                out.push(button("Ya, jalankan", ACCENT, Ui::connect_vpn));
                out.push(button("Batal", DIM, |ui| ui.vpn = None));
            }
            None => out.push(button("Sambungkan VPN kantor", ACCENT, |ui| ui.vpn = Some(Vpn::Confirm))),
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
            Err(error) => eprintln!("{error}"),
        }
        self.refresh_inbox();
    }

    pub(super) fn inbox_lines(&mut self, width: usize) -> Vec<Line> {
        if self.open_note.is_some() {
            return self.note_lines(width);
        }
        let mut out = vec![
            button("+ Note baru", ACCENT, |ui| ui.start_input("Note baru", "", |ui, text| ui.start_note(text, "gandalf"))),
            button("+ Tulis panjang di editor", ACCENT, |ui| match notes::create("") {
                Ok(file) => {
                    edit(&file);
                    ui.open_note = Some(file);
                }
                Err(error) => eprintln!("{error}"),
            }),
            gap(),
        ];
        if self.input.is_none() {
            out.extend(self.note_list(width, false, "Belum ada note."));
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
                ("…", WARN, "Gandalf sedang mikir")
            } else if note.error.is_some() {
                ("!", BAD, "gagal, buka untuk coba lagi")
            } else if note.unread {
                ("●", ACCENT, "jawaban baru")
            } else if note.answers > 0 {
                ("✓", DIM, "sudah dijawab")
            } else {
                ("○", DIM, "belum dikirim")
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
                self.file_error = None;
                self.scroll = 0;
            }
            Err(error) => self.file_error = Some(error),
        }
        self.refresh_inbox();
    }

    fn pick_file(&mut self) {
        let types = notes::TYPES.map(|t| format!("*.{t}")).join(";");
        self.background(
            move || proc::pick("Pilih file buat Gandalf", &format!("Dokumen dan gambar|{types}"), false),
            |ui, picked| match picked {
                Ok(source) if source.is_empty() => {}
                Ok(source) => ui.attach(&source),
                Err(error) => ui.file_error = Some(error),
            },
        );
    }

    pub(super) fn file_lines(&mut self, width: usize) -> Vec<Line> {
        if self.open_note.is_some() {
            return self.note_lines(width);
        }
        let mut out = vec![
            button("+ Pilih file", ACCENT, Ui::pick_file),
            button("+ Tarik file ke sini", ACCENT, |ui| ui.start_input("Tarik file ke pane ini, lalu Enter", "", Ui::attach)),
            gap(),
        ];
        if let Some(error) = &self.file_error {
            out.extend(wrapped(error, width, BAD));
            out.push(gap());
        }
        if self.input.is_some() {
            return out;
        }
        out.extend(wrapped("Isi file dikirim ke model. Jangan unggah data rahasia atau kredensial.", width, DIM));
        out.push(gap());
        out.extend(self.note_list(width, true, "Belum ada file."));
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
            button("‹ Semua", DIM, |ui| {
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
            let name = if gandalf { format!("{} Gandalf", data::icon(&data::heroes()[0], false, data::pixel_icons())) } else { "Lu".into() };
            out.push(line(name, if gandalf { ACCENT } else { GOOD }));
            out.extend(wrapped(&without_mark(&turn.text), width, "0"));
            out.push(gap());
        }
        if note.pending {
            out.push(line("Gandalf sedang mikir…", WARN));
            return out;
        }
        if let Some(error) = &note.error {
            out.extend(wrapped(error, width, BAD));
        }
        if note.turns.last().is_some_and(|t| t.who == "Lu" && !t.text.is_empty()) {
            let file = file.clone();
            out.push(button("Kirim ke Gandalf", ACCENT, move |_| notes::ask(&file, "gandalf")));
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
            out.push(button("Salin jawaban", ACCENT, move |_| proc::copy(&answer)));
        }
        let reply_to = file.clone();
        out.push(button("Balas", ACCENT, move |ui| {
            let file = reply_to.clone();
            ui.start_input("Balasan", "", move |_, text| match notes::append(&file, "Lu", text) {
                Ok(()) => notes::ask(&file, "gandalf"),
                Err(error) => eprintln!("{error}"),
            });
        }));
        let mine = note.turns.iter().rfind(|t| t.who == "Lu").map_or("", |t| t.text.as_str());
        // The attachment line stays put; only what I typed is editable.
        let (attached, typed): (Vec<&str>, Vec<&str>) = mine.split('\n').partition(|l| l.starts_with("File: "));
        let (attached, typed) = (attached.join("\n"), typed.join("\n").trim().to_string());
        if !typed.is_empty() {
            let file = file.clone();
            out.push(button("Edit pesan gua", ACCENT, move |ui| {
                let (file, attached) = (file.clone(), attached.clone());
                ui.start_input("Edit pesan (Gandalf jawab ulang)", &typed, move |_, text| {
                    let whole = if attached.is_empty() { text.to_string() } else { format!("{attached}\n{text}") };
                    match notes::rewrite(&file, &whole) {
                        Ok(()) => notes::ask(&file, "gandalf"),
                        Err(error) => eprintln!("{error}"),
                    }
                });
            }));
        }
        let to_edit = file.clone();
        out.push(button("Buka di editor", DIM, move |_| edit(&to_edit)));
        if self.deleting {
            out.push(line("Hapus note ini?", BAD));
            out.push(button("Ya, hapus", BAD, move |ui| {
                if let Err(error) = notes::parse(&file).and_then(|note| notes::remove(&note)) {
                    eprintln!("{error}");
                }
                ui.open_note = None;
                ui.deleting = false;
                ui.refresh_inbox();
            }));
            out.push(button("Batal", DIM, |ui| ui.deleting = false));
        } else {
            out.push(button("Hapus", BAD, |ui| {
                ui.deleting = true;
                ui.scroll = usize::MAX;
            }));
        }
        out
    }
}

pub fn edit(file: &Path) {
    proc::launch(&data::editor(), &[&file.to_string_lossy()]);
}
