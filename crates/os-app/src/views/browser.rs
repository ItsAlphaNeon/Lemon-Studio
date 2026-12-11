// Copyright (C) 2026 ItsAlphaNeon
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Docked browser (left): four tabs, a tree of the project / plugin database / folders / favorites, drag sources.
// spec: ui/main-window.md §4, ui/browser.md (§4 options menu, §5 search, §6 dropped folders, §10 favorites, §11 index)

use std::path::{Path, PathBuf};
use std::rc::Rc;

use os_ui::{Color, Rect};

use crate::app::{Action, State, Ui};
use crate::icons::{self, Icon};

/// Row pitch and indent per depth level (spec: ui/browser.md §2).
pub const ROW_H: f32 = 23.0;
const INDENT: f32 = 13.0;
/// Top of the list area.
pub const LIST_Y: f32 = 142.0;
/// Footer height below the list.
pub const FOOTER_H: f32 = 28.0;

/// Category colour indices (`cat_color`); 255 = folder.
const FOLDER: u8 = 255;
/// Category index of files in dropped folders (text colour, spec §6).
const FILE: u8 = 254;
/// Height of the info panel above the footer (spec §6).
pub const INFO_H: f32 = 84.0;

/// (label, icon, category colour index). Only the roots with content: FL's other disk-folder roots (Recent files,
/// Channel presets, Packs...) are left out until Lemon Studio has content for them (owner decision); dropped folders
/// follow these. Plugin presets: the preset store, user and factory (spec: plugins/presets.md "Browser").
/// Channel presets: the channel state files (`crate::channel_states`; empty until one is saved). My projects: the user's
/// projects folder, as FL lists its own (`save_form::default_root`, where the Save as and New project forms put them
/// and the backups go; empty until a project is saved there).
const ROOTS: &[(&str, Icon, u8)] = &[
    ("Current project", Icon::Page, 0),
    ("Plugin library", Icon::Speaker, 1),
    (PLUGIN_PRESETS, Icon::FilePreset, 1),
    (CHANNEL_PRESETS, Icon::FilePreset, 1),
    (MY_PROJECTS, Icon::Folder, FOLDER),
];
pub const PLUGIN_PRESETS: &str = "Plugin presets";
pub const CHANNEL_PRESETS: &str = "Channel presets";
pub const MY_PROJECTS: &str = "My projects";

/// Tree key of the All tab's Channel presets root.
pub fn channel_presets_key() -> String {
    format!("0:{CHANNEL_PRESETS}")
}

/// Tree key of the All tab's Plugin presets root; a plugin's node is `<this>/<plugin folder name>`.
pub fn presets_key() -> String {
    format!("0:{PLUGIN_PRESETS}")
}

/// The "Current project" tree's sections, in screenshot order (spec §2), without the one nothing is tracked in yet
/// (Remote control). History: the undo history (spec: ui/settings-choices.md "Undo history: the four checks
/// (2026-10-16)"). Initialized controls: the project's initial values, shown only while there are some (spec:
/// ui/settings-choices.md "Advanced: Initialize controls automatically"). Project data: the project's data folder, opened
/// like a folder, shown only while the project has one (spec: ui/data-folder.md §3).
const PROJECT: &[(&str, Icon)] = &[
    ("History", Icon::Undo),
    ("Patterns", Icon::Note),
    ("Effects", Icon::Speaker),
    ("Generators", Icon::Plug),
    (REMOTE_CONTROL, Icon::MidiControl),
    (INITIALIZED_CONTROLS, Icon::Slide),
    (PROJECT_DATA, Icon::Folder),
    ("Samples", Icon::Wave),
];
pub const INITIALIZED_CONTROLS: &str = "Controls with a start value";
/// The controller links, one row each (`crate::remote_ui::label`); VIEW > Remote control opens it.
pub const REMOTE_CONTROL: &str = "Remote control";
pub const PROJECT_DATA: &str = "Project data";

/// The Current project, Plugin database and Favorites tabs (spec §1).
pub const PROJECT_TAB: usize = 1;
pub const PLUGIN_TAB: usize = 2;
pub const FAV_TAB: usize = 3;

/// The Plugin database's section listing every plugin by format (spec §2).
pub const INSTALLED: &str = "Installed";
/// The format folder of the plugins built into Lemon Studio, under Installed.
pub const BUILT_IN: &str = "Built-in";

/// Tree key of the Current project tab's root.
pub fn project_root() -> String {
    format!("{PROJECT_TAB}:{}", ROOTS[0].0)
}

/// The Current project tree's sections, in order.
pub fn sections() -> impl Iterator<Item = &'static str> {
    PROJECT.iter().map(|&(l, _)| l)
}

/// Tree key of section `name` of the Current project tab; `None` for a section the tree does not list.
pub fn section_key(name: &str) -> Option<String> {
    sections().any(|l| l == name).then(|| format!("{}/{name}", project_root()))
}

/// What a row stands for; everything but `None`, `File` and `History` can be dragged (spec §3).
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    None,
    /// 1-based pattern number.
    Pattern(u16),
    /// Rack row.
    Channel(usize),
    /// Sample file path.
    Sample(String),
    /// A generator (index into `Plugins::available`).
    Generator(usize),
    /// An effect (index into `Plugins::effects`).
    Effect(usize),
    /// A non-audio file in a dropped folder (not draggable, spec §6).
    File(String),
    /// A parameter of a hosted plugin: hosted key, parameter index (spec: plugins/plugin-parameters.md §6).
    Param(usize, usize),
    /// An entry of the undo history, 0 = "Last reset" (`History::entries`): a click goes back or forward to it; not
    /// draggable.
    History(usize),
    /// A plugin preset file (any `presets::IMPORT_EXTS` type) or factory preset path: dropped, it loads (spec:
    /// plugins/presets.md "Drag and drop").
    Preset(String),
    /// Lemon Studio's container (its Patcher, `crate::container`): dropped on a slot or channel with Shift, it wraps
    /// the plugin there; without, it puts an empty container there (spec: plugins/patcher/README.md §3.3 "Shift+drop").
    Container,
}

#[derive(Debug, Clone)]
pub struct Row {
    /// Open/closed state key (tab-qualified path).
    pub key: String,
    pub depth: u8,
    pub label: String,
    pub icon: Icon,
    pub cat: u8,
    /// `Some(open)` for an expandable row.
    pub open: Option<bool>,
    /// Drawn brighter (current pattern, opened roots).
    pub bright: bool,
    pub item: Item,
    /// Disk entry (dropped folders, spec §6): shown in the info panel.
    pub path: Option<PathBuf>,
}

/// Keys of the rows that start opened (the project tab shows Patterns, like the screenshot).
pub fn default_open() -> std::collections::HashSet<String> {
    ["1:Current project", "1:Current project/Patterns", "2:Plugin library"].iter().map(|k| k.to_string()).collect()
}

/// Options-menu toggles (spec §4); `DEFAULT_OPTS` are on in a fresh browser.
pub const OPT_PARENTS: &str = "parents";
pub const OPT_EXPAND: &str = "expand";
pub const OPT_FOLDERS: &str = "folders";
pub const OPT_TOP: &str = "top";
pub const OPT_TYPE: &str = "type";
pub const OPT_TAGS: &str = "tags";
pub const OPT_INDEX: &str = "index";
pub const OPT_REINDEX: &str = "reindex";
pub const OPT_AUTOHIDE: &str = "autohide";
pub const OPT_HIDEDRAG: &str = "hidedrag";
pub const OPT_CONTRAST: &str = "contrast";
pub const OPT_PREVIEW: &str = "preview";
/// Sort files by Type, by Date (neither: by Name), and Group off (`crate::browser_pick`).
pub const OPT_SORT_TYPE: &str = "sort_type";
pub const OPT_SORT_DATE: &str = "sort_date";
pub const OPT_NOGROUP: &str = "nogroup";
pub const DEFAULT_OPTS: &[&str] = &[OPT_FOLDERS, OPT_TAGS, OPT_INDEX, OPT_REINDEX, OPT_HIDEDRAG];
/// Every toggle, in menu order (`browser.txt` keeps the ones that are on).
/// Show icons and text on tabs ▸ Icons / Text; neither is Auto.
pub const OPT_TABS_ICONS: &str = "tabicons";
pub const OPT_TABS_TEXT: &str = "tabtext";

/// Show icons and text on tabs ▸: 0 Auto (names when the tabs are wide enough for them, else icons), 1 Icons, 2 Text.
pub fn tabs_mode(s: &State) -> u8 {
    if opt(s, OPT_TABS_ICONS) { 1 } else if opt(s, OPT_TABS_TEXT) { 2 } else { 0 }
}

