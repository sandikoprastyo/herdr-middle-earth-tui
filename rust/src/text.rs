//! Every string people see, from data/text.json. `t!` looks its key up
//! while compiling, so a key that doesn't exist fails `cargo build`.
use crate::data;
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering};

// `TEXT`: (key, [English, Indonesian]), written by build.rs.
include!(concat!(env!("OUT_DIR"), "/text.rs"));

/// 0 is English, 1 Indonesian.
static LANGUAGE: AtomicUsize = AtomicUsize::new(0);

pub fn language() -> usize {
    LANGUAGE.load(Ordering::Relaxed)
}

/// For a choice not yet saved: the installer words its next screen in it.
pub fn set(language: usize) {
    LANGUAGE.store(language.min(1), Ordering::Relaxed);
}

/// Reads the chosen language again; true when it changed.
pub fn reload() -> bool {
    let next = usize::from(data::indonesian());
    LANGUAGE.swap(next, Ordering::Relaxed) != next
}

const fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

pub const fn index(key: &str) -> usize {
    let mut i = 0;
    while i < TEXT.len() {
        if same(TEXT[i].0.as_bytes(), key.as_bytes()) {
            return i;
        }
        i += 1;
    }
    panic!("no such key in data/text.json");
}

pub fn at(index: usize) -> &'static str {
    TEXT[index].1[language()]
}

/// "{name}" in a text is replaced by the value of that name.
pub fn fill(template: &str, values: &[(&str, &dyn Display)]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let found = rest[start..].find('}').and_then(|end| {
            let name = &rest[start + 1..start + end];
            values.iter().find(|(n, _)| *n == name).map(|(_, value)| (start + end + 1, value))
        });
        match found {
            Some((next, value)) => {
                out.push_str(&rest[..start]);
                out.push_str(&value.to_string());
                rest = &rest[next..];
            }
            None => {
                out.push_str(&rest[..=start]);
                rest = &rest[start + 1..];
            }
        }
    }
    out + rest
}

/// `t!("key")` is the text itself; `t!("key", name = value)` fills its "{name}".
macro_rules! t {
    ($key:literal) => {
        $crate::text::at(const { $crate::text::index($key) })
    };
    ($key:literal, $($name:ident = $value:expr),+) => {
        $crate::text::fill(t!($key), &[$((stringify!($name), &$value as &dyn std::fmt::Display)),+])
    };
}

#[cfg(test)]
mod tests {
    use super::fill;

    #[test]
    fn fills_names_and_leaves_other_braces() {
        assert_eq!(fill("{a} of {b} {c} {", &[("a", &1), ("b", &"two {a}")]), "1 of two {a} {c} {");
    }
}
