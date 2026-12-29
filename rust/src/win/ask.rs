//! Windows' own dialogs for files and questions. They run on a thread of their own, so the widget
//! goes on meanwhile.

use super::com;
use crate::job::Job;
use crate::log::log;
use std::path::PathBuf;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND, LPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog,
    IShellItem, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowThreadProcessId, IDYES, IsWindowVisible, SetForegroundWindow, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONWARNING, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MessageBoxW,
};
use windows::core::{BOOL, HRESULT, HSTRING, Result, w};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Info,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Spotify's zip or json files, one or more.
    OpenFiles { title: String },
    /// A place for a PNG picture with this name.
    SaveFile { name: String },
    /// No is the answer to a hasty Enter.
    YesNo { title: String, text: String },
    Tell { title: String, text: String, sign: Sign },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// None: cancelled.
    Files(Vec<PathBuf>),
    Yes,
    No,
}

/// over: the window it belongs to; that one waits, and stays below it.
pub fn start(ask: Ask, over: Option<HWND>) -> Job<Answer> {
    let over = over.map(|h| h.0 as usize);
    Job::start(move || {
        let over = over.map(|h| HWND(h as *mut _));
        com(COINIT_APARTMENTTHREADED);
        let files = |r: Result<Vec<PathBuf>>| {
            let cancelled = HRESULT::from_win32(ERROR_CANCELLED.0);
            let files = r.map_err(|e| if e.code() != cancelled { log(&format!("could not ask for a file: {e:?}")) });
            Answer::Files(files.unwrap_or_default())
        };
        match ask {
            Ask::OpenFiles { title } => files(open_files(&title, over)),
            Ask::SaveFile { name } => files(save_file(&name, over)),
            Ask::YesNo { title, text } => {
                let style = MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND | MB_TOPMOST;
                // SAFETY: the strings live through the call.
                let said = unsafe { MessageBoxW(over, &HSTRING::from(text), &HSTRING::from(title), style) };
                if said == IDYES { Answer::Yes } else { Answer::No }
            }
            Ask::Tell { title, text, sign } => {
                let icon = match sign {
                    Sign::Info => MB_ICONINFORMATION,
                    Sign::Warning => MB_ICONWARNING,
                    Sign::Error => MB_ICONERROR,
                };
                // SAFETY: as above.
                unsafe { MessageBoxW(over, &HSTRING::from(text), &HSTRING::from(title), icon | MB_SETFOREGROUND | MB_TOPMOST) };
                Answer::Yes
            }
        }
    })
}

/// Bring the open one to the front.
pub fn raise() {
    unsafe extern "system" fn look(hwnd: HWND, _: LPARAM) -> BOOL {
        let (mut name, mut pid) = ([0u16; 16], 0);
        // SAFETY: both are valid places for the results; Windows may refuse the last call.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let len = GetClassNameW(hwnd, &mut name) as usize;
            // the class of all of Windows' own dialogs
            let found = pid == std::process::id() && String::from_utf16_lossy(&name[..len]) == "#32770" && IsWindowVisible(hwnd).as_bool();
            if found {
                let _ = SetForegroundWindow(hwnd);
            }
            (!found).into()
        }
    }
    // SAFETY: plain call; stopping early counts as an error.
    let _ = unsafe { EnumWindows(Some(look), LPARAM(0)) };
}

fn path(item: &IShellItem) -> Result<PathBuf> {
    // SAFETY: the name is Windows' and freed after it was copied.
    unsafe {
        let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(std::ffi::OsString::from(name.to_string()?));
        CoTaskMemFree(Some(name.0.cast()));
        Ok(path)
    }
}

fn open_files(title: &str, over: Option<HWND>) -> Result<Vec<PathBuf>> {
    let kinds = [
        COMDLG_FILTERSPEC { pszName: w!("Spotify"), pszSpec: w!("*.zip;*.json") },
        COMDLG_FILTERSPEC { pszName: w!("*"), pszSpec: w!("*.*") },
    ];
    // SAFETY: plain calls; the strings live through them.
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetTitle(&HSTRING::from(title))?;
        d.SetFileTypes(&kinds)?;
        d.SetOptions(d.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
        d.Show(over)?;
        let all = d.GetResults()?;
        (0..all.GetCount()?).map(|i| path(&all.GetItemAt(i)?)).collect()
    }
}

fn save_file(name: &str, over: Option<HWND>) -> Result<Vec<PathBuf>> {
    // SAFETY: as above.
    unsafe {
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetFileName(&HSTRING::from(name))?;
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("PNG"), pszSpec: w!("*.png") }])?;
        d.SetDefaultExtension(w!("png"))?;
        d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM)?; // asks before replacing, as by default
        d.Show(over)?;
        Ok(vec![path(&d.GetResult()?)?])
    }
}
