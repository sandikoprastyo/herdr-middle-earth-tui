//! Builds a colour TrueType font (COLR/CPAL) from the pixel sprites. Each drawing is a 16x16
//! square spread over two monospace cells.
use crate::data;
use crate::sprite::{Pixels, sprite};

pub const FAMILY: &str = "Middle-earth Icons";
const GRID: usize = 16;
const UNITS: i32 = 2048;
const ADVANCE: i32 = 1200; // one Cascadia Mono cell
// The line box, and an icon drawn a little smaller inside it so rows don't touch.
const LINE_TOP: i32 = 1930;
const LINE_BOTTOM: i32 = -470;
const PIXEL: i32 = 132; // 16 pixels, narrower than two cells
const BOTTOM: i32 = (LINE_TOP + LINE_BOTTOM) / 2 - (GRID as i32 / 2) * PIXEL;
const MARGIN: i32 = ADVANCE - (GRID as i32 / 2) * PIXEL; // outer side of each half

/// One horizontal run of pixels: x, y, width.
type Run = (usize, usize, usize);

/// The top square of the drawing, around its head: the part that tells characters apart.
fn crop(pixels: &Pixels) -> Pixels {
    let filled: Vec<(usize, usize)> = pixels.iter().enumerate().flat_map(|(y, row)| row.iter().enumerate().filter(|(_, c)| c.is_some()).map(move |(x, _)| (x, y))).collect();
    let top = filled.iter().map(|&(_, y)| y).min().unwrap_or(0);
    let head = || filled.iter().filter(|&&(_, y)| y < top + GRID).map(|&(x, _)| x as isize);
    let span = head().min().unwrap_or(0) + head().max().unwrap_or(0) + 1 - GRID as isize;
    let left = (span as f64 / 2.0 + 0.5).floor() as isize;
    (0..GRID)
        .map(|y| (0..GRID).map(|x| usize::try_from(left + x as isize).ok().and_then(|x| pixels.get(top + y)?.get(x)?.clone())).collect())
        .collect()
}

fn u16s(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|&v| (v as u16).to_be_bytes()).collect()
}

