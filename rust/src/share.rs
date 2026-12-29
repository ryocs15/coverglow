//! A song for others: its link, the picture's file name and its form for the clipboard.

use crate::draw::image::Rgb;
use crate::win::spotify::search_links;

/// The song's page on Spotify's website; without its id, a search for it.
pub fn song_link(id: Option<&str>, title: &str, artist: &str) -> String {
    match id {
        Some(id) => format!("https://open.spotify.com/track/{id}"),
        None => search_links(format!("{title} {artist}").trim()).1,
    }
}

/// Title and artist as a file name.
pub fn file_name(title: &str, artist: &str) -> String {
    let allowed = |c: &char| !r#"<>:"/\|?*"#.contains(*c) && !c.is_control();
    let mut parts = [(title, 60), (artist, 40)].map(|(text, most)| {
        text.chars().filter(allowed).take(most).collect::<String>().trim().to_string()
    }).to_vec();
    parts.retain(|p| !p.is_empty());
    if parts.is_empty() { "song".into() } else { parts.join(" - ") }
}

/// A picture as Windows' clipboard takes it (CF_DIB): header, then BGR rows from the bottom, each
/// filled up to 4 bytes.
pub fn clipboard_picture(img: &Rgb) -> Vec<u8> {
    let line = (img.w * 3).next_multiple_of(4);
    let mut out = Vec::with_capacity(40 + line * img.h);
    out.extend(40u32.to_le_bytes());
    out.extend((img.w as i32).to_le_bytes());
    out.extend((img.h as i32).to_le_bytes());
    out.extend(1u16.to_le_bytes()); // planes
    out.extend(24u16.to_le_bytes()); // bits per pixel
    out.extend(0u32.to_le_bytes()); // not compressed
    out.extend(((line * img.h) as u32).to_le_bytes());
    out.extend([0; 16]); // resolution and palette: none
    for row in img.data.chunks(img.w * 3).rev() {
        out.extend(row.as_chunks::<3>().0.iter().flat_map(|[r, g, b]| [*b, *g, *r]));
        out.extend(std::iter::repeat_n(0, line - row.len()));
    }
    out
}
