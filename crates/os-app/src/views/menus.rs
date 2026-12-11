// Copyright (C) 2026 ItsAlphaNeon
// Copyright (C) 2026 thacer13
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Menu bar contents and the dropdown.
//!
//! Structure, sizes and colours follow the captured menus (spec: ui/menus.md). Product names and
//! cloud / shop entries are not reproduced; entries with no behaviour yet are greyed out: dim, never
//! highlighted, and they only answer "not available yet".
// spec: ui/menus.md, ui/main-window.md §3

use os_ui::{Font, Rect};

use crate::app::{Action, State, Ui, Win};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Item,
    /// Section header row (not clickable).
    Head,
    Sep,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    None,
    Check(bool),
    Radio(bool),
}

/// What a menu entry does. `App::menu_item` and the menus' own logic (what works, what is ticked, which ▸ entries open
/// a submenu) read it, never the label, so a label can change alone (the naming pass renamed most of them).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MenuCmd {
    /// Nothing yet (greyed out), a heading or separator, or an entry dispatched by its place (FILE's first entries,
    /// About: `FILE_NEW`, ...).
    None,
    SaveToNewFolder,
    SaveAsTemplate,
    DeleteUnused,
    ExportZip,
    /// FILE ▸ Export all playlist track groups... (`crate::group_export`).
    ExportGroups,
    RestoreBackup,
    Undo,
    Redo,
    MorePlugins,
    Sampler,
    /// ADD ▸ MIDI Out: a Lemon MIDI Out channel (spec: plugins/midi-out.md §6.2).
    MidiOut,
    AudioClip,
    AutomationClip,
    Layer,
    /// ADD's display modes of the plugin menus.
    View(crate::plugin_db::MenuView),
    PluginPalette,
    ClipPalette,
    Rescan,
    /// ADD > Pattern: a new empty pattern.
    NewPattern,
    Pattern(crate::patterns::Cmd),
    /// VIEW's window entries: toggle the window.
    Window(Win),
    CloseAll(crate::app::CloseAll),
    IntoWorkspace,
    /// VIEW > Align all channel editors.
    AlignEditors,
    /// TOOLS > Save MIDI clipboard to browser.
    SaveMidiClip,
    /// TOOLS > Save audio clipboard to browser (`crate::audio_clipboard`).
    SaveAudioClip,
    /// HELP > Diagnostics (`crate::diagnostics`).
    Diagnostics,
    /// HELP > Check for updates (`crate::update`).
    CheckUpdates,
    /// HELP's entries that open a page in the web browser (`crate::help_links`).
    Web(&'static str),
    /// The menu bar's ways into the browser.
    Jump(crate::browser::Jump),
    /// A settings tab.
    Settings(usize),
    Midi(crate::midi_cfg::Switch),
    Typing,
    Metronome,
    Record(crate::record::Opt),
    StepEdit,
    Autoscroll,
    Groups,
    Multilink,
    ClearLog,
    /// TOOLS > Retro audio capture: Enabled, and Open capture in audio editor.
    AudioLog,
    DumpAudioLog,
    /// The last tweaked parameters' entries.
    Params(crate::params::MenuEntry),
    StopSound,
    CancelRecording,
    SelectUnused,
    PurgeClips,
    /// TOOLS ▸ Switch auto-bypass for all plugins (`crate::mixer::MCmd::AutoBypassAll`).
    AutoBypassAll,
    ResetEmptyTracks,
    /// TOOLS ▸ Set up for live performance: Prepare for performance mode (spec: ui/performance-mode.md §1).
    PrepPerformance,
    /// TOOLS ▸ Set up for MIDI export: every instrument channel becomes a MIDI Out channel (spec: plugins/midi-out.md
    /// §6.6, ui/menus.md).
    PrepMidiExport,
    /// TOOLS ▸ Chord progression tool...: the progression box (`crate::chord_tool`).
    Chords,
    /// TOOLS ▸ Lock all tracks to their clips / Unlock all tracks from their clips (`crate::playlist::Cmd::LockClips`).
    LockClips(bool),
    RemoveTeslas,
    /// A ▸ entry with a submenu built (`sub_items`).
    Sub(Sub),
}

/// The submenus the dropdown builds (`sub_items`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sub {
    Templates,
    Import,
    Effect,
    Toolbars,
    Arrange,
    Background,
    OneClick,
    DumpLog,
    AudioLog,
    ClipsAll,
    ClipsSel,
    Editors,
    KeyFocus,
    Declick,
    Tutorials,
}

#[derive(Clone, Copy)]
pub struct Item {
    pub kind: Kind,
    pub label: &'static str,
    pub cmd: MenuCmd,
    pub shortcut: &'static str,
    /// Implemented in this build.
    pub works: bool,
    pub mark: Mark,
    /// Opens a submenu (drawn with an arrow); `submenu` gives the ones built so far, the others are greyed out.
    pub sub: bool,
}

const fn it(label: &'static str, shortcut: &'static str) -> Item {
    Item { kind: Kind::Item, label, cmd: MenuCmd::None, shortcut, works: false, mark: Mark::None, sub: false }
}
const fn head(label: &'static str) -> Item {
    Item { kind: Kind::Head, label, cmd: MenuCmd::None, shortcut: "", works: false, mark: Mark::None, sub: false }
}
const SEP: Item = Item { kind: Kind::Sep, label: "", cmd: MenuCmd::None, shortcut: "", works: false, mark: Mark::None, sub: false };

impl Item {
    const fn cmd(self, cmd: MenuCmd) -> Item {
        Item { cmd, ..self }
    }
    const fn on(self) -> Item {
        Item { works: true, ..self }
    }
    const fn sub(self) -> Item {
        Item { sub: true, ..self }
    }
    const fn tick(self) -> Item {
        Item { mark: Mark::Check(false), ..self }
    }
    const fn radio(self, on: bool) -> Item {
        Item { mark: Mark::Radio(on), ..self }
    }
}

/// One dropdown: its title, column widths and the items of each column.
pub struct Menu {
    pub title: &'static str,
    pub cols: &'static [(f32, &'static [Item])],
}

// Flat item indices (columns in order) used by the app; `tests::indices` checks them.
pub const FILE_NEW: usize = 0;
pub const FILE_OPEN: usize = 2;
pub const FILE_SAVE: usize = 4;
pub const FILE_SAVE_AS: usize = 5;
pub const FILE_SAVE_VERSION: usize = 6;
/// FILE > Export audio (Ctrl+R; the toolbar's render button) and Export MP3 (Shift+Ctrl+R): the Export form (spec:
/// audio/export.md §2).
pub const FILE_EXPORT: usize = 12;
pub const FILE_EXPORT_MP3: usize = 13;
/// FILE > Export MIDI... (Shift+Ctrl+M; spec: ui/midi-files.md §10.1).
pub const FILE_EXPORT_MIDI: usize = 14;
/// FILE > Export zipped project...: the project and its samples in one .zip (`crate::zipped`).
pub const EXPORT_ZIP_LABEL: &str = "Export zipped project...";
pub const FILE_EXIT: usize = 20;
/// OPTIONS > Theme settings (flat index: header counts).
#[cfg(test)]
pub const OPT_THEME: usize = 5;
/// TOOLS > Set keyboard focus of all plugins to ▸ (`rack::key_focus_items`).
pub const KEY_FOCUS_LABEL: &str = "Set keyboard focus of all plugins to";
/// OPTIONS > Metronome (spec: ui/metronome.md §1).
pub const METRONOME_LABEL: &str = "Metronome";
/// OPTIONS > the record options (spec: ui/recording.md §3).
pub const PRECOUNT_LABEL: &str = "Count-in";
pub const WAIT_LABEL: &str = "Start on input";
pub const BLEND_LABEL: &str = "Blend recorded notes";
pub const LOOP_LABEL: &str = "Loop record";

/// OPTIONS > Auto scrolling (spec: ui/auto-scrolling.md §1).
pub const AUTOSCROLL_LABEL: &str = "Auto scrolling";
/// OPTIONS > Enable groups (spec: ui/enable-groups.md §1).
pub const GROUPS_LABEL: &str = "Grouped clips move together";
/// OPTIONS > Step edit (spec: ui/step-edit.md).
pub const STEP_EDIT_LABEL: &str = "Step edit";
/// OPTIONS ▸ Switches: Multilink to controllers (spec: ui/remote-control.md §4).
pub const MULTILINK_LABEL: &str = "Multi MIDI learn";
/// VIEW > Into workspace: windows partly outside the workspace move fully back in (`App::move_into_workspace`). A plain
/// entry after "Arrange windows" (spec: ui/settings-choices.md "Advanced: Don't limit
/// windows to screen (2026-10-16)").
pub const INTO_WORKSPACE_LABEL: &str = "Into workspace";
pub const ALIGN_LABEL: &str = "Align all channel editors";
/// Index of the OPTIONS menu.
pub const OPTIONS_MENU: usize = 5;
/// OPTIONS > Project info (the toolbar's info button).
pub const OPT_INFO: usize = 9;
/// HELP > About (the toolbar logo, the Help button's right click, the macOS application menu).
pub const HELP_MENU: usize = 7;
pub const HELP_ABOUT: usize = 11;
/// Index of the ADD and TOOLS menus.
pub const ADD_MENU: usize = 2;
pub const TOOLS_MENU: usize = 6;
/// `MenuItem(PATTERNS, PATTERN_PICK + n)` selects pattern `n` (the pattern list column).
pub const PATTERNS: usize = 3;
pub const PATTERN_PICK: usize = 1000;
/// `MenuItem(0, RECENT_PICK + n)` opens recent project `n` (FILE's Recent projects rows, `crate::recent`);
/// `MenuSub(0, RECENT_MORE)` opens their More ▸.
pub const RECENT_PICK: usize = 1000;
pub const RECENT_MORE: usize = RECENT_PICK + crate::recent::KEEP;
pub const VIEW: usize = 4;
pub const EDIT_MENU: usize = 1;

