//! Characters, places, icons and the per-machine settings.
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::sync::LazyLock;

/// The wiki: names, emoji and both languages of every character and place.
static LORE: LazyLock<(Vec<Entry>, Vec<Entry>)> = LazyLock::new(|| {
    let lore: Value = serde_json::from_str(include_str!("../data/lore.json")).expect("lore.json");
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
    /// What a character is called in for; only the characters with a role have one.
    pub skill: Option<String>,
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
            skill: v["skill"].as_str().map(String::from),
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

    /// Whether `/gandalf` starts agents by this character's key. Such a name is never drawn at random.
    pub fn has_role(&self) -> bool {
        self.texts[0].skill.is_some()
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

/// The text behind a UTF-16 byte order mark, which PowerShell 5's `>` and Notepad can write.
fn utf16(bytes: &[u8]) -> Option<String> {
    let (rest, unit): (_, fn([u8; 2]) -> u16) = match bytes {
        [0xff, 0xfe, rest @ ..] => (rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => (rest, u16::from_be_bytes),
        _ => return None,
    };
    let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|pair| unit(*pair)).collect();
    Some(String::from_utf16_lossy(&units))
}

/// A text file as it is meant: UTF-16 read as such, other bytes that are not UTF-8 marked.
pub fn read_lossy(path: &std::path::Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(utf16(&bytes).unwrap_or_else(|| String::from_utf8(bytes).unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())))
}

pub fn read_json(path: &std::path::Path) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    // Not lossy: a settings file saved again must not have its letters replaced.
    let text = utf16(&bytes).or_else(|| String::from_utf8(bytes).ok())?;
    // Notepad may start the file with a byte order mark.
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Writes beside the file and renames over it: a crash or a full disk leaves the old one.
pub fn write_atomic(path: &std::path::Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let done = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// Whether Setting has Indonesian chosen; English otherwise.
pub fn indonesian() -> bool {
    config().language == "id"
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
}

/// config.json over the defaults.
pub struct Config {
    pub language: String,
    pub workspace: String,
    pub forge: String,
    pub gitlab_host: String,
    pub kanban: String,
    pub jira_url: String,
    pub jira_email: String,
    pub ticket_prefix: String,
    pub notes_dir: String,
    pub vpn_script: String,
    pub editor: String,
    pub pixel_icons: bool,
    pub notify: bool,
    pub second_eye: bool,
    pub auto_report: bool,
    /// The floating buddy, and which side of it talks: "smeagol" or "gollum".
    pub buddy: bool,
    pub buddy_mode: String,
    /// The buddy stands in its own window over the terminal instead of the menu column.
    pub buddy_window: bool,
    pub buddy_sound: bool,
    /// The buddy in its own window crawls about rather than staying put.
    pub buddy_walk: bool,
    /// The menu keeps blank rows at its foot, where the buddy covers nothing.
    pub buddy_den: bool,
    /// "omp" or "claude": the CLI that answers as Gandalf.
    pub brain: String,
    /// What characters are started with; empty means the agent's own default.
    pub light_model: String,
    pub light_effort: String,
    pub heavy_model: String,
    pub heavy_effort: String,
}

fn merged(file: &std::path::Path) -> Map<String, Value> {
    let mut all = Map::new();
    for key in ["forge", "gitlabHost", "kanban", "jiraUrl", "jiraEmail", "ticketPrefix", "notesDir", "vpnScript", "editor", "lightModel", "lightEffort", "heavyModel", "heavyEffort"] {
        all.insert(key.into(), json!(""));
    }
    all.insert("workspace".into(), json!(home().join("Documents").to_string_lossy()));
    all.insert("language".into(), json!("en"));
    all.insert("pixelIcons".into(), json!(false));
    all.insert("notify".into(), json!(true));
    all.insert("secondEye".into(), json!(false));
    all.insert("autoReport".into(), json!(true));
    all.insert("brain".into(), json!("omp"));
    all.insert("buddy".into(), json!(true));
    all.insert("buddyMode".into(), json!("smeagol"));
    all.insert("buddyWindow".into(), json!(true));
    all.insert("buddySound".into(), json!(true));
    all.insert("buddyWalk".into(), json!(true));
    all.insert("buddyDen".into(), json!(true));
    if let Some(Value::Object(saved)) = read_json(file) {
        all.extend(saved);
    }
    all
}

pub fn config() -> Config {
    let all = merged(&dir().join("config.json"));
    let text = |key: &str| all.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let on = |key: &str| all.get(key).and_then(Value::as_bool).unwrap_or(false);
    Config {
        language: text("language"),
        workspace: text("workspace"),
        forge: text("forge"),
        gitlab_host: text("gitlabHost"),
        kanban: text("kanban"),
        jira_url: text("jiraUrl"),
        jira_email: text("jiraEmail"),
        ticket_prefix: text("ticketPrefix"),
        notes_dir: text("notesDir"),
        vpn_script: text("vpnScript"),
        editor: text("editor"),
        pixel_icons: on("pixelIcons"),
        notify: on("notify"),
        second_eye: on("secondEye"),
        auto_report: on("autoReport"),
        buddy: on("buddy"),
        buddy_mode: text("buddyMode"),
        buddy_window: on("buddyWindow"),
        buddy_sound: on("buddySound"),
        buddy_walk: on("buddyWalk"),
        buddy_den: on("buddyDen"),
        brain: text("brain"),
        light_model: text("lightModel"),
        light_effort: text("lightEffort"),
        heavy_model: text("heavyModel"),
        heavy_effort: text("heavyEffort"),
    }
}

pub fn save(patch: Value) -> Result<(), String> {
    let _ = std::fs::create_dir_all(dir());
    save_to(&dir().join("config.json"), patch)
}

pub fn save_to(file: &std::path::Path, patch: Value) -> Result<(), String> {
    // Saving over a file that does not parse would replace every setting with a default.
    if file.exists() && !read_json(file).is_some_and(|v| v.is_object()) {
        return Err(t!("setting.brokenConfig", file = file.display()));
    }
    let mut all = merged(file);
    if let Value::Object(patch) = patch {
        all.extend(patch);
    }
    let text = serde_json::to_string_pretty(&all).unwrap_or_default();
    write_atomic(file, format!("{text}\n")).map_err(|error| format!("config.json: {error}"))
}

pub fn pixel_icons() -> bool {
    config().pixel_icons
}

pub fn env_file() -> PathBuf {
    dir().join(".env")
}

/// Tokens: our own file first, then where omp keeps them, then the environment.
pub fn secret(name: &str) -> Option<String> {
    [env_file(), home().join(".omp").join("agent").join(".env")]
        .iter()
        .find_map(|file| env_value(name, &read_lossy(file).ok()?))
        .or_else(|| std::env::var(name).ok())
}

/// `NAME=value` in a .env file. An empty value stays empty: the next line is another secret.
fn env_value(name: &str, text: &str) -> Option<String> {
    let line = regex_lite::Regex::new(&format!(r#"(?m)^[ \t]*(?:export[ \t]+)?{name}[ \t]*=[ \t]*["']?([^\s"']+)"#)).expect("pattern");
    line.captures(text.trim_start_matches('\u{feff}')).map(|m| m[1].to_string())
}

pub fn editor() -> String {
    let chosen = config().editor;
    if !chosen.is_empty() {
        return chosen;
    }
    let zed = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"Programs\Zed\bin\zed.exe");
    if zed.exists() { zed.to_string_lossy().into_owned() } else { "notepad.exe".into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_env_value_never_takes_the_next_line() {
        let text = "JIRA_API_TOKEN=\nOTHER_API_KEY=dummy\r\nexport QUOTED = \"abc\"\n";
        assert_eq!(env_value("JIRA_API_TOKEN", text), None);
        assert_eq!(env_value("OTHER_API_KEY", text).as_deref(), Some("dummy"));
        assert_eq!(env_value("QUOTED", text).as_deref(), Some("abc"));
        assert_eq!(env_value("A", "\u{feff}A=1").as_deref(), Some("1"));
        assert_eq!(env_value("A", "A=\r\nB=2"), None);
    }

    #[test]
    fn utf16_files_are_read() {
        let file = std::env::temp_dir().join(format!("hme-utf16-{}", std::process::id()));
        let bytes: Vec<u8> = "\u{feff}{\"a\":\"é\"}".encode_utf16().flat_map(u16::to_le_bytes).collect();
        std::fs::write(&file, bytes).unwrap();
        assert_eq!(read_json(&file).unwrap()["a"], "é");
        assert_eq!(read_lossy(&file).unwrap(), "{\"a\":\"é\"}");
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn a_broken_config_is_left_alone() {
        let file = std::env::temp_dir().join(format!("hme-config-{}.json", std::process::id()));
        std::fs::write(&file, "{ \"forge\": \"gh\", }").unwrap();
        assert!(save_to(&file, json!({ "kanban": "none" })).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ \"forge\": \"gh\", }");
        std::fs::write(&file, "\u{feff}{ \"forge\": \"gh\" }").unwrap();
        save_to(&file, json!({ "kanban": "none" })).unwrap();
        let saved = read_json(&file).unwrap();
        assert_eq!((saved["forge"].as_str(), saved["kanban"].as_str()), (Some("gh"), Some("none")));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn the_twelve_roles_have_a_skill_in_both_languages() {
        let roles: Vec<_> = heroes().iter().filter(|h| h.has_role()).map(|h| h.key.as_str()).collect();
        let mut expected = ["gandalf", "aragorn", "legolas", "gimli", "sam", "elrond", "galadriel", "saruman", "bilbo", "merry", "arwen", "faramir"];
        let mut sorted = roles.clone();
        sorted.sort_unstable();
        expected.sort_unstable();
        assert_eq!(sorted, expected);
        assert!(heroes().iter().filter(|h| h.has_role()).all(|h| h.texts.iter().all(|t| t.skill.as_deref().is_some_and(|s| !s.is_empty()))));
    }

    #[test]
    fn numbers_icons_and_finds_names() {
        let sam = find("sam").unwrap();
        assert_eq!(icon(sam, true, true), "\u{ee0e}\u{ee0f}");
        assert_eq!(icon(find("shire").unwrap(), false, true), "\u{ee80}\u{ee81}");
        assert_eq!(hero_named("x Samwise the Gardener").unwrap().key, "sam");
        assert_eq!((heroes().len(), realms().len()), (21, 15));
    }
}
