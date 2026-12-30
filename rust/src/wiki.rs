//! Wiki pages: pixel art drawn with half blocks, facts, then the story; and the page's own tab.
use crate::data::{self, Entry};
use crate::{console, text};
use regex_lite::Regex;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

include!(concat!(env!("OUT_DIR"), "/sprites.rs"));

const ACCENT: &str = "1;38;2;224;102;46";
const DIM: &str = "38;2;160;142;118";

type Pixels = Vec<Vec<Option<String>>>;

fn paint(style: &str, text: &str) -> String {
    format!("\x1b[{style}m{text}\x1b[0m")
}

/// The sprites are SVGs made only of 1-unit-high rects on a square grid.
fn sprite(name: &str) -> Pixels {
    let Some(svg) = sprite_svg(name) else { return Vec::new() };
    let size: usize = Regex::new(r#"viewBox="0 0 (\d+)"#).expect("pattern").captures(svg).and_then(|m| m[1].parse().ok()).unwrap_or(0);
    let mut pixels: Pixels = vec![vec![None; size]; size];
    let attribute = Regex::new(r#"\s([\w-]+)="([^"]*)""#).expect("pattern");
    for rect in Regex::new("<rect [^>]*>").expect("pattern").find_iter(svg) {
        let (mut x, mut y, mut w, mut h, mut fill) = (0, 0, 0, 0, "");
        for m in attribute.captures_iter(rect.as_str()) {
            let value = m.get(2).map_or("", |v| v.as_str());
            match &m[1] {
                "x" => x = value.parse().unwrap_or(0),
                "y" => y = value.parse().unwrap_or(0),
                "width" => w = value.parse().unwrap_or(0),
                "height" => h = value.parse().unwrap_or(0),
                "fill" => fill = value,
                _ => {}
            }
        }
        let Some(hex) = fill.strip_prefix('#').filter(|f| f.len() == 6 && f.chars().all(|c| c.is_ascii_hexdigit())) else { continue };
        let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
        let color = format!("{};{};{}", channel(0), channel(2), channel(4));
        for row in y..size.min(y + h) {
            for column in x..size.min(x + w) {
                pixels[row][column] = Some(color.clone());
            }
        }
    }
    pixels
}

/// Two pixel rows per text row: the upper one is the glyph's colour, the lower its background.
fn blocks(pixels: &Pixels) -> Vec<String> {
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

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let last = lines.last_mut().expect("never empty");
        if !last.is_empty() && last.chars().count() + word.chars().count() + 1 > width {
            lines.push(word.into());
        } else {
            if !last.is_empty() {
                last.push(' ');
            }
            last.push_str(word);
        }
    }
    lines
}

pub fn page(key: &str, rare: bool, width: usize, pixels: bool) -> Vec<String> {
    let Some(entry) = data::find(key) else { return vec![String::new(), format!("  {}", t!("wiki.notFound", key = key))] };
    let words = entry.text();
    let hero: Option<&Entry> = data::heroes().iter().find(|h| h.key == key);
    let rare_name = hero.and_then(|h| h.rare.as_deref());
    let name = rare_name.filter(|_| rare).unwrap_or(&entry.name);
    let art = blocks(&sprite(&if hero.is_some() && rare { format!("{key}-rare") } else { key.into() }));
    let art_width = sprite(key).len();
    let beside = width >= art_width + 40;
    let text_width = width.saturating_sub(4 + if beside { art_width + 3 } else { 0 }).clamp(20, 76);
    let body_width = width.saturating_sub(4).min(76);

    let mut head = vec![paint(ACCENT, &format!("{}  {}", data::icon(entry, hero.is_some() && rare, pixels), name.to_uppercase()))];
    head.extend(wrap(&words.title, text_width).iter().map(|l| paint(DIM, l)));
    head.push(String::new());
    for (label, value) in &words.facts {
        for (i, part) in wrap(value, text_width.saturating_sub(15)).iter().enumerate() {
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
    for paragraph in &words.story {
        out.push(String::new());
        out.extend(wrap(paragraph, body_width).iter().map(|l| format!("  {l}")));
    }
    if let Some(rare_name) = rare_name.filter(|_| !rare) {
        out.push(String::new());
        out.push(format!("  {}", paint(DIM, &t!("wiki.rareEdition", name = rare_name))));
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
        let footer: String = t!("wiki.footer").chars().take(width.saturating_sub(1)).collect();
        shown.push(paint(DIM, &footer));
        let body: Vec<String> = shown.iter().map(|l| format!("{l}\x1b[K")).collect();
        console::write(&format!("\x1b[H{}", body.join("\r\n")));
    }

    fn scroll_by(&mut self, step: isize) {
        self.scroll = self.scroll.saturating_add_signed(step);
        self.draw();
    }
}

fn quit() -> ! {
    console::write("\x1b[?1006l\x1b[?1000l\x1b[?25h\x1b[?1049l");
    std::process::exit(0);
}

/// `menu wiki <key> [rare]`, or HME_WIKI=<key> and HME_RARE=1.
pub fn run(key: Option<String>, rare: bool) {
    let key = key.or_else(|| std::env::var("HME_WIKI").ok()).unwrap_or_default();
    let rare = rare || std::env::var("HME_RARE").is_ok_and(|v| v == "1");
    console::raw_mode();
    console::write("\x1b[?1049h\x1b[?25l\x1b[?1000h\x1b[?1006h");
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
            Ok(data) => match data.as_str() {
                "q" | "\x1b" | "\x03" => quit(),
                "\x1b[A" | "k" => tab.scroll_by(-1),
                "\x1b[B" | "j" => tab.scroll_by(1),
                "\x1b[5~" => tab.scroll_by(-10),
                "\x1b[6~" | " " => tab.scroll_by(10),
                _ => {}
            },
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
    /// PAGE_CASES points at [key, rare, width, lines] produced by the TS page().
    #[test]
    fn draws_pages_like_wikipage_ts() {
        let Ok(file) = std::env::var("PAGE_CASES") else { return };
        // The language the cases were made in: "en" (default) or "id".
        crate::text::set(usize::from(std::env::var("PAGE_LANG").is_ok_and(|v| v == "id")));
        let cases = crate::data::read_json(std::path::Path::new(&file)).expect("cases");
        for case in cases.as_array().expect("list") {
            let (key, rare, width) = (case[0].as_str().unwrap(), case[1].as_bool().unwrap(), case[2].as_u64().unwrap() as usize);
            let lines = super::page(key, rare, width, true);
            let expected: Vec<&str> = case[3].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
            assert_eq!(lines, expected, "{key} rare={rare} width={width}");
        }
        println!("{} pages", cases.as_array().unwrap().len());
    }
}