const FILE: &[Item] = &[
    it("New", "").on(),
    it("New from template", "").sub().cmd(MenuCmd::Sub(Sub::Templates)),
    it("Open...", "Ctrl+O").on(),
    SEP,
    it("Save", "Ctrl+S").on(),
    it("Save as...", "Shift+Ctrl+S").on(),
    it("Save new version", "Ctrl+N").on(),
    it("Save to new project folder...", "").on().cmd(MenuCmd::SaveToNewFolder),
    it("Save as template...", "").on().cmd(MenuCmd::SaveAsTemplate),
    it(DELETE_UNUSED_LABEL, "").on().cmd(MenuCmd::DeleteUnused),
    SEP,
    it("Import", "").sub().cmd(MenuCmd::Sub(Sub::Import)),
    it("Export audio...", "Ctrl+R").on(),
    it("Export MP3...", "Shift+Ctrl+R").on(),
    it("Export MIDI...", "Shift+Ctrl+M").on(),
    it("Export all playlist track groups...", "").on().cmd(MenuCmd::ExportGroups),
    it(EXPORT_ZIP_LABEL, "").on().cmd(MenuCmd::ExportZip),
    SEP,
    it("Restore backup...", "").on().cmd(MenuCmd::RestoreBackup),
    SEP,
    it("Exit", "").on(),
];

/// The project's undo history (spec: ui/settings-choices.md "Undo history: the four checks (2026-10-16)"): the first
/// entry names what Ctrl+Z does next, Redo (Ctrl+Alt+Z) is there with Alternate undo mode on and a history to act on
/// (`label_now`, `in_menu`).
const EDIT: &[Item] = &[it("Undo", "Ctrl+Z").cmd(MenuCmd::Undo), it("Redo", "Ctrl+Alt+Z").cmd(MenuCmd::Redo)];

const ADD_PLUGINS: &[Item] = &[
    it("More plugins...", "").on().cmd(MenuCmd::MorePlugins),
    SEP,
    head("Channel"),
    it("Sampler", "").on().cmd(MenuCmd::Sampler),
    it(crate::lemon_midi_out::LEMON_MIDI_OUT, "").on().cmd(MenuCmd::MidiOut),
    head("Misc"),
    it("Audio clip", "").on().cmd(MenuCmd::AudioClip),
    it("Automation clip", "").on().cmd(MenuCmd::AutomationClip),
    it("Layer", "").on().cmd(MenuCmd::Layer),
    SEP,
    // The plugin menus' display mode (spec: ui/plugin-menu.md §2-3; `mark_of` puts the dot).
    it("Categories", "").radio(true).on().cmd(MenuCmd::View(crate::plugin_db::MenuView::Categories)),
    it("Simple", "").radio(false).on().cmd(MenuCmd::View(crate::plugin_db::MenuView::Simple)),
    it("By vendor", "").radio(false).on().cmd(MenuCmd::View(crate::plugin_db::MenuView::Vendor)),
];
const ADD_OTHER: &[Item] = &[
    head("Other"),
    it("Effect", "").sub().cmd(MenuCmd::Sub(Sub::Effect)),
    it("Plugin palette", "F8").on().cmd(MenuCmd::PluginPalette),
    it("Browse plugin library", "").cmd(MenuCmd::Jump(crate::browser::Jump::PluginDb)),
    it("Browse all installed plugins", "").cmd(MenuCmd::Jump(crate::browser::Jump::Installed)),
    it("Browse presets", "").cmd(MenuCmd::Jump(crate::browser::Jump::Presets)),
    SEP,
    it("Rescan plugins (fast)", "").on().cmd(MenuCmd::Rescan),
    it("Manage plugins", "").cmd(MenuCmd::Settings(crate::views::settings::PLUGINS)),
    SEP,
    it("Automation for the most recent parameter", "").cmd(MenuCmd::Params(crate::params::MenuEntry::Automation)),
    SEP,
    it("Pattern", "").on().cmd(MenuCmd::NewPattern),
];

/// The pattern list column is built from the project; this is its placeholder (never drawn).
const PAT_LIST: &[Item] = &[];
const PAT_CMDS: &[Item] = &[
    it("New empty pattern...", "Shift+F4").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::FindFirst)),
    it("Next empty pattern...", "F4").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::FindNext)),
    it("Next empty pattern (unnamed)", "Ctrl+F4").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::FindNextNoName)),
    SEP,
    it("Select in arranger", "").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::SelectInPlaylist)),
    it("Rename and colour...", "F2").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::Rename)),
    it("Change color...", "").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::ChangeColor)),
    it("Random color", "").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::RandomColor)),
    it("Open in project browser", "Shift+Ctrl+P").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::OpenInBrowser)),
    it("Set time signature...", "").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::TimeSignature)),
    it("Transpose...", "").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::Transpose)),
    SEP,
    it("Insert one", "Shift+Ctrl+Ins").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::InsertOne)),
    it("Clone", "Shift+Ctrl+C").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::Clone)),
    it("Delete", "Shift+Ctrl+Del").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::Delete)),
    SEP,
    it("Move up", "Shift+Ctrl+Up").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::MoveUp)),
    it("Move down", "Shift+Ctrl+Down").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::MoveDown)),
    SEP,
    it("Split by instrument", "").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::SplitByChannel)),
    // Spec: ui/pattern-render.md.
    it("Render to audio clip", "").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::QuickRender)),
    it("Render as audio clip...", "").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::RenderAsClip)),
    it("Render and replace...", "").on().cmd(MenuCmd::Pattern(crate::patterns::Cmd::RenderReplace)),
];

const VIEW_ITEMS: &[Item] = &[
    head("Windows"),
    it("Arranger", "F5").on().tick().cmd(MenuCmd::Window(Win::Playlist)),
    it("Piano roll", "F7").on().tick().cmd(MenuCmd::Window(Win::PianoRoll)),
    it("Instrument rack", "F6").on().tick().cmd(MenuCmd::Window(Win::ChannelRack)),
    it("Mixer", "F9").on().tick().cmd(MenuCmd::Window(Win::Mixer)),
    it("Browser", "Alt+F8").on().tick().cmd(MenuCmd::Window(Win::Browser)),
    it("Clip palette", "Ctrl+F8").on().cmd(MenuCmd::ClipPalette),
    it("Plugin palette", "F8").on().cmd(MenuCmd::PluginPalette),
    it("Tap tempo", "Ctrl+F5").tick().cmd(MenuCmd::Window(Win::Tapper)),
    it("Touch controller", "Alt+F7").tick().cmd(MenuCmd::Window(Win::Touch)),
    it("Script output", ""),
    it("Toolbars", "").sub().cmd(MenuCmd::Sub(Sub::Toolbars)),
    it("Plugin performance monitor", "").cmd(MenuCmd::Window(Win::Perf)),
    head("Layout"),
    it("Close all windows", "F12").on().cmd(MenuCmd::CloseAll(crate::app::CloseAll::All)),
    it("Close all plugin windows", "Alt+F12").on().cmd(MenuCmd::CloseAll(crate::app::CloseAll::Plugins)),
    it("Close all unfocused windows", "Ctrl+F12").on().cmd(MenuCmd::CloseAll(crate::app::CloseAll::Unfocused)),
    it(ALIGN_LABEL, "Shift+F12").on().cmd(MenuCmd::AlignEditors),
    it("Arrange windows", "").sub().cmd(MenuCmd::Sub(Sub::Arrange)),
    it(INTO_WORKSPACE_LABEL, "").on().cmd(MenuCmd::IntoWorkspace),
    it("Background", "").sub().cmd(MenuCmd::Sub(Sub::Background)),
    head("Browser"),
    it("Undo history", "").cmd(MenuCmd::Jump(crate::browser::Jump::Section("History"))),
    it("Patterns", "").cmd(MenuCmd::Jump(crate::browser::Jump::Section("Patterns"))),
    it("Instruments in use", "").cmd(MenuCmd::Jump(crate::browser::Jump::Section("Generators"))),
    it("Effects in use", "").cmd(MenuCmd::Jump(crate::browser::Jump::Section("Effects"))),
    it("Remote control", "").cmd(MenuCmd::Jump(crate::browser::Jump::Section(crate::views::browser::REMOTE_CONTROL))),
    it("Plugin library", "Shift+F8").cmd(MenuCmd::Jump(crate::browser::Jump::PluginDb)),
];

