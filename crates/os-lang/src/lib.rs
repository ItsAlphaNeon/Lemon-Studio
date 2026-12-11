// Copyright (C) 2026 ItsAlphaNeon
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The languages Lemon Studio's interface is drawn in, and the lookups its labels go through.
//!
//! The interface is written in English, and an English label is its own key: [`t`] hands back its translation in the
//! language chosen in Settings ▸ General ▸ Language, or the label itself when that language has none (or is English).
//! A label is looked up **where it is drawn**, never where it is a key (an action, a hit, a `settings.txt` value), and
//! what the user typed (channel, pattern and project names) is drawn as it is.
//!
//! Text with values in it goes through [`tr!`], a template whose `{}` the translation may move: `tr!("Opened {}",
//! path.display())`, translated as `"Abierto: {}"`; a translation reorders with `{0}`, `{1}`.
//!
//! The languages are gettext catalogs (`.po`, read by [`Catalog`]): the ones built in (`languages/`) and any the user
//! folder's `Languages` folder holds ([`load_folder`]), which may also stand in for a built-in one of the same tag
//! while it is being worked on. Each names its translators, whom Settings credits.
//!
//! The language is the whole process's ([`set`]); a test sets its own thread's ([`set_for_this_thread`]), so tests
//! running side by side never see each other's.
// spec: ui/settings.md "General" (Language)

mod catalog;
pub mod pseudo;

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::{Display, Write as _};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::RwLock;

pub use catalog::{Catalog, ParseError};

/// The catalogs built in: one per file in `languages/`.
const BUILT_IN: &[(&str, &str)] = &[("es.po", include_str!("../languages/es.po"))];

/// The folder of the user folder that holds the user's own catalogs (`load_folder`).
pub const USER_FOLDER: &str = "Languages";

/// A language the interface can be drawn in: English, the source text, or one with a catalog.
#[derive(Clone, Copy, Debug, Default)]
pub struct Language(Option<&'static Catalog>);

impl PartialEq for Language {
    fn eq(&self, other: &Language) -> bool {
        match (self.0, other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => std::ptr::eq(a, b),
            _ => false,
        }
    }
}

impl Eq for Language {}

impl Language {
    /// English: the text the interface is written in.
    pub const ENGLISH: Language = Language(None);

    /// Its tag, as `settings.txt` keeps the choice: `en`, `es`, `pt-BR`.
    pub fn tag(self) -> &'static str {
        self.0.map_or("en", Catalog::tag)
    }

    /// Its own name, never translated: `English (US)`, `Español`.
    pub fn name(self) -> &'static str {
        self.0.map_or("English (US)", Catalog::name)
    }

    /// Its entry in the Language list: its name and tag, `Español (es)`.
    pub fn label(self) -> String {
        format!("{} ({})", self.name(), self.tag())
    }

    /// Its English name, `Spanish`, when its catalog gives one.
    pub fn english_name(self) -> Option<&'static str> {
        match self.0 {
            None => Some("English"),
            Some(c) => c.english_name(),
        }
    }

    /// Who translated it (none for English).
    pub fn translators(self) -> &'static [String] {
        self.0.map_or(&[], Catalog::translators)
    }

    pub fn is_english(self) -> bool {
        self.0.is_none()
    }

    /// Its catalog: none for English.
    pub fn catalog(self) -> Option<&'static Catalog> {
        self.0
    }
}

/// The languages there are: the built-in catalogs, those of the user folder (by tag, standing in for a built-in one),
/// and the pseudo-language when it is offered.
struct Registry {
    built_in: Vec<&'static Catalog>,
    user: Vec<&'static Catalog>,
    pseudo: Option<&'static Catalog>,
}

static REGISTRY: RwLock<Option<Registry>> = RwLock::new(None);

/// Reads `REGISTRY`, building it (the built-in catalogs) the first time.
fn registry<T>(f: impl FnOnce(&Registry) -> T) -> T {
    if let Some(r) = REGISTRY.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return f(r);
    }
    let mut w = REGISTRY.write().unwrap_or_else(|e| e.into_inner());
    let r = w.get_or_insert_with(|| Registry {
        // The built-in catalogs are checked by this crate's tests: one that does not read is left out.
        built_in: BUILT_IN.iter().filter_map(|(_, src)| Catalog::parse(src).ok()).map(keep).collect(),
        user: Vec::new(),
        pseudo: pseudo::offered().then(|| keep(Catalog::pseudo(pseudo::TAG, pseudo::NAME))),
    });
    f(r)
}

