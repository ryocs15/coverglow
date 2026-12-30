use coverglow::lang::{Lang, current, set_lang, t, t_in, table, upper};

#[test]
fn string_tables_have_the_same_keys() {
    let mut tr: Vec<_> = table(Lang::Tr).keys().collect();
    let mut en: Vec<_> = table(Lang::En).keys().collect();
    tr.sort();
    en.sort();
    assert_eq!(tr, en);
    assert_eq!(tr.len(), 264);
}

#[test]
fn missing_key_falls_back() {
    assert_eq!(t_in(Lang::En, "no_such_key", &[]), "no_such_key");
}

#[test]
fn values_are_filled_in_once() {
    assert_eq!(t_in(Lang::Tr, "sleep_status", &[("m", "5")]), " · ☾ 5 DK");
    // a value that looks like a placeholder (a song title may) stays as it is
    assert_eq!(t_in(Lang::En, "dur_hm", &[("h", "{m}"), ("m", "7")]).matches("{m}").count(), 1);
}

#[test]
fn the_chosen_language_is_used() {
    set_lang(Lang::En);
    assert!(current() == Lang::En && t("dlg_close", &[]) == "Close");
}

#[test]
fn every_text_the_app_asks_for_exists() {
    // the names that are put together at run time
    for key in ["sl_hours", "sl_tracks", "sl_artists"] {
        assert!(table(Lang::En).contains_key(key) && table(Lang::Tr).contains_key(key), "{key}");
    }
}

#[test]
fn turkish_capitals_keep_their_dot() {
    assert_eq!(upper(Lang::Tr, "2026 Özeti ılık"), "2026 ÖZETİ ILIK");
    assert_eq!(upper(Lang::En, "2026 in review"), "2026 IN REVIEW");
}