const OPTIONS: &[Item] = &[
    head("System"),
    it("MIDI settings", "F10").cmd(MenuCmd::Settings(crate::views::settings::MIDI)),
    it("Audio settings", "").cmd(MenuCmd::Settings(crate::views::settings::AUDIO)),
    it("General settings", "").cmd(MenuCmd::Settings(crate::views::settings::GENERAL)),
    it("File settings", "").cmd(MenuCmd::Settings(crate::views::settings::FILE)),
    it("Theme settings", "").cmd(MenuCmd::Settings(crate::views::settings::THEME)),
    it("Manage plugins", "").cmd(MenuCmd::Settings(crate::views::settings::PLUGINS)),
    head("Project"),
    it("Project general settings", "").cmd(MenuCmd::Settings(crate::views::settings::PROJECT)),
    it("Project info", "F11").cmd(MenuCmd::Settings(crate::views::settings::INFO)),
    head("Info"),
    it("Debugging log", "").cmd(MenuCmd::Settings(crate::views::settings::DEBUG)),
    head("MIDI"),
    it("Enable MIDI remote control", "").on().tick().cmd(MenuCmd::Midi(crate::midi_cfg::Switch::Remote)),
    it("Enable MIDI output", "").on().tick().cmd(MenuCmd::Midi(crate::midi_cfg::Switch::Output)),
    it("Enable MIDI master sync", "").on().tick().cmd(MenuCmd::Midi(crate::midi_cfg::Switch::MasterSync)),
    head("Switches"),
    it("Computer MIDI keyboard", "Ctrl+T").on().tick().cmd(MenuCmd::Typing),
    it(METRONOME_LABEL, "Ctrl+M").on().tick().cmd(MenuCmd::Metronome),
    it(PRECOUNT_LABEL, "Ctrl+P").on().tick().cmd(MenuCmd::Record(crate::record::Opt::Precount)),
    it(WAIT_LABEL, "Ctrl+I").on().tick().cmd(MenuCmd::Record(crate::record::Opt::Wait)),
    it(BLEND_LABEL, "Ctrl+B").on().tick().cmd(MenuCmd::Record(crate::record::Opt::Blend)),
    it(STEP_EDIT_LABEL, "Ctrl+E").on().tick().cmd(MenuCmd::StepEdit),
    it(LOOP_LABEL, "").on().tick().cmd(MenuCmd::Record(crate::record::Opt::Loop)),
    it(AUTOSCROLL_LABEL, "").on().tick().cmd(MenuCmd::Autoscroll),
    it(GROUPS_LABEL, "Shift+Alt+G").on().tick().cmd(MenuCmd::Groups),
    it(MULTILINK_LABEL, "Ctrl+J").on().tick().cmd(MenuCmd::Multilink),
];

const TOOLS_A: &[Item] = &[
    it("Browser find...", "Ctrl+F").cmd(MenuCmd::Jump(crate::browser::Jump::Find)),
    it(ONE_CLICK_LABEL, "").sub().cmd(MenuCmd::Sub(Sub::OneClick)),
    it("Chord progression tool...", "").on().cmd(MenuCmd::Chords),
    it("Control builder", ""),
    head("Clipboard"),
    it(SAVE_AUDIO_CLIP_LABEL, "").on().cmd(MenuCmd::SaveAudioClip),
    it(SAVE_MIDI_CLIP_LABEL, "").on().cmd(MenuCmd::SaveMidiClip),
    head("MIDI capture"),
    it(DUMP_LOG_LABEL, "").sub().cmd(MenuCmd::Sub(Sub::DumpLog)),
    it(CLEAR_LOG_LABEL, "").on().cmd(MenuCmd::ClearLog),
    head(LOGGER_HEAD),
    it(LOGGER_ON_LABEL, "").on().tick().cmd(MenuCmd::AudioLog),
    it(LOGGER_SETTINGS_LABEL, "").sub().cmd(MenuCmd::Sub(Sub::AudioLog)),
    it(LOGGER_DUMP_LABEL, "").on().cmd(MenuCmd::DumpAudioLog),
    head("Recent parameters"),
    it("Most recent", "").sub().cmd(MenuCmd::Params(crate::params::MenuEntry::Last)),
    it("Second most recent", "").sub().cmd(MenuCmd::Params(crate::params::MenuEntry::NextToLast)),
];
const TOOLS_B: &[Item] = &[
    head("Project clean-up"),
    it("Stop sound", "Ctrl+H").on().cmd(MenuCmd::StopSound),
    it("Cancel recording", "").on().cmd(MenuCmd::CancelRecording),
    SEP,
    it("Set up for live performance", "").on().cmd(MenuCmd::PrepPerformance),
    it(crate::lemon_midi_out::PREP_LABEL, "").on().cmd(MenuCmd::PrepMidiExport),
    it("Select unused instruments", "").on().cmd(MenuCmd::SelectUnused),
    it("Remove unused audio clips", "").on().cmd(MenuCmd::PurgeClips),
    it(crate::mixer::AUTO_BYPASS_ALL_LABEL, "").on().cmd(MenuCmd::AutoBypassAll),
    it(CLIPS_ALL_LABEL, "").sub().cmd(MenuCmd::Sub(Sub::ClipsAll)),
    it(CLIPS_SEL_LABEL, "").sub().cmd(MenuCmd::Sub(Sub::ClipsSel)),
    it("Lock all tracks to their clips", "").on().cmd(MenuCmd::LockClips(true)),
    it("Unlock all tracks from their clips", "").on().cmd(MenuCmd::LockClips(false)),
    it("Reset empty tracks", "").on().cmd(MenuCmd::ResetEmptyTracks),
    it(REMOVE_TESLAS_LABEL, "").on().cmd(MenuCmd::RemoveTeslas),
    it(DELETE_UNUSED_LABEL, "").on().cmd(MenuCmd::DeleteUnused),
    it(EDITORS_LABEL, "").sub().cmd(MenuCmd::Sub(Sub::Editors)),
    it(KEY_FOCUS_LABEL, "").sub().cmd(MenuCmd::Sub(Sub::KeyFocus)),
    it(DECLICK_LABEL, "").sub().cmd(MenuCmd::Sub(Sub::Declick)),
];

const HELP: &[Item] = &[
    it("Help index", "").on().cmd(MenuCmd::Web(crate::help_links::HELP_INDEX_URL)),
    it("Tutorials", "").sub().cmd(MenuCmd::Sub(Sub::Tutorials)),
    it("Keyboard shortcuts", "").on().cmd(MenuCmd::Web(crate::help_links::SHORTCUTS_URL)),
    head("Support"),
    it("Troubleshooting", "").on().cmd(MenuCmd::Web(crate::help_links::TROUBLESHOOTING_URL)),
    it("Report a bug", "").on().cmd(MenuCmd::Web(crate::help_links::REPORT_BUG_URL)),
    it("Diagnostics", "").on().cmd(MenuCmd::Diagnostics),
    it("What's new", "").on().cmd(MenuCmd::Web(crate::help_links::WHATS_NEW_URL)),
    it("Check for updates", "").on().cmd(MenuCmd::CheckUpdates),
    SEP,
    it("Lemon Studio website", "").on().cmd(MenuCmd::Web(crate::help_links::WEBSITE_URL)),
    it("About...", "").cmd(MenuCmd::Settings(crate::views::settings::ABOUT)),
];

pub const MENUS: &[Menu] = &[
    Menu { title: "FILE", cols: &[(216.0, FILE)] },
    Menu { title: "EDIT", cols: &[(121.0, EDIT)] },
    Menu { title: "ADD", cols: &[(176.0, ADD_PLUGINS), (239.0, ADD_OTHER)] },
    Menu { title: "PATTERNS", cols: &[(80.0, PAT_LIST), (243.0, PAT_CMDS)] },
    Menu { title: "VIEW", cols: &[(244.0, VIEW_ITEMS)] },
    Menu { title: "OPTIONS", cols: &[(217.0, OPTIONS)] },
    Menu { title: "TOOLS", cols: &[(212.0, TOOLS_A), (247.0, TOOLS_B)] },
    Menu { title: "HELP", cols: &[(207.0, HELP)] },
];

/// Flat item `i` of `menu` (columns in order; the pattern list column has no items).
pub fn item_at(menu: usize, i: usize) -> Option<&'static Item> {
    MENUS.get(menu)?.cols.iter().flat_map(|(_, items)| items.iter()).nth(i)
}

/// Menu bar font: Cuprum 18 px condensed (spec §3).
pub const BAR_FONT: Font = Font::condensed(18, 6);

/// Menu bar item layout: (x0, x1, average character width of the font). Left edges are the measured word
/// starts. The words are as wide as the font makes them; where a text engine sets them wider than the slots
/// were measured for, all eight are condensed one step further so that no word runs into the next.
///
/// In another language than English (`os_lang`) the titles are other words, mostly longer: they are set one after the
/// other from the left, a gap between them, condensed until they fit in the menu bar's panel.
pub fn bar_layout(c: &mut os_ui::Canvas) -> [(f32, f32, f32); 8] {
    const X: [f32; 8] = [8.0, 35.0, 61.0, 88.0, 143.0, 176.0, 226.0, 266.0];
    const END: f32 = 300.0;
    let mut out = [(0.0, 0.0, 6.0); 8];
    if !os_lang::current().is_english() {
        // The panel's right edge (`toolbar::menu_bar`), less the hover's margin.
        const ROOM: f32 = 292.0;
        const GAP: f32 = 8.0;
        for width in [BAR_FONT.width, 5, 4, 3] {
            let f = Font::condensed(BAR_FONT.size, width);
            let mut x = X[0];
            for (i, m) in MENUS.iter().enumerate() {
                let w = c.text_width(f, os_lang::t(m.title));
                out[i] = (x, x + w, f32::from(width));
                x += w + GAP;
            }
            if x - GAP <= ROOM {
                break;
            }
        }
        return out;
    }
    for width in [BAR_FONT.width, 5, 4] {
        let f = Font::condensed(BAR_FONT.size, width);
        let mut fits = true;
        for (i, m) in MENUS.iter().enumerate() {
            let x1 = X[i] + c.text_width(f, m.title);
            fits &= x1 + 4.0 <= X.get(i + 1).copied().unwrap_or(END);
            out[i] = (X[i], x1, f32::from(width));
        }
        if fits {
            break;
        }
    }
    out
}


