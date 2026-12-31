//! The notice of a newer release, and the clicks that look for one and install it.
use super::*;
use crate::{time, update};

#[derive(Default)]
pub struct State {
    /// A release newer than this program.
    pub latest: Option<String>,
    /// A look or an install is under way.
    busy: bool,
}

impl Ui {
    /// Reads what the last look found, and once a day looks again. Says nothing when that fails.
    pub(super) fn update_tick(&mut self) {
        let dir = data::dir();
        self.update.latest = update::available(&dir);
        if let Some(why) = update::take_failure(&dir) {
            self.update.busy = false;
            self.say(t!("update.failed", why = why), BAD);
        }
        if update::due(&dir, time::now_ms()) {
            thread::spawn(move || update::check(&dir, update::redirect));
        }
    }

    fn check_update(&mut self) {
        if std::mem::replace(&mut self.update.busy, true) {
            return;
        }
        self.say(t!("update.checking"), DIM);
        self.background(
            || update::check(&data::dir(), update::redirect),
            |ui, found| {
                ui.update.busy = false;
                match found {
                    Ok(latest) => {
                        match &latest {
                            Some(latest) => ui.say(t!("update.available", latest = latest, version = update::CURRENT), WARN),
                            None => ui.say(t!("update.latest", version = update::CURRENT), GOOD),
                        }
                        ui.update.latest = latest;
                    }
                    Err(why) => ui.say(t!("update.checkFailed", why = why), BAD),
                }
            },
        );
    }

    fn install_update(&mut self) {
        let Some(latest) = self.update.latest.clone() else { return };
        if std::mem::replace(&mut self.update.busy, true) {
            return;
        }
        self.say(t!("update.downloading", latest = latest), DIM);
        self.background(
            move || update::download(&latest, &data::dir().join("update"), update::fetch).and_then(|exe| update::start(&exe)),
            |ui, started| match started {
                // Stays busy: the installer closes this menu and opens the new one.
                Ok(()) => ui.say(t!("update.installing"), GOOD),
                Err(why) => {
                    ui.update.busy = false;
                    ui.say(t!("update.failed", why = why), BAD);
                }
            },
        );
    }

    /// The Setting panel's part about updates.
    pub(super) fn update_lines(&self, width: usize) -> Vec<Line> {
        let mut out: Vec<Line> = wrapped("UPDATE", width, ACCENT).collect();
        match &self.update.latest {
            Some(latest) => {
                out.extend(wrapped(&t!("update.available", latest = latest, version = update::CURRENT), width, WARN));
                out.push(button(t!("update.install", latest = latest), GOOD, Ui::install_update));
            }
            None => {
                out.extend(wrapped(&format!("v{}", update::CURRENT), width, "1"));
                out.push(button(t!("update.check"), DIM, Ui::check_update));
            }
        }
        out.push(gap());
        out
    }
}
