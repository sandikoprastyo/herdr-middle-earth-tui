//! Characters, places, icons and the per-machine settings, read the way the TS version reads them.
use serde_json::Value;
use std::path::PathBuf;
use std::sync::LazyLock;

/// The same file src/lore.ts imports.
static LORE: LazyLock<(Vec<Entry>, Vec<Entry>)> = LazyLock::new(|| {
    let lore: Value = serde_json::from_str(include_str!("../../src/lore.json")).expect("lore.json");
    let entries = |key: &str| lore[key].as_array().expect("lore list").iter().map(Entry::new).collect();
    (entries("heroes"), entries("realms"))
});

const HERO_BASE: u32 = 0xee00;
const REALM_BASE: u32 = 0xee80;

/// The wiki text of one entry in one language. Names are never translated.
pub struct Text {
    pub title: String,
    pub facts: Vec<(String, String)>,
    pub story: Vec<String>,
}

pub struct Entry {
    pub key: String,
    pub name: String,
    pub icon: String,
    pub rare: Option<String>,
    pub reserved: bool,
    /// English, then Indonesian.
    texts: [Text; 2],
}

impl Entry {
    fn new(v: &Value) -> Self {
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let page = |v: &Value| Text {
            title: text(&v["title"]),
            facts: list(&v["facts"]).iter().map(|f| (text(&f[0]), text(&f[1]))).collect(),
            story: list(&v["story"]).iter().map(text).collect(),
        };
        Entry {
            key: text(&v["key"]),
            name: text(&v["name"]),
            icon: text(&v["icon"]),
            rare: v["rare"].as_str().map(String::from),
            reserved: v["reserved"].as_bool().unwrap_or(false),
            texts: [page(&v["en"]), page(&v["id"])],
        }
    }

    /// The wiki text in the chosen language.
    pub fn text(&self) -> &Text {
        &self.texts[crate::text::language()]
    }
}

pub fn heroes() -> &'static [Entry] {
    &LORE.0
}

pub fn realms() -> &'static [Entry] {
    &LORE.1
}

pub fn find(key: &str) -> Option<&'static Entry> {
    heroes().iter().chain(realms()).find(|e| e.key == key)
}

/// The entry a sidebar label such as "Samwise the Gardener" refers to.
pub fn hero_named(label: &str) -> Option<&'static Entry> {
    heroes().iter().find(|h| h.rare.iter().chain([&h.name]).any(|n| label.ends_with(n.as_str())))
}

/// Two private-use characters drawn by our pixel font, or the emoji where the font isn't set up.
pub fn icon(entry: &Entry, rare: bool, pixels: bool) -> String {
    if !pixels {
        return entry.icon.clone();
    }
    let point = if let Some(i) = heroes().iter().position(|h| h.key == entry.key) {
        HERO_BASE + i as u32 * 4 + if rare { 2 } else { 0 }
    } else {
        REALM_BASE + realms().iter().position(|r| r.key == entry.key).unwrap_or(0) as u32 * 2
    };
    [point, point + 1].into_iter().filter_map(char::from_u32).collect()
}

pub fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("herdr").join("middle-earth")
}

pub fn read_json(path: &std::path::Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Whether Setting has Indonesian chosen; English otherwise.
pub fn indonesian() -> bool {
    read_json(&dir().join("config.json")).is_some_and(|c| c["language"] == "id")
}

pub fn pixel_icons() -> bool {
    read_json(&dir().join("config.json")).is_some_and(|c| c["pixelIcons"].as_bool().unwrap_or(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_and_names_match_icons_ts() {
        let sam = find("sam").unwrap();
        assert_eq!(icon(sam, true, true), "\u{ee0e}\u{ee0f}");
        assert_eq!(icon(find("shire").unwrap(), false, true), "\u{ee80}\u{ee81}");
        assert_eq!(hero_named("x Samwise the Gardener").unwrap().key, "sam");
        assert_eq!((heroes().len(), realms().len()), (21, 15));
    }
}
