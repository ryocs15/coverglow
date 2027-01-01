use coverglow::lang::{Lang, current, set_lang, t_in, table, upper};

#[test]
fn string_tables_have_the_same_keys() {
    let places = |text: &str| {
        let mut all: Vec<_> = text.split('{').skip(1).map(|p| p.split('}').next().unwrap().to_string()).collect();
        all.sort();
        all
    };
    let en = table(Lang::En);
    for lang in Lang::ALL {
        assert_eq!(table(lang).len(), 267, "{lang:?}");
        for (key, text) in table(lang) {
            assert!(!text.is_empty() && places(text) == places(&en[key]), "{lang:?} {key}");
        }
        for (key, n) in [("days", 7), ("weekdays", 7), ("months", 12), ("months_full", 12), ("months_of", 12)] {
            assert_eq!(table(lang)[key].split_whitespace().count(), n, "{lang:?} {key}");
        }
    }
}

#[test]
fn a_language_is_found_by_its_code_and_by_windows_number() {
    for lang in Lang::ALL {
        set_lang(lang);
        assert!(current() == lang && Lang::from_code(lang.code()) == lang);
    }
    // Mexico, Poland, Turkey, Britain, Germany
    assert_eq!([0x080A, 0x0415, 0x041F, 0x0809, 0x0407].map(Lang::from_windows), [Lang::Es, Lang::Pl, Lang::Tr, Lang::En, Lang::En]);
    assert_eq!(Lang::from_code("xx"), Lang::En);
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
