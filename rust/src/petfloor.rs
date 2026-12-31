//! Where the overlay buddy may be: only over cells the terminal shows as blank. No windows here,
//! so it can be tested.
use crate::width::columns;

/// The terminal's screen as cells, each blank or not; the text itself is not kept.
pub struct Screen {
    /// The top left corner of the first cell, and the size of one, in screen pixels.
    pub left: f64,
    pub top: f64,
    pub cell: (f64, f64),
    pub cols: usize,
    pub rows: usize,
    blank: Vec<bool>,
}

/// A stretch he can stand on: the left edges his window may have, and where its bottom is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ledge {
    pub left: i32,
    pub right: i32,
    pub floor: i32,
}

impl Screen {
    /// `text` is one line per row drawn from (`left`, `top`), the rows `width` pixels wide and
    /// `row` pixels tall.
    pub fn new(left: f64, top: f64, width: f64, row: f64, text: &str) -> Option<Screen> {
        let lines: Vec<&str> = text.trim_end_matches(['\r', '\n']).split('\n').map(|line| line.trim_end_matches('\r')).collect();
        let widths: Vec<usize> = lines.iter().map(|line| line.chars().map(columns).sum()).collect();
        // Most rows are exactly as wide as the screen; a character we misjudge makes one differ.
        let cols = *widths.iter().max_by_key(|w| widths.iter().filter(|other| other == w).count())?;
        if cols == 0 || width <= 0.0 || row <= 0.0 {
            return None;
        }
        let mut blank = vec![true; cols * lines.len()];
        for ((line, total), cells) in lines.iter().zip(widths).zip(blank.chunks_mut(cols)) {
            let mut mark = |shift: isize| {
                let mut at = shift;
                for c in line.chars() {
                    let wide = columns(c) as isize;
                    if !matches!(c, ' ' | '\u{a0}' | '\0') {
                        for column in at..at + wide.max(1) {
                            if let Some(cell) = usize::try_from(column).ok().and_then(|column| cells.get_mut(column)) {
                                *cell = false;
                            }
                        }
                    }
                    at += wide;
                }
            };
            mark(0);
            // Unsure of a row's widths, count it from its right end as well and keep both.
            if total != cols {
                mark(cols as isize - total as isize);
            }
        }
        Some(Screen { left, top, cell: (width / cols as f64, row), cols, rows: lines.len(), blank })
    }

    /// Where a window `w` by `h` pixels covers nothing but blank cells.
    pub fn ledges(&self, w: i32, h: i32) -> Vec<Ledge> {
        let (cw, ch) = self.cell;
        let tall = (f64::from(h) / ch).ceil().max(1.0) as usize;
        // Blank cells upwards from each column's cell in the row being looked at.
        let mut streak = vec![0; self.cols];
        let mut out = Vec::new();
        for (bottom, row) in self.blank.chunks(self.cols).enumerate() {
            let mut start = None;
            for column in 0..=self.cols {
                let open = column < self.cols && {
                    streak[column] = if row[column] { streak[column] + 1 } else { 0 };
                    streak[column] >= tall
                };
                match (open, start) {
                    (true, None) => start = Some(column),
                    (false, Some(first)) => {
                        start = None;
                        let left = (self.left + first as f64 * cw).ceil() as i32;
                        let right = (self.left + column as f64 * cw).floor() as i32 - w;
                        if right >= left {
                            out.push(Ledge { left, right, floor: (self.top + (bottom + 1) as f64 * ch).floor() as i32 });
                        }
                    }
                    _ => {}
                }
            }
        }
        out
    }

    /// The lowest a floor can be.
    pub fn bottom(&self) -> i32 {
        (self.top + self.rows as f64 * self.cell.1).floor() as i32
    }
}

/// The ledge under a window at `x` whose bottom is at `floor`, allowing for rounding.
fn under(ledges: &[Ledge], x: i32, floor: i32) -> Option<Ledge> {
    ledges.iter().copied().find(|l| (l.floor - floor).abs() <= 2 && (l.left - 1..=l.right + 1).contains(&x))
}

