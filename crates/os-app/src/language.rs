// Copyright (C) 2026 ItsAlphaNeon
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! General ▸ Language: the language the interface is drawn in (`os_lang`). The choice applies at once, no restart, and
//! is kept as its tag, `language=es`, in `settings.txt`; a tag no longer available reads as English.
//!
//! Besides the built-in languages, the `.po` files in the user folder's `Languages` folder are languages of their own,
//! or stand in for the built-in one of the same tag: a translator sees their work by choosing it, and Update languages
//! reads the folder again after a change, with no rebuild. Settings credits each language's translators.
// spec: ui/settings.md "General" (Language)

use std::path::PathBuf;

use os_lang::Language;

/// The combo's label on the General page.
pub const COMBO: &str = "Language";
/// General ▸ Language's button: reads the user folder's languages again.
pub const UPDATE: &str = "Update languages";
/// Its name in `settings.txt`.
const KEY: &str = "language";

/// The user folder's own languages (`os_lang::USER_FOLDER`).
pub fn folder() -> Option<PathBuf> {
    os_paths::user_dir().map(|d| d.join(os_lang::USER_FOLDER))
}

/// At start: reads the user folder's languages, then draws in the language kept from the last run.
pub fn start() {
    if !cfg!(any(test, feature = "test-util")) {
        if let Some(dir) = folder() {
            os_lang::load_folder(&dir);
        }
    }
    apply(kept());
}

/// The language kept in `settings.txt`: English when none is, or it is no longer there.
pub fn kept() -> Language {
    crate::prefs::text(KEY).and_then(|tag| os_lang::find(&tag)).unwrap_or(Language::ENGLISH)
}

/// Draws the interface in `language` from the next repaint on. Tests, which run side by side, draw in theirs alone.
fn apply(language: Language) {
    if cfg!(any(test, feature = "test-util")) {
        os_lang::set_for_this_thread(Some(language));
    } else {
        os_lang::set(language);
    }
}

/// Chooses `language`: kept, and drawn in at once.
pub fn choose(language: Language) {
    crate::prefs::set_text(KEY, language.tag());
    apply(language);
}

/// The combo's text: the language being drawn in, as the list names it.
pub fn shown() -> String {
    os_lang::current().label()
}

/// The credit under the combo: who translated the language being drawn in (none for English).
pub fn credit() -> Option<String> {
    let names = os_lang::current().translators();
    (!names.is_empty()).then(|| os_lang::tr!("Translated by {}", names.join(", ")))
}

/// About's credits: each language and who translated it.
pub fn credits() -> Vec<String> {
    os_lang::languages()
        .into_iter()
        .filter(|l| !l.translators().is_empty() && l.tag() != os_lang::pseudo::TAG)
        .map(|l| os_lang::tr!("{}: translated by {}", l.label(), l.translators().join(", ")))
        .collect()
}

/// Update languages: reads the user folder's languages again; what it found, as the status line says it. The language
/// being drawn in follows the folder (one that left it falls back to the built-in one of its tag, or to English).
pub fn update() -> String {
    let Some(dir) = folder() else { return os_lang::t("There is no user folder to read languages from").into() };
    let tag = os_lang::current().tag();
    let (count, unread) = os_lang::load_folder(&dir);
    apply(os_lang::find(tag).unwrap_or(Language::ENGLISH));
    let found = os_lang::tr!("Languages: {} found in {}", count, dir.display());
    match unread.first() {
        Some(u) => {
            let file = u.path.file_name().map_or_else(String::new, |f| f.to_string_lossy().into_owned());
            os_lang::tr!("{}; {} could not be read: {}", found, file, u.error)
        }
        None => found,
    }
}

impl crate::app::App {
    /// General ▸ Language's menu: the interface is drawn in `language` from now on; the status line says so, in it.
    pub(crate) fn choose_language(&mut self, language: Language) -> Option<String> {
        choose(language);
        self.language_changed();
        Some(os_lang::tr!("Language: {}", language.label()))
    }

