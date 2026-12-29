//! config.json; the Spotify refresh token is stored DPAPI-encrypted as refresh_token_enc.

use crate::log::log;
use crate::store::{ReadError, read_json, save_text, set_aside};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use serde_json::{Map, Value};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::PCWSTR;

/// No Debug on purpose: the map holds the plain refresh token.
pub struct Config {
    path: PathBuf,
    map: Mutex<Map<String, Value>>,
    saving: Mutex<()>,
    /// The last save failed.
    unsaved: AtomicBool,
}

impl Config {
    pub fn load(path: &Path) -> Config {
        let mut map = match read_json(path) {
            Ok(Value::Object(m)) => m,
            Ok(_) => {
                set_aside(path, &ReadError::Broken("not an object".into()));
                Map::new()
            }
            Err(ReadError::Missing) => Map::new(), // first run
            Err(e) => {
                set_aside(path, &e);
                Map::new()
            }
        };
        let enc = map.shift_remove("refresh_token_enc");
        let enc = enc.as_ref().and_then(Value::as_str).filter(|s| !s.is_empty());
        if let Some(enc) = enc {
            match decrypt(enc) {
                Ok(token) => {
                    map.insert("refresh_token".into(), token.into());
                }
                Err(e) => {
                    // other user / PC: the user reconnects
                    log(&format!("could not decrypt the saved token: {e}"));
                    map.shift_remove("refresh_token");
                }
            }
        }
        let plain = enc.is_none() && token_of(&map).is_some();
        let cfg = Config { path: path.into(), map: Mutex::new(map), saving: Mutex::new(()), unsaved: AtomicBool::new(false) };
        if plain {
            cfg.save(); // older versions stored it in plain text: encrypt it now
        }
        cfg
    }

    fn map(&self) -> MutexGuard<'_, Map<String, Value>> {
        self.map.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self, key: &str) -> Option<Value> {
        self.map().get(key).cloned()
    }

    pub fn set(&self, key: &str, value: Value) {
        self.map().insert(key.into(), value);
    }

    pub fn set_default(&self, key: &str, value: Value) {
        self.map().entry(key).or_insert(value);
    }

    pub fn remove(&self, key: &str) {
        self.map().shift_remove(key);
    }

    pub fn save(&self) {
        // held from the snapshot to the swap, so an older snapshot is never written last
        let _one = self.saving.lock().unwrap_or_else(|e| e.into_inner());
        let map = self.map().clone();
        let result = write(&self.path, map);
        let again = self.unsaved.swap(result.is_err(), Ordering::Relaxed);
        if let Err(e) = result
            && !again
        {
            log(&format!("could not save config: {e}"));
        }
    }

    /// Try once more if the last save failed: a new login token must not get lost.
    pub fn save_again(&self) {
        if self.unsaved.load(Ordering::Relaxed) {
            self.save();
        }
    }
}

fn token_of(map: &Map<String, Value>) -> Option<&str> {
    map.get("refresh_token").and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn write(path: &Path, mut map: Map<String, Value>) -> Result<(), Box<dyn Error>> {
    if let Some(token) = token_of(&map) {
        let enc = STANDARD.encode(dpapi(token.as_bytes(), true)?);
        map.insert("refresh_token_enc".into(), enc.into());
    }
    map.shift_remove("refresh_token");
    let mut out = Vec::new();
    let indent = serde_json::ser::PrettyFormatter::with_indent(b" ");
    map.serialize(&mut serde_json::Serializer::with_formatter(&mut out, indent))?;
    Ok(save_text(path, &String::from_utf8(out)?)?)
}

fn decrypt(enc: &str) -> Result<String, Box<dyn Error>> {
    // a FromUtf8Error's text holds no token bytes, so it is safe to log
    Ok(String::from_utf8(dpapi(&STANDARD.decode(enc)?, false)?)?)
}

/// Windows DPAPI: only this Windows user on this PC can decrypt (other programs reading the file can't).
fn dpapi(data: &[u8], protect: bool) -> windows::core::Result<Vec<u8>> {
    let src = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() };
    let mut out = CRYPT_INTEGER_BLOB::default();
    let flags = CRYPTPROTECT_UI_FORBIDDEN;
    // SAFETY: src points at data, which outlives the call and is only read; on success out holds
    // cbData bytes allocated by Windows, copied here and then freed once.
    unsafe {
        if protect {
            CryptProtectData(&src, PCWSTR::null(), None, None, None, flags, &mut out)?;
        } else {
            CryptUnprotectData(&src, None, None, None, None, flags, &mut out)?;
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        Ok(bytes)
    }
}
