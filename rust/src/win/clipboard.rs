//! Putting text and pictures on the clipboard.

use crate::draw::image::Rgb;
use crate::share::clipboard_picture;
use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::core::Result;

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;

pub fn copy_text(text: &str) -> bool {
    let bytes: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    put(CF_UNICODETEXT, &bytes).is_ok()
}

pub fn copy_picture(img: &Rgb) -> bool {
    put(CF_DIB, &clipboard_picture(img)).is_ok()
}

fn put(kind: u32, bytes: &[u8]) -> Result<()> {
    // SAFETY: the memory has the size of bytes. After SetClipboardData succeeds it belongs to
    // Windows, else it is freed here. The clipboard is closed on every way out.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let to = GlobalLock(memory).cast::<u8>();
        if !to.is_null() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
        }
        let _ = GlobalUnlock(memory);
        // another program may be using it for a moment
        let open = || OpenClipboard(None).inspect_err(|_| std::thread::sleep(Duration::from_millis(10)));
        let done = open().or_else(|_| open()).or_else(|_| open()).or_else(|_| open()).and_then(|()| {
            let done = EmptyClipboard().and_then(|()| SetClipboardData(kind, Some(HANDLE(memory.0))));
            let _ = CloseClipboard();
            done
        });
        if done.is_err() {
            let _ = GlobalFree(Some(memory));
        }
        done.map(|_| ())
    }
}