pub const ALL_OPTS: &[&str] = &[OPT_TABS_ICONS, OPT_TABS_TEXT, OPT_PARENTS, OPT_EXPAND, OPT_FOLDERS, OPT_TOP, OPT_TYPE, OPT_TAGS, OPT_INDEX, OPT_REINDEX, OPT_AUTOHIDE, OPT_HIDEDRAG, OPT_CONTRAST, OPT_PREVIEW, OPT_SORT_TYPE, OPT_SORT_DATE, OPT_NOGROUP];

pub fn opt(s: &State, k: &str) -> bool {
    s.browser_opts.contains(k)
}

/// Whether `row` matches the search text `q` (lower case), spec §5.
pub fn matches(s: &State, row: &Row, q: &str) -> bool {
    !q.is_empty() && (opt(s, OPT_FOLDERS) || row.open.is_none()) && row.label.to_lowercase().contains(q)
}

/// A node is open when the user opened it, or always while searching (search covers the whole tree).
fn is_open(s: &State, key: &str) -> bool {
    !s.browser_search.is_empty() || s.browser_open.contains(key)
}

/// The visible rows of the active tab, top to bottom (filtered while searching, spec §5).
pub fn rows(s: &State) -> Vec<Row> {
    let all = tree(s);
    if s.browser_search.is_empty() {
        return all;
    }
    let q = s.browser_search.to_lowercase();
    let hit: Vec<bool> = all.iter().map(|r| matches(s, r, &q)).collect();
    // "Expand folders" (§4): what a found folder holds is listed under it; `inside[i]` = the depth of the found folder
    // row i is in.
    let mut inside: Vec<Option<u8>> = vec![None; all.len()];
    if opt(s, OPT_EXPAND) {
        let mut under: Option<u8> = None;
        for (i, r) in all.iter().enumerate() {
            if under.is_some_and(|d| r.depth <= d) {
                under = None;
            }
            if under.is_some() {
                inside[i] = under;
            } else if hit[i] && r.open.is_some() {
                under = Some(r.depth);
            }
        }
    }
    if !opt(s, OPT_PARENTS) {
        return all.into_iter().zip(hit.into_iter().zip(inside)).filter(|(_, (h, n))| *h || n.is_some()).map(|(mut r, (_, n))| {
            r.depth = n.map_or(0, |d| r.depth - d);
            r
        }).collect();
    }
    // Keep matches, what found folders hold, and their ancestors.
    let mut keep: Vec<bool> = hit.iter().zip(&inside).map(|(h, n)| *h || n.is_some()).collect();
    let mut stack: Vec<usize> = Vec::new();
    for (i, r) in all.iter().enumerate() {
        while stack.last().is_some_and(|&p| all[p].depth >= r.depth) {
            stack.pop();
        }
        if hit[i] && inside[i].is_none() {
            for &p in &stack {
                keep[p] = true;
            }
        }
        stack.push(i);
    }
    all.into_iter().zip(keep).filter(|(_, k)| *k).map(|(r, _)| r).collect()
}

fn tree(s: &State) -> Vec<Row> {
    let mut out = Vec::new();
    let tab = s.browser_tab;
    let mut roots: Vec<Result<usize, usize>> = match tab {
        0 => (0..ROOTS.len()).map(Ok).collect(),
        1 => vec![Ok(0)],
        2 => vec![Ok(1)],
        _ => {
            fav_rows(s, &mut out);
            return out;
        }
    };
    if tab == 0 {
        // Dropped folders follow the roots, in alphabetical order of their labels (spec §6).
        let name = |r: &Result<usize, usize>| match *r {
            Ok(i) => ROOTS[i].0.to_lowercase(),
            Err(f) => root_label(s, &s.browser_folders[f]).to_lowercase(),
        };
        let fixed = roots.len();
        for f in 0..s.browser_folders.len() {
            let me = root_label(s, &s.browser_folders[f]).to_lowercase();
            let at = (fixed..roots.len()).find(|&j| name(&roots[j]) > me).unwrap_or(roots.len());
            roots.insert(at, Err(f));
        }
    }
    for r in roots {
        let r = match r {
            Ok(r) => r,
            Err(f) => {
                let path = &s.browser_folders[f];
                let key = disk_key(path);
                let label = root_label(s, path);
                let open = s.browser_open.contains(&key) || search_opens(s, path, &label);
                let icon = if open { Icon::FolderOpen } else { Icon::Folder };
                out.push(Row { key: key.clone(), depth: 0, label, icon, cat: FOLDER, open: Some(open), bright: true, item: Item::None, path: Some(path.clone()) });
                if open {
                    disk_rows(s, path, &key, 1, &mut out);
                }
                continue;
            }
        };
        let (label, icon, cat) = ROOTS[r];
        let key = format!("{tab}:{label}");
        let open = is_open(s, &key);
        // Drawn in the interface's language; its key stays English (`section_key`).
        out.push(Row { key: key.clone(), depth: 0, label: os_lang::t(label).into(), icon, cat, open: Some(open), bright: open, item: Item::None, path: None });
        if !open {
            continue;
        }
        match r {
            0 => project_rows(s, &key, cat, &mut out),
            1 => plugin_rows(s, &key, cat, &mut out),
            2 => preset_rows(s, &key, cat, &mut out),
            3 => {
                if let Some(dir) = crate::channel_states::root().filter(|d| d.is_dir()) {
                    disk_rows(s, &dir, &key, 1, &mut out);
                }
            }
            _ => {
                if let Some(dir) = crate::save_form::default_root().filter(|d| d.is_dir()) {
                    disk_rows(s, &dir, &key, 1, &mut out);
                }
            }
        }
    }
    out
}

fn section(s: &State, parent: &str, label: &str, icon: Icon, cat: u8, out: &mut Vec<Row>) -> bool {
    let key = format!("{parent}/{label}");
    let open = is_open(s, &key);
    out.push(Row { key, depth: 1, label: os_lang::t(label).into(), icon, cat, open: Some(open), bright: open, item: Item::None, path: None });
    open
}

fn leaf(out: &mut Vec<Row>, parent: &str, label: String, icon: Icon, cat: u8, bright: bool, item: Item) {
    out.push(Row { key: format!("{parent}/{label}"), depth: 2, label, icon, cat, open: None, bright, item, path: None });
}

/// Tree key of a dropped folder root (All tab).
pub fn disk_key(path: &Path) -> String {
    format!("0:@{}", path.display())
}

/// A dropped folder's label: its name (the whole path for a drive root).
pub fn folder_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

/// A dropped folder root's label: its Browser name (File ▸ Browser extra search folders, `crate::search_folders`),
/// else the folder's name.
pub fn root_label(s: &State, path: &Path) -> String {
    s.browser_names.get(path).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| folder_name(path))
}

/// One directory entry of a dropped folder (spec §6).
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub dir: bool,
    pub size: u64,
    pub modified: Option<std::time::SystemTime>,
    /// When the file was made: Sort files by ▸ Date (`crate::browser_pick`).
    pub created: Option<std::time::SystemTime>,
}

/// The listing of `dir`: subfolders, then files, each sorted by name, hidden/system entries left out
/// (spec §6). Cached until the structure is reread (Ctrl+R).
pub fn list_dir(s: &State, dir: &Path) -> Rc<Vec<Entry>> {
    if let Some(v) = s.browser_dirs.borrow().get(dir) {
        return v.clone();
    }
    let mut v: Vec<Entry> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let md = crate::browser_index::listed_metadata(&e)?;
                    let name = e.file_name().to_string_lossy().into_owned();
                    Some(Entry { name, path: e.path(), dir: md.is_dir(), size: md.len(), modified: md.modified().ok(), created: md.created().ok() })
                })
                .collect()
        })
        .unwrap_or_default();
    crate::browser_pick::sort(s, &mut v);
    let v = Rc::new(v);
    s.browser_dirs.borrow_mut().insert(dir.to_path_buf(), v.clone());
    v
}

/// Icon for a file by extension (spec §6 table).
fn file_icon(name: &str) -> Icon {
    if crate::browser_index::is_audio_file(name) {
        return Icon::FileAudio;
    }
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "mid" | "midi" => Icon::PianoRoll,
        "flp" | "lemon" => Icon::FileProject,
        "txt" | "url" | "pdf" | "nfo" | "rtf" | "htm" | "html" | "md" => Icon::FileText,
        "fxp" | "fxb" | "fst" | "vstpreset" | "nmsv" | "spf" | "h2p" | "clap-preset" | "ospreset" | "oschannel" => Icon::FilePreset,
        "zip" | "rar" | "7z" => Icon::FileZip,
        _ => Icon::FileBlank,
    }
}