/// A catalog kept for the rest of the process: labels looked up in it are borrowed from it for as long as they are
/// drawn. Catalogs are read once each (a user folder's again only when one of its files changed).
fn keep(c: Catalog) -> &'static Catalog {
    Box::leak(Box::new(c))
}

impl Registry {
    /// English first, then the others by tag (a user catalog in place of the built-in one of its tag), then the
    /// pseudo-language.
    fn languages(&self) -> Vec<Language> {
        let mut out: Vec<&'static Catalog> = self.user.clone();
        out.extend(self.built_in.iter().filter(|b| !self.user.iter().any(|u| u.tag() == b.tag())));
        out.sort_by(|a, b| a.tag().cmp(b.tag()));
        std::iter::once(Language::ENGLISH)
            .chain(out.into_iter().map(|c| Language(Some(c))))
            .chain(self.pseudo.map(|c| Language(Some(c))))
            .collect()
    }
}

/// Every language, in the Language list's order: English first, then the others by tag.
pub fn languages() -> Vec<Language> {
    registry(Registry::languages)
}

/// The language tagged `tag` (`en` is English); case and `_` / `-` do not matter.
pub fn find(tag: &str) -> Option<Language> {
    let norm = |t: &str| t.replace('_', "-").to_ascii_lowercase();
    let want = norm(tag);
    languages().into_iter().find(|l| norm(l.tag()) == want)
}

/// A catalog file the user folder holds that could not be read, and why.
#[derive(Debug, Clone)]
pub struct Unread {
    pub path: PathBuf,
    pub error: String,
}

/// Every catalog read from a user folder so far, by the hash of its text, so reading the folder again keeps one copy.
static READ: RwLock<Option<HashMap<u64, &'static Catalog>>> = RwLock::new(None);

/// Reads the catalogs (`*.po`) in `dir`, the user folder's `Languages` folder, in place of those it held before: each
/// is a language of its own, or stands in for the built-in one of the same tag. Returns how many it read and those it
/// could not read. A folder that does not exist holds none.
pub fn load_folder(dir: &Path) -> (usize, Vec<Unread>) {
    let (user, unread) = read_folder(dir);
    let count = user.len();
    registry(|_| ());
    if let Some(r) = REGISTRY.write().unwrap_or_else(|e| e.into_inner()).as_mut() {
        r.user = user;
    }
    (count, unread)
}

/// The catalogs in `dir`, one per tag, and the files that could not be read.
fn read_folder(dir: &Path) -> (Vec<&'static Catalog>, Vec<Unread>) {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("po")))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut user: Vec<&'static Catalog> = Vec::new();
    let mut unread = Vec::new();
    for path in files {
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                unread.push(Unread { path, error: e.to_string() });
                continue;
            }
        };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h);
        let hash = h.finish();
        let known = READ.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&hash).copied());
        let catalog = match known {
            Some(c) => c,
            None => match Catalog::parse(&text) {
                Ok(c) => {
                    let c = keep(c);
                    READ.write().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(hash, c);
                    c
                }
                Err(e) => {
                    unread.push(Unread { path, error: e.to_string() });
                    continue;
                }
            },
        };
        // Two files of one tag: the later (by name) wins.
        user.retain(|c| c.tag() != catalog.tag());
        user.push(catalog);
    }
    (user, unread)
}

/// The language being drawn in, for the whole process (null: English).
static CURRENT: AtomicPtr<Catalog> = AtomicPtr::new(std::ptr::null_mut());

thread_local! {
    /// A test's own language (`set_for_this_thread`), over the process's.
    static THIS_THREAD: Cell<Option<Language>> = const { Cell::new(None) };
}

/// The language the interface is drawn in.
pub fn current() -> Language {
    if let Some(l) = THIS_THREAD.with(Cell::get) {
        return l;
    }
    let p = CURRENT.load(Ordering::Acquire);
    // SAFETY: CURRENT only ever holds null or a catalog `keep` leaked, which lives for the rest of the process.
    Language(unsafe { p.cast_const().as_ref() })
}

/// Draws the whole interface in `language` from the next label on: a repaint shows it.
pub fn set(language: Language) {
    let p = language.0.map_or(std::ptr::null_mut(), |c| std::ptr::from_ref(c).cast_mut());
    CURRENT.store(p, Ordering::Release);
}

/// This thread draws in `language` (`None`: the process's again), whatever the others do: for tests, which run side by
/// side.
pub fn set_for_this_thread(language: Option<Language>) {
    THIS_THREAD.with(|l| l.set(language));
}

