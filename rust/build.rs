//! Embeds the pixel sprites, so the binary needs no files beside it, and turns data/text.json
//! into the table behind `t!`. A text missing a language fails the build.
use serde_json::Value;
use std::collections::BTreeSet;
use std::{env, fs, path::Path};

fn main() {
    let src = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("data");
    let out = env::var("OUT_DIR").unwrap();
    sprites(&src.join("sprites"), &Path::new(&out).join("sprites.rs"));

    let read = |name: &str| -> Value {
        let file = src.join(name);
        println!("cargo:rerun-if-changed={}", file.display());
        serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
    };
    fs::write(Path::new(&out).join("text.rs"), table(&read("text.json"))).unwrap();
    check_lore(&read("lore.json"));
    for song in read("songs.json")["builtIn"].as_array().expect("songs.json: builtIn") {
        for key in ["file", "en", "id"] {
            assert!(song[key].is_string(), "songs.json: {song} has no {key}");
        }
    }
}

fn sprites(dir: &Path, out: &Path) {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok()?.strip_suffix(".svg").map(String::from))
        .collect();
    names.sort();
    let arms: String = names
        .iter()
        .map(|n| format!("        {n:?} => include_str!({:?}),\n", dir.join(format!("{n}.svg"))))
        .collect();
    let code = format!("fn sprite_svg(name: &str) -> Option<&'static str> {{\n    Some(match name {{\n{arms}        _ => return None,\n    }})\n}}\n");
    fs::write(out, code).unwrap();
}

/// The "{name}" slots of a text.
fn slots(text: &str) -> BTreeSet<&str> {
    text.split('{')
        .skip(1)
        .filter_map(|part| part.split_once('}').map(|(name, _)| name))
        .filter(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric()))
        .collect()
}

fn table(texts: &Value) -> String {
    let mut rows = String::new();
    for (key, entry) in texts.as_object().expect("text.json: an object") {
        let get = |language: &str| entry[language].as_str().unwrap_or_else(|| panic!("text.json: {key} has no {language}"));
        let (en, id) = (get("en"), get("id"));
        assert_eq!(slots(en), slots(id), "text.json: {key}: the languages take different {{values}}");
        rows += &format!("    ({key:?}, [{en:?}, {id:?}]),\n");
    }
    format!("pub const TEXT: &[(&str, [&str; 2])] = &[\n{rows}];\n")
}

/// Every wiki entry reads the same in both languages: a title, as many facts and as many paragraphs.
fn check_lore(lore: &Value) {
    for group in ["heroes", "realms"] {
        for entry in lore[group].as_array().expect("lore.json: a list") {
            let shape = |language: &str| {
                let text = &entry[language];
                let count = |part: &str| text[part].as_array().map(Vec::len);
                match (text["title"].as_str(), count("facts"), count("story")) {
                    (Some(_), Some(facts), Some(story)) => (facts, story),
                    _ => panic!("lore.json: {} has no complete {language} text", entry["key"]),
                }
            };
            assert_eq!(shape("en"), shape("id"), "lore.json: {}: the languages differ in length", entry["key"]);
            assert_eq!(entry["en"]["skill"].is_string(), entry["id"]["skill"].is_string(), "lore.json: {}: a skill in one language only", entry["key"]);
        }
    }
}