/// What a file row stands for (spec §6): an audio file a sample, a preset file a preset, anything else a file.
fn file_item(name: &str, path: &str) -> Item {
    if crate::browser_index::is_audio_file(name) {
        Item::Sample(path.into())
    } else if crate::presets::is_preset_file(Path::new(path)) || crate::presets::is_factory(Path::new(path)) || crate::channel_states::is_state_file(Path::new(path)) {
        Item::Preset(path.into())
    } else {
        Item::File(path.into())
    }
}

/// While searching, whether disk folder `path` (shown as `label`) shows open: it holds a match the index knows of
/// (spec §11), or it matches itself with "Expand folders" on (§4).
fn search_opens(s: &State, path: &Path, label: &str) -> bool {
    if s.browser_search.is_empty() {
        return false;
    }
    let q = s.browser_search.to_lowercase();
    let folders = opt(s, OPT_FOLDERS);
    (opt(s, OPT_EXPAND) && folders && label.to_lowercase().contains(&q))
        || (opt(s, OPT_INDEX) && s.browser_index.match_dirs(&q, folders).is_some_and(|d| d.contains(path)))
}

/// Rows of an opened disk folder: its subfolders (recursing into opened ones), then its files.
fn disk_rows(s: &State, dir: &Path, key: &str, depth: u8, out: &mut Vec<Row>) {
    for e in list_dir(s, dir).iter() {
        let k = format!("{key}/{}", e.name);
        if e.dir {
            let open = s.browser_open.contains(&k) || search_opens(s, &e.path, &e.name);
            let icon = if open { Icon::FolderOpen } else { Icon::Folder };
            out.push(Row { key: k.clone(), depth, label: e.name.clone(), icon, cat: FOLDER, open: Some(open), bright: open, item: Item::None, path: Some(e.path.clone()) });
            if open {
                disk_rows(s, &e.path, &k, depth.saturating_add(1), out);
            }
        } else {
            let (label, item) = (crate::browser_index::disk_label(&e.name, &e.path, false), file_item(&e.name, &e.path.to_string_lossy()));
            out.push(Row { key: k, depth, label, icon: file_icon(&e.name), cat: FILE, open: None, bright: false, item, path: Some(e.path.clone()) });
        }
    }
}

fn project_rows(s: &State, root: &str, cat: u8, out: &mut Vec<Row>) {
    let p = &s.session.project;
    for &(name, icon) in PROJECT {
        if name == INITIALIZED_CONTROLS && p.init_controls.is_empty() {
            continue;
        }
        if name == PROJECT_DATA {
            if let Some(dir) = crate::data_folder_ui::folder(s) {
                data_folder_rows(s, root, &dir, cat, out);
            }
            continue;
        }
        if !section(s, root, name, icon, cat, out) {
            continue;
        }
        let parent = format!("{root}/{name}");
        match name {
            // Undone steps grey, their arrow mirrored (spec: ui/settings-choices.md "Undo history: the four checks").
            "History" => {
                for (e, step) in s.session.history.entries(&s.session.settings) {
                    let icon = if s.session.history.undone(e) { Icon::Redo } else { Icon::Undo };
                    let (bright, item) = (s.session.history.current(e), Item::History(e));
                    out.push(Row { key: format!("{parent}/{e}"), depth: 2, label: os_lang::t(step).into(), icon, cat, open: None, bright, item, path: None });
                }
            }
            "Patterns" => {
                let mut pats: Vec<_> = p.patterns.iter().collect();
                pats.sort_by_key(|p| p.number);
                for pat in pats {
                    let label = pat.name.clone().unwrap_or_else(|| os_lang::tr!("Pattern {}", pat.number));
                    leaf(out, &parent, label, Icon::Note, cat, pat.number == s.pattern(), Item::Pattern(pat.number));
                }
            }
            // Hosted plugins open into their parameters (spec: plugins/plugin-parameters.md §6).
            "Generators" => {
                for i in 0..p.channels.len() {
                    let label = channel_label(s, i).unwrap_or_default();
                    plugin_node(s, out, &parent, label, Icon::Plug, cat, i == s.selected_channel, Item::Channel(i), i);
                    // A channel's container's plugins follow it, in its order (plugins/patcher §4.4).
                    for mem in crate::container::members(&s.session, i as u16, crate::container::CHANNEL).unwrap_or_default() {
                        let Some(key) = crate::container::member_key(&s.session, i, mem.id) else { continue };
                        let label = crate::container::member_label(&s.session, key).unwrap_or_default();
                        let icon = if mem.instrument { Icon::Plug } else { Icon::Speaker };
                        plugin_node(s, out, &parent, label, icon, cat, false, Item::None, key);
                    }
                }
            }
            "Effects" => {
                for m in &p.mixer {
                    for k in (0..m.slots.len()).filter(|&k| m.slots[k].is_some()) {
                        let label = crate::params::effect_label(&s.session, m.index, k as u8).unwrap_or_default();
                        plugin_node(s, out, &parent, label, Icon::Speaker, cat, false, Item::None, crate::plugins::fx_key(m.index, k as u8));
                        // A container's effects follow it, in its order (Lemon Studio's design: plugins/patcher §4.2).
                        let list = crate::container::members(&s.session, m.index, k as u8).unwrap_or_default();
                        for mem in &list {
                            let Some(key) = crate::container::member_key(&s.session, crate::container::place_key(m.index, k as u8), mem.id) else { continue };
                            let label = crate::container::member_label(&s.session, key).unwrap_or_default();
                            plugin_node(s, out, &parent, label, Icon::Speaker, cat, false, Item::None, key);
                        }
                    }
                }
            }
            REMOTE_CONTROL => {
                for l in crate::remote::links(&s.session.settings) {
                    leaf(out, &parent, crate::remote_ui::label(s, &l), Icon::MidiControl, cat, false, Item::None);
                }
            }
            // "<owner> - <setting>", as the automation clip on the control is named.
            INITIALIZED_CONTROLS => {
                for c in &p.init_controls {
                    leaf(out, &parent, crate::init_ui::name(s, c.target), Icon::Slide, cat, false, Item::None);
                }
            }
            "Samples" => {
                for c in &p.channels {
                    if let Some(path) = c.sample_path.as_ref().filter(|p| !p.is_empty()) {
                        let file = path.rsplit(['/', '\\']).next().unwrap_or(path).to_string();
                        leaf(out, &parent, file, Icon::Wave, cat, false, Item::Sample(path.clone()));
                    }
                }
            }
            _ => {}
        }
    }
}

/// The Project data section: the data folder `dir`, opened like a folder (its subfolders, then its files).
fn data_folder_rows(s: &State, root: &str, dir: &Path, cat: u8, out: &mut Vec<Row>) {
    let key = format!("{root}/{PROJECT_DATA}");
    let open = is_open(s, &key);
    let icon = if open { Icon::FolderOpen } else { Icon::Folder };
    out.push(Row { key: key.clone(), depth: 1, label: os_lang::t(PROJECT_DATA).into(), icon, cat, open: Some(open), bright: open, item: Item::None, path: Some(dir.to_path_buf()) });
    if open {
        disk_rows(s, dir, &key, 2, out);
    }
}

/// A channel's row label under Generators.
pub fn channel_label(s: &State, i: usize) -> Option<String> {
    let c = s.session.project.channels.get(i)?;
    Some(c.name.clone().or_else(|| crate::project_plugins::plugin_title(c)).unwrap_or_else(|| os_lang::tr!("Channel {}", i + 1)))
}

/// A generator / effect row: a leaf, or a node listing its parameters when it is a hosted plugin that has some.
#[allow(clippy::too_many_arguments)]
fn plugin_node(s: &State, out: &mut Vec<Row>, parent: &str, label: String, icon: Icon, cat: u8, bright: bool, item: Item, key: usize) {
    if !s.session.params.has_params(key) {
        return leaf(out, parent, label, icon, cat, bright, item);
    }
    let k = format!("{parent}/{label}");
    let open = is_open(s, &k);
    out.push(Row { key: k.clone(), depth: 2, label, icon, cat, open: Some(open), bright: bright || open, item, path: None });
    if open {
        for (index, e) in s.session.params.visible(key) {
            out.push(Row { key: format!("{k}/{index}"), depth: 3, label: e.name.clone(), icon: Icon::Slide, cat, open: None, bright: false, item: Item::Param(key, index), path: None });
        }
    }
}

