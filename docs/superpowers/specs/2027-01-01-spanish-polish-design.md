# Spanish and Polish

**Why:** Coverglow has Turkish and English only. The user chose Spanish and Polish (approved 2027-01-01).

**What**
- `rust/lang/es.json` and `pl.json` with every text. Informal; Spanish with "tú", neutral between Spain and Latin America.
- Language page: Türkçe, English, Español, Polski. First start: the Windows display language, else English.
- Numbers: Spanish 12.345, Polish 12 345, both 80% and 3,5 s.
- Polish counts as "Odtworzenia: 5", so no plural rules are needed.
- Installer and the "already running" message in both languages.

**Approaches:** texts built in (chosen: can't be missing or broken) or loaded from a folder (anyone can add one, but a
broken file breaks the app, and nobody asked).

**How:** the texts and the language list sit in `src/lang.rs`, the number formats in `src/fmt.rs`; the next language is one enum value, one file and its rows in those two.

**Checks:** all tables have the same keys and placeholders; lists (months, days) have the same length; pictures of every
page looked at for cut texts. No native speaker has checked the texts.