/// Whether an entry does something in this build: its static flag, or one of the label-dispatched commands
/// `App::menu_item` handles (settings tabs, pattern commands, window toggles, plugin picker, undo, the ways into the
/// browser), or a ▸ entry whose submenu is built.
pub fn works(menu: usize, item: &Item) -> bool {
    item.works
        || opens_sub(menu, item)
        || match item.cmd {
            MenuCmd::Settings(_) | MenuCmd::Pattern(_) | MenuCmd::Window(_) | MenuCmd::PluginPalette | MenuCmd::ClipPalette | MenuCmd::Undo | MenuCmd::Redo | MenuCmd::Params(_) => true,
            MenuCmd::Jump(j) => j.available(),
            _ => false,
        }
}

/// An entry's text now, in the interface's language (`os_lang`): FILE's first item names the Default template, "New
/// (<name>)" (spec: ui/settings-choices.md "Miscellaneous: seven more checks, Default template and Startup project").
/// What the entry does is read from the entry, never from this text.
pub fn label_of(menu: usize, item: &Item) -> std::borrow::Cow<'static, str> {
    match (menu, item.label) {
        (0, "New") => os_lang::tr!("New ({})", crate::templates::name()).into(),
        (_, l) => os_lang::t(l).into(),
    }
}

/// The key shown beside `item`: the browser's and the pickers' follow General ▸ Input ▸ Manage shortcuts
/// (`crate::shortcuts::menu_key`).
pub fn shortcut_now(item: &Item) -> &'static str {
    crate::shortcuts::menu_key(item.label, item.shortcut)
}

/// `label_of` for the project as it is now: EDIT's entries name the step they act on, "Undo step seq edit" (spec:
/// ui/settings-choices.md "Undo history: the four checks (2026-10-16)").
pub fn label_now(s: &State, menu: usize, item: &Item) -> std::borrow::Cow<'static, str> {
    match (menu, item.label) {
        (EDIT_MENU, "Undo") => os_lang::owned(&crate::history::edit_label(&s.session, false)).into(),
        (EDIT_MENU, "Redo") => os_lang::owned(&crate::history::edit_label(&s.session, true)).into(),
        (TOOLS_MENU, LOGGER_HEAD) => os_lang::tr!("{} (memory used: {}MB)", os_lang::t(LOGGER_HEAD), crate::audio_log::memory_mb()).into(),
        _ => label_of(menu, item),
    }
}

/// Whether an entry is in its menu now: EDIT's Redo only with Alternate undo mode on and a history to act on (spec:
/// ui/menus.md "EDIT": only Undo while the history is empty).
pub fn in_menu(s: &State, menu: usize, item: &Item) -> bool {
    !(menu == EDIT_MENU && item.label == "Redo") || crate::history::redo_shown(&s.session)
}

/// Whether an entry can be chosen now: it works (`works`), EDIT's have a step to act on, the project file rows
/// that need a saved project have one (`needs_file`), Save MIDI clipboard to browser has notes to save and Save audio
/// clipboard to browser audio.
pub fn active(s: &State, menu: usize, item: &Item) -> bool {
    works(menu, item)
        && (menu != EDIT_MENU || crate::history::edit_enabled(&s.session, item.label == "Redo"))
        && (s.session.path.is_some() || !needs_file(menu, item.label))
        && (!matches!(item.cmd, MenuCmd::SaveMidiClip) || !s.piano.clipboard.is_empty())
        && (!matches!(item.cmd, MenuCmd::SaveAudioClip) || crate::audio_clipboard::has_audio())
}

/// TOOLS ▸ Save MIDI clipboard to browser (`App::save_midi_clipboard`).
pub const SAVE_MIDI_CLIP_LABEL: &str = "Save MIDI clipboard to browser";
/// TOOLS ▸ Save audio clipboard to browser (`App::save_audio_clipboard`).
pub const SAVE_AUDIO_CLIP_LABEL: &str = "Save audio clipboard to browser";

/// FILE / TOOLS ▸ Delete unused files and save project.
pub const DELETE_UNUSED_LABEL: &str = "Clean up and save";

/// The rows greyed out for a project that was never saved (spec: ui/menu-submenus.md §1): Save to new project
/// folder..., Delete unused files and save project, and Revert to last backup (Lemon Studio rule: a project never
/// saved has no backups of its own; "untitled" ones may be any other's).
pub fn needs_file(menu: usize, label: &str) -> bool {
    match menu {
        0 => matches!(label, "Save to new project folder..." | DELETE_UNUSED_LABEL | "Restore backup..."),
        TOOLS_MENU => label == DELETE_UNUSED_LABEL,
        _ => false,
    }
}

fn item_action(menu: usize, i: usize, item: &Item) -> Action {
    if let MenuCmd::Window(w) = item.cmd {
        return Action::ToggleWin(w);
    }
    if opens_sub(menu, item) {
        return Action::MenuSub(menu, i);
    }
    Action::MenuItem(menu, i)
}

/// A ▸ entry whose submenu the dropdown opens (`submenu`). Last tweaked ▸ and Next to last tweaked ▸ open theirs at the
/// mouse from `App::menu_item` instead (`MenuCmd::Params`).
fn opens_sub(_menu: usize, item: &Item) -> bool {
    item.sub && sub_items(item.cmd).is_some()
}

/// TOOLS > Switch all plugin editors to ▸ and Change declicking for selected channels to ▸, also in the channel rack's
/// options menu (spec: ui/channel-rack.md §17).
pub const ONE_CLICK_LABEL: &str = "Quick record";
/// TOOLS > Macros: every Tesla in the mixer goes, after a question (FL: Remove all Edison instances; spec:
/// plugins/tesla/README.md "Recording into Tesla from Lemon Studio").
pub const REMOVE_TESLAS_LABEL: &str = "Remove all audio editor instances";
pub const DUMP_LOG_LABEL: &str = "Capture MIDI into pattern";
pub const CLEAR_LOG_LABEL: &str = "Clear log";
/// TOOLS > Retro audio capture (spec: ui/audio-logger.md); its header shows the memory the capture takes.
pub const LOGGER_HEAD: &str = "Retro audio capture";
pub const LOGGER_ON_LABEL: &str = "Enabled";
pub const LOGGER_SETTINGS_LABEL: &str = "Settings";
pub const LOGGER_DUMP_LABEL: &str = "Open capture in audio editor";
pub const EDITORS_LABEL: &str = "Set all plugin windows to";
pub const DECLICK_LABEL: &str = "Change click removal of selected channels to";
/// TOOLS > Switch all / selected audio clip channels to ▸, also in the channel rack's options menu (spec:
/// ui/channel-switches.md §1).
pub const CLIPS_ALL_LABEL: &str = "Set all audio clip channels to";
pub const CLIPS_SEL_LABEL: &str = "Switch selected audio clip channels to";

/// What fills the submenu of ▸ entry `label` of `menu`: the app's own popup items, as the same submenu shows them
/// elsewhere (the channel rack's options menu, the plugin menus). `None` while it is not built: the entry stays greyed
/// out. The dropdown opens it to the right of the row (`App::open_menu_sub`).
pub fn sub_items(cmd: MenuCmd) -> Option<fn(&State) -> Vec<crate::playlist::PItem>> {
    let MenuCmd::Sub(sub) = cmd else { return None };
    Some(match sub {
        // spec: ui/midi-files.md §1: FL's Import holds only MIDI file...
        Sub::Import => |_| vec![crate::playlist::PItem::new("MIDI file...", crate::playlist::Cmd::MidiImport(false))],
        // spec: ui/project-templates.md
        Sub::Templates => crate::project_files_ui::template_items,
        // spec: ui/plugin-menu.md §1: the effects, a pick into the selected mixer track's first empty slot as from F8.
        Sub::Effect => |s| crate::plugin_menu::items(s, crate::plugin_menu::Target::Fx(None), true),
        Sub::Editors => |_| crate::rack::editor_items(),
        // spec: ui/channel-switches.md §3, §6
        Sub::KeyFocus => |_| crate::rack::key_focus_items(),
        // spec: ui/one-click-recording.md §2
        Sub::OneClick => crate::one_click_ui::items,
        // spec: ui/recording.md §6
        Sub::DumpLog => crate::score_log_ui::items,
        Sub::AudioLog => crate::audio_log_ui::items,
        Sub::Declick => crate::rack::declick_items,
        Sub::ClipsAll => |_| crate::rack::stretch_items(true),
        Sub::ClipsSel => |_| crate::rack::stretch_items(false),
        // spec: ui/toolbar-menu.md §8
        Sub::Toolbars => toolbar_items,
        // spec: ui/menu-submenus.md §2
        Sub::Arrange => crate::arrange::items,
        // spec: ui/menu-submenus.md §3
        Sub::Background => crate::wallpaper::items,
        // spec: ui/menus.md "HELP"
        Sub::Tutorials => |_| crate::help_links::tutorial_items(),
    })
}