/// Plugin presets: a folder per plugin with presets (the user's preset folders and the factory presets' plugins, by
/// name), each listing the user's presets (sub-folders as folders), then a "Factory" folder with the factory ones.
fn preset_rows(s: &State, root: &str, cat: u8, out: &mut Vec<Row>) {
    let user_root = crate::presets::root();
    let mut plugins: Vec<String> = user_root.as_deref().map(|r| list_dir(s, r).iter().filter(|e| e.dir).map(|e| e.name.clone()).collect()).unwrap_or_default();
    for f in crate::presets::factory_plugins() {
        if !plugins.iter().any(|p| p == f) {
            plugins.push(f.to_string());
        }
    }
    plugins.sort_by_key(|p| p.to_lowercase());
    let preset = |out: &mut Vec<Row>, parent: &str, depth: u8, label: String, path: &Path| {
        let disk = (!crate::presets::is_factory(path)).then(|| path.to_path_buf());
        out.push(Row { key: format!("{parent}/{label}"), depth, label, icon: Icon::FilePreset, cat, open: None, bright: false, item: Item::Preset(path.to_string_lossy().into_owned()), path: disk });
    };
    let folder = |out: &mut Vec<Row>, key: &str, depth: u8, label: &str| -> bool {
        let open = is_open(s, key);
        let icon = if open { Icon::FolderOpen } else { Icon::Folder };
        out.push(Row { key: key.to_string(), depth, label: label.into(), icon, cat: FOLDER, open: Some(open), bright: open, item: Item::None, path: None });
        open
    };
    for plugin in plugins {
        let pk = format!("{root}/{plugin}");
        if !folder(out, &pk, 1, &plugin) {
            continue;
        }
        if let Some(dir) = user_root.as_ref().map(|r| r.join(&plugin)) {
            let entries = list_dir(s, &dir);
            for e in entries.iter().filter(|e| e.dir) {
                let k = format!("{pk}/{}", e.name);
                if folder(out, &k, 2, &e.name) {
                    for f in list_dir(s, &e.path).iter().filter(|f| !f.dir && crate::presets::is_preset_file(&f.path)) {
                        preset(out, &k, 3, crate::presets::shown_name(&f.path), &f.path);
                    }
                }
            }
            for e in entries.iter().filter(|e| !e.dir && crate::presets::is_preset_file(&e.path)) {
                preset(out, &pk, 2, crate::presets::shown_name(&e.path), &e.path);
            }
        }
        let fac = crate::presets::factory(&s.session.settings, &plugin);
        if fac.is_empty() {
            continue;
        }
        let fk = format!("{pk}/<factory>");
        if folder(out, &fk, 2, os_lang::t("Factory")) {
            for p in &fac {
                preset(out, &fk, 3, p.name.clone(), &p.path);
            }
        }
    }
}

/// The plugin menus' generators and effects (spec §2, ui/plugin-menu.md §5): Generators and Effects by category, then
/// Installed with both by format.
fn plugin_rows(s: &State, root: &str, cat: u8, out: &mut Vec<Row>) {
    let lists = [("Generators", Icon::Plug, &s.plugdb.lists.gens, false), ("Effects", Icon::Speaker, &s.plugdb.lists.fx, true)];
    let folder = |out: &mut Vec<Row>, key: String, depth: u8, label: &str| -> bool {
        let open = is_open(s, &key);
        let icon = if open { Icon::FolderOpen } else { Icon::Folder };
        out.push(Row { key, depth, label: label.into(), icon, cat, open: Some(open), bright: open, item: Item::None, path: None });
        open
    };
    let plugin = |out: &mut Vec<Row>, parent: &str, depth: u8, e: &crate::plugin_db::Entry, icon: Icon, effect: bool| {
        let item = if effect { Item::Effect(e.index) } else { Item::Generator(e.index) };
        out.push(Row { key: format!("{parent}/{}", e.label), depth, label: e.label.clone(), icon, cat, open: None, bright: false, item, path: None });
    };
    for &(name, icon, list, effect) in &lists {
        if !section(s, root, name, icon, cat, out) {
            continue;
        }
        let parent = format!("{root}/{name}");
        for c in crate::plugin_db::categories(effect) {
            let key = format!("{parent}/{c}");
            if list.iter().any(|e| e.category == c) && folder(out, key.clone(), 2, os_lang::t(c)) {
                for e in list.iter().filter(|e| e.category == c) {
                    plugin(out, &key, 3, e, icon, effect);
                }
            }
        }
        // Lemon Studio's own: the container after the categories, under its own name (owner request #8 on the name is
        // open), in both sections, as it holds instruments on a channel and effects in a slot. Dragged with Shift it
        // wraps the plugin it is dropped on (`App::drop_container_on_slot`, `App::drop_container_on_rack`).
        let label = crate::container::CONTAINER.to_string();
        out.push(Row { key: format!("{parent}/{label}"), depth: 2, label, icon, cat, open: None, bright: false, item: Item::Container, path: None });
    }
    if !section(s, root, INSTALLED, Icon::Plug, cat, out) {
        return;
    }
    for &(name, icon, list, effect) in &lists {
        let parent = format!("{root}/{INSTALLED}/{name}");
        if !folder(out, parent.clone(), 2, os_lang::t(name)) {
            continue;
        }
        for f in [BUILT_IN, "CLAP", "VST3", "VST2", "native"] {
            let of = |e: &&crate::plugin_db::Entry| if e.builtin { f == BUILT_IN } else { f == crate::plugin_db::format_label(e.format) };
            let key = format!("{parent}/{f}");
            if list.iter().any(|e| of(&e)) && folder(out, key.clone(), 3, os_lang::t(if f == "native" { "Native" } else { f })) {
                for e in list.iter().filter(of) {
                    plugin(out, &key, 4, e, icon, effect);
                }
            }
        }
    }
}

/// The Favorites tab (spec §10): the favorite generators, effects (the plugin manager's star) and files, flat, each
/// group alphabetical.
fn fav_rows(s: &State, out: &mut Vec<Row>) {
    let root = format!("{FAV_TAB}:");
    for (list, icon, effect) in [(&s.plugdb.lists.gens, Icon::Plug, false), (&s.plugdb.lists.fx, Icon::Speaker, true)] {
        for e in list.iter().filter(|e| e.favorite) {
            let item = if effect { Item::Effect(e.index) } else { Item::Generator(e.index) };
            out.push(Row { key: format!("{root}plugin:{}", e.uid), depth: 0, label: e.label.clone(), icon, cat: 1, open: None, bright: false, item, path: None });
        }
    }
    let mut files: Vec<&crate::browser::Fav> = s.browser_favs.iter().collect();
    files.sort_by_cached_key(|f| f.label.to_lowercase());
    for f in files {
        let p = PathBuf::from(&f.path);
        let name = p.file_name().map_or(f.path.clone(), |n| n.to_string_lossy().into_owned());
        let factory = crate::presets::is_factory(&p);
        let icon = if factory { Icon::FilePreset } else { file_icon(&name) };
        let item = file_item(&name, &f.path);
        // A factory preset has no file; a file that is gone is still listed, without its info.
        let disk = (!factory && p.exists()).then_some(p);
        out.push(Row { key: format!("{root}{}", f.path), depth: 0, label: f.label.clone(), icon, cat: FILE, open: None, bright: false, item, path: disk });
    }
}

/// Whether `row` is a favorite (spec §10): a plugin the plugin manager stars, or a file in the favorites.
pub fn is_favorite(s: &State, row: &Row) -> bool {
    match &row.item {
        Item::Generator(i) => s.plugdb.lists.gens.iter().any(|e| e.index == *i && e.favorite),
        Item::Effect(i) => s.plugdb.lists.fx.iter().any(|e| e.index == *i && e.favorite),
        Item::Sample(p) | Item::Preset(p) | Item::File(p) => s.browser_favs.iter().any(|f| f.path == *p),
        _ => false,
    }
}

/// Height of the list viewport for a browser of height `h` (from `WORK_Y`).
pub fn list_h(s: &State) -> f32 {
    (s.screen.1 - list_top(s) - FOOTER_H - info_h(&rows(s), s)).max(0.0)
}

/// The selected disk entry, shown in the info panel (spec §6), unless it is a sample (its waveform panel, §7b).
fn info_path(rows: &[Row], s: &State) -> Option<PathBuf> {
    let k = s.browser_sel.as_deref()?;
    rows.iter().find(|r| r.key == k && !matches!(r.item, Item::Sample(_)))?.path.clone()
}