/// Where he should be, being at `x` and `floor` with a window `w` wide. He stays where he is
/// while that is clear, sinking to what is below; otherwise the nearest spot, low and roomy ones
/// first.
pub fn settle(screen: &Screen, ledges: &[Ledge], x: i32, floor: i32, w: i32) -> Option<(Ledge, i32)> {
    let roomy = |l: &Ledge| l.right - l.left >= 2 * w;
    let best = |wanted: &dyn Fn(&Ledge) -> bool| {
        ledges.iter().copied().filter(|l| wanted(l)).min_by_key(|l| {
            let away = (x.clamp(l.left, l.right) - x).abs() + (l.floor - floor).abs();
            away + 2 * (screen.bottom() - l.floor) - (l.right - l.left).min(3 * w)
        })
    };
    let mut at = match under(ledges, x, floor) {
        // Boxed into a corner while there is room to walk elsewhere, he moves over.
        Some(here) if here.right - here.left < w / 2 && ledges.iter().any(roomy) => best(&roomy)?,
        Some(here) => here,
        None => best(&|_| true)?,
    };
    let x = x.clamp(at.left, at.right);
    let step = screen.cell.1.ceil() as i32;
    while let Some(lower) = ledges.iter().copied().find(|l| l.floor > at.floor && l.floor - at.floor <= step && (l.left..=l.right).contains(&x)) {
        at = lower;
    }
    Some((at, x))
}

/// Where something let go at `x` with its bottom at `y` comes down: the first ledge beneath.
pub fn beneath(ledges: &[Ledge], x: i32, y: i32) -> Option<Ledge> {
    ledges.iter().copied().filter(|l| l.floor >= y && (l.left..=l.right).contains(&x)).min_by_key(|l| l.floor)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cells of 10 by 20 pixels at the origin.
    fn screen(rows: &[&str]) -> Screen {
        Screen::new(0.0, 0.0, 10.0 * rows[0].chars().count() as f64, 20.0, &rows.join("\n")).unwrap()
    }

    /// No cell the window touches has text in it.
    fn clear(rows: &[&str], x: i32, floor: i32, w: i32, h: i32) -> bool {
        rows.iter().enumerate().all(|(y, row)| {
            let (top, bottom) = (y as i32 * 20, (y as i32 + 1) * 20);
            bottom <= floor - h || top >= floor || row.chars().enumerate().all(|(c, ch)| ch == ' ' || (c as i32 + 1) * 10 <= x || c as i32 * 10 >= x + w)
        })
    }

    const BUSY: [&str; 6] = [
        "text text text      ",
        "                    ",
        "          x         ",
        "                    ",
        "                    ",
        "> prompt            ",
    ];

    #[test]
    fn every_ledge_covers_blank_cells_only() {
        let screen = screen(&BUSY);
        for (w, h) in [(40, 40), (65, 30), (100, 60)] {
            let ledges = screen.ledges(w, h);
            assert!(!ledges.is_empty(), "{w}x{h}");
            for l in ledges {
                for x in [l.left, l.right] {
                    assert!(clear(&BUSY, x, l.floor, w, h), "{w}x{h} at {x} {l:?}");
                }
            }
        }
        // No three rows running are blank from side to side.
        assert!(screen.ledges(200, 60).is_empty());
    }

    #[test]
    fn moves_off_text_that_appears_and_hides_with_no_room() {
        let before = screen(&["          ", "          ", "          "]);
        let (at, x) = settle(&before, &before.ledges(40, 40), 30, 60, 40).unwrap();
        assert_eq!((at.floor, x), (60, 30));
        let rows = ["          ", "          ", "    words "];
        let after = screen(&rows);
        let (at, x) = settle(&after, &after.ledges(40, 40), x, at.floor, 40).unwrap();
        assert!(clear(&rows, x, at.floor, 40, 40), "{x} {at:?}");
        let full = screen(&["xxxxxxxxxx", "xxxxxxxxxx", "xxxxxxxxxx"]);
        assert_eq!(settle(&full, &full.ledges(40, 40), x, 60, 40), None);
    }

    #[test]
    fn sinks_to_the_text_below_and_lands_on_the_first_floor_beneath() {
        let screen = screen(&BUSY);
        let ledges = screen.ledges(40, 40);
        // From mid-air over the prompt he comes down until it stops him.
        let (at, x) = settle(&screen, &ledges, 20, 80, 40).unwrap();
        assert_eq!((at.floor, x), (100, 20));
        assert_eq!(beneath(&ledges, 20, 50).map(|l| l.floor), Some(60));
    }

    #[test]
    fn a_wide_character_takes_two_cells_and_a_misjudged_row_is_read_from_both_ends() {
        let screen = Screen::new(0.0, 0.0, 60.0, 20.0, "漢    \n      \n      ").unwrap();
        assert_eq!(screen.cols, 6);
        assert!(screen.ledges(40, 60).iter().all(|l| l.left >= 20));
        // One column too many in the last row: blank only where both readings say so.
        let odd = Screen::new(0.0, 0.0, 60.0, 20.0, "      \n      \n   a   ").unwrap();
        assert!(odd.ledges(10, 20).iter().filter(|l| l.floor == 60).all(|l| l.right + 10 <= 20 || l.left >= 40));
    }
}
