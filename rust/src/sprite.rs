//! The pixel drawings, embedded at build time. Each is an SVG made only of 1-unit-high rects on
//! a square grid.
use regex_lite::Regex;

include!(concat!(env!("OUT_DIR"), "/sprites.rs"));

/// Rows of "r;g;b" colours; `None` is transparent.
pub type Pixels = Vec<Vec<Option<String>>>;

pub fn sprite(name: &str) -> Pixels {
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