/// The selected sample, whose waveform panel shows above the footer (spec §7b).
fn wave_of(rows: &[Row], s: &State) -> Option<String> {
    let k = s.browser_sel.as_deref()?;
    match &rows.iter().find(|r| r.key == k)?.item {
        Item::Sample(p) => Some(p.clone()),
        _ => None,
    }
}

/// The sample the waveform panel shows, if any (spec §7b).
pub fn wave_sample(s: &State) -> Option<String> {
    wave_of(&rows(s), s)
}

/// The height the panel above the footer takes: the waveform panel's or the info panel's, else none.
fn info_h(rows: &[Row], s: &State) -> f32 {
    if wave_of(rows, s).is_some() {
        WAVE_SLOT
    } else if info_path(rows, s).is_some() {
        INFO_H
    } else {
        0.0
    }
}

/// The room the waveform panel takes above the footer (spec §7b): 4 px, the 101 px panel, 4 px.
const WAVE_SLOT: f32 = 109.0;
/// The waveform panel's height with its border.
const WAVE_H: f32 = 101.0;

/// The selected sample's waveform panel (spec §7b): the file's waveform, a loop and its cue markers when the file has
/// them, the play / stop button, the rate and bit depth, and the play cursor while the preview sounds.
fn paint_wave(ui: &mut Ui, s: &State, sample: &str, slot: Rect, list: Rect) {
    let t = ui.t;
    ui.c.fill_rect(slot, t.browser_tabs);
    let outer = Rect::new(list.x, slot.y + 4.0, list.w, WAVE_H);
    s.browser_wave_rect.set(Some(outer));
    let inner = Rect::new(outer.x + 1.0, outer.y + 1.0, outer.w - 2.0, outer.h - 2.0);
    let file = crate::plugins::resolve_sample(&s.session.settings, sample);
    let facts = {
        let mut cache = s.browser_facts.borrow_mut();
        match cache.as_ref() {
            Some((p, f)) if p == sample => f.clone(),
            _ => {
                let f = std::rc::Rc::new(crate::wav_facts::read(Path::new(&file)));
                *cache = Some((sample.to_string(), f.clone()));
                f
            }
        }
    };
    let looped = facts.sample_loop.is_some();
    ui.c.fill_rect(outer, t.s(0x0b1419));
    ui.c.fill_rect(inner, if looped { t.s(0x261c21) } else { t.s(0x131c21) });
    let hov = ui.hit(inner, Action::BrowserWave, "Click to play the sample from its start");
    let wave = s.session.samples.wave(&s.session.settings, sample);
    let frames = wave.as_ref().map_or(0, |w| w.frames);
    let x_of = |frame: f64| inner.x + (frame / frames.max(1) as f64 * f64::from(inner.w)) as f32;
    if let Some(w) = &wave {
        // One column per pixel: the lowest to the highest value under it, as one band about the middle row.
        let base = if looped { t.s(0x94888d) } else { t.s(0x81888d) };
        let col = if hov { base.mix(t.s(0x131c21), 0.3) } else { base };
        let mid = (inner.y + inner.h / 2.0).floor();
        let amp = (inner.h / 2.0 - 1.0).floor();
        let n = inner.w as usize;
        for i in 0..n {
            let (a, b) = (i * w.peaks.len() / n.max(1), ((i + 1) * w.peaks.len() / n.max(1)).max(i * w.peaks.len() / n.max(1) + 1));
            let (lo, hi) = w.peaks[a.min(w.peaks.len())..b.min(w.peaks.len())].iter().fold((0.0f32, 0.0f32), |(lo, hi), &(l, h)| (lo.min(l), hi.max(h)));
            let (y0, y1) = ((mid - hi.clamp(-1.0, 1.0) * amp).round(), (mid - lo.clamp(-1.0, 1.0) * amp).round());
            ui.c.fill_rect(Rect::new(inner.x + i as f32, y0, 1.0, (y1 - y0).max(1.0)), col);
        }
        // The loop's ends, red; the cue markers, small orange triangles along the top.
        if let Some((a, b)) = facts.sample_loop {
            for f in [f64::from(a), f64::from(b) + 1.0] {
                let x = x_of(f).clamp(inner.x, inner.right() - 1.0).floor();
                ui.c.fill_rect(Rect::new(x, inner.y, 1.0, inner.h), t.s(0xed1313));
            }
        }
        for &c in &facts.cues {
            let x = x_of(f64::from(c)).floor() + 0.5;
            let y = inner.y;
            ui.c.fill_polygon(&[(x - 3.5, y), (x + 3.5, y), (x, y + 4.5)], t.h(0xea9049));
        }
    }
    // The play cursor, with a trail fading behind it, while the preview of this sample sounds.
    let play = s.browser_play.as_ref().filter(|p| p.path == sample);
    let at = play.and_then(|p| p.at(crate::anim::now()).map(|t| (t, p.file_secs)));
    if let Some((secs, len)) = at.filter(|(_, len)| *len > 0.0) {
        let x = (inner.x + secs / len * inner.w).floor().min(inner.right() - 1.0);
        ui.c.push_clip(inner);
        const TRAIL: usize = 24;
        for k in 1..=TRAIL {
            let u = 1.0 - k as f32 / (TRAIL + 1) as f32;
            ui.c.fill_rect(Rect::new(x - k as f32, inner.y, 1.0, inner.h), t.h(0x9d7a54).with_alpha((u * u * 150.0) as u8));
        }
        ui.c.fill_rect(Rect::new(x, inner.y, 1.0, inner.h), t.h(0xf8bc7e));
        ui.c.pop_clip();
    }
    // The button: ▶, or a square while the preview sounds.
    let b = Rect::new(outer.x + 4.0, outer.bottom() - 16.0, 24.0, 14.0);
    let bhov = ui.hit(b, Action::BrowserWavePlay, if at.is_some() { "Stop the preview" } else { "Play the sample" });
    ui.c.fill_rrect(b, 2.0, t.s(0x0f1519));
    let face = if at.is_some() { t.h(0xda833a) } else { t.s(0x878787) };
    ui.c.fill_rrect(Rect::new(b.x + 1.0, b.y + 1.0, b.w - 2.0, b.h - 2.0), 2.0, if bhov { face.shade(0.15) } else { face });
    let (cx, cy) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
    if at.is_some() {
        ui.c.fill_rect(Rect::new(cx - 3.0, cy - 2.5, 6.0, 5.0), t.s(0x000000));
    } else {
        ui.c.fill_polygon(&[(cx - 2.5, cy - 3.0), (cx + 2.5, cy), (cx - 2.5, cy + 3.0)], t.s(0x000000));
    }
    // The rate and bit depth (and the tempo an `acid` chunk gives), bottom right.
    if let Some(w) = &wave {
        let mut info = crate::wav_facts::rate_text(w.rate);
        if let Some(beats) = facts.beats.filter(|_| w.secs() > 0.0) {
            info += &format!(" {} BPM", (f64::from(beats) * 60.0 / w.secs()).round());
        }
        info += &format!(" {}", facts.pcm_bits.unwrap_or(32));
        let f = os_ui::Font::new(13);
        ui.c.text_right(f, inner.right() - 5.0, outer.bottom() - 16.0, t.text_dim, &info);
    }
}

/// `35 B`, `12.4 KB`, `2.29 MB` (spec §6).
pub fn size_text(n: u64) -> String {
    let f = n as f64;
    if n < 1024 {
        format!("{n} B")
    } else if f < 1024.0 * 1024.0 {
        format!("{:.2} KB", f / 1024.0)
    } else if f < 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} MB", f / 1024.0 / 1024.0)
    } else {
        format!("{:.2} GB", f / 1024.0 / 1024.0 / 1024.0)
    }
}

/// Local `M/D/YYYY h:mm:ss AM` (spec §6).
pub fn date_text(t: std::time::SystemTime) -> String {
    let Some((y, mo, d, h, mi, se)) = local_time(t) else { return String::new() };
    let (h12, ap) = match h {
        0 => (12, "AM"),
        1..=11 => (h, "AM"),
        12 => (12, "PM"),
        _ => (h - 12, "PM"),
    };
    format!("{mo}/{d}/{y} {h12}:{mi:02}:{se:02} {ap}")
}

/// A file time in the local time zone: (year, month, day, hour, minute, second).
fn local_time(t: std::time::SystemTime) -> Option<(u16, u16, u16, u16, u16, u16)> {
    use chrono::{Datelike, Timelike};
    let l = chrono::DateTime::<chrono::Local>::from(t);
    let n = |v: u32| u16::try_from(v).ok();
    Some((u16::try_from(l.year()).ok()?, n(l.month())?, n(l.day())?, n(l.hour())?, n(l.minute())?, n(l.second())?))
}