/// `text` in the interface's language: its translation, or `text` itself when there is none.
pub fn t(text: &str) -> &str {
    match current().0 {
        None => text,
        Some(c) => c.get(text).unwrap_or(text),
    }
}

/// `t` for a label whose English means more than one thing: `context` (the catalog's `msgctxt`) says which. A
/// catalog with no entry in that context translates it as plain `text`.
pub fn t_in<'a>(context: &str, text: &'a str) -> &'a str {
    match current().0 {
        None => text,
        Some(c) => c.get_in(context, text).unwrap_or(text),
    }
}

/// `t` for a label a menu or a list keeps.
pub fn owned(text: &str) -> String {
    t(text).to_string()
}

/// Template `template` translated (`t`), then filled in: each `{}` takes the next of `args`, `{0}`, `{1}` the one at
/// that place, and `{{` / `}}` are braces. What `tr!` expands to.
pub fn format(template: &str, args: &[&dyn Display]) -> String {
    fill(t(template), args)
}

/// `format` in `context` (`t_in`).
pub fn format_in(context: &str, template: &str, args: &[&dyn Display]) -> String {
    fill(t_in(context, template), args)
}

fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16 * args.len());
    let mut next = 0;
    let mut rest = template;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            out.push_str(&tail[..1]);
            rest = &tail[2..];
            continue;
        }
        if let Some(end) = tail.strip_prefix('{').and_then(|t| t.find('}')) {
            let inside = &tail[1..=end];
            let at = if inside.is_empty() {
                next += 1;
                Some(next - 1)
            } else {
                inside.parse::<usize>().ok()
            };
            if let Some(arg) = at.and_then(|a| args.get(a)) {
                let _ = write!(out, "{arg}");
                rest = &tail[end + 2..];
                continue;
            }
        }
        // Not a placeholder (or one with no value): kept as it is.
        out.push_str(&tail[..1]);
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

/// The places of the values a template takes, in the order it writes them: `"{} of {}"` is `[0, 1]`, `"{1} de {0}"`
/// `[1, 0]`. A translation must take the same values as its English (the catalog tests check it).
pub fn placeholders(template: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut next = 0;
    let mut rest = template;
    while let Some(i) = rest.find(['{', '}']) {
        let tail = &rest[i..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            rest = &tail[2..];
            continue;
        }
        match tail.strip_prefix('{').and_then(|t| t.find('}').map(|e| &t[..e])) {
            Some("") => {
                out.push(next);
                next += 1;
                rest = &tail[2..];
            }
            Some(n) if n.parse::<usize>().is_ok() => {
                out.push(n.parse().unwrap_or_default());
                rest = &tail[n.len() + 2..];
            }
            _ => rest = &tail[1..],
        }
    }
    out
}

