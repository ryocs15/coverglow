//! Bringing in the listening history downloaded from Spotify, and deleting it again.

use super::dialog::Asked;
use super::{App, Desktop};
use crate::dialog::Deed;
use crate::fmt::fmt_int;
use crate::import::{ImportSummary, import_spotify_history, load_imported_history};
use crate::job::Job;
use crate::log::log;
use crate::summary::Days;
use crate::win::ask::{Ask, Sign};
use serde_json::json;
use std::fs;
use std::io::{ErrorKind, Result};
use std::path::PathBuf;

/// Its numbers and all imported days; None: no music in the files.
pub(super) type Import = Job<Result<Option<(ImportSummary, Days)>>>;

impl<D: Desktop> App<D> {
    pub(super) fn ask_for_import(&mut self) {
        if self.import.is_none() {
            let title = self.t("imp_title");
            self.ask(Asked::Import, Ask::OpenFiles { title });
        }
    }

    pub(super) fn start_import(&mut self, files: Vec<PathBuf>) {
        if files.is_empty() {
            return;
        }
        let out = self.paths.stats_import.clone();
        self.import = Some(Job::start(move || {
            let summary = import_spotify_history(&files, &out)?;
            Ok(summary.map(|s| (s, load_imported_history(&out))))
        }));
    }

    /// Each tick: is it done? Its message waits until no other question is open.
    pub(super) fn follow_import(&mut self, now: f64) {
        if self.asked.is_some() {
            return;
        }
        let Some(result) = self.import.as_ref().and_then(Job::take) else { return };
        self.import = None;
        match result {
            Some(Ok(Some((s, days)))) => {
                for (key, value) in [("list_tab", json!("stats")), ("stats_period", json!("all")), ("queue_collapsed", json!(false))] {
                    self.cfg.set(key, value);
                }
                self.cfg.save();
                self.replace_imported(days, now);
                let [n, h] = [s.n, s.hours].map(|v| fmt_int(v as i64, self.look().lang));
                let text = self.t_with("imp_ok", &[("n", &n), ("h", &h), ("a", &s.first), ("b", &s.last)]);
                self.tell(text, Sign::Info);
            }
            Some(Ok(None)) => self.tell(format!("{}\n\n{}", self.t("imp_none"), self.t("imp_hint")), Sign::Warning),
            failed => {
                let e = failed.and_then(Result::err).map_or("?".into(), |e| e.to_string());
                log(&format!("import: {e}"));
                self.tell(self.t_with("imp_fail", &[("e", &e)]), Sign::Error);
            }
        }
    }

    pub(super) fn ask_to_delete_import(&mut self) {
        if self.import.is_none() {
            let (title, text) = (self.t("imp_title"), self.t("imp_del_q"));
            self.ask(Asked::DeleteImport, Ask::YesNo { title, text });
        }
    }

    pub(super) fn delete_import(&mut self, now: f64) {
        match fs::remove_file(&self.paths.stats_import) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                log(&format!("could not delete the imported data: {e}"));
                self.tell(e.to_string(), Sign::Error);
            }
            _ => self.replace_imported(Days::new(), now),
        }
    }

    fn replace_imported(&mut self, days: Days, now: f64) {
        self.lists.set_imported(days);
        self.do_deed(Deed::RenewIndex, now);
    }

    fn tell(&mut self, text: String, sign: Sign) {
        let title = self.t("imp_title");
        self.ask(Asked::Nothing, Ask::Tell { title, text, sign });
    }
}
