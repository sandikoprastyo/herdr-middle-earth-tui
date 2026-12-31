//! The notice of a newer release, and the clicks that look for one and install it.
use super::*;
use crate::{time, update};
use std::time::{Duration, Instant};

/// Past the download and the installer's own time limit: whatever was under way has died.
const BUSY_FOR: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
pub struct State {
    /// A release newer than this program.
    pub latest: Option<String>,
    /// When the look or install under way began.
    busy: Option<Instant>,
}

impl State {
    /// True when nothing is under way, and notes that something now is.
    fn start(&mut self, now: Instant) -> bool {
        if self.busy.is_some_and(|at| now.duration_since(at) < BUSY_FOR) {
            return false;
        }
        self.busy = Some(now);
        true
    }
}

impl Ui {
    /// Reads what the last look found, and once a day looks again. Says nothing when that fails.
    pub(super) fn update_tick(&mut self) {
        let dir = data::dir();
        self.update.latest = update::available(&dir);
        if let Some(why) = update::take_failure(&dir) {
            self.update.busy = None;
            self.say(t!("update.failed", why = why), BAD);
        }
        if update::due(&dir, time::now_ms()) {
            thread::spawn(move || update::check(&dir, update::redirect));
        }
    }

    fn check_update(&mut self) {
        if !self.update.start(Instant::now()) {
            return;
        }
        self.say(t!("update.checking"), DIM);
        self.background(
            || update::check(&data::dir(), update::redirect),
            |ui, found| {
                ui.update.busy = None;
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
        if !self.update.start(Instant::now()) {
            return;
        }
        self.say(t!("update.downloading", latest = latest), DIM);
        self.background(
            move || update::download(&latest, &data::dir().join("update"), update::fetch).and_then(|exe| update::start(&exe)),
            |ui, started| match started {
                // Stays busy: the installer closes this menu and opens the new one.
                Ok(()) => ui.say(t!("update.installing"), GOOD),
                Err(why) => {
                    ui.update.busy = None;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_install_that_died_does_not_stay_under_way() {
        let (mut state, now) = (State::default(), Instant::now());
        assert!(state.start(now) && !state.start(now + BUSY_FOR / 2));
        assert!(state.start(now + BUSY_FOR));
    }
}