/// The submenu of ▸ entry `label` of `menu` (`sub_items`; a test's or another view's way to it by name).
pub fn submenu(menu: usize, label: &str) -> Option<fn(&State) -> Vec<crate::playlist::PItem>> {
    MENUS.get(menu)?.cols.iter().flat_map(|(_, items)| items.iter()).find(|it| it.label == label).and_then(|it| sub_items(it.cmd))
}

/// The submenu that row `i` of `menu`'s dropdown opens: a ▸ entry's (`submenu`), or FILE's More ▸ with the older recent
/// projects.
pub fn sub_at(menu: usize, i: usize) -> Option<fn(&State) -> Vec<crate::playlist::PItem>> {
    if (menu, i) == (0, RECENT_MORE) {
        return Some(crate::recent::more_items);
    }
    item_at(menu, i).and_then(|it| sub_items(it.cmd))
}

/// A row of FILE's Recent projects section (spec: ui/recent-projects.md §2): the heading, a project with its key, More ▸.
#[derive(Debug, Clone, PartialEq)]
enum Recent {
    Head,
    Project(usize, std::path::PathBuf),
    More,
}

/// FILE's Recent projects section: nothing while the list is empty, else the heading, the ten newest, and More ▸ when
/// there are older ones.
fn recent_rows() -> Vec<Recent> {
    let list = crate::recent::list();
    if list.is_empty() {
        return Vec::new();
    }
    let mut rows = vec![Recent::Head];
    rows.extend(list.iter().take(crate::recent::SHOWN).cloned().enumerate().map(|(n, p)| Recent::Project(n, p)));
    if list.len() > crate::recent::SHOWN {
        rows.push(Recent::More);
    }
    rows
}

/// Whether FILE's Recent projects section goes before item `i` of `items`: the separator over Revert to last backup,
/// so it follows the exports as in FL.
fn recent_before(menu: usize, items: &[Item], i: usize) -> bool {
    menu == 0 && items.get(i + 1).is_some_and(|n| n.cmd == MenuCmd::RestoreBackup)
}


/// An entry's tick or radio state now: window entries follow their window (the browser its panel), the typing keyboard
/// switch its toggle, ADD's display modes the plugin menus' mode; other ticks are drawn unticked.
fn mark_of(s: &State, _menu: usize, item: &Item) -> Mark {
    let on = match (item.mark, item.cmd) {
        (Mark::Radio(_), MenuCmd::View(v)) => return Mark::Radio(s.plugdb.prefs.menu_view == v),
        (Mark::Check(_), cmd) => match cmd {
            // The browser is a panel of its own, shown by its own switch.
            MenuCmd::Window(Win::Browser) => s.show_browser,
            MenuCmd::Window(w) => s.shown(w),
            MenuCmd::Typing => s.toggles.contains(&"typing"),
            MenuCmd::Metronome => crate::metronome::on(),
            MenuCmd::Record(o) => o.on(&s.session.settings),
            MenuCmd::Autoscroll => crate::autoscroll::on(),
            MenuCmd::Groups => crate::enable_groups::on(),
            MenuCmd::StepEdit => crate::step_edit::on(&s.session.settings),
            MenuCmd::Multilink => s.multilink.on,
            MenuCmd::Midi(sw) => sw.on(&s.session.settings),
            MenuCmd::AudioLog => crate::audio_log::enabled(&s.session.settings),
            _ => false,
        },
        (mk, _) => return mk,
    };
    Mark::Check(on)
}

// ---------------------------------------------------------------------------------------------------------------
// The menus as a native menu bar shows them (macOS): the same entries and what they do, built from `MENUS` and the
// project as the dropdown is, so the two never differ (but for the ▸ entries: no native submenus yet).

/// One row of a menu in the native menu bar.
#[derive(Clone, PartialEq)]
pub struct BarRow {
    pub kind: Kind,
    pub label: String,
    /// As written in `MENUS` ("Shift+Ctrl+S").
    pub shortcut: &'static str,
    pub enabled: bool,
    pub mark: Mark,
    /// What choosing it does (`pick`): menu and flat item index (`PATTERN_PICK + n` for pattern `n`).
    pub pick: Option<(usize, usize)>,
}

/// A menu of the native menu bar: its title ("File") and rows; columns follow one another, a separator between them.
#[derive(Clone, PartialEq)]
pub struct BarMenu {
    pub title: String,
    pub rows: Vec<BarRow>,
}

/// The menu bar for the project and windows as they are now.
pub fn bar_model(s: &State) -> Vec<BarMenu> {
    MENUS
        .iter()
        .enumerate()
        .map(|(mi, m)| {
            let mut rows = Vec::new();
            let mut flat = 0usize;
            for (ci, (_, items)) in m.cols.iter().enumerate() {
                if ci > 0 && !rows.is_empty() {
                    rows.push(BarRow { kind: Kind::Sep, label: String::new(), shortcut: "", enabled: false, mark: Mark::None, pick: None });
                }
                if mi == PATTERNS && ci == 0 {
                    for n in crate::patterns::listed(s) {
                        let mark = Mark::Radio(n == s.pattern());
                        rows.push(BarRow { kind: Kind::Item, label: crate::patterns::name_of(&s.session, n), shortcut: "", enabled: true, mark, pick: Some((mi, PATTERN_PICK + n as usize)) });
                    }
                }
                for (i, item) in items.iter().enumerate() {
                    if recent_before(mi, items, i) {
                        rows.extend(recent_rows().into_iter().map(|r| match r {
                            Recent::Head => BarRow { kind: Kind::Head, label: os_lang::owned(crate::recent::HEADING), shortcut: "", enabled: false, mark: Mark::None, pick: None },
                            Recent::Project(n, p) => {
                                let pick = Some((mi, RECENT_PICK + n));
                                BarRow { kind: Kind::Item, label: crate::recent::label(&p), shortcut: crate::recent::KEYS[n], enabled: true, mark: Mark::None, pick }
                            }
                            // Native submenus are not built yet.
                            Recent::More => BarRow { kind: Kind::Item, label: os_lang::owned(crate::recent::MORE), shortcut: "", enabled: false, mark: Mark::None, pick: None },
                        }));
                    }
                    if !in_menu(s, mi, item) {
                        flat += 1;
                        continue;
                    }
                    // Native submenus are not built yet: a ▸ entry the dropdown opens stays greyed out there.
                    let enabled = item.kind == Kind::Item && active(s, mi, item) && !opens_sub(mi, item);
                    let pick = enabled.then_some((mi, flat));
                    rows.push(BarRow { kind: item.kind, label: label_now(s, mi, item).into_owned(), shortcut: shortcut_now(item), enabled, mark: mark_of(s, mi, item), pick });
                    flat += 1;
                }
            }
            BarMenu { title: bar_title(os_lang::t(m.title)), rows }
        })
        .collect()
}

/// A menu's title as a native menu bar writes it: "FILE" is "File", "AÑADIR" "Añadir".
pub fn bar_title(title: &str) -> String {
    let mut chars = title.chars();
    chars.next().into_iter().chain(chars.flat_map(char::to_lowercase)).collect()
}

/// What choosing the menu bar row `pick` (`BarRow::pick`) does: what the same row of the dropdown does.
pub fn pick(menu: usize, i: usize) -> Action {
    match item_at(menu, i) {
        Some(item) if i < PATTERN_PICK => item_action(menu, i, item),
        _ => Action::MenuItem(menu, i),
    }
}

// Row heights follow the display scale like FL's popup menus (spec: ui/ui-scaling.md §2).
fn row_h(m: &os_ui::kit::menu::Metrics, it: &Item) -> f32 {
    match it.kind {
        Kind::Item => m.row,
        Kind::Head => m.head,
        Kind::Sep => m.sep,
    }
}

