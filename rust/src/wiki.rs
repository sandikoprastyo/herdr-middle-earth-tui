//! Wiki pages: pixel art drawn with half blocks, facts, then the story; and the page's own tab.
use crate::data::{self, Entry};
use crate::sprite::{Pixels, sprite};
use crate::width::{cut, wrap};
use crate::{console, text};
use regex_lite::Regex;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const ACCENT: &str = "1;38;2;224;102;46";
const DIM: &str = "38;2;160;142;118";

fn paint(style: &str, text: &str) -> String {
    format!("\x1b[{style}m{text}\x1b[0m")
}

/// Two pixel rows per text row: the upper one is the glyph's colour, the lower its background.
pub(crate) fn blocks(pixels: &Pixels) -> Vec<String> {
    pixels
        .chunks(2)
        .map(|pair| {
            (0..pair[0].len())
                .map(|x| match (&pair[0][x], pair.get(1).and_then(|row| row[x].as_ref())) {
                    (Some(top), Some(bottom)) => paint(&format!("38;2;{top};48;2;{bottom}"), "▀"),
                    (Some(top), None) => paint(&format!("38;2;{top}"), "▀"),
                    (None, Some(bottom)) => paint(&format!("38;2;{bottom}"), "▄"),
                    (None, None) => " ".into(),
                })
                .collect()
        })
        .collect()
}

pub fn page(key: &str, rare: bool, width: usize, pixels: bool) -> Vec<String> {
    let Some(entry) = data::find(key) else { return vec![String::new(), format!("  {}", t!("wiki.notFound", key = key))] };
    let words = entry.text();
    let hero: Option<&Entry> = data::heroes().iter().find(|h| h.key == key);
    let rare_name = hero.and_then(|h| h.rare.as_deref());
    let name = rare_name.filter(|_| rare).unwrap_or(&entry.name);
    let mut art = blocks(&sprite(&if hero.is_some() && rare { format!("{key}-rare") } else { key.into() }));
    let art_width = sprite(key).len();
    // A drawing that does not fit is left out: half of one says nothing.
    if art_width + 2 > width {
        art.clear();
    }
    let beside = !art.is_empty() && width >= art_width + 40;
    let body_width = width.saturating_sub(4).clamp(1, 76);
    let text_width = if beside { width.saturating_sub(4 + art_width + 3).min(76) } else { body_width };

    let title = format!("{}  {}", data::icon(entry, hero.is_some() && rare, pixels), name.to_uppercase());
    let mut head: Vec<String> = wrap(&title, text_width).iter().map(|l| paint(ACCENT, l)).collect();
    head.extend(wrap(&words.title, text_width).iter().map(|l| paint(DIM, l)));
    head.push(String::new());
    // Too narrow for two columns: each fact's name goes above its value.
    let stacked = text_width < 30;
    for (label, value) in &words.facts {
        if stacked {
            head.extend(wrap(label, text_width).iter().map(|l| paint(DIM, l)));
            head.extend(wrap(value, text_width.saturating_sub(2)).iter().map(|l| format!("  {l}")));
            continue;
        }
        for (i, part) in wrap(value, text_width - 15).iter().enumerate() {
            head.push(format!("{} {part}", paint(DIM, &format!("{:<14}", if i == 0 { label.as_str() } else { "" }))));
        }
    }

    let mut out = vec![String::new()];
    if beside {
        let blank = " ".repeat(art_width);
        for i in 0..art.len().max(head.len()) {
            out.push(format!("  {}   {}", art.get(i).unwrap_or(&blank), head.get(i).map_or("", String::as_str)));
        }
    } else {
        out.extend(art.iter().map(|l| format!("  {l}")));
        out.push(String::new());
        out.extend(head.iter().map(|l| format!("  {l}")));
    }
    out.push(String::new());
    out.push(format!("  {}", paint(DIM, &"─".repeat(body_width))));
    if let Some(skill) = &words.skill {
        out.push(String::new());
        out.push(format!("  {}", paint(ACCENT, t!("wiki.skill"))));
        out.extend(wrap(skill, body_width).iter().map(|l| format!("  {l}")));
    }
    for paragraph in &words.story {
        out.push(String::new());
        out.extend(wrap(paragraph, body_width).iter().map(|l| format!("  {l}")));
    }
    if let Some(rare_name) = rare_name.filter(|_| !rare) {
        out.push(String::new());
        out.extend(wrap(&t!("wiki.rareEdition", name = rare_name), body_width).iter().map(|l| format!("  {}", paint(DIM, l))));
    }
    out.push(String::new());
    out
}

