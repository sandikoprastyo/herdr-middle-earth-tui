//! How many columns text takes in a terminal, and the one place it is cut or wrapped to fit.
//! Emoji and CJK take two; the colour sequences our own lines carry take none.
use std::borrow::Cow;

/// Text from outside shown as itself: its escape sequences must not paint, hide or move anything.
pub fn unpainted(text: &str) -> Cow<'_, str> {
    if text.contains('\x1b') { Cow::Owned(text.replace('\x1b', "␛")) } else { Cow::Borrowed(text) }
}

use std::borrow::Cow;

/// Columns for one character. Where terminals differ it counts high: a line cut early is better
/// than one that runs past the edge.
fn columns(c: char) -> usize {
    match u32::from(c) {
        0x0300..=0x036f | 0x0483..=0x0489 | 0x0591..=0x05bd | 0x0610..=0x061a | 0x064b..=0x065f | 0x0e31 | 0x0e34..=0x0e3a | 0x0e47..=0x0e4e => 0,
        0x1ab0..=0x1aff | 0x1dc0..=0x1dff | 0x200b..=0x200f | 0x2028..=0x202e | 0x2060..=0x2064 | 0x20d0..=0x20ff | 0xfe00..=0xfe0e | 0xfe20..=0xfe2f => 0,
        0xfeff | 0xe0000..=0xe01ef => 0,
        // VS16 turns the character before it into a two-column emoji.
        0xfe0f => 1,
        0x1100..=0x115f | 0x231a..=0x231b | 0x2329..=0x232a | 0x23e9..=0x23ec | 0x23f0 | 0x23f3 | 0x25fd..=0x25fe | 0x2614..=0x2615 => 2,
        0x2648..=0x2653 | 0x267f | 0x2693 | 0x26a1 | 0x26aa..=0x26ab | 0x26bd..=0x26be | 0x26c4..=0x26c5 | 0x26ce | 0x26d4 | 0x26ea => 2,
        0x26f2..=0x26f3 | 0x26f5 | 0x26fa | 0x26fd | 0x2705 | 0x270a..=0x270b | 0x2728 | 0x274c | 0x274e | 0x2753..=0x2755 | 0x2757 => 2,
        0x2795..=0x2797 | 0x27b0 | 0x27bf | 0x2b1b..=0x2b1c | 0x2b50 | 0x2b55 | 0x2e80..=0x303e | 0x3041..=0x33ff => 2,
        // Trigrams, hexagrams and Tai Xuan Jing signs became wide in Unicode 16.
        0x2630..=0x2637 | 0x268a..=0x268f | 0x1d300..=0x1d356 | 0x1d360..=0x1d376 | 0x1f7f0 => 2,
        0x3400..=0x9fff | 0xa000..=0xa4cf | 0xa960..=0xa97f | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe10..=0xfe19 | 0xfe30..=0xfe6f => 2,
        0xff00..=0xff60 | 0xffe0..=0xffe6 | 0x16fe0..=0x18d7f | 0x1aff0..=0x1b2ff | 0x1f004 | 0x1f0cf | 0x1f18e | 0x1f191..=0x1f19a => 2,
        0x1f1e6..=0x1f2ff | 0x1f300..=0x1f64f | 0x1f680..=0x1f6ff | 0x1f7e0..=0x1f7eb | 0x1f900..=0x1f9ff | 0x1fa70..=0x1faff => 2,
        0x20000..=0x3fffd => 2,
        _ => 1,
    }
}

/// The length of the colour sequence `text` starts with.
fn colour(text: &str) -> Option<usize> {
    let body = text.strip_prefix("\x1b[")?;
    let end = body.find(|c: char| !(c.is_ascii_digit() || c == ';'))?;
    body[end..].starts_with('m').then_some(end + 3)
}

pub fn cells(text: &str) -> usize {
    let (mut rest, mut total) = (text, 0);
    while let Some(c) = rest.chars().next() {
        let skip = colour(rest).unwrap_or_else(|| {
            total += columns(c);
            c.len_utf8()
        });
        rest = &rest[skip..];
    }
    total
}

/// The first thing `text` shows as one, and its columns: a character with the marks and joined
/// emoji after it. A line is never cut inside one.
fn cluster(text: &str) -> (&str, usize) {
    let mut chars = text.char_indices();
    let Some((_, first)) = chars.next() else { return ("", 0) };
    let (mut end, mut total, mut joined) = (first.len_utf8(), columns(first), false);
    for (at, c) in chars {
        let sticks = !c.is_control() && (joined || columns(c) == 0 || matches!(c, '\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}'));
        if !sticks {
            break;
        }
        joined = c == '\u{200d}';
        end = at + c.len_utf8();
        total += columns(c);
    }
    (&text[..end], total)
}

fn printable(part: &str) -> impl Iterator<Item = char> {
    part.chars().map(|c| if c.is_control() { ' ' } else { c })
}

/// `text` on one line of at most `width` columns, ending in "…" when something was left out.
/// Colour sequences are kept; every other control character becomes a space.
pub fn cut(text: &str, width: usize) -> String {
    let long = cells(text) > width;
    let limit = if long { width.saturating_sub(1) } else { width };
    let (mut rest, mut used, mut painted) = (text, 0, false);
    let mut out = String::with_capacity(text.len());
    while !rest.is_empty() {
        if let Some(length) = colour(rest) {
            out.push_str(&rest[..length]);
            rest = &rest[length..];
            painted = true;
            continue;
        }
        let (part, size) = cluster(rest);
        used += size;
        if used > limit {
            break;
        }
        out.extend(printable(part));
        rest = &rest[part.len()..];
    }
    if long && width > 0 {
        out.push('…');
        if painted {
            out.push_str("\x1b[0m");
        }
    }
    out
}

