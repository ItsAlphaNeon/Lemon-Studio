// Copyright (C) 2026 ItsAlphaNeon
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! A language's catalog: a gettext `.po` file read into the table `crate::t` looks labels up in.
//!
//! The subset of the format read here is what Poedit, Weblate and `msgmerge` write:
//!
//! ```text
//! # A translator's comment.
//! #: crates/os-app/src/views/settings.rs
//! msgctxt "menu"          (optional: tells two uses of the same English apart)
//! msgid "Language"
//! msgstr "Idioma"
//! ```
//!
//! - A string may go on over the next lines, each a `"..."` of its own; `\n`, `\t`, `\r`, `\"` and `\\` are escapes.
//! - The entry with an empty `msgid` is the header: `Language:` is the language's tag (required), `X-Language-Name:` its
//!   own name as the Language list shows it, `X-English-Name:` its English name, and `X-Translators:` the people who
//!   translated it (separated by `;`), whom Settings credits; without it, `Last-Translator:` is credited.
//! - An entry with an empty `msgstr`, or flagged `#, fuzzy`, is not translated yet: the label stays English.
//! - `#~` (obsolete) lines are skipped. `msgid_plural` entries keep their first form (`msgstr[0]`) for now.
// spec: ui/settings.md "General" (Language)

use std::collections::HashMap;
use std::fmt;

/// A catalog that could not be read: where and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// The line it stopped at, from 1.
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

/// One language's translations, read from its `.po` file.
#[derive(Debug, Default)]
pub struct Catalog {
    tag: String,
    name: String,
    english_name: Option<String>,
    translators: Vec<String>,
    /// English text to its translation.
    entries: HashMap<Box<str>, Box<str>>,
    /// The entries with a `msgctxt`, by context.
    contexts: HashMap<Box<str>, HashMap<Box<str>, Box<str>>>,
    /// The pseudo-language: every label is spelled out of its English (`crate::pseudo`), with no table.
    pub(crate) pseudo: bool,
}

impl Catalog {
    /// The language's tag (`es`, `pt-BR`): `Language:` in the header, with `_` written as `-`.
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// The language's own name (`Español`), as the Language list shows it; never translated.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The language's English name (`Spanish`), when the header gives one.
    pub fn english_name(&self) -> Option<&str> {
        self.english_name.as_deref()
    }

    /// Who translated it, as Settings credits them.
    pub fn translators(&self) -> &[String] {
        &self.translators
    }