/// The info panel above the footer: title, date, size, path of the selected disk entry (spec §6).
fn paint_info(ui: &mut Ui, s: &State, path: &Path, r: Rect) {
    let t = ui.t;
    ui.c.fill_rect(r, t.browser_tabs);
    icons::draw(ui.c, Icon::FolderPlus, Rect::new(r.right() - 52.0, r.bottom() - 50.0, 44.0, 44.0), t.browser_tabs.shade(0.1));
    let md = std::fs::metadata(path).ok();
    let dir = md.as_ref().is_some_and(|m| m.is_dir());
    let size = if dir { list_dir(s, path).iter().filter(|e| !e.dir).map(|e| e.size).sum() } else { md.as_ref().map_or(0, |m| m.len()) };
    let date = md.and_then(|m| m.modified().ok()).map(date_text).unwrap_or_default();
    let f = os_ui::Font::new(13);
    // The values start after the longest name, in the interface's language (35 px in English).
    let names = ["Title", "Date", "Size", "Path"].map(os_lang::t);
    let name_w = names.iter().map(|n| ui.c.text_width(f, n)).fold(0.0, f32::max);
    let (lx, lh) = (r.x + 5.0, 15.0);
    let vx = (lx + name_w + 6.0).max(r.x + 40.0).round();
    let vw = r.right() - vx - 4.0;
    let mut y = r.y + 3.0;
    let title = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
    for (k, v) in [(names[0], title), (names[1], date), (names[2], size_text(size))] {
        ui.c.text(f, lx, y, t.text_dim, k);
        ui.c.text_clip(f, vx, y, vw, t.text, &v);
        y += lh;
    }
    ui.c.text(f, lx, y, t.text_dim, names[3]);
    // Wrap the path at any character (FL breaks mid-word too).
    let mut line = String::new();
    for ch in path.display().to_string().chars() {
        line.push(ch);
        if ui.c.text_width(f, &line) > vw {
            let last = line.pop().unwrap_or(' ');
            ui.c.text(f, vx, y, t.text, &line);
            y += lh;
            line = last.to_string();
            if y + lh > r.bottom() {
                return;
            }
        }
    }
    ui.c.text(f, vx, y, t.text, &line);
}

/// Top of the rows: below the search box when "Search box on top" is on (spec §4).
pub fn list_top(s: &State) -> f32 {
    let lift = super::work_y(s) - super::WORK_Y;
    lift + if opt(s, OPT_TOP) { LIST_Y + SEARCH_ROW } else { LIST_Y }
}

/// Height of the search row above the list ("Search box on top").
const SEARCH_ROW: f32 = 27.0;

/// Largest useful scroll offset.
pub fn max_scroll(s: &State) -> f32 {
    (rows(s).len() as f32 * ROW_H - list_h(s)).max(0.0)
}

/// A hovered row whose label does not fit scrolls it slowly to its end and back (spec §9): the row, when the hover
/// began, the label's rect, how much of the label is cut and the offset last painted.
#[derive(Debug, Clone, PartialEq)]
pub struct Marquee {
    pub key: String,
    pub since: std::time::Instant,
    pub rect: Rect,
    pub over: f32,
    pub off: f32,
}

/// The scroll's pause at either end (s) and speed (px/s).
const MARQUEE_WAIT: f32 = 1.0;
const MARQUEE_SPEED: f32 = 30.0;

/// How far a label cut by `over` px is scrolled `t` s into the hover: still, to its end, still, back to its start, and
/// again; whole px.
pub fn marquee_offset(t: f32, over: f32) -> f32 {
    if over <= 0.0 {
        return 0.0;
    }
    let run = over / MARQUEE_SPEED;
    let p = t.max(0.0) % (2.0 * (MARQUEE_WAIT + run));
    let out = (p - MARQUEE_WAIT).clamp(0.0, run);
    let back = (p - 2.0 * MARQUEE_WAIT - run).clamp(0.0, run);
    ((out - back) * MARQUEE_SPEED).round()
}