/// `format!` for text the interface draws: `tr!("Opened {}", path.display())` is `"Opened {}"` translated, then
/// filled in. Each value is anything `Display`; a value needing a format of its own (`{:.1}`) is formatted first.
#[macro_export]
macro_rules! tr {
    ($template:literal $(,)?) => {
        $crate::format($template, &[])
    };
    ($template:literal, $($arg:expr),+ $(,)?) => {
        $crate::format($template, &[$(&$arg as &dyn ::std::fmt::Display),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spanish() -> Language {
        find("es").expect("Spanish is built in")
    }

    /// Every built-in catalog reads, names its language and translators, and takes the values its English takes.
    #[test]
    fn built_in_catalogs_read() {
        for (file, src) in BUILT_IN {
            let c = Catalog::parse(src).unwrap_or_else(|e| panic!("{file}: {e}"));
            assert_eq!(Some(c.tag()), file.strip_suffix(".po"), "{file}: the file is named after its tag");
            assert_ne!(c.name(), c.tag(), "{file}: X-Language-Name");
            assert!(!c.translators().is_empty(), "{file}: X-Translators credits who translated it");
            assert!(!c.is_empty(), "{file}");
            for (context, english, translated) in c.entries() {
                let (mut want, mut got) = (placeholders(english), placeholders(translated));
                want.sort_unstable();
                got.sort_unstable();
                assert_eq!(want, got, "{file}: {context:?} {english:?} -> {translated:?} takes other values");
            }
        }
    }

    #[test]
    fn english_is_the_source() {
        set_for_this_thread(Some(Language::ENGLISH));
        assert_eq!(t("Language"), "Language");
        assert_eq!(tr!("Opened {}", "song.lemon"), "Opened song.lemon");
        assert!(current().is_english());
        assert_eq!((current().tag(), current().label()), ("en", "English (US) (en)".to_string()));
        set_for_this_thread(None);
    }

    #[test]
    fn spanish_translates_and_falls_back() {
        set_for_this_thread(Some(spanish()));
        assert_eq!(t("Language"), "Idioma");
        assert_eq!(t("not a label anywhere"), "not a label anywhere", "no entry: the English");
        assert_eq!(current().label(), "Español (es)");
        set_for_this_thread(None);
    }

    /// A thread's own language leaves the others' alone.
    #[test]
    fn a_threads_language_is_its_own() {
        set_for_this_thread(Some(spanish()));
        let other = std::thread::spawn(|| t("Language").to_string()).join().unwrap();
        assert_eq!((t("Language"), other.as_str()), ("Idioma", "Language"));
        set_for_this_thread(None);
    }

    #[test]
    fn languages_list_english_first_and_find_by_tag() {
        let all = languages();
        assert!(all[0].is_english());
        assert!(all.iter().any(|l| l.tag() == "es"));
        assert_eq!(find("EN"), Some(Language::ENGLISH));
        assert_eq!(find("es"), find("ES"));
        assert_eq!(find("xx"), None);
    }

    #[test]
    fn templates_fill_in_order_or_by_place() {
        assert_eq!(fill("{} of {}", &[&1, &2]), "1 of 2");
        assert_eq!(fill("{1} de {0}", &[&1, &2]), "2 de 1");
        assert_eq!(fill("{{literal}} {}", &[&"x"]), "{literal} x");
        assert_eq!(fill("{} and {}", &[&"one"]), "one and {}", "a value missing: the placeholder stays");
        assert_eq!(fill("{name} {", &[&"x"]), "{name} {", "not placeholders");
        assert_eq!(placeholders("{} of {}"), [0, 1]);
        assert_eq!(placeholders("{1} de {0} {{x}}"), [1, 0]);
        assert_eq!(placeholders("{name}"), Vec::<usize>::new());
    }

    fn po(tag: &str, name: &str, word: &str) -> String {
        format!(
            "msgid \"\"\nmsgstr \"Language: {tag}\\nX-Language-Name: {name}\\nX-Translators: Tester\\n\"\n\nmsgid \"Language\"\nmsgstr \"{word}\"\n"
        )
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("os-lang-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A user folder's catalog is a language of its own, or stands in for the built-in one of its tag; files that do not
    /// read are reported, others are not catalogs. (Read into a registry of the test's own: the process's Spanish
    /// stays the built-in one for the tests beside it.)
    #[test]
    fn user_catalogs_add_a_language_or_stand_in_for_one() {
        let dir = temp_dir("folder");
        std::fs::write(dir.join("fr.po"), po("fr", "Français", "Langue")).unwrap();
        std::fs::write(dir.join("es.po"), po("es", "Español", "Lengua")).unwrap();
        std::fs::write(dir.join("broken.po"), "msgid \"a\"").unwrap();
        std::fs::write(dir.join("notes.txt"), "not a catalog").unwrap();
        let (user, unread) = read_folder(&dir);
        assert_eq!(user.len(), 2);
        assert_eq!(unread.len(), 1);
        assert!(unread[0].path.ends_with("broken.po"));
        let r = Registry { built_in: registry(|r| r.built_in.clone()), user, pseudo: None };
        let tags: Vec<&str> = r.languages().iter().map(|l| l.tag()).collect();
        assert_eq!(tags, ["en", "es", "fr"]);
        let langs = r.languages();
        assert_eq!(langs[1].catalog().and_then(|c| c.get("Language")), Some("Lengua"), "the user's Spanish stands in");
        assert_eq!((langs[2].name(), langs[2].translators()), ("Français", &["Tester".to_string()][..]));
        // Read again unchanged: the same catalogs, not copies.
        let (again, _) = read_folder(&dir);
        assert!(again.iter().any(|c| std::ptr::eq(*c, langs[2].catalog().unwrap())));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(read_folder(&dir).0.is_empty(), "no folder: no catalogs");
    }

    /// `load_folder` puts the folder's languages in the list, and takes them out when they are gone.
    #[test]
    fn load_folder_lists_the_user_languages() {
        let dir = temp_dir("load");
        std::fs::write(dir.join("x-test.po"), po("x-test", "Testish", "Tongue")).unwrap();
        assert_eq!(load_folder(&dir).0, 1);
        let l = find("x-test").expect("listed");
        set_for_this_thread(Some(l));
        assert_eq!(t("Language"), "Tongue");
        set_for_this_thread(None);
        std::fs::remove_dir_all(&dir).unwrap();
        load_folder(&dir);
        assert_eq!(find("x-test"), None);
    }
}
