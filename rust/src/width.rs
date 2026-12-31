//! How many columns text takes in a terminal, and the one place it is cut or wrapped to fit.
//! Emoji and CJK take two; the colour sequences our own lines carry take none.
use std::borrow::Cow;

/// Text from outside shown as itself: its escape sequences must not paint, hide or move anything.
pub fn unpainted(text: &str) -> Cow<'_, str> {
    if text.contains('\x1b') { Cow::Owned(text.replace('\x1b', "␛")) } else { Cow::Borrowed(text) }
}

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

/// `text` on one line of at most `width` columns, ending in "…" when something was left out.
/// Colour sequences are kept; every other control character becomes a space.
pub fn cut(text: &str, width: usize) -> String {
    let long = cells(text) > width;
    let limit = if long { width.saturating_sub(1) } else { width };
    let (mut rest, mut used, mut painted) = (text, 0, false);
    let mut out = String::with_capacity(text.len());
    while let Some(c) = rest.chars().next() {
        if let Some(length) = colour(rest) {
            out.push_str(&rest[..length]);
            rest = &rest[length..];
            painted = true;
            continue;
        }
        used += columns(c);
        if used > limit {
            break;
        }
        out.push(if c.is_control() { ' ' } else { c });
        rest = &rest[c.len_utf8()..];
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
    format!("…{}", cut(&text[from..], width.saturating_sub(1)))
}

/// Word wrap of plain text by columns; a word longer than a line is split.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for raw in text.split('\n') {
        let (mut current, mut used) = (String::new(), 0);
        for word in raw.split(' ') {
            let wanted: usize = word.chars().map(columns).sum();
            if !current.is_empty() {
                if used + 1 + wanted > width {
                    out.push(std::mem::take(&mut current));
                    used = 0;
                } else {
                    current.push(' ');
                    used += 1;
                }
            }
            for c in word.chars().map(|c| if c.is_control() { ' ' } else { c }) {
                if used + columns(c) > width && !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                    used = 0;
                }
                current.push(c);
                used += columns(c);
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
}