pub fn paint(ui: &mut Ui, s: &State, r: Rect) {
    let t = ui.t;
    // Measured with the browser top at `WORK_Y`; it moves up with a hidden toolbar (spec: ui/toolbar-menu.md §5).
    let dy = r.y - super::WORK_Y;
    // The panel left of the splitter: 201 px measured, wider as the splitter is dragged (§9).
    let bw = r.w - SPLITTER;
    ui.hit(r, Action::Swallow, "");
    // Title bar.
    ui.c.fill_rect(Rect::span(0.0, bw - 1.0, 83.0 + dy, 105.0 + dy), t.browser_title);
    let at = menu_at(s);
    let menu_open = s.playlist.popup.as_ref().is_some_and(|p| p.x == at.0 && p.y == at.1);
    let mhov = ui.hit(Rect::new(2.0, 85.0 + dy, 16.0, 18.0), Action::BrowserMenu, "Browser options");
    if mhov || menu_open {
        ui.c.stroke_rrect(Rect::new(3.0, 86.0 + dy, 15.0, 16.0), 2.0, 1.2, t.browser_tab_outline);
    }
    icons::draw(ui.c, Icon::ArrowRight, Rect::new(5.0, 87.0 + dy, 12.0, 14.0), if mhov || menu_open { t.glyph } else { t.text_dim });
    // Collapse structure and Reread structure (spec §4, "Title-bar icons"): outlined like the ▸ while hovered.
    for (r, icon, action, hint) in [
        (Rect::new(17.0, 85.0 + dy, 16.0, 18.0), Icon::ArrowUp, Action::BrowserCollapse, "Collapse structure (Ctrl+Up)"),
        (Rect::new(33.0, 85.0 + dy, 15.0, 18.0), Icon::Back, Action::BrowserReread, "Reread structure (Ctrl+R)"),
    ] {
        let hov = ui.hit(r, action, hint);
        if hov {
            ui.c.stroke_rrect(Rect::new(r.x + 1.0, 86.0 + dy, r.w - 1.0, 16.0), 2.0, 1.2, t.browser_tab_outline);
        }
        icons::draw(ui.c, icon, Rect::new(r.x + 1.0, 87.0 + dy, 12.0, 14.0), if hov { t.glyph } else { t.text_dim });
    }
    // Level with the arrows before it (their middle is y 94).
    let tf = os_ui::Font::new(14);
    let ty = 94.0 + dy - ui.c.cap_mid(tf);
    ui.c.text_clip(tf, 52.0, ty, bw - 56.0, t.text_dim, os_lang::t("Browser"));
    // Tabs (spec ui/browser.md §1): FL's five without Online content, sharing the strip.
    ui.c.fill_rect(Rect::span(0.0, bw - 1.0, 106.0 + dy, 141.0 + dy), t.browser_tabs);
    // The tabs' names in the interface's language (their hints too, translated where the hint is drawn).
    const TIPS: [&str; 4] = ["All", "Current project", "Plugin library", "Favorites"];
    let names_shown = TIPS.map(os_lang::t);
    // Show icons and text on tabs ▸ (§4): names share the strip's width; Auto shows them once every name fits its
    // tab, icons otherwise.
    let tab_font = os_ui::Font::new(13);
    let tab_w = (bw - 4.0) / 4.0;
    let fits = names_shown.iter().all(|n| ui.c.text_width(tab_font, n) + 10.0 <= tab_w);
    let names = match tabs_mode(s) {
        1 => false,
        2 => true,
        _ => fits,
    };
    for (i, icon) in [Icon::Wave, Icon::Page, Icon::Speaker, Icon::Star].into_iter().enumerate() {
        let cx = if names { 2.0 + tab_w * (i as f32 + 0.5) } else { 25.0 + 50.0 * i as f32 };
        let rr = if names { Rect::new(cx - tab_w / 2.0 + 1.0, 108.0 + dy, tab_w - 2.0, 30.0) } else { Rect::new(cx - 18.0, 108.0 + dy, 36.0, 30.0) };
        let hov = ui.hit(rr, Action::BrowserTab(i), TIPS[i]);
        if i == s.browser_tab {
            ui.c.stroke_rrect(rr, 4.0, 1.5, t.browser_tab_outline);
        }
        let c = if hov || i == s.browser_tab { t.glyph } else { t.glyph.shade(-0.1) };
        if names {
            let w = ui.c.text_width(tab_font, names_shown[i]).min(rr.w - 6.0);
            ui.c.push_clip(rr.inset(2.0));
            ui.c.text_mid(tab_font, cx - w / 2.0, 123.0 + dy, c, names_shown[i]);
            ui.c.pop_clip();
        } else {
            icons::draw(ui.c, icon, Rect::new(cx - 9.0, 114.0 + dy, 18.0, 18.0), c);
        }
    }
    // List.
    let top = list_top(s);
    let search_on_top = opt(s, OPT_TOP);
    if search_on_top {
        ui.c.fill_rect(Rect::new(0.0, LIST_Y + dy, bw, SEARCH_ROW), t.browser_footer);
        search_box(ui, s, Rect::new(13.0, LIST_Y + dy + 4.0, bw - 38.0, 20.0));
    }
    let rows = rows(s);
    let info = info_path(&rows, s);
    let wave = wave_of(&rows, s);
    let ih = info_h(&rows, s);
    let list = Rect::span(13.0, bw - 1.0, top, r.bottom() - FOOTER_H - ih);
    ui.c.fill_rect(Rect::new(0.0, top, 13.0, list.h), t.browser_tabs.shade(0.02));
    ui.c.fill_rect(list, t.browser_list);
    ui.hit(Rect::new(0.0, top, bw, list.h), Action::BrowserList, "");
    ui.c.push_clip(Rect::new(0.0, top, bw, list.h));
    let cats: [Color; 2] = [t.cat_project, t.cat_plugin_db];
    let scroll = s.browser_scroll.min((rows.len() as f32 * ROW_H - list.h).max(0.0)).max(0.0);
    let sel = s.browser_sel.as_deref();
    let mut marquee = None;
    for (i, row) in rows.iter().enumerate() {
        let y = top + ROW_H * i as f32 - scroll;
        if y + ROW_H < list.y || y > list.bottom() {
            continue;
        }
        let x = 13.0 + INDENT * f32::from(row.depth);
        let rect = Rect::new(13.0, y, bw - 13.0, ROW_H);
        // A parameter row's hint carries its value (spec: plugins/plugin-parameters.md §6); read for the hovered row only.
        let hint = match row.item {
            Item::Param(key, index) if ui.hovering(rect) => crate::params_ui::row_hint(s, key, index),
            _ => row.label.clone(),
        };
        let hov = ui.hit(rect, Action::BrowserRow(i), hint);
        if sel == Some(row.key.as_str()) || hov || crate::browser_pick::selected(s, &row.key) {
            ui.c.fill_rect(rect, t.browser_row_hi);
        }
        let base = match row.cat {
            FOLDER => t.browser_folder,
            FILE => t.text.shade(-0.08),
            c => cats[usize::from(c).min(1)],
        };
        let c = if row.bright { base.shade(0.12) } else if row.depth > 0 { base.shade(-0.06) } else { base };
        let c = if matches!(row.item, Item::History(e) if s.session.history.undone(e)) { t.text_faint } else { c };
        // Expander: only an opened node shows its ▾ in the gutter (FL screenshots, spec §2).
        if row.open == Some(true) && s.browser_search.is_empty() {
            let (ax, cy) = (x - 9.0, y + ROW_H / 2.0);
            for k in 0..4 {
                let k = k as f32;
                ui.c.fill_rect(Rect::new(ax + k, cy - 2.0 + k, 7.0 - 2.0 * k, 1.0), t.text_dim);
            }
        }
        // File-type tints (spec §6): audio / project orange, MIDI blue.
        let ic = match row.icon {
            Icon::FileAudio | Icon::FileProject => t.browser_search,
            Icon::PianoRoll if row.cat == FILE => t.cat_plugin_db,
            _ => c,
        };
        icons::draw(ui.c, row.icon, Rect::new(x + 6.0, y + 3.0, 17.0, 17.0), ic);
        // A favorite's star at the row's right end (§10); the label stops before it.
        let fav = is_favorite(s, row);
        if fav {
            let sc = if hov || sel == Some(row.key.as_str()) { t.glyph } else { t.text_dim };
            icons::draw(ui.c, Icon::Star, Rect::new(bw - 19.0, y + 5.0, 13.0, 13.0), sc);
        }
        let (f, w) = (os_ui::Font::new(17), bw - 1.0 - x - 27.0 - if fav { 16.0 } else { 0.0 });
        // The label level with the icon (both are centred on the row).
        let ty = y + ROW_H / 2.0 - ui.c.cap_mid(f);
        let over = ui.c.text_width(f, &row.label) - w;
        // Hovered, a label that does not fit scrolls (§9) rather than being cut.
        if hov && over > 0.0 {
            let now = crate::anim::now();
            let since = s.browser_marquee.borrow().as_ref().filter(|m| m.key == row.key).map_or(now, |m| m.since);
            let off = marquee_offset(now.duration_since(since).as_secs_f32(), over);
            let lr = Rect::new(x + 25.0, y, w, ROW_H);
            ui.c.push_clip(lr);
            ui.c.text(f, lr.x - off, ty, c, &row.label);
            ui.c.pop_clip();
            marquee = Some(Marquee { key: row.key.clone(), since, rect: lr, over, off });
            continue;
        }
        let label = if row.path.is_some() { middle_cut(ui, f, &row.label, w) } else { row.label.clone() };
        ui.c.text_clip(f, x + 25.0, ty, w, c, &label);
    }
    *s.browser_marquee.borrow_mut() = marquee;
    let indexing = opt(s, OPT_INDEX) && s.browser_index.building();
    let empty = os_lang::t(if s.browser_search.is_empty() {
        "No favorites yet: right-click a file or a plugin, tick Favorite"
    } else if indexing {
        "No matches yet (indexing folders)"
    } else {
        "No matches"
    });
    if rows.is_empty() && (s.browser_tab == FAV_TAB || !s.browser_search.is_empty()) {
        // Wrapped to the list's width, in whatever language it is drawn in.
        let f = os_ui::Font::new(14).italic();
        let chars: Vec<char> = empty.chars().collect();
        for (k, (start, n)) in super::settings::wrap(ui, f, empty, list.right() - 26.0).into_iter().enumerate() {
            let line: String = chars[start..start + n].iter().collect();
            ui.c.text(f, 22.0, top + 6.0 + 18.0 * k as f32, t.text_faint, line.trim_end());
        }
    }
    ui.c.pop_clip();
    if let Some(sample) = &wave {
        paint_wave(ui, s, sample, Rect::new(0.0, list.bottom(), bw, ih), list);
    } else if let Some(p) = &info {
        s.browser_wave_rect.set(None);
        paint_info(ui, s, p, Rect::new(0.0, list.bottom(), bw, ih));
    } else {
        s.browser_wave_rect.set(None);
    }
    // Footer: the search field takes the width the splitter adds.
    let fy = r.bottom() - 27.0;
    ui.c.fill_rect(Rect::new(0.0, fy, bw, 27.0), t.browser_footer);
    // Tags: not available yet, greyed out.
    let tags = Rect::new(13.0, fy + 4.0, 41.0, 20.0);
    ui.off(tags, "Tags");
    ui.c.fill_rrect(tags, 3.0, t.sunken);
    let tags_text = os_lang::t("TAGS");
    let tags_font = ui.c.fit_font(os_ui::Font::condensed(11, 6).bold(), tags_text, tags.w - 4.0);
    ui.c.text_center(tags_font, tags, ui.t.tx(0xc0c8cc), tags_text);
    ui.veil(tags, t.browser_footer);
    let field = Rect::new(57.0, fy + 4.0, bw - 82.0, 20.0);
    if !search_on_top {
        search_box(ui, s, field);
    } else {
        ui.c.fill_rrect(field, 3.0, t.sunken);
    }
    icons::draw(ui.c, Icon::Folder, Rect::new(field.right() - 18.0, fy + 7.0, 14.0, 14.0), t.text_faint);
    let glass = Rect::new(bw - 23.0, fy + 3.0, 21.0, 21.0);
    // With text in the box the magnifier becomes a cross that clears it (§5).
    if s.browser_search.is_empty() {
        let hov = ui.hit(glass, Action::BrowserSearch, "Search the browser (Enter = find next, Esc = clear)");
        icons::draw(ui.c, Icon::Search, Rect::new(glass.x + 2.0, fy + 5.0, 17.0, 17.0), if hov { t.browser_search.shade(0.2) } else { t.browser_search });
    } else {
        let hov = ui.hit(glass, Action::BrowserClear, "Clear the search");
        icons::draw(ui.c, Icon::Close, Rect::new(glass.x + 3.0, fy + 6.0, 15.0, 15.0), if hov { t.browser_search.shade(0.2) } else { t.browser_search });
    }
    // Splitter: drags the browser's width (§9).
    ui.c.fill_rect(Rect::new(bw, r.y, 6.0, r.h), t.splitter);
    ui.c.fill_rect(Rect::new(bw + 6.0, r.y, 2.0, r.h), t.splitter_dark);
    ui.hit(Rect::new(bw, r.y, SPLITTER, r.h), Action::BrowserSplitter, "Browser: drag to resize, double-click for the default width");
}