struct Tab {
    key: String,
    rare: bool,
    scroll: usize,
    size: (usize, usize),
}

impl Tab {
    fn draw(&mut self) {
        let (width, height) = self.size;
        let lines = page(&self.key, self.rare, width, data::pixel_icons());
        let visible = height.saturating_sub(1);
        self.scroll = self.scroll.min(lines.len().saturating_sub(visible));
        let mut shown: Vec<String> = lines.into_iter().skip(self.scroll).take(visible).collect();
        shown.resize(visible, String::new());
        let footer = cut(t!("wiki.footer"), width.saturating_sub(1));
        shown.push(paint(DIM, &footer));
        let body: Vec<String> = shown.iter().map(|l| format!("{}\x1b[K", cut(l, width))).collect();
        console::write(&format!("\x1b[H{}", body.join("\r\n")));
    }

    fn scroll_by(&mut self, step: isize) {
        self.scroll = self.scroll.saturating_add_signed(step);
        self.draw();
    }
}

fn quit() -> ! {
    console::write("\x1b[?1006l\x1b[?1000l\x1b[?25h\x1b[?7h\x1b[?1049l");
    std::process::exit(0);
}

/// `hme-tui wiki <key> [rare]`, or HME_WIKI=<key> and HME_RARE=1.
pub fn run(key: Option<String>, rare: bool) {
    let key = key.or_else(|| std::env::var("HME_WIKI").ok()).unwrap_or_default();
    let rare = rare || std::env::var("HME_RARE").is_ok_and(|v| v == "1");
    console::raw_mode();
    console::write("\x1b[?1049h\x1b[?7l\x1b[?25l\x1b[?1000h\x1b[?1006h");
    let (send, inbox) = channel();
    std::thread::spawn(move || {
        while let Some(chunk) = console::read() {
            if send.send(chunk).is_err() {
                return;
            }
        }
    });
    let mut tab = Tab { key, rare, scroll: 0, size: console::size().unwrap_or((80, 24)) };
    tab.draw();
    let mouse = Regex::new(r"\x1b\[<(\d+);(\d+);(\d+)([Mm])").expect("pattern");
    let mut looked = Instant::now();
    loop {
        match inbox.recv_timeout(Duration::from_millis(200)) {
            Ok(data) if mouse.is_match(&data) => {
                for m in mouse.captures_iter(&data) {
                    match &m[1] {
                        "64" => tab.scroll_by(-3),
                        "65" => tab.scroll_by(3),
                        "0" if &m[4] == "M" && m[3].parse() == Ok(tab.size.1) && m[2].parse().is_ok_and(|x: usize| x <= 12) => quit(),
                        _ => {}
                    }
                }
            }
            // Held keys arrive several in one read.
            Ok(data) => {
                for key in console::keys(&data) {
                    match key {
                        "q" | "\x1b" | "\x03" => quit(),
                        "\x1b[A" | "k" => tab.scroll_by(-1),
                        "\x1b[B" | "j" => tab.scroll_by(1),
                        "\x1b[5~" => tab.scroll_by(-10),
                        "\x1b[6~" | " " => tab.scroll_by(10),
                        _ => {}
                    }
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            Err(_) => {}
        }
        if let Some(size) = console::size().filter(|s| *s != tab.size) {
            tab.size = size;
            tab.draw();
        }
        // The menu may have changed the language; looking once a second is plenty.
        if looked.elapsed() >= Duration::from_secs(1) {
            looked = Instant::now();
            if text::reload() {
                tab.draw();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_role_page_shows_its_skill_even_when_narrow() {
        for entry in crate::data::heroes().iter().filter(|h| h.has_role()) {
            let shown = super::page(&entry.key, false, 36, false).iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ");
            assert!(shown.contains(entry.text().skill.as_deref().unwrap()), "{}", entry.key);
        }
    }

    #[test]
    fn no_page_runs_past_a_narrow_panel() {
        for entry in crate::data::heroes().iter().chain(crate::data::realms()) {
            for width in [14, 18, 26, 36, 56] {
                for line in super::page(&entry.key, false, width, false) {
                    assert!(crate::width::cells(&line) <= width, "{} at {width}: {line}", entry.key);
                }
            }
        }
    }

    #[test]
    fn draws_every_page() {
        for entry in crate::data::heroes().iter().chain(crate::data::realms()) {
            let lines = super::page(&entry.key, false, 100, false);
            assert!(lines.len() > 10, "{}", entry.key);
            assert!(lines.iter().any(|l| l.contains('▀') || l.contains('▄')), "{} has no drawing", entry.key);
        }
    }
}