    /// How many labels it translates.
    pub fn len(&self) -> usize {
        self.entries.len() + self.contexts.values().map(HashMap::len).sum::<usize>()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `text`'s translation, if the catalog has one.
    pub fn get(&self, text: &str) -> Option<&str> {
        if self.pseudo {
            return (!crate::pseudo::is_spelled(text)).then(|| crate::pseudo::spell(text));
        }
        self.entries.get(text).map(|s| &**s)
    }

    /// `text`'s translation in `context`; an entry without a context stands in when there is none for it.
    pub fn get_in(&self, context: &str, text: &str) -> Option<&str> {
        if self.pseudo {
            return (!crate::pseudo::is_spelled(text)).then(|| crate::pseudo::spell(text));
        }
        self.contexts.get(context).and_then(|c| c.get(text)).map(|s| &**s).or_else(|| self.get(text))
    }

    /// Every entry: its context, its English and its translation (the tests check them).
    pub fn entries(&self) -> impl Iterator<Item = (Option<&str>, &str, &str)> {
        let plain = self.entries.iter().map(|(k, v)| (None, &**k, &**v));
        let with = self.contexts.iter().flat_map(|(c, m)| m.iter().map(move |(k, v)| (Some(&**c), &**k, &**v)));
        plain.chain(with)
    }

    /// The pseudo-language (`crate::pseudo`): `tag` and `name` as the Language list shows it.
    pub(crate) fn pseudo(tag: &str, name: &str) -> Catalog {
        Catalog {
            tag: tag.into(),
            name: name.into(),
            english_name: Some("Pseudo-language".into()),
            pseudo: true,
            ..Default::default()
        }
    }

    /// Reads a `.po` file.
    pub fn parse(source: &str) -> Result<Catalog, ParseError> {
        let mut cat = Catalog::default();
        let mut header: Option<String> = None;
        let mut entry = Entry::default();
        let mut field: Option<Field> = None;
        for (n, raw) in source.lines().enumerate() {
            let line_no = n + 1;
            let line = raw.trim();
            let err = |message: &str| ParseError { line: line_no, message: message.into() };
            if line.is_empty() {
                field = None;
                continue;
            }
            if let Some(comment) = line.strip_prefix('#') {
                // Comments come before the entry they are about: one after a msgstr starts the next entry, whose
                // flags (`#, fuzzy`) they may be.
                if entry.text.is_some() {
                    std::mem::take(&mut entry).finish(&mut cat, &mut header).map_err(|m| err(&m))?;
                }
                field = None;
                if let Some(flags) = comment.strip_prefix(',') {
                    entry.fuzzy |= flags.split(',').any(|f| f.trim() == "fuzzy");
                }
                continue;
            }
            if line.starts_with('"') {
                let Some(f) = field else { return Err(err("a string with no msgid, msgstr or msgctxt before it")) };
                let s = quoted(line).map_err(|m| err(&m))?;
                entry.field(f).push_str(&s);
                continue;
            }
            let (keyword, rest) =
                line.split_once(char::is_whitespace).ok_or_else(|| err("a keyword without its string"))?;
            let f = match keyword {
                "msgctxt" => Field::Context,
                "msgid" => Field::Id,
                "msgid_plural" => Field::Plural,
                "msgstr" | "msgstr[0]" => Field::Str,
                k if k.starts_with("msgstr[") => Field::OtherForm,
                _ => return Err(err(&format!("unknown keyword {keyword:?}"))),
            };
            // A msgctxt, or a msgid with no msgctxt just before it, starts the next entry.
            let starts = match f {
                Field::Context => entry.started(),
                Field::Id => entry.id.is_some() || entry.text.is_some(),
                _ => false,
            };
            if starts {
                std::mem::take(&mut entry).finish(&mut cat, &mut header).map_err(|m| err(&m))?;
            }
            let given = match f {
                Field::Context => entry.context.is_some(),
                Field::Id => entry.id.is_some(),
                Field::Plural => !entry.plural.is_empty(),
                Field::Str => entry.text.is_some(),
                Field::OtherForm => false,
            };
            if given {
                return Err(err(&format!("{keyword} given twice in one entry")));
            }
            let s = quoted(rest.trim()).map_err(|m| err(&m))?;
            entry.field(f).push_str(&s);
            field = Some(f);
        }
        if entry.started() {
            let line = source.lines().count();
            entry.finish(&mut cat, &mut header).map_err(|message| ParseError { line, message })?;
        }
        let header =
            header.ok_or(ParseError { line: 1, message: "no header (the entry with an empty msgid)".into() })?;
        cat.read_header(&header).map_err(|m| ParseError { line: 1, message: m })?;
        Ok(cat)
    }

    fn read_header(&mut self, header: &str) -> Result<(), String> {
        let mut last_translator = None;
        for line in header.lines() {
            let Some((key, value)) = line.split_once(':') else { continue };
            let value = value.trim();
            match key.trim() {
                "Language" => self.tag = value.replace('_', "-"),
                "X-Language-Name" => self.name = value.into(),
                "X-English-Name" => self.english_name = Some(value.into()).filter(|v: &String| !v.is_empty()),
                "X-Translators" => {
                    self.translators =
                        value.split(';').map(str::trim).filter(|v| !v.is_empty()).map(String::from).collect()
                }
                // `Name <email>`: the name only.
                "Last-Translator" => {
                    last_translator = value
                        .split('<')
                        .next()
                        .map(str::trim)
                        .filter(|v| !v.is_empty() && *v != "FULL NAME")
                        .map(String::from)
                }
                _ => {}
            }
        }
        if self.tag.is_empty() {
            return Err("the header has no Language: tag".into());
        }
        if self.name.is_empty() {
            self.name = self.tag.clone();
        }
        if self.translators.is_empty() {
            self.translators.extend(last_translator);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    Context,
    Id,
    Plural,
    Str,
    /// `msgstr[1]` and on: kept nowhere yet.
    OtherForm,
}

/// The entry being read.
#[derive(Default)]
struct Entry {
    context: Option<String>,
    id: Option<String>,
    plural: String,
    text: Option<String>,
    other: String,
    fuzzy: bool,
}

impl Entry {
    fn started(&self) -> bool {
        self.context.is_some() || self.id.is_some() || self.text.is_some()
    }

    fn field(&mut self, f: Field) -> &mut String {
        match f {
            Field::Context => self.context.get_or_insert_default(),
            Field::Id => self.id.get_or_insert_default(),
            Field::Plural => &mut self.plural,
            Field::Str => self.text.get_or_insert_default(),
            Field::OtherForm => &mut self.other,
        }
    }

    /// Files the entry: the header, a translation, or nothing (not translated yet).
    fn finish(self, cat: &mut Catalog, header: &mut Option<String>) -> Result<(), String> {
        let id = self.id.ok_or("an entry with no msgid")?;
        let text = self.text.ok_or_else(|| format!("{id:?} has no msgstr"))?;
        let context = self.context;
        if id.is_empty() && context.is_none() {
            if header.is_some() {
                return Err("a second header".into());
            }
            *header = Some(text);
            return Ok(());
        }
        if text.is_empty() || self.fuzzy {
            return Ok(());
        }
        let map = match context {
            Some(c) => cat.contexts.entry(c.into_boxed_str()).or_default(),
            None => &mut cat.entries,
        };
        if map.insert(id.clone().into_boxed_str(), text.into_boxed_str()).is_some() {
            return Err(format!("{id:?} is translated twice"));
        }
        Ok(())
    }
}

/// The text of a `"..."` string, its escapes read.
fn quoted(s: &str) -> Result<String, String> {
    let inner = s
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .filter(|_| s.len() >= 2)
        .ok_or_else(|| format!("{s:?} is not a quoted string"))?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => return Err(format!("unknown escape \\{other}")),
                None => return Err("a string ending in a lone \\".into()),
            },
            '"' => return Err("an unescaped \" inside a string".into()),
            c => out.push(c),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = r#"msgid ""
msgstr ""
"Language: pt_BR\n"
"X-Language-Name: Português (Brasil)\n"
"X-English-Name: Portuguese (Brazil)\n"
"X-Translators: Ana; Bruno\n"
"Last-Translator: Someone Else <someone@example.com>\n"
"Content-Type: text/plain; charset=UTF-8\n"
"#;

    #[test]
    fn reads_the_header() {
        let c = Catalog::parse(HEADER).unwrap();
        assert_eq!(c.tag(), "pt-BR");
        assert_eq!(c.name(), "Português (Brasil)");
        assert_eq!(c.english_name(), Some("Portuguese (Brazil)"));
        assert_eq!(c.translators(), ["Ana", "Bruno"]);
        assert!(c.is_empty());
    }

    #[test]
    fn last_translator_is_credited_without_their_address() {
        let c = Catalog::parse("msgid \"\"\nmsgstr \"Language: de\\nLast-Translator: Jo Doe <jo@example.com>\\n\"\n")
            .unwrap();
        assert_eq!(c.translators(), ["Jo Doe"]);
        assert_eq!(c.name(), "de", "no name: the tag");
    }

    #[test]
    fn reads_entries_contexts_and_continued_strings() {
        let src = format!(
            "{HEADER}\n# a comment\n#: somewhere.rs\nmsgid \"Language\"\nmsgstr \"Idioma\"\n\nmsgctxt \"menu\"\nmsgid \"Open\"\nmsgstr \"Abrir\"\n\nmsgid \"\"\n\"Two \"\n\"lines\\n\"\nmsgstr \"Dos \"\n\"líneas\\n\"\n\nmsgid \"Say \\\"hi\\\"\\tnow\"\nmsgstr \"Di \\\"hola\\\"\\tya\"\n"
        );
        let c = Catalog::parse(&src).unwrap();
        assert_eq!(c.get("Language"), Some("Idioma"));
        assert_eq!(c.get("Open"), None, "only in its context");
        assert_eq!(c.get_in("menu", "Open"), Some("Abrir"));
        assert_eq!(c.get_in("menu", "Language"), Some("Idioma"), "a context falls back to the plain entry");
        assert_eq!(c.get("Two lines\n"), Some("Dos líneas\n"));
        assert_eq!(c.get("Say \"hi\"\tnow"), Some("Di \"hola\"\tya"));
        assert_eq!(c.len(), 4);
    }

    #[test]
    fn untranslated_fuzzy_and_obsolete_entries_stay_english() {
        let src = format!(
            "{HEADER}\nmsgid \"Empty\"\nmsgstr \"\"\n\n#, fuzzy\nmsgid \"Fuzzy\"\nmsgstr \"Borroso\"\n\n#~ msgid \"Gone\"\n#~ msgstr \"Ido\"\n\nmsgid \"Kept\"\nmsgstr \"Guardado\"\n"
        );
        let c = Catalog::parse(&src).unwrap();
        assert_eq!(
            (c.get("Empty"), c.get("Fuzzy"), c.get("Gone"), c.get("Kept")),
            (None, None, None, Some("Guardado"))
        );
    }

    #[test]
    fn plural_entries_keep_their_first_form() {
        let src = format!(
            "{HEADER}\nmsgid \"{{}} file\"\nmsgid_plural \"{{}} files\"\nmsgstr[0] \"{{}} archivo\"\nmsgstr[1] \"{{}} archivos\"\n"
        );
        assert_eq!(Catalog::parse(&src).unwrap().get("{} file"), Some("{} archivo"));
    }

    #[test]
    fn bad_catalogs_say_where() {
        let no_header = Catalog::parse("msgid \"a\"\nmsgstr \"b\"\n").unwrap_err();
        assert!(no_header.message.contains("header"), "{no_header}");
        let twice =
            Catalog::parse(&format!("{HEADER}\nmsgid \"a\"\nmsgstr \"b\"\n\nmsgid \"a\"\nmsgstr \"c\"\n")).unwrap_err();
        assert!(twice.message.contains("twice"), "{twice}");
        let stray = Catalog::parse(&format!("{HEADER}\nmsgid \"a\"\nmsgstr \"b\"\nnonsense \"x\"\n")).unwrap_err();
        assert_eq!(stray.line, HEADER.lines().count() + 4);
        assert!(Catalog::parse(&format!("{HEADER}\nmsgid \"a\nmsgstr \"b\"\n")).is_err(), "an unclosed string");
        assert!(Catalog::parse("msgid \"\"\nmsgstr \"Content-Type: text/plain\\n\"\n").is_err(), "no Language");
    }
}