/// Paints menu `menu`'s dropdown under its title. `k`: the canvas is at the Pop-ups scaling, a window position `x` is
/// `x / k` (see `Ui::scaled`).
pub fn paint_dropdown(ui: &mut Ui, s: &State, menu: usize, k: f32) {
    let Some(m) = MENUS.get(menu) else { return };
    let x0 = bar_layout(ui.c)[menu].0;
    let t = ui.t;
    let mt = os_ui::kit::menu::metrics(ui.c.scale);
    let (row, border) = (mt.row, mt.border);

    // Pattern list column: one row per project pattern (spec: ui/menus.md, PATTERNS).
    // spec: ui/pattern-menu.md §2: only used patterns, the column as wide as the longest name.
    let pats: Vec<(u16, String)> = if menu == PATTERNS {
        crate::patterns::listed(s).into_iter().map(|n| (n, crate::patterns::name_of(&s.session, n))).collect()
    } else {
        Vec::new()
    };
    let list_w = pats.iter().map(|(_, n)| ui.c.text_width(Font::new(14), n) + 28.0).fold(80.0f32, f32::max).ceil();
    // FILE's Recent projects section (spec: ui/recent-projects.md §2).
    let recent = if menu == 0 { recent_rows() } else { Vec::new() };
    let recent_h: f32 = recent.iter().map(|r| if *r == Recent::Head { mt.head } else { row }).sum();
    let has_recent = |items: &[Item]| (0..items.len()).any(|i| recent_before(menu, items, i));
    // A column is FL's width, or wider when an entry needs it in this font: its label, then its shortcut or its ▸
    // (EDIT grows with the step its entries name, "Undo piano roll delete note  Ctrl+Z").
    let mut col_ws = Vec::with_capacity(m.cols.len());
    for (ci, (w, items)) in m.cols.iter().enumerate() {
        if menu == PATTERNS && ci == 0 {
            col_ws.push(list_w);
            continue;
        }
        let f = Font::new(14);
        let mut need = *w;
        for it in items.iter().filter(|it| matches!(it.kind, Kind::Item) && in_menu(s, menu, it)) {
            let key = if it.shortcut.is_empty() { 0.0 } else { ui.c.text_width(f.italic(), shortcut_now(it)) + 16.0 };
            need = need.max(20.0 + ui.c.text_width(f, &label_now(s, menu, it)) + key + if it.sub { 18.0 } else { 8.0 });
        }
        if has_recent(items) {
            for r in recent.iter().filter(|r| **r != Recent::Head) {
                let (label, key, sub) = recent_text(r);
                let key = if key.is_empty() { 0.0 } else { ui.c.text_width(f.italic(), key) + 16.0 };
                need = need.max(20.0 + ui.c.text_width(f, &label) + key + if sub { 18.0 } else { 8.0 });
            }
        }
        col_ws.push(need.ceil());
    }

    let width: f32 = col_ws.iter().sum::<f32>() + border * 2.0;
    let col_h = |items: &[Item]| items.iter().filter(|it| in_menu(s, menu, it)).map(|it| row_h(&mt, it)).sum::<f32>();
    let body_h = m
        .cols
        .iter()
        .enumerate()
        .map(|(ci, (_, items))| match (menu == PATTERNS && ci == 0, has_recent(items)) {
            (true, _) => pats.len() as f32 * row,
            (false, true) => col_h(items) + recent_h,
            (false, false) => col_h(items),
        })
        .fold(0.0, f32::max);
    // Under its title in the menu bar, wherever the toolbar's layout puts it, at Toolbars scaling (`super::band_rect`;
    // spec: ui/ui-scaling.md §1, ui/toolbar-menu.md §8).
    let (ax, ay) = match (menu == PATTERNS, s.pat_ui.menu_at) {
        (true, Some(at)) => at,
        _ => {
            let at = super::band_rect(s, Rect::new(x0 - 4.0, 78.0, 0.0, 0.0));
            (at.x, at.y)
        }
    };
    let r = Rect::new((ax / k).min(s.screen.0 / k - width).max(0.0), ay / k, width, body_h + border * 2.0);
    let away = !r.contains(ui.mouse.0, ui.mouse.1);
    // It drops from its title (spec: ui/animations.md §4.2).
    use crate::motion::Slot;
    let key = crate::motion::key((menu, ax.to_bits(), ay.to_bits()));
    let mut draw = s.motion.borrow_mut().menu_begin(ui.c, Slot::Dropdown, key, r, (r.x, r.y), k);
    let behind = s.menu_sub.is_some() && s.playlist.popup.is_some();
    s.motion.borrow_mut().menu_behind(ui.c, &mut draw, Slot::Dropdown, behind, r, k);
    s.motion.borrow_mut().captions_live(Slot::Dropdown, r, k);
    // Lemon (spec: ui/lemon-design.md §9): a rounded panel, rounded row highlights.
    let lemon = super::lemon(ui);
    super::playlist::menu_panel(ui, r, &mt);
    ui.hit(r, Action::Swallow, "");
    let font = Font::new(14);
    // Text sits where it does at 100 %, moved by half of what the row lost.
    let dy = (row - os_ui::kit::menu::ROW) / 2.0;
    // The ▸ entry whose submenu is open stays lit, as in the app's popups.
    let open = s.menu_sub.filter(|_| s.playlist.popup.is_some());
    let rows = |ui: &mut Ui, lit: &mut Lit| {
        let mut cx = r.x + border;
        let mut flat = 0usize;
        for (ci, (_, items)) in m.cols.iter().enumerate() {
            let cw = &col_ws[ci];
            let col = Rect::new(cx, r.y + border, *cw, body_h);
            if ci > 0 {
                ui.c.fill_rect(Rect::new(cx - 1.0, col.y, 1.0, body_h), t.menu_pop_head);
            }
            let mut y = col.y;
            if menu == PATTERNS && ci == 0 {
                for (n, name) in &pats {
                    let rr = Rect::new(col.x, y, col.w, row);
                    let hov = ui.hit(rr, Action::MenuItem(menu, PATTERN_PICK + *n as usize), "Select pattern");
                    ui.menu_row(crate::app::MENU_DROPDOWN);
                    let on = hov || (*n == s.pattern() && away);
                    if hov && lit.glide {
                        lit.hot = Some(rr);
                    } else if on && lemon {
                        os_ui::kit::row_highlight(ui.c, t, rr);
                    } else if on {
                        ui.c.fill_rect(rr, ui.t.s(0x03080c));
                    }
                    let col = if *n == s.pattern() { t.glyph } else { t.menu_pop_text };
                    let dx = if on { 22.0 } else { 20.0 };
                    ui.c.text_clip(font, rr.x + dx, rr.y + 2.0 + dy, rr.w - dx - 4.0, col, name);
                    y += row;
                }
            }
            for (i, item) in items.iter().enumerate() {
                if recent_before(menu, items, i) {
                    y = paint_recent(ui, s, &recent, Rect::new(col.x, y, col.w, 0.0), open, lit);
                }
                if !in_menu(s, menu, item) {
                    flat += 1;
                    continue;
                }
                let h = row_h(&mt, item);
                let rr = Rect::new(col.x, y, col.w, h);
                match item.kind {
                    Kind::Sep => ui.c.fill_rect(Rect::new(col.x, y + mt.sep_line, col.w, mt.line), t.menu_pop_head),
                    Kind::Head => head_row(ui, rr, &label_now(s, menu, item)),
                    Kind::Item => {
                        let ok = active(s, menu, item);
                        // Greyed-out entries never light up; they only say they are not available yet (EDIT's without a
                        // step to act on say nothing).
                        if ok {
                            let hov = ui.hit(rr, item_action(menu, flat, item), item.label);
                            ui.menu_row(crate::app::MENU_DROPDOWN);
                            lit.row(ui, rr, hov, open == Some(flat));
                        } else if !works(menu, item) {
                            ui.off(rr, item.label);
                        }
                        let mark = mark_of(s, menu, item);
                        let (mx, my) = (rr.x + 10.0, rr.y + row / 2.0);
                        match mark {
                            Mark::Check(true) => {
                                ui.c.line(mx - 4.0, my, mx - 1.0, my + 3.0, 1.5, t.menu_pop_text);
                                ui.c.line(mx - 1.0, my + 3.0, mx + 4.0, my - 3.0, 1.5, t.menu_pop_text);
                            }
                            Mark::Radio(on) => {
                                if on {
                                    ui.c.fill_circle(mx, my, 3.0, t.menu_pop_text);
                                } else {
                                    ui.c.stroke_circle(mx, my, 3.5, 1.0, t.menu_pop_dim);
                                }
                            }
                            _ => {}
                        }
                        let key = if item.shortcut.is_empty() { "" } else { shortcut_now(item) };
                        let caption = s.motion.borrow().caption(Slot::Dropdown, lit.next());
                        row_text(ui, rr, &label_now(s, menu, item), key, item.sub, ok, caption);
                    }
                }
                flat += 1;
                y += h;
            }
            cx += cw;
        }
    };
    // From Polished up the highlight bar glides from row to row under the rows' text, so it is painted before them. Text
    // only blends over what is already there; going through the rows once without painting says where the bar goes.
    let glide = crate::motion::glides();
    if glide {
        let mut dry = Lit { glide, hot: None, shown: 0 };
        ui.dry(|ui| rows(ui, &mut dry));
        let up = Rect::new(r.x * k, r.y * k, r.w * k, r.h * k);
        if let Some(b) = s.motion.borrow_mut().glide(Slot::Dropdown, key, dry.hot, up) {
            light(ui, b);
        }
    }
    rows(ui, &mut Lit { glide, hot: None, shown: 0 });
    crate::motion::Motion::menu_end(ui.c, draw);
}

/// The dropdown's highlight: the row under the mouse goes to the gliding bar (`glide`), or is lit where it is.
struct Lit {
    glide: bool,
    hot: Option<Rect>,
    /// The captions drawn so far, for their entrance (`Motion::caption`).
    shown: usize,
}

impl Lit {
    /// The next caption's place in the order.
    fn next(&mut self) -> usize {
        self.shown += 1;
        self.shown - 1
    }

    /// Row `rr`, under the mouse (`hov`) or lit anyway (`stays`: its submenu is open).
    fn row(&mut self, ui: &mut Ui, rr: Rect, hov: bool, stays: bool) {
        if hov && self.glide {
            self.hot = Some(rr);
        } else if hov || stays {
            light(ui, rr);
        }
    }
}

/// A heading row: its band and small text.
fn head_row(ui: &mut Ui, rr: Rect, label: &str) {
    let t = ui.t;
    if super::lemon(ui) {
        ui.c.fill_rrect(Rect::new(rr.x + 3.0, rr.y + 1.0, rr.w - 6.0, rr.h - 2.0), 4.0f32.min(rr.h / 2.0 - 1.0).max(0.0), t.menu_pop_head);
    } else {
        ui.c.fill_rect(rr, t.menu_pop_head);
    }
    ui.c.text(Font::new(12), rr.x + 4.0, rr.y + 1.0 + (rr.h - os_ui::kit::menu::HEAD) / 2.0, t.menu_pop_head_text, label);
}

