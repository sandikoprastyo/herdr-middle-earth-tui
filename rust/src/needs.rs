//! "Needs you": agents waiting on an answer, or holding words typed into their input box and
//! never sent. Read off the screen, only to point at the pane: nothing is ever typed back.
use crate::secrets;

#[derive(Debug, PartialEq)]
pub enum Need {
    /// Waiting for a permission or an answer.
    Answer,
    /// What sits unsent in the input box.
    Unsent(String),
}

/// A screen character and how it is painted.
#[derive(Clone, Copy)]
struct Cell {
    c: char,
    /// Dim or italic: how placeholders, suggestions and hints are drawn.
    faint: bool,
    colored: bool,
}

/// The screen line by line, and whether it carried any styling at all.
fn cells(screen: &str) -> (Vec<Vec<Cell>>, bool) {
    let mut lines = vec![Vec::new()];
    let (mut dim, mut italic, mut colored, mut styled) = (false, false, false, false);
    let mut chars = screen.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' => lines.push(Vec::new()),
            '\r' => {}
            '\x1b' => {
                if chars.next_if_eq(&'[').is_none() {
                    continue;
                }
                let mut params = String::new();
                let Some(last) = chars.by_ref().find(|c| {
                    let done = ('@'..='~').contains(c);
                    if !done {
                        params.push(*c);
                    }
                    done
                }) else {
                    break;
                };
                if last != 'm' {
                    continue;
                }
                let mut codes = params.split(';').map(|p| p.parse::<u16>().unwrap_or(0));
                while let Some(code) = codes.next() {
                    styled |= code != 0;
                    match code {
                        0 => (dim, italic, colored) = (false, false, false),
                        2 => dim = true,
                        3 => italic = true,
                        22 => dim = false,
                        23 => italic = false,
                        39 => colored = false,
                        30..=37 | 90..=97 => colored = true,
                        // Its own numbers follow: 5;n or 2;r;g;b. 48 and 58 are not the text's color.
                        38 | 48 | 58 => {
                            colored |= code == 38;
                            let skip = if codes.next() == Some(5) { 1 } else { 3 };
                            codes.by_ref().take(skip).for_each(drop);
                        }
                        _ => {}
                    }
                }
            }
            c => lines.last_mut().expect("a line").push(Cell { c, faint: dim || italic, colored }),
        }
    }
    (lines, styled)
}

fn plain(line: &[Cell]) -> String {
    line.iter().map(|c| c.c).collect()
}

/// The typed words of one line: faint ones blanked, and whatever sits far to the right (a hint,
/// a mascot) left out.
fn typed(line: &[Cell], keep: impl Fn(&Cell) -> bool) -> String {
    let text: String = line.iter().map(|c| if keep(c) { c.c } else { ' ' }).collect();
    text.split("    ").next().unwrap_or("").trim().to_string()
}

/// The most blanks a continuation line of a draft starts with.
const INDENT: usize = 24;

/// The lines of the input box and how to read its first, for the programs whose box is known.
fn input_box(program: &str, lines: &[Vec<Cell>]) -> Option<Vec<String>> {
    match program {
        // Between the last two rules, behind a ">" or "❯" prompt.
        "claude" | "agy" => {
            let rules: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| plain(l).starts_with("──────────")).map(|(i, _)| i).collect();
            let [.., from, to] = rules[..] else { return None };
            let first = lines.get(from + 1).filter(|_| from + 1 < to)?;
            if !matches!(first.first().map(|c| c.c), Some('>' | '❯')) || !first.get(1).is_none_or(|c| c.c.is_whitespace()) {
                return None;
            }
            // agy paints its placeholder; what I type keeps the terminal's own color.
            let keep = move |c: &Cell| !c.faint && !(program == "agy" && c.colored);
            // An indented line of a draft is still typing; only one far to the right is a mascot.
            let rest = lines[from + 2..to].iter().map(|l| {
                let inner = l.trim_ascii_cells();
                typed(if l.len() - inner.len() <= INDENT { inner } else { l }, keep)
            });
            Some(std::iter::once(typed(first.get(1..).unwrap_or_default().trim_ascii_cells(), keep)).chain(rest).collect())
        }
        // From the last "╰─ " down; further lines are indented under it.
        "omp" => {
            let at = lines.iter().rposition(|l| plain(l).starts_with("╰─ "))?;
            let keep = |c: &Cell| !c.faint;
            let rest = lines[at + 1..].iter().take_while(|l| plain(l).starts_with("   ")).map(|l| typed(l.trim_ascii_cells(), keep));
            Some(std::iter::once(typed(&lines[at][3..], keep)).chain(rest).collect())
        }
        _ => None,
    }
}

trait Trim {
    /// Without the blanks in front, the non-breaking one after a prompt included.
    fn trim_ascii_cells(&self) -> &Self;
}

