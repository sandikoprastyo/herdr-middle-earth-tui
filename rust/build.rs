//! Embeds the pixel sprites, so the binary needs no files beside it.
use std::{env, fs, path::Path};

fn main() {
    let dir = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../src/sprites");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok()?.strip_suffix(".svg").map(String::from))
        .collect();
    names.sort();
    let arms: String = names
        .iter()
        .map(|n| format!("        {n:?} => include_str!({:?}),\n", dir.join(format!("{n}.svg"))))
        .collect();
    let code = format!("fn sprite_svg(name: &str) -> Option<&'static str> {{\n    Some(match name {{\n{arms}        _ => return None,\n    }})\n}}\n");
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("sprites.rs"), code).unwrap();
}
