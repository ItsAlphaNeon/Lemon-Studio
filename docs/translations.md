# Translations

Lemon Studio's interface is written in English and can be drawn in other languages, chosen in **Settings ▸ General ▸
Language**. The choice applies at once, with no restart, and is kept as the language's tag (`language=es`) in the user
folder's `settings.txt`. Each language names the people who translated it: Settings credits them under the Language
combo, and About lists every language with its translators.

Languages today: English (US) and Español, translated by
[alexisanchez0123456789abcdef-ux](https://github.com/alexisanchez0123456789abcdef-ux)
([#420](https://github.com/ItsAlphaNeon/Lemon-Studio/issues/420)).

## For translators

A language is one [gettext](https://www.gnu.org/software/gettext/manual/html_node/PO-Files.html) catalog, a `.po`
file: the English text of each label, and its translation.

```
msgid "Language"
msgstr "Idioma"
```

The built-in catalogs are in [`crates/os-lang/languages/`](../crates/os-lang/languages/), one per language, named after
its tag (`es.po`). Any `.po` editor works on them (Poedit, Lokalize, Weblate), or a plain text editor.

### The header

The catalog's first entry, the one with an empty `msgid`, says which language it is and who made it:

```
msgid ""
msgstr ""
"Language: es\n"
"X-Language-Name: Español\n"
"X-English-Name: Spanish\n"
"X-Translators: your-name; another-name\n"
"Content-Type: text/plain; charset=UTF-8\n"
```

- `Language`: the language's tag, as in `pt-BR` or `es`. Required.
- `X-Language-Name`: the language's own name, as the Language list shows it (it is never translated).
- `X-English-Name`: its name in English.
- `X-Translators`: who translated it, separated by `;`. Settings and About credit these names. Without it,
  `Last-Translator` is credited (without its e-mail address).

### The entries

- The `msgid` is the exact English the code draws, spaces and punctuation included. A label with no entry, or an
  empty `msgstr`, stays English, so a catalog can be finished piece by piece.
- An entry flagged `#, fuzzy` (as editors flag a guess) is not used until the flag is removed.
- `{}` marks a value the program fills in: `"Languages: {} found in {}"`. The translation keeps every one of them, and
  may move them; to change their order, number them from 0 in the English order: `"{1}: {0}"`.
- `msgctxt` tells two uses of the same English apart where they need different words. An entry without a context
  translates the text wherever it has none of its own.
- `\n`, `\t`, `\"` and `\\` are escapes inside a string; a long string may go on over the next lines, each a `"..."` of
  its own.
- Plural forms (`msgid_plural`) read their first form only, for now.

### Trying your work without building Lemon Studio

Put your `.po` file in the `Languages` folder of the user folder (Settings ▸ General ▸ Language ▸ Update languages
reads it). On macOS that is `~/Library/Application Support/Lemon Studio/Languages`; the other systems' user folders are
listed in [development.md](development.md#where-things-live). A file there is a language of its own, or stands in for
the built-in one of the same tag, so a correction to Spanish shows by putting a copy of `es.po` there. After a change,
press **Update languages**: the language being drawn in is read again. A file that cannot be read is named in the
status line with the line and the reason.

### Finding what is left

Set `OPENSTUDIO_PSEUDO_LANGUAGE=1` before starting Lemon Studio and choose `[Ƥşḗŭḓǿ]` in the Language list. Every label
that can be translated is then drawn accented, a third longer and in brackets: `[Ŀàñğüàğé~~~]`. Plain English is text
the program does not look up yet (see below); a bracket cut off means a label with no room for a longer language.

Without starting it, `OS_LANGUAGE_SHOT=<folder> cargo test -p os-app language_shots` draws every window in every
language into `<folder>` (`OS_LANGUAGE_SHOT_ONLY=es` for one language), and writes `qps-ploc-texts.txt`: every text the
windows looked up, the `msgid`s a catalog needs.

### Adding a language

1. Start from `es.po`'s English (`msgid`s), with an empty `msgstr` for each, and your own header.
2. Save it as `crates/os-lang/languages/<tag>.po` and add its line to `BUILT_IN` in
   [`crates/os-lang/src/lib.rs`](../crates/os-lang/src/lib.rs).
3. `cargo test -p os-lang` checks every built-in catalog: it reads, has its header and credits, and each translation
   takes the same values as its English.

Nothing else changes: the Language list, the credits and the saved choice come from the catalogs.

## For developers

The interface's English is its own key, and a label is translated **where it is drawn**: `os_lang::t("Language")` (also
`os_ui::lang::t` in the plugins) returns the label in the language chosen, or the label itself. What a control answers
to stays English: its action, its hit, its `settings.txt` value, a settings group's name. Text the user typed (names of
channels, patterns, projects, files) is drawn as it is.

```rust
ui.c.text(font, x, y, ink, os_lang::t(label));
```

Text with values in it is a template, so a language can put the values where its grammar wants them:

```rust
self.state.message = Some(os_lang::tr!("Languages: {} found in {}", count, dir.display()));
```

Pieces translated one by one (`format!("{} {}", t("Opened"), path)`) cannot be reordered; use `tr!`. A value that needs a
format of its own is formatted first: `tr!("Tempo {} BPM", format!("{bpm:.3}"))`.

Where the program already translates for you:

- the Settings window: tabs, group titles, checks, combos and their choices, value boxes, buttons, text rows;
- the menu bar, its dropdowns and the macOS menu bar (`views::menus::label_of`), and the popups: a popup entry whose
  text is written in the code (`PItem::new("Delete", ..)`, a `&'static str`) is translated, one made at run time (a
  `String`: a name, a device) is drawn as it is (`PItem::text`);
- hints and the status line, when drawn (a hint with values in it is made with `tr!`);
- dialogs: captions, message text (not the highlighted names), buttons, form labels;
- the widget kit (`os_ui::kit`): labels, knob captions, list boxes, text buttons, pills, panel and window titles,
  menus;
- the windows: the browser, channel rack, playlist, piano roll, mixer, channel window and tool windows, and the
  plugin editors' captions. Default names (`Track 3`, `Pattern 1`) are kept in English in the project and translated
  where drawn (`playlist::track_shown`, `mixer::shown_name`).

For a label in a window laid out for English, `views::fit_label` translates it and condenses the font until it fits its
room; `views::template_parts` splits a translated one-value template where its value goes, for a value drawn in a
colour of its own.

Measure the text you draw: translate first, then measure and draw the same `&str`, so centring, right alignment and
widths hold in every language. Most languages are longer than English; give a label room, or clip it (`text_clip`).

Tests run side by side, each with its own language (`os_lang::set_for_this_thread`); the app's own choice
(`crate::language::choose`) does that in tests, so a test that picks Spanish never changes another's labels.
