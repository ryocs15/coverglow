//! Hebrew and Arabic: the characters of a text as they stand on the screen, from left to right.
// shortcut: Indian scripts and Thai are still set letter by letter, so some of their marks are misplaced; a shaping
// library (rustybuzz) if that matters.

use std::borrow::Cow;
use unicode_bidi::BidiInfo;
use unicode_normalization::char::canonical_combining_class;

/// Letters from U+0621 on: how many forms each has (alone, end, start, middle), one after another from U+FE80.
const FORMS: &[u8; 42] = b"122224242444442222444444440000004444444224";
/// Persian and Urdu letters: letter, first form, forms.
const MORE: [(u32, u32, u8); 13] = [
    (0x679, 0xFB66, 4), (0x67E, 0xFB56, 4), (0x686, 0xFB7A, 4), (0x688, 0xFB88, 2), (0x691, 0xFB8C, 2),
    (0x698, 0xFB8A, 2), (0x6A9, 0xFB8E, 4), (0x6AF, 0xFB92, 4), (0x6BA, 0xFB9E, 2), (0x6BE, 0xFBAA, 4),
    (0x6C1, 0xFBA6, 4), (0x6CC, 0xFBFC, 4), (0x6D2, 0xFBAE, 2),
];
const LAM: char = '\u{644}';

fn is_mark(c: char) -> bool {
    canonical_combining_class(c) != 0
}

/// First form of an Arabic letter and how many it has.
fn forms(c: char) -> Option<(u32, u8)> {
    let c = c as u32;
    if let Some((_, first, n)) = MORE.iter().find(|m| m.0 == c) {
        return Some((*first, *n));
    }
    let i = c.checked_sub(0x621)? as usize;
    let n = FORMS.get(i)? - b'0';
    (n > 0).then(|| (0xFE80 + FORMS[..i].iter().map(|n| (n - b'0') as u32).sum::<u32>(), n))
}

/// Does it join the letter before it (after it)? The long line (tatweel) joins both.
fn joins(c: char, after: bool) -> bool {
    c == '\u{640}' || forms(c).is_some_and(|(_, n)| n == 4 || n == 2 && !after)
}

/// Arabic letters in the form they have beside their neighbours.
fn join(text: &str) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut before = None;
    for i in 0..chars.len() {
        let c = chars[i];
        if c == '\0' || is_mark(c) {
            out.extend((c != '\0').then_some(c));
            continue;
        }
        let next = (i + 1..chars.len()).find(|n| !is_mark(chars[*n]));
        let linked = before.is_some_and(|b| joins(b, true)) && joins(c, false);
        let together = |alef: char| Some(0xFEF5 + 2 * "آأإا".chars().position(|a| a == alef)? as u32);
        before = Some(c);
        let shape = if let Some((n, sign)) = next.filter(|_| c == LAM).and_then(|n| Some((n, together(chars[n])?))) {
            before = Some(std::mem::take(&mut chars[n])); // lam and alef are one sign
            Some(sign + linked as u32)
        } else {
            let on = joins(c, true) && next.is_some_and(|n| joins(chars[n], false));
            forms(c).map(|(first, _)| first + linked as u32 + 2 * on as u32)
        };
        out.push(shape.and_then(char::from_u32).unwrap_or(c));
    }
    out
}

/// Brackets open to the other side.
fn mirrored(c: char) -> char {
    const PAIRS: &str = "()[]{}<>«»";
    PAIRS.chars().position(|p| p == c).and_then(|i| PAIRS.chars().nth(i ^ 1)).unwrap_or(c)
}

/// Texts of other scripts stay as they are.
pub fn visual(text: &str) -> Cow<'_, str> {
    if !text.chars().any(|c| matches!(c as u32, 0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFC)) {
        return text.into();
    }
    let text = join(text);
    let info = BidiInfo::new(&text, None);
    let mut out = String::new();
    for p in &info.paragraphs {
        let levels = info.reordered_levels_per_char(p, p.range.clone());
        let start = text[..p.range.start].chars().count();
        let chars: Vec<char> = text[p.range.clone()].chars().collect();
        for i in BidiInfo::reorder_visual(&levels[start..start + chars.len()]) {
            // marks come before their letter this way, where the font wants them: they have no width
            out.push(if levels[start + i].is_rtl() { mirrored(chars[i]) } else { chars[i] });
        }
    }
    out.into()
}