impl Trim for [Cell] {
    fn trim_ascii_cells(&self) -> &Self {
        &self[self.iter().position(|c| !c.c.is_whitespace()).unwrap_or(self.len())..]
    }
}

/// The unsent words in the input box. `None` when there are none, or when it can't be told: an
/// unknown program, or a screen without styling, where a placeholder looks like typing.
fn unsent(program: &str, screen: &str) -> Option<String> {
    let (lines, styled) = cells(screen);
    if !styled {
        return None;
    }
    let text = input_box(program, &lines)?.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

/// `screen` is the visible pane with its colors; `asks` tells a question from its plain text.
pub fn of(program: &str, status: &str, screen: &str, asks: impl Fn(&str) -> bool) -> Option<Need> {
    // Herdr calls agy idle while it asks to trust a folder.
    let question = || program == "agy" && status != "working" && asks(&cells(screen).0.iter().map(|l| plain(l)).collect::<Vec<_>>().join("\n"));
    if status == "blocked" || question() {
        return Some(Need::Answer);
    }
    let text = unsent(program, screen)?;
    Some(Need::Unsent(if secrets::content(&text) { t!("report.hidden").into() } else { text }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: &str = "\x1b[0m\x1b[38;2;136;136;136m────────────────────\x1b[0m";

    fn boxed(inside: &str) -> String {
        format!("answer above\r\n{RULE}\r\n{inside}\r\n{RULE}\r\n  ⏵⏵ auto mode on\r\n")
    }

    // The screens below are as Herdr printed them for claude, agy 1.6.5 and omp.
    #[test]
    fn claude_typing_counts_but_its_placeholder_does_not() {
        assert_eq!(unsent("claude", &boxed(">\u{a0}\x1b[0m\x1b[2mTry \"how does <filepath> work?\"\x1b[0m")), None);
        assert_eq!(unsent("claude", &boxed("❯\u{a0}halo belum terkirim          ((·)(·))")), Some("halo belum terkirim".into()));
        assert_eq!(unsent("claude", &boxed(">\u{a0}")), None);
        assert_eq!(unsent("claude", &boxed(">\u{a0}[Pasted text #1 +2 lines]")), Some("[Pasted text #1 +2 lines]".into()));
    }

    #[test]
    fn an_indented_draft_under_an_empty_first_line_counts() {
        assert_eq!(unsent("claude", &boxed(">\u{a0}\x1b[0m\r\n      indented")), Some("indented".into()));
    }
    #[test]
    fn agy_typing_counts_but_its_painted_placeholder_does_not() {
        let empty = "\x1b[0m\x1b[38;2;122;162;247m> \x1b[0m\x1b[38;2;126;134;173mAuto mode: edits & safe commands auto-approved\x1b[0m";
        assert_eq!(unsent("agy", &boxed(empty)), None);
        let typing = "\x1b[0m\x1b[38;2;122;162;247m>\x1b[0m teks nganggur\r\n  dua";
        assert_eq!(unsent("agy", &boxed(typing)), Some("teks nganggur dua".into()));
    }

    #[test]
    fn omp_typing_counts_but_its_hint_does_not() {
        let mark = "\x1b[0m\x1b[38;2;156;163;176m╰─ \x1b[0m\x1b[38;2;229;229;231m";
        let empty = format!("π > model\r\n{mark}                    \x1b[0m\x1b[38;2;0;180;255m⇧⇥\x1b[0m \x1b[0m\x1b[3m\x1b[38;2;141;148;163mto change thinking effort\x1b[0m");
        assert_eq!(unsent("omp", &empty), None);
        let lines = format!("π > model\r\n{mark}baris satu\x1b[0m\r\n\x1b[38;2;156;163;176m   \x1b[0mbaris dua\x1b[0m\r\n");
        assert_eq!(unsent("omp", &lines), Some("baris satu baris dua".into()));
    }

    #[test]
    fn says_nothing_when_it_cannot_tell() {
        // No styling: a placeholder would pass for typing.
        assert_eq!(unsent("claude", "──────────\n❯ Try \"fix typecheck errors\"\n──────────\n"), None);
        assert_eq!(unsent("codex", &boxed(">\u{a0}halo")), None);
        // A menu that is not the input box.
        assert_eq!(unsent("claude", &boxed("  1. Yes")), None);
    }

    #[test]
    fn a_blocked_agent_needs_an_answer() {
        assert_eq!(of("claude", "blocked", "", |_| false), Some(Need::Answer));
        let trust = "\x1b[1mDo you trust the contents of this project?\x1b[0m\r\n> Yes, I trust this folder";
        assert_eq!(of("agy", "idle", trust, |s| s.contains("Do you trust")), Some(Need::Answer));
        assert_eq!(of("claude", "idle", trust, |_| true), None);
    }
}