/// A row under the mouse, or the ▸ row whose submenu is open.
fn light(ui: &mut Ui, rr: Rect) {
    let lemon = super::lemon(ui);
    super::playlist::menu_highlight(ui, rr, lemon);
}

/// A row's text: its label, its key (italic, at the right) and its ▸ (`sub`); dim when it cannot be chosen (`ok`).
fn row_text(ui: &mut Ui, rr: Rect, label: &str, key: &str, sub: bool, ok: bool, caption: (f32, f32)) {
    let t = ui.t;
    let font = Font::new(14);
    // Text sits where it does at 100 %, moved by half of what the row lost.
    let (dy, my) = ((rr.h - os_ui::kit::menu::ROW) / 2.0, rr.cy());
    let color = if ok { t.menu_pop_text } else { t.menu_pop_dim };
    let color = color.with_alpha((f32::from(color.a) * caption.1) as u8);
    ui.c.text_clip(font, rr.x + 20.0 - caption.0, rr.y + 2.0 + dy, rr.w - 24.0, color, label);
    let right = rr.right() - if sub { 16.0 } else { 8.0 };
    if !key.is_empty() {
        let sc = if ok { t.menu_pop_shortcut } else { t.menu_pop_dim.mix(t.menu_pop, 0.35) };
        ui.c.text_right(font.italic(), right, rr.y + 3.0 + dy, sc, key);
    }
    if sub {
        let ax = rr.right() - 11.0;
        ui.c.line(ax, my - 3.5, ax + 3.5, my, 1.2, t.menu_pop_dim);
        ui.c.line(ax + 3.5, my, ax, my + 3.5, 1.2, t.menu_pop_dim);
    }
}

/// A Recent projects row's label, key and whether it opens a submenu.
fn recent_text(r: &Recent) -> (String, &'static str, bool) {
    match r {
        Recent::Head => (os_lang::owned(crate::recent::HEADING), "", false),
        Recent::Project(n, p) => (crate::recent::label(p), crate::recent::KEYS[*n], false),
        Recent::More => (os_lang::owned(crate::recent::MORE), "", true),
    }
}