fn u32s(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn padded(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
}

/// A glyph of rectangles, one per run, as clockwise contours.
fn outline(runs: &[Run], shift: i32) -> Vec<u8> {
    if runs.is_empty() {
        return Vec::new();
    }
    let points: Vec<(i32, i32)> = runs
        .iter()
        .flat_map(|&(x, y, width)| {
            let (x0, x1) = (shift + x as i32 * PIXEL, shift + (x + width) as i32 * PIXEL);
            let (y0, y1) = (BOTTOM + (GRID - 1 - y) as i32 * PIXEL, BOTTOM + (GRID - y) as i32 * PIXEL);
            [(x0, y0), (x0, y1), (x1, y1), (x1, y0)]
        })
        .collect();
    let (xs, ys): (Vec<i32>, Vec<i32>) = points.iter().copied().unzip();
    let low = |v: &[i32]| v.iter().copied().min().unwrap_or(0);
    let high = |v: &[i32]| v.iter().copied().max().unwrap_or(0);
    let deltas = |v: &[i32]| u16s(&v.iter().scan(0, |last, &p| Some(p - std::mem::replace(last, p))).collect::<Vec<_>>());
    let mut ends: Vec<i32> = (0..runs.len()).map(|i| i as i32 * 4 + 3).collect();
    ends.push(0); // no instructions
    let mut glyph = u16s(&[runs.len() as i32, low(&xs), low(&ys), high(&xs), high(&ys)]);
    glyph.extend(u16s(&ends));
    glyph.extend(std::iter::repeat_n(1, points.len()));
    glyph.extend(deltas(&xs));
    glyph.extend(deltas(&ys));
    padded(glyph)
}

fn runs(half: &Pixels, wanted: impl Fn(&Option<String>) -> bool) -> Vec<Run> {
    let mut out = Vec::new();
    for (y, row) in half.iter().enumerate() {
        let mut x = 0;
        while x < row.len() {
            let width = row[x..].iter().take_while(|c| wanted(c)).count();
            if width > 0 {
                out.push((x, y, width));
            }
            x += width.max(1);
        }
    }
    out
}

fn checksum(bytes: &[u8]) -> u32 {
    bytes.chunks(4).fold(0u32, |sum, chunk| {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// Every drawing in the font: (sprite name, first code point), as `data::icon` numbers them.
fn drawings() -> Vec<(String, u32)> {
    let point = |entry, rare| data::icon(entry, rare, true).chars().next().map_or(0, u32::from);
    let heroes = data::heroes().iter().flat_map(|h| {
        // Gollum has no rare edition: the slot holds his other face, for the buddy.
        let second = if h.key == "gollum" { Some("mean") } else { h.rare.as_ref().map(|_| "rare") };
        let rare = second.map(|second| (format!("{}-{second}", h.key), point(h, true)));
        std::iter::once((h.key.clone(), point(h, false))).chain(rare)
    });
    heroes.chain(data::realms().iter().map(|r| (r.key.clone(), point(r, false)))).collect()
}

pub fn build() -> Vec<u8> {
    let mut colors: Vec<String> = Vec::new();
    let mut glyphs: Vec<Vec<u8>> = vec![Vec::new()]; // .notdef
    let mut mapped: Vec<(i32, i32)> = Vec::new(); // (code point, glyph id)
    let mut halves: Vec<(usize, Pixels, i32)> = Vec::new();
    for (name, point) in drawings() {
        let square = crop(&sprite(&name));
        for side in 0..2 {
            let half: Pixels = square.iter().map(|row| row[side * GRID / 2..(side + 1) * GRID / 2].to_vec()).collect();
            let shift = if side == 1 { 0 } else { MARGIN };
            glyphs.push(outline(&runs(&half, Option::is_some), shift));
            let id = glyphs.len() - 1;
            mapped.push((point as i32 + side as i32, id as i32));
            halves.push((id, half, shift));
        }
    }
    // Colour layers come after the mapped glyphs: one glyph per colour per half.
    let mut bases: Vec<[i32; 3]> = Vec::new();
    let mut layers: Vec<[i32; 2]> = Vec::new();
    for (id, half, shift) in &halves {
        let mut used: Vec<&String> = Vec::new();
        for color in half.iter().flatten().flatten() {
            if !used.contains(&color) {
                used.push(color);
            }
        }
        if used.is_empty() {
            continue;
        }
        bases.push([*id as i32, layers.len() as i32, used.len() as i32]);
        for color in used {
            glyphs.push(outline(&runs(half, |c| c.as_ref() == Some(color)), *shift));
            let index = colors.iter().position(|c| c == color).unwrap_or_else(|| {
                colors.push(color.clone());
                colors.len() - 1
            });
            layers.push([glyphs.len() as i32 - 1, index as i32]);
        }
    }

    let mut offsets = vec![0u32];
    for glyph in &glyphs {
        offsets.push(offsets[offsets.len() - 1] + glyph.len() as u32);
    }
    let word = |glyph: &[u8], at: usize| glyph.get(at..at + 2).map_or(0, |b| i32::from(i16::from_be_bytes([b[0], b[1]])));
    let max_points = glyphs.iter().map(|g| word(g, 0) * 4).max().unwrap_or(0);
    let (top, bottom, count_glyphs) = (LINE_TOP, LINE_BOTTOM, glyphs.len() as i32);

    // cmap format 4: one segment per run of consecutive code points and glyph ids, then the end marker.
    let mut segments: Vec<(i32, i32, i32)> = Vec::new(); // (start, end, delta)
    for &(code, id) in &mapped {
        match segments.last_mut() {
            Some(last) if code == last.1 + 1 && id - code == last.2 => last.1 = code,
            _ => segments.push((code, code, id - code)),
        }
    }
    segments.push((0xffff, 0xffff, 1));
    let count = segments.len() as i32;
    let range = 2 << count.ilog2();
    let mut format4 = u16s(&[4, 16 + count * 8, 0, count * 2, range, (range / 2).ilog2() as i32, count * 2 - range]);
    format4.extend(u16s(&segments.iter().map(|s| s.1).chain([0]).collect::<Vec<_>>()));
    format4.extend(u16s(&segments.iter().map(|s| s.0).collect::<Vec<_>>()));
    format4.extend(u16s(&segments.iter().map(|s| s.2).collect::<Vec<_>>()));
    format4.extend(vec![0; segments.len() * 2]);

    let names: Vec<(i32, Vec<u8>)> = [
        (1, FAMILY.to_string()),
        (2, "Regular".into()),
        (3, format!("{FAMILY} 1.0")),
        (4, FAMILY.into()),
        (5, "Version 1.0".into()),
        (6, "MiddleEarthIcons".into()),
    ]
    .into_iter()
    .map(|(id, text)| (id, text.encode_utf16().flat_map(u16::to_be_bytes).collect()))
    .collect();
    let mut name = u16s(&[0, names.len() as i32, 6 + names.len() as i32 * 12]);
    let mut at = 0;
    for (id, text) in &names {
        name.extend(u16s(&[3, 1, 0x409, *id, text.len() as i32, at]));
        at += text.len() as i32;
    }
    names.iter().for_each(|(_, text)| name.extend(text));

    let mut os2 = u16s(&[4, ADVANCE, 400, 5, 0, 650, 600, 0, 75, 650, 600, 0, 350, 50, 260, 0]);
    os2.extend([0; 10]);
    os2.extend(u32s(&[0, 0x1000_0000, 0, 0]));
    os2.extend(b"MEAR");
    os2.extend(u16s(&[0x40, mapped[0].0, mapped[mapped.len() - 1].0, top, bottom, 0, top, -bottom]));
    os2.extend(u32s(&[1, 0]));
    os2.extend(u16s(&[1062, 1434, 0, 32, 1]));

    let mut colr = u16s(&[0, bases.len() as i32]);
    colr.extend(u32s(&[14, 14 + bases.len() as u32 * 6]));
    colr.extend(u16s(&[layers.len() as i32]));
    colr.extend(u16s(bases.as_flattened()));
    colr.extend(u16s(layers.as_flattened()));

    let mut cpal = u16s(&[0, colors.len() as i32, 1, colors.len() as i32]);
    cpal.extend(u32s(&[14]));
    cpal.extend(u16s(&[0]));
    for color in &colors {
        let channel: Vec<u8> = color.split(';').filter_map(|c| c.parse().ok()).collect();
        cpal.extend([channel[2], channel[1], channel[0], 255]);
    }

    let mut cmap = u16s(&[0, 1, 3, 1]);
    cmap.extend(u32s(&[12]));
    cmap.extend(format4);

    let mut head = u32s(&[0x0001_0000, 0x0001_0000, 0, 0x5f0f_3cf5]);
    head.extend(u16s(&[0x000b, UNITS]));
    head.extend(u32s(&[0, 0, 0, 0]));
    head.extend(u16s(&[0, bottom, ADVANCE, top, 0, 8, 2, 1, 0]));

    let mut hhea = u32s(&[0x0001_0000]);
    hhea.extend(u16s(&[top, bottom, 0, ADVANCE, 0, 0, ADVANCE, 1, 0, 0, 0, 0, 0, 0, 0, count_glyphs]));

    let mut maxp = u32s(&[0x0001_0000]);
    maxp.extend(u16s(&[count_glyphs, max_points, max_points / 4, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]));

    // Sorted by tag, as the table directory requires.
    let tables: [(&str, Vec<u8>); 12] = [
        ("COLR", colr),
        ("CPAL", cpal),
        ("OS/2", os2),
        ("cmap", cmap),
        ("glyf", glyphs.concat()),
        ("head", head),
        ("hhea", hhea),
        ("hmtx", glyphs.iter().flat_map(|g| u16s(&[ADVANCE, word(g, 2)])).collect()),
        ("loca", u32s(&offsets)),
        ("maxp", maxp),
        ("name", name),
        ("post", u32s(&[0x0003_0000, 0, 0, 1, 0, 0, 0, 0])),
    ];

    let total = tables.len() as i32;
    let search = (1 << total.ilog2()) * 16;
    let mut font = u32s(&[0x0001_0000]);
    font.extend(u16s(&[total, search, (search / 16).ilog2() as i32, total * 16 - search]));
    let mut offset = 12 + tables.len() * 16;
    let mut head_at = 0;
    for (tag, table) in &tables {
        font.extend(tag.as_bytes());
        font.extend(u32s(&[checksum(table), offset as u32, table.len() as u32]));
        if *tag == "head" {
            head_at = offset;
        }
        offset += table.len().next_multiple_of(4);
    }
    for (_, table) in tables {
        font.extend(padded(table));
    }
    let adjustment = 0xb1b0_afbau32.wrapping_sub(checksum(&font));
    font[head_at + 8..head_at + 12].copy_from_slice(&adjustment.to_be_bytes());
    font
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_font_every_table_checks_out_in() {
        let font = build();
        // With the adjustment in place the whole file sums to the magic number.
        assert_eq!(checksum(&font), 0xb1b0_afba);
        let tables = u16::from_be_bytes([font[4], font[5]]) as usize;
        assert_eq!(tables, 12);
        for entry in font[12..12 + tables * 16].chunks(16) {
            let number = |at: usize| u32::from_be_bytes(entry[at..at + 4].try_into().unwrap()) as usize;
            let (offset, length) = (number(8), number(12));
            assert!(offset % 4 == 0 && offset + length <= font.len());
        }
        // Heroes, their rare editions, Gollum's other face and the realms, two halves each.
        let rares = data::heroes().iter().filter(|h| h.rare.is_some()).count();
        assert_eq!(drawings().len(), data::heroes().len() + rares + 1 + data::realms().len());
        assert!(drawings().iter().all(|(name, _)| !sprite(name).is_empty()));
    }
}