    /// Every label is drawn again in the language now chosen: the whole window repaints (the native menu bar follows
    /// from the menus' model, `views::menus::bar_model`).
    pub(crate) fn language_changed(&mut self) {
        self.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The choice is kept by tag and drawn in at once; a tag no longer there reads as English.
    #[test]
    fn the_choice_is_kept_by_tag() {
        let spanish = os_lang::find("es").expect("built in");
        choose(spanish);
        assert_eq!(crate::prefs::text(KEY).as_deref(), Some("es"));
        assert_eq!((kept(), os_lang::t("Language")), (spanish, "Idioma"));
        assert_eq!(shown(), "Español (es)");
        assert!(credit().is_some_and(|c| c.contains("alexisanchez0123456789abcdef-ux")), "the translator is credited");
        crate::prefs::set_text(KEY, "xx");
        assert_eq!(kept(), Language::ENGLISH);
        choose(Language::ENGLISH);
        assert_eq!((os_lang::t("Language"), credit()), ("Language", None));
        assert!(credits().iter().any(|c| c.starts_with("Español (es)")), "About credits every translated language");
    }

    /// Settings ▸ General ▸ Language lists every language by its own name, English marked; choosing Español draws the
    /// window in it at once, the translator credited under the combo, and English draws it as before.
    #[test]
    fn choosing_a_language_in_settings_redraws_in_it() {
        use crate::app::{Action, App};
        use crate::views::settings::{self, SAct};
        let Ok(mut c) = os_ui::Canvas::new(1920, 1080, 1.0) else { return };
        let mut app = App::new(None);
        app.open_settings(settings::GENERAL);
        app.paint(&mut c, None);
        let combo = |app: &App| {
            app.hits
                .iter()
                .rev()
                .find(|h| matches!(&h.action, Action::Settings(SAct::Combo(l, ..)) if *l == COMBO))
                .map(|h| h.rect)
                .expect("the Language combo works")
        };
        let click = |app: &mut App, c: &mut os_ui::Canvas, r: os_ui::Rect| {
            app.mouse_move(r.cx(), r.cy());
            app.mouse_down();
            app.mouse_up();
            app.paint(c, None);
        };
        let r = combo(&app);
        click(&mut app, &mut c, r);
        let p = app.state.playlist.popup.as_ref().expect("its menu");
        let labels: Vec<&str> = p.items.iter().map(|it| it.text()).collect();
        assert_eq!(&labels[..2], ["English (US) (en)", "Español (es)"]);
        assert_eq!(p.items[0].mark, crate::playlist::Mark::Radio(true));
        let at = p.items.iter().position(|it| it.text() == "Español (es)").unwrap();
        let item = app.hits.iter().rev().find(|h| h.action == Action::PlPopup(at)).map(|h| h.rect).expect("its entry");
        click(&mut app, &mut c, item);
        assert_eq!(os_lang::current().tag(), "es");
        assert_eq!(app.state.message.as_deref(), Some("Idioma: Español (es)"));
        // The page is drawn in Spanish: the group is still known by its English, its title shown translated.
        let page = settings::page(settings::GENERAL, &app.state);
        let language = page.iter().find(|g| g.title == "Language").expect("the group");
        assert!(
            language
                .rows
                .iter()
                .any(|r| matches!(r, settings::Row::Text(t, _) if t.contains("alexisanchez0123456789abcdef-ux"))),
            "the translator is credited"
        );
        assert!(
            app.hits.iter().any(|h| h.action == Action::Settings(SAct::Group("Language"))),
            "a group still answers to its English"
        );
        choose(Language::ENGLISH);
        assert_eq!(os_lang::t("Language"), "Language");
    }

    /// The window in every language, for looking at it: `OS_LANGUAGE_SHOT=<folder>` writes `<tag>-<view>.png` there,
    /// one per view below (FILE open, Settings ▸ General and About, the main window, each tool window, the plugin
    /// editors). `OS_LANGUAGE_SHOT_ONLY=<tag>` limits it to one language, `OS_LANGUAGE_SHOT_VIEWS=a,b` to some views.
    #[test]
    fn language_shots() {
        use crate::app::{Action, App, Win};
        use crate::views::settings;
        let Some(dir) = std::env::var_os("OS_LANGUAGE_SHOT").map(PathBuf::from) else { return };
        std::fs::create_dir_all(&dir).unwrap();
        let only = std::env::var("OS_LANGUAGE_SHOT_ONLY").ok();
        let views = std::env::var("OS_LANGUAGE_SHOT_VIEWS").ok();
        let wanted = |name: &str| views.as_deref().is_none_or(|v| v.split(',').any(|w| w == name));
        let notes = |app: &mut App| {
            let pat = &mut app.state.session.project.get_mut().patterns[0];
            pat.notes = (0..16).map(|i| os_model::Note { length: 24, key: 60 + (i % 5) as u16 * 2, ..os_model::Note::step(0, i * 48) }).collect();
        };
        type Setup = Box<dyn Fn(&mut App)>;
        // (name, opened over the piano roll, what opens it).
        let mut shots: Vec<(&str, bool, Setup)> = vec![
            ("file-menu", false, Box::new(|app| app.state.menu_open = Some(0))),
            ("general", false, Box::new(|app| app.open_settings(settings::GENERAL))),
            ("about", false, Box::new(|app| app.open_settings(settings::ABOUT))),
            ("main", false, Box::new(|_| {})),
            ("browser-all", false, Box::new(|app| app.state.browser_tab = 0)),
            ("mixer", false, Box::new(|app| app.state.z = vec![Win::Mixer])),
            ("piano", true, Box::new(|_| {})),
            (
                "channel",
                false,
                Box::new(|app| {
                    app.state.plugin_channel = 0;
                    app.state.raise(Win::Plugin);
                }),
            ),
            ("tapper", false, Box::new(|app| app.act(Action::ToggleWin(Win::Tapper)))),
            ("touch", false, Box::new(|app| app.act(Action::ToggleWin(Win::Touch)))),
            ("perf", false, Box::new(|app| app.act(Action::ToggleWin(Win::Perf)))),
            ("strum", true, Box::new(App::open_strum)),
            ("arp", true, Box::new(App::open_arp)),
            ("note-props", true, Box::new(|app| app.open_note_props(0))),
        ];
        use crate::piano_dlg::Tool;
        for tool in [Tool::Flam, Tool::Flip, Tool::Levels, Tool::Limit, Tool::Claw, Tool::Lfo, Tool::Quantize, Tool::Chop, Tool::Randomize] {
            let name: &'static str = Box::leak(format!("piano-{tool:?}").to_lowercase().into_boxed_str());
            shots.push((name, true, Box::new(move |app| app.open_piano_tool(tool))));
        }
        for language in os_lang::languages() {
            if only.as_deref().is_some_and(|o| o != language.tag()) {
                continue;
            }
            choose(language);
            for (name, on_piano, setup) in &shots {
                if !wanted(name) {
                    continue;
                }
                let Ok(mut c) = os_ui::Canvas::new(1920, 1080, 1.0) else { return };
                let mut app = App::new(None);
                if *on_piano {
                    notes(&mut app);
                    app.state.z = vec![Win::PianoRoll];
                }
                app.paint(&mut c, None);
                let before = c.pixmap.clone();
                setup(&mut app);
                app.invalidate();
                app.paint(&mut c, None);
                // A window opened over the main one is saved alone: what changed, with a margin.
                let shot = changed(&before, &c.pixmap).and_then(|r| c.pixmap.clone_rect(r)).unwrap_or_else(|| c.pixmap.clone());
                shot.save_png(dir.join(format!("{}-{name}.png", language.tag()))).unwrap();
            }
            // Every text the pseudo-language spelled: what these views look up.
            if language.tag() == os_lang::pseudo::TAG {
                std::fs::write(dir.join(format!("{}-texts.txt", language.tag())), os_lang::pseudo::spelled().join("\n")).unwrap();
            }
        }
        choose(Language::ENGLISH);
    }

    /// The part of `after` that differs from `before`, 12 px around, when it is a window's worth (less than half the
    /// frame); `None` for a change across the whole frame.
    fn changed(before: &tiny_skia::Pixmap, after: &tiny_skia::Pixmap) -> Option<tiny_skia::IntRect> {
        let w = after.width() as usize;
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        for (i, (a, b)) in before.pixels().iter().zip(after.pixels()).enumerate() {
            if a != b {
                let (x, y) = (i % w, i / w);
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
        }
        if x0 > x1 || (x1 - x0) * (y1 - y0) * 2 > w * after.height() as usize {
            return None;
        }
        let (x0, y0) = (x0.saturating_sub(12), y0.saturating_sub(12));
        let (x1, y1) = ((x1 + 12).min(w - 1), (y1 + 12).min(after.height() as usize - 1));
        tiny_skia::IntRect::from_xywh(x0 as i32, y0 as i32, (x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32)
    }
}