/// Paints FILE's Recent projects section from the top of `at` (its x and width) down; `open`: the dropdown's open
/// submenu. Returns the y under it.
fn paint_recent(ui: &mut Ui, s: &State, rows: &[Recent], at: Rect, open: Option<usize>, lit: &mut Lit) -> f32 {
    let mt = os_ui::kit::menu::metrics(ui.c.scale);
    let mut y = at.y;
    for r in rows {
        let (label, key, sub) = recent_text(r);
        let (act, hint) = match r {
            Recent::Head => {
                head_row(ui, Rect::new(at.x, y, at.w, mt.head), &label);
                y += mt.head;
                continue;
            }
            Recent::Project(n, p) => (Action::MenuItem(0, RECENT_PICK + n), p.to_string_lossy().into_owned()),
            Recent::More => (Action::MenuSub(0, RECENT_MORE), "Older recent projects".to_string()),
        };
        let rr = Rect::new(at.x, y, at.w, mt.row);
        let hov = ui.hit(rr, act, hint);
        ui.menu_row(crate::app::MENU_DROPDOWN);
        lit.row(ui, rr, hov, sub && open == Some(RECENT_MORE));
        let caption = s.motion.borrow().caption(crate::motion::Slot::Dropdown, lit.next());
        row_text(ui, rr, &label, key, sub, true, caption);
        y += mt.row;
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indices() {
        let l = |i| item_at(0, i).map(|it| it.label);
        assert_eq!(l(FILE_NEW), Some("New"));
        assert_eq!(l(FILE_OPEN), Some("Open..."));
        assert_eq!(l(FILE_SAVE), Some("Save"));
        assert_eq!(l(FILE_SAVE_AS), Some("Save as..."));
        assert_eq!(l(FILE_EXPORT), Some("Export audio..."));
        assert_eq!(l(FILE_EXPORT_MP3), Some("Export MP3..."));
        assert_eq!(l(FILE_EXPORT_MIDI), Some("Export MIDI..."));
        assert_eq!(l(FILE_SAVE_VERSION), Some("Save new version"));
        assert_eq!(item_at(OPTIONS_MENU, OPT_INFO).map(|it| it.label), Some("Project info"));
        assert_eq!(item_at(HELP_MENU, HELP_ABOUT).map(|it| it.label), Some("About..."));
        assert_eq!(MENUS[ADD_MENU].title, "ADD");
        assert_eq!(MENUS[TOOLS_MENU].title, "TOOLS");
        assert_eq!(l(FILE_EXIT), Some("Exit"));
        assert_eq!(MENUS[PATTERNS].title, "PATTERNS");
        assert_eq!(MENUS[VIEW].title, "VIEW");
        assert_eq!(MENUS[OPTIONS_MENU].title, "OPTIONS");
        assert_eq!(item_at(OPTIONS_MENU, OPT_THEME).map(|it| it.label), Some("Theme settings"));
    }

    /// The native menu bar (macOS) is the dropdowns: every entry in order, greyed out and ticked alike, choosing one
    /// doing what the dropdown's does, and the project's patterns in PATTERNS. Its ▸ entries stay greyed out (no native
    /// submenus yet).
    #[test]
    fn bar_model_follows_the_dropdowns() {
        let mut app = crate::app::App::new(None);
        let bar = bar_model(&app.state);
        assert_eq!(bar.iter().map(|m| m.title.as_str()).collect::<Vec<_>>(), ["File", "Edit", "Add", "Patterns", "View", "Options", "Tools", "Help"]);
        for (mi, m) in MENUS.iter().enumerate() {
            let items: Vec<&Item> = m.cols.iter().flat_map(|(_, items)| items.iter()).collect();
            let rows: Vec<&BarRow> = bar[mi].rows.iter().filter(|r| r.pick.is_none_or(|(_, i)| i < PATTERN_PICK)).collect();
            // The columns' separator rows aside, the rows are the items.
            let rows: Vec<&BarRow> = rows.into_iter().filter(|r| r.kind != Kind::Sep || items.iter().any(|it| it.kind == Kind::Sep)).collect();
            let named: Vec<(&str, bool)> = rows.iter().filter(|r| r.kind == Kind::Item).map(|r| (r.label.as_str(), r.enabled)).collect();
            let want: Vec<(String, bool)> = items
                .iter()
                .filter(|it| it.kind == Kind::Item && in_menu(&app.state, mi, it))
                .map(|it| (label_now(&app.state, mi, it).into_owned(), active(&app.state, mi, it) && !opens_sub(mi, it)))
                .collect();
            let want: Vec<(&str, bool)> = want.iter().map(|(l, w)| (l.as_str(), *w)).collect();
            assert_eq!(named, want, "{}", m.title);
        }
        let save = bar[0].rows.iter().find(|r| r.label == "Save").unwrap();
        assert_eq!((save.shortcut, save.pick), ("Ctrl+S", Some((0, FILE_SAVE))));
        let playlist = bar[VIEW].rows.iter().find(|r| r.label == "Arranger").unwrap();
        assert_eq!(pick(VIEW, playlist.pick.unwrap().1), Action::ToggleWin(Win::Playlist));
        assert_eq!(playlist.mark, Mark::Check(app.state.shown(Win::Playlist)));
        // Patterns in use head PATTERNS, the current one marked.
        assert_eq!(bar[PATTERNS].rows[0].label, "New empty pattern...", "a new project uses no pattern yet");
        app.state.session.project.get_mut().patterns.iter_mut().find(|p| p.number == 1).expect("pattern 1").name = Some("Intro".into());
        let first = bar_model(&app.state)[PATTERNS].rows[0].clone();
        assert_eq!((first.label.as_str(), first.mark, first.pick), ("Intro", Mark::Radio(true), Some((PATTERNS, PATTERN_PICK + 1))));
        // Live state: hiding the playlist unticks it.
        app.state.hide(Win::Playlist);
        let playlist = bar_model(&app.state)[VIEW].rows.iter().find(|r| r.label == "Arranger").unwrap().clone();
        assert_eq!(playlist.mark, Mark::Check(false));
        let declick = bar[TOOLS_MENU].rows.iter().find(|r| r.label == DECLICK_LABEL).unwrap();
        assert_eq!((declick.enabled, declick.pick), (false, None), "no native submenus yet");
    }

    /// Every entry that works says what it does (`MenuCmd`), but for those dispatched by their place (FILE's first
    /// entries): none falls through to "not available yet", whatever its label.
    #[test]
    fn working_entries_have_their_command() {
        let by_place = [(0, FILE_NEW), (0, FILE_OPEN), (0, FILE_SAVE), (0, FILE_SAVE_AS), (0, FILE_SAVE_VERSION), (0, FILE_EXPORT), (0, FILE_EXPORT_MP3), (0, FILE_EXPORT_MIDI), (0, FILE_EXIT)];
        for (mi, m) in MENUS.iter().enumerate() {
            for (i, it) in m.cols.iter().flat_map(|(_, items)| items.iter()).enumerate().filter(|(_, it)| it.kind == Kind::Item) {
                if works(mi, it) && !by_place.contains(&(mi, i)) {
                    assert_ne!(it.cmd, MenuCmd::None, "{} works but has no command", it.label);
                }
            }
        }
    }

    /// The ▸ entries with a built submenu work, and open it; the others stay greyed out (spec: ui/menus.md "Look").
    #[test]
    fn built_submenus_work_the_others_stay_greyed() {
        let app = crate::app::App::new(None);
        let mut built = Vec::new();
        for (mi, m) in MENUS.iter().enumerate() {
            for (i, it) in m.cols.iter().flat_map(|(_, items)| items.iter()).enumerate().filter(|(_, it)| it.sub) {
                let built_here = submenu(mi, it.label).is_some();
                assert_eq!(works(mi, it), built_here || matches!(it.cmd, MenuCmd::Params(_)), "{}", it.label);
                assert_eq!(item_action(mi, i, it) == Action::MenuSub(mi, i), built_here, "{}", it.label);
                if built_here {
                    built.push(it.label);
                }
            }
        }
        assert_eq!(built, ["New from template", "Import", "Effect", "Toolbars", "Arrange windows", "Background", ONE_CLICK_LABEL, DUMP_LOG_LABEL, LOGGER_SETTINGS_LABEL, CLIPS_ALL_LABEL, CLIPS_SEL_LABEL, EDITORS_LABEL, KEY_FOCUS_LABEL, DECLICK_LABEL, "Tutorials"]);
        let labels = |menu, label| submenu(menu, label).unwrap()(&app.state).iter().map(|p| p.label.to_string()).collect::<Vec<_>>();
        let modes = ["Fade out only", "Transient", "Transient (tail continues)", "Standard (tail continues)", "Smooth (tail continues)", "Crossfade (tail continues)"];
        assert_eq!(labels(TOOLS_MENU, DECLICK_LABEL), modes, "the six declick modes in order (spec: audio/declick.md)");
        assert_eq!(labels(TOOLS_MENU, EDITORS_LABEL), ["Attached", "Detached"]);
        // ADD > Effect: the effect plugin menu as a submenu (spec: ui/plugin-menu.md §1-2).
        let fx = submenu(ADD_MENU, "Effect").unwrap()(&app.state);
        assert_eq!(fx, crate::plugin_menu::items(&app.state, crate::plugin_menu::Target::Fx(None), true));
        assert_eq!(labels(TOOLS_MENU, KEY_FOCUS_LABEL), ["Enabled", "Disabled"]);
    }

    /// ADD's Categories / Simple / By vendor are the plugin menus' display mode: the dot follows it, a pick sets it as
    /// the plugin menus' own radios do (spec: ui/plugin-menu.md §2-3).
    #[test]
    fn add_radios_are_the_plugin_menus_display_mode() {
        use crate::plugin_db::MenuView;
        let mut app = crate::app::App::new(None);
        let index = |label: &str| MENUS[ADD_MENU].cols.iter().flat_map(|(_, items)| items.iter()).position(|it| it.label == label).unwrap();
        let radios = |app: &crate::app::App| {
            let add = &bar_model(&app.state)[ADD_MENU];
            ["Categories", "Simple", "By vendor"].map(|l| add.rows.iter().find(|r| r.label == l).map(|r| (r.enabled, r.mark)).unwrap())
        };
        assert_eq!(app.state.plugdb.prefs.menu_view, MenuView::Categories);
        assert_eq!(radios(&app), [(true, Mark::Radio(true)), (true, Mark::Radio(false)), (true, Mark::Radio(false))]);
        app.menu_item(ADD_MENU, index("By vendor"));
        assert_eq!(app.state.plugdb.prefs.menu_view, MenuView::Vendor);
        assert_eq!(radios(&app), [(true, Mark::Radio(false)), (true, Mark::Radio(false)), (true, Mark::Radio(true))]);
        // The plugin menus show the same choice; their own radio changes ADD's.
        let footer = crate::plugin_menu::items(&app.state, crate::plugin_menu::Target::All, false);
        assert_eq!(footer.iter().find(|i| i.label == "By vendor").map(|i| i.mark), Some(crate::playlist::Mark::Radio(true)));
        crate::plugin_menu::run(&mut app, crate::plugin_menu::PlugCmd::View(MenuView::Simple));
        assert_eq!(radios(&app)[1], (true, Mark::Radio(true)));
        app.menu_item(ADD_MENU, index("Categories"));
        assert_eq!(app.state.plugdb.prefs.menu_view, MenuView::Categories);
    }
}

/// A pattern's right-click menu in the playlist picker: the PATTERNS commands without the pattern list
/// (spec: ui/pattern-menu.md §3); commands not built yet are greyed out.
pub fn pattern_popup(x: f32, y: f32) -> crate::playlist::Popup {
    use crate::playlist::{Cmd, PItem, Popup};
    let items = PAT_CMDS
        .iter()
        .map(|it| match it.kind {
            Kind::Sep => PItem::sep(),
            Kind::Head => PItem::head(it.label),
            Kind::Item => match it.cmd {
                MenuCmd::Pattern(c) if it.works => PItem::new(it.label, Cmd::Pattern(c)).key(it.shortcut),
                _ => PItem::not_yet(it.label).key(it.shortcut),
            },
        })
        .collect();
    Popup { x, y, items, sub: None, scroll: [0; 2] }
}

/// The Toolbars menu: the hint panel's and the bare toolbar's right-click menu (spec: ui/toolbar-menu.md §8).
pub fn hint_popup(s: &State, x: f32, y: f32) -> crate::playlist::Popup {
    crate::playlist::Popup { x, y, items: toolbar_items(s), sub: None, scroll: [0; 2] }
}

/// The Toolbars menu's entries, also VIEW > Toolbars ▸ (spec: ui/toolbar-menu.md §1, §8): Edit (the toolbar editor),
/// Separators, Flat buttons, Hint bar and Hide; the presets, the factory ones then the user's, the current layout's
/// checked.
pub fn toolbar_items(s: &State) -> Vec<crate::playlist::PItem> {
    use crate::playlist::{Cmd, Mark, PItem};
    use crate::views::toolbar::Switch;
    let o = s.toolbar;
    let switch = |label: &'static str, sw: Switch, on: bool| PItem::new(label, Cmd::Toolbar(sw)).mark(Mark::Check(on));
    let mut items = vec![
        PItem::head("Toolbars"),
        switch("Edit", Switch::Edit, s.bar.editing),
        switch("Separators", Switch::Separators, o.separators),
        switch("Flat buttons", Switch::Flat, o.flat),
        switch("Show detected MIDI chords near the status bar", Switch::Chords, o.chords),
        PItem::sep(),
        switch("Status bar", Switch::HintBar, o.hint_bar),
        // A command: always the dim mark (§1).
        switch("Hide", Switch::Hide, false).key("Ctrl+F11"),
        PItem::col(),
    ];
    items.extend(preset_items(s));
    items
}

/// The toolbar presets as menu entries (spec: ui/toolbar-menu.md §8): "Presets" with the factory ones, then "User
/// presets" with the user's when there are any; the first one with the current layout checked.
pub fn preset_items(s: &State) -> Vec<crate::playlist::PItem> {
    use crate::playlist::{Cmd, Mark, PItem};
    use crate::toolbar::{PresetId, PRESETS};
    let factory = s.bar.layout.factory();
    let user = if factory.is_none() { s.bar.user_current().map(|p| p.name.clone()) } else { None };
    let mut items = vec![PItem::head("Presets")];
    items.extend(PRESETS.iter().enumerate().map(|(i, p)| PItem::new(p.name, Cmd::ToolbarPreset(PresetId::Factory(i))).mark(Mark::Radio(factory == Some(i)))));
    if !s.bar.user.is_empty() {
        items.push(PItem::head("User presets"));
        items.extend(s.bar.user.iter().map(|p| {
            let on = user.as_deref() == Some(p.name.as_str());
            PItem::new(p.name.clone(), Cmd::ToolbarPreset(PresetId::User(p.path.clone()))).mark(Mark::Radio(on))
        }));
    }
    items
}

/// The toolbar editor's preset menu (spec: ui/toolbar-menu.md §8): Save preset as..., Delete preset (the current
/// layout's user preset only), then the presets.
pub fn editor_presets_popup(s: &State, x: f32, y: f32) -> crate::playlist::Popup {
    use crate::playlist::{Cmd, PItem};
    let mut items = vec![PItem::new("Save preset as...", Cmd::ToolbarSave)];
    let delete = PItem::new("Delete preset", Cmd::ToolbarDelete);
    items.push(if s.bar.layout.factory().is_none() && s.bar.user_current().is_some() { delete } else { delete.off() });
    items.push(PItem::sep());
    items.extend(preset_items(s));
    crate::playlist::Popup { x, y, items, sub: None, scroll: [0; 2] }
}

/// The time display's right-click menu: Mode and Middle unit, one dot each (spec: ui/time-display.md §1).
pub fn clock_popup(s: &State, x: f32, y: f32) -> crate::playlist::Popup {
    use crate::clock::{Mode, RATES};
    use crate::playlist::{Cmd, Mark, PItem, Popup};
    let c = s.clock;
    let mode = |m: Mode| PItem::new(m.label(), Cmd::ClockMode(m)).mark(Mark::Radio(c.mode == m));
    let mut items = vec![PItem::head("Mode"), mode(Mode::Bar), mode(Mode::Msc)];
    items.extend((0..RATES.len()).map(|i| mode(Mode::Smpte(i))));
    items.push(PItem::head("Middle unit"));
    items.push(PItem::new("Step", Cmd::ClockBeat(false)).mark(Mark::Radio(!c.beat)));
    items.push(PItem::new("Beat", Cmd::ClockBeat(true)).mark(Mark::Radio(c.beat)));
    Popup { x, y, items, sub: None, scroll: [0; 2] }
}