/// Like `cut`, but keeps the end: of a long path the file name matters most.
pub fn tail(text: &str, width: usize) -> String {
    if cells(text) <= width {
        return cut(text, width);
    }
    let mut used = 1;
    let from = text.char_indices().rev().take_while(|(_, c)| {
        used += columns(*c);
        used <= width
    });
    let from = from.last().map_or(text.len(), |(at, _)| at);
    let mut start = 0;
    while start < from {
        start += cluster(&text[start..]).0.len();
    }
    let from = start;
    format!("…{}", cut(&text[from..], width.saturating_sub(1)))
}

/// Cut wherever the edge falls, for diffs: every space counts there.
pub fn chunks(text: &str, width: usize) -> Vec<String> {
    let (mut out, mut current, mut used) = (Vec::new(), String::new(), 0);
    let mut rest = text;
    while !rest.is_empty() {
        let (part, size) = cluster(rest);
        if used + size > width.max(1) && !current.is_empty() {
            out.push(std::mem::take(&mut current));
            used = 0;
        }
        current.extend(printable(part));
        used += size;
        rest = &rest[part.len()..];
    }
    out.push(current);
    out
}

/// Word wrap of plain text by columns. A line keeps its indent, up to half the width; a word
/// longer than a line is split, a path after one of its separators where it can be.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for raw in text.split('\n') {
        let raw = if raw.contains('\t') { Cow::Owned(raw.replace('\t', "    ")) } else { Cow::Borrowed(raw) };
        let body = raw.trim_start_matches(' ');
        let mut used = (raw.len() - body.len()).min(width / 2);
        let mut current = " ".repeat(used);
        for (i, word) in body.split(' ').enumerate() {
            let wanted: usize = word.chars().map(columns).sum();
            if i > 0 && !current.is_empty() {
                if used + 1 + wanted > width {
                    out.push(std::mem::take(&mut current));
                    used = 0;
                } else {
                    current.push(' ');
                    used += 1;
                }
            }
            for piece in word.split_inclusive(['\\', '/']) {
                let size: usize = piece.chars().map(columns).sum();
                if wanted > width && size <= width && used + size > width && !current.trim().is_empty() {
                    out.push(std::mem::take(&mut current));
                    used = 0;
                }
                let mut rest = piece;
                while !rest.is_empty() {
                    let (part, size) = cluster(rest);
                    if used + size > width && !current.is_empty() {
                        // An indent alone is no line of its own.
                        if current.trim().is_empty() {
                            current.clear();
                        } else {
                            out.push(std::mem::take(&mut current));
                        }
                        used = 0;
                    }
                    current.extend(printable(part));
                    used += size;
                    rest = &rest[part.len()..];
                }
            }
        }
        out.push(current);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_columns_not_code_points() {
        assert_eq!((cells("abc"), cells("🚀🔥"), cells("テスト"), cells("e\u{301}"), cells("\x1b[38;2;1;2;3mab\x1b[0m")), (3, 4, 6, 1, 2));
    }

    #[test]
    fn cuts_to_the_columns_given() {
        assert_eq!(cut("Éowyn\tRohan", 20), "Éowyn Rohan");
        assert_eq!(cut("abcdef", 4), "abc…");
        assert_eq!(cut("🚀🔥 rilis", 4), "🚀…");
        assert_eq!(cut("テスト", 6), "テスト");
        assert_eq!(cut("abc", 0), "");
        // Colours survive a cut; a cursor move smuggled in does not.
        assert_eq!(cut("\x1b[1mabcdef\x1b[0m", 4), "\x1b[1mabc…\x1b[0m");
        assert_eq!(cut("a\x1b[2Jb", 20), "a [2Jb");
        for width in 1..12 {
            assert!(cells(&cut("ab テスト 🚀 cd", width)) <= width, "{width}");
            assert!(cells(&tail("src/テスト/🚀.txt", width)) <= width, "{width}");
        }
        assert_eq!(tail("a/long/path.txt", 9), "…path.txt");
    }

    #[test]
    fn counts_unicode_16_wide_signs() {
        assert_eq!(cells("\u{4dc0}\u{1f7f0}\u{2630}"), 6);
    }

    #[test]
    fn outside_escapes_are_shown_not_obeyed() {
        assert_eq!(cut(&unpainted("\x1b[8mhidden\x1b[0m"), 40), "␛[8mhidden␛[0m");
    }

    #[test]
    fn wraps_by_columns() {
        assert_eq!(wrap("satu dua tiga", 8), ["satu dua", "tiga"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("テストの名前", 5), ["テス", "トの", "名前"]);
    }

    #[test]
    fn keeps_indents_paths_and_joined_emoji_readable() {
        assert_eq!(wrap("fn a() {\n    let x = 1;\n\tb\n}", 30), ["fn a() {", "    let x = 1;", "    b", "}"]);
        assert_eq!(wrap("        abcdefgh", 8), ["    abcd", "efgh"]);
        assert_eq!(wrap(r"di C:\Users\btn\AppData\Roaming", 14), ["di", r"C:\Users\btn\", r"AppData\", "Roaming"]);
        let family = "👨\u{200d}👩\u{200d}👧";
        assert_eq!(cut(&format!("ab{family}cd"), 6), "ab…");
        assert_eq!(wrap(&format!("abc{family}"), 7), ["abc", family]);
        assert_eq!(chunks("+  a  bc", 4), ["+  a", "  bc"]);
    }
}