/// The splitter's width right of the browser panel.
const SPLITTER: f32 = 8.0;

/// A long disk name shortened in the middle with ".." to fit `w` (FL screenshots, spec §6).
fn middle_cut(ui: &mut Ui, f: os_ui::Font, text: &str, w: f32) -> String {
    if ui.c.text_width(f, text) <= w {
        return text.to_string();
    }
    let ch: Vec<char> = text.chars().collect();
    for keep in (1..ch.len()).rev() {
        let head = keep.div_ceil(2);
        let s: String = ch[..head].iter().chain([&'.', &'.']).chain(&ch[ch.len() - (keep - head)..]).collect();
        if ui.c.text_width(f, &s) <= w {
            return s;
        }
    }
    String::new()
}

/// Where the options menu opens (just below the title bar's ▸, spec §4).
pub fn menu_at(s: &State) -> (f32, f32) {
    (1.0, 105.0 + super::work_y(s) - super::WORK_Y)
}

/// The search field (spec §5): typed text, a caret while focused; click focuses.
fn search_box(ui: &mut Ui, s: &State, r: Rect) {
    let t = ui.t;
    ui.hit(r, Action::BrowserSearch, "Search the browser (Enter = find next, Esc = clear)");
    ui.c.fill_rrect(r, 3.0, t.sunken);
    if s.browser_search_focus {
        ui.c.stroke_rrect(r, 3.0, 1.0, t.browser_search);
    }
    let f = os_ui::Font::new(14);
    let text_w = r.w - 26.0;
    // Show the end of a long query.
    let mut shown: &str = &s.browser_search;
    while ui.c.text_width(f, shown) > text_w && !shown.is_empty() {
        let cut = shown.char_indices().nth(1).map_or(shown.len(), |(i, _)| i);
        shown = &shown[cut..];
    }
    ui.c.text_clip(f, r.x + 5.0, r.y + 1.0, text_w, t.glyph, shown);
    if s.browser_search_focus {
        let cx = r.x + 6.0 + ui.c.text_width(f, shown);
        ui.c.fill_rect(Rect::new(cx, r.y + 4.0, 1.0, r.h - 8.0), t.glyph);
    }
}

/// Everything the drag tag can cover with the mouse at (x, y), however it swings.
pub fn ghost_rect(x: f32, y: f32) -> Rect {
    crate::motion::tag_reach(x, y)
}

/// The tag that follows the cursor during a browser drag (spec §3): a card with the item's name hanging by its top
/// centre just below and right of the mouse, slightly see-through, with a soft shadow. From Animations ▸ Polished up
/// it swings after the mouse like a sign on a nail (spec: ui/animations.md §4.1, `crate::motion`); below, it hangs
/// rigid.
pub fn paint_ghost(ui: &mut Ui, s: &State) {
    if let Some((label, x, y)) = &s.browser_drag {
        let angle = s.motion.borrow().tag_angle();
        paint_tag(ui, label, *x, *y, angle, 0.9);
    }
}

/// The glow on where a browser drag would drop in window `win` (spec: ui/animations.md §4.6): a faint wash of the
/// accent colour with an outline, drawn with the window so that what covers the window covers it.
pub fn paint_drop_glows(ui: &mut Ui, s: &State, win: crate::app::Win) {
    let glows = s.motion.borrow_mut().drop_glows(s.drop_on, win);
    for (r, a) in glows {
        let c = ui.t.accent;
        ui.c.fill_rect(r, c.with_alpha((a * 26.0) as u8));
        ui.c.stroke_rrect(r.inset(0.75), 2.0, 1.5, c.with_alpha((a * 200.0) as u8));
    }
}

/// The tag of a cancelled drag in window `win` (None: the main one), falling away (spec: ui/animations.md §4.1).
pub fn paint_fall(ui: &mut Ui, s: &State, win: Option<crate::app::Win>) {
    let fall = s.motion.borrow_mut().falling(win);
    if let Some((label, x, y, angle, alpha)) = fall {
        paint_tag(ui, &label, x, y, angle, 0.9 * alpha);
    }
}

/// The drag tag `label` hanging from the mouse at (`x`, `y`), turned by `angle` (radians, clockwise), at opacity
/// `alpha`.
fn paint_tag(ui: &mut Ui, label: &str, x: f32, y: f32, angle: f32, alpha: f32) {
    use crate::motion::{TAG_H, TAG_MAX_W, TAG_PIN};
    let t = ui.t;
    let f = os_ui::Font::new(15);
    let w = (ui.c.text_width(f, label) + 18.0).clamp(40.0, TAG_MAX_W).round();
    let (px, py) = ((x + TAG_PIN.0).round(), (y + TAG_PIN.1).round());
    let card = Rect::new((px - w / 2.0).round(), py, w, TAG_H);
    let layer = ui.c.begin_layer(Rect::new(card.x - 6.0, card.y - 2.0, card.w + 12.0, card.h + 10.0), true);
    // A soft shadow, from Subtle up (at Off the tag is the plain card).
    if crate::anim::level() > crate::anim::Level::Off {
        for (grow, alpha) in [(3.0, 28), (1.5, 42)] {
            let sh = Rect::new(card.x - grow, card.y + 2.0 - grow / 2.0, card.w + 2.0 * grow, card.h + grow);
            ui.c.fill_rrect(sh, 4.0 + grow, Color::rgb(0).with_alpha(alpha));
        }
    }
    ui.c.fill_rrect(card, 4.0, t.browser_row_hi.shade(0.08));
    ui.c.stroke_rrect(card, 4.0, 1.0, t.browser_tab_outline);
    // Text writes every pixel around it too: on the card, or it would leave a black line on the cleared layer.
    ui.c.push_clip(card.inset(1.0));
    ui.c.text_clip(f, card.x + 9.0, card.y + 3.0, card.w - 14.0, t.glyph, label);
    ui.c.pop_clip();
    if let Some(tag) = ui.c.take_layer(layer) {
        ui.c.sprite(&tag, px, py, angle, 1.0, 0.0, 0.0, alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// My projects lists the user's projects folder, as FL lists its own: each project's folder and the backups, which
    /// open like any folder.
    #[test]
    fn my_projects_lists_the_users_projects_folder() {
        let dir = std::env::temp_dir().join(format!("os_myprojects_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Song").join("Samples")).unwrap();
        std::fs::write(dir.join("Song").join("Song.lemon"), b"x").unwrap();
        std::fs::create_dir_all(dir.join("Backup")).unwrap();
        crate::save_form::TEST_ROOT.with(|d| *d.borrow_mut() = Some(dir.clone()));
        let mut app = crate::app::App::new(None);
        let key = format!("0:{MY_PROJECTS}");
        assert!(rows(&app.state).iter().any(|r| r.key == key), "a root of the All tab");
        app.state.browser_open.insert(key.clone());
        app.state.browser_open.insert(format!("{key}/Song"));
        let labels: Vec<String> = rows(&app.state).into_iter().map(|r| r.label).collect();
        for want in ["Backup", "Song", "Song.lemon"] {
            assert!(labels.iter().any(|l| l == want), "{want} in {labels:?}");
        }
        crate::save_form::TEST_ROOT.with(|d| *d.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// File dates read in the local time zone on every platform (spec §6): within a day of the UTC date.
    #[test]
    fn dates_are_local_and_twelve_hour() {
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000); // 2023-11-14 22:13:20 UTC
        let text = date_text(t);
        assert!(text.contains("/2023 ") && (text.starts_with("11/14/") || text.starts_with("11/15/")), "{text}");
        assert!(text.ends_with(" AM") || text.ends_with(" PM"), "{text}");
        assert_eq!(size_text(1536), "1.50 KB");
    }

    /// A long label's scroll (§9): still for a second, 30 px/s to its end, still, back to its start, and again.
    #[test]
    fn long_labels_scroll_to_the_end_and_back() {
        let over = 60.0;
        let at = |t: f32| marquee_offset(t, over);
        assert_eq!([at(0.5), at(2.0), at(3.5), at(5.0), at(6.0), at(8.0)], [0.0, 30.0, 60.0, 30.0, 0.0, 30.0]);
        assert_eq!(marquee_offset(3.0, 0.0), 0.0, "a label that fits stays");
    }
}
