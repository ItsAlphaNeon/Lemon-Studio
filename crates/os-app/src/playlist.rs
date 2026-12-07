// Copyright (C) 2026 ItsAlphaNeon
// Copyright (C) 2026 thacer13
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Playlist state and editing: tools, clips, tracks, time markers, automation points, undo.
// spec: ui/playlist.md; flp/events/playlist.md (clips, windows, markers); flp/events/automation.md

use std::borrow::Cow;
#[cfg(test)]
use std::collections::HashMap;
pub use crate::edit::playlist::*;
pub use crate::icon::ICONS;
use std::path::{Path, PathBuf};

use os_model::{
    target, AutoMode, AutoPoint, ChannelKind, Clip, ClipSource, PlaylistTrack, Rgb, TimeMarker,
};
use os_ui::Rect;

use crate::app::{App, Drag, State};
use crate::snap::EditorSnap;
use crate::control::command::Command;

/// The shown arrangement's clips and tracks have their ids, for commands (a clip just made gets its own on the next
/// tick); only then, as a settle numbers everything new.
pub(crate) fn clip_ids(s: &mut State) {
    if clips(&s.session).iter().any(|c| c.id.is_none()) {
        crate::control_ui::settle_ids(s);
    }
}

/// A playlist edit made of `commands`: one undo step named `name` (none when nothing changed); the error as the
/// message.
fn arr_apply(s: &mut State, name: &'static str, commands: Vec<Command>) -> Option<String> {
    if commands.is_empty() {
        return None;
    }
    crate::control_ui::command(s, name, None, commands).err()
}

/// A playlist edit `f` of the interface's own (it works on the shown arrangement's clips and markers) applied as
/// commands: what it made of them goes in by `set_clips` and `set_markers`, as one undo step named `name` (when nothing
/// changed, the empty step the edit's snapshot made before). `f` works on the arrangement, which is put back before the commands apply its result, so the step
/// holds their undo and a client could have made the same edit. The selection `f` leaves is kept: the commands give
/// the clips their order.
pub fn arr_edit<R>(s: &mut State, name: &'static str, f: impl FnOnce(&mut State) -> R) -> R {
    arr_begin(s, name);
    let begun = s.playlist.arr_before.is_some();
    let r = f(s);
    // Nothing changed: the step a snapshot made before the edit, as before (a button's release drops it, a key's
    // keeps it).
    if begun && !arr_commit(s, Vec::new()) {
        snapshot_as(&mut s.session, name);
    }
    r
}

/// The shown arrangement's clips and markers as an edit or a drag starts (`arr_commit` turns what it makes of them
/// into commands), with the step's name. A project without an arrangement yet: the first edit makes one, the whole
/// arrangement's step.
pub fn arr_begin(s: &mut State, name: &'static str) {
    if s.session.project.arrangement().is_none() {
        snapshot_as(&mut s.session, name);
        s.playlist.arr_before = None;
        return;
    }
    clip_ids(s);
    if markers(&s.session).iter().any(|m| m.id.is_none()) {
        crate::control_ui::settle_ids(s);
    }
    s.playlist.arr_before = Some((name, clips(&s.session).to_vec(), markers(&s.session).to_vec()));
}

/// `arr_commit` with `first` applied before the clips' and markers' commands.
fn arr_commit_first(s: &mut State, first: Vec<Command>) -> bool {
    s.playlist.arr_first = first;
    arr_commit(s, Vec::new())
}

/// The edit begun by `arr_begin` applied as commands: what it made of the clips and markers goes in by `set_clips` and
/// `set_markers`, with `extra` (what else the edit changes, as commands), as one undo step; the arrangement is put
/// back first, so the step holds the commands' undo. The selection the edit left is kept (the commands give the clips
/// their order). False when nothing changed (no step, none of `extra` applied).
pub fn arr_commit(s: &mut State, extra: Vec<Command>) -> bool {
    let Some((name, clips0, markers0)) = s.playlist.arr_before.take() else {
        s.playlist.arr_first.clear();
        return false;
    };
    let (clips1, markers1) = (clips(&s.session).to_vec(), markers(&s.session).to_vec());
    let same = |a: &[Clip], b: &[Clip]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x == y && x.id.0 == y.id.0);
    let clips_changed = !same(&clips0, &clips1);
    let markers_changed = markers0 != markers1;
    if !clips_changed && !markers_changed {
        s.playlist.arr_first.clear();
        return false;
    }
    let sel = s.playlist.sel.clone();
    let p = &s.session.project;
    let mut commands = std::mem::take(&mut s.playlist.arr_first);
    if clips_changed {
        commands.push(Command::SetClips { clips: clips1.iter().map(|c| crate::control::command::ClipIn::of(c, p)).collect() });
    }
    if markers_changed {
        commands.push(Command::SetMarkers { markers: markers1.iter().map(crate::control::command::MarkerIn::of).collect() });
    }
    commands.extend(extra);
    {
        let a = arr_mut(&mut s.session);
        (a.clips, a.markers) = (clips0, markers0);
    }
    if let Err(e) = crate::control_ui::command(s, name, None, commands) {
        s.message = Some(e);
    }
    s.playlist.sel = sel;
    true
}

/// The points of automation channel `ch` (its index) as an edit or a drag of them starts (`auto_commit`).
pub fn auto_begin(s: &mut State, ch: u16, name: &'static str) {
    if s.session.project.automation(ch).is_some_and(|a| a.points.iter().any(|p| p.id.is_none())) || s.session.project.channels.iter().any(|c| c.id.is_none()) {
        crate::control_ui::settle_ids(s);
    }
    s.playlist.auto_before = s.session.project.automation(ch).map(|a| (name, ch, a.points.clone()));
}

/// The edit begun by `auto_begin` applied as `set_points`, one undo step (the points put back first, so the step holds
/// its undo). False when nothing changed (no step).
pub fn auto_commit(s: &mut State) -> bool {
    let Some((name, ch, before)) = s.playlist.auto_before.take() else { return false };
    let Some(after) = s.session.project.automation(ch).map(|a| a.points.clone()) else { return false };
    let same = before.len() == after.len() && before.iter().zip(&after).all(|(a, b)| a == b && a.id.0 == b.id.0);
    let Some(channel) = s.session.project.channels.iter().find(|c| c.index == ch).map(|c| c.id.0) else { return false };
    if same {
        return false;
    }
    crate::edit::playlist::put_points(&mut s.session, ch, before);
    let c = Command::SetPoints { channel, points: after.iter().map(crate::control::command::PointIn::of).collect() };
    if let Err(e) = crate::control_ui::command(s, name, None, vec![c]) {
        s.message = Some(e);
    }
    true
}

/// `auto_begin`, `f`, `auto_commit`: an edit of automation channel `ch`'s points as one step.
fn auto_edit(s: &mut State, ch: u16, f: impl FnOnce(&mut State)) {
    auto_begin(s, ch, ARRANGER_EDIT);
    f(s);
    auto_commit(s);
}

/// `Command::SetPlaylistTrack` on track `t` (0-based) setting nothing yet.
pub fn track_cmd(t: u16) -> Command {
    Command::set_playlist_track(t + 1)
}

/// Every track's mute state now (a project without an arrangement yet: a new one's, every track on).
fn tracks_on(s: &State) -> Vec<bool> {
    s.session.project.arrangement().map_or_else(|| vec![true; usize::from(TRACKS)], |a| a.tracks.iter().map(|t| t.enabled).collect())
}

/// The tracks on or off as `on` says, one step (the tracks whose state changes).
fn put_tracks_on(s: &mut State, on: Vec<bool>) {
    let now = tracks_on(s);
    // A new arrangement's tracks are on (`arr_mut`): those to change are the ones `on` switches off.
    let commands: Vec<Command> = on
        .iter()
        .enumerate()
        .filter(|&(k, v)| now.get(k).is_some_and(|n| n != v))
        .map(|(k, &v)| {
            let mut c = track_cmd(k as u16);
            if let Command::SetPlaylistTrack { enabled, .. } = &mut c {
                *enabled = Some(v);
            }
            c
        })
        .collect();
    if let Some(e) = arr_apply(s, ARRANGER_EDIT, commands) {
        s.message = Some(e);
    }
}

/// Track row pitch at the default size (spec: ui/main-window.md §6); a clip fills its row less the 3 px gap.
pub const ROW_H: f32 = 48.0;
/// Picker item pitch: FL's measured 30 px rows (§1), the smallest; a right-drag on the picker's scroll bar makes the
/// items up to [`PICK_ROW_MAX`] tall, previews of their contents (spec: ui/scroll-bars.md §3).
pub const PICK_ROW: f32 = 31.0;
pub const PICK_ROW_MAX: f32 = 200.0;
/// Track heights Alt+wheel can reach, and the step per wheel notch (§6; FL's `16 + 2 × h`, h = 0..=132, 3 per notch).
pub const ROW_MIN: f32 = 16.0;
pub const ROW_MAX: f32 = 280.0;
pub const ROW_STEP: f32 = 6.0;
/// Title strip of a clip incl. its top border (spec: ui/playlist.md §2).
pub const TITLE_H: f32 = 15.0;
/// Marker lane under the ruler, when the arrangement has time markers (§1).
pub const MARKER_H: f32 = 17.0;
/// Edge grab zone for resizing (OS choice, §3).
pub const EDGE: f32 = 6.0;

/// Playlist tools (§3) and their letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlTool {
    #[default]
    Draw,
    Paint,
    Delete,
    Mute,
    Slip,
    Slice,
    Select,
    Zoom,
    Playback,
}

impl PlTool {
    pub const ALL: [PlTool; 9] =
        [PlTool::Draw, PlTool::Paint, PlTool::Delete, PlTool::Mute, PlTool::Slip, PlTool::Slice, PlTool::Select, PlTool::Zoom, PlTool::Playback];

    pub fn from_letter(c: &str) -> Option<PlTool> {
        Some(match c.to_ascii_lowercase().as_str() {
            "p" => PlTool::Draw,
            "b" => PlTool::Paint,
            "d" => PlTool::Delete,
            "t" => PlTool::Mute,
            "s" => PlTool::Slip,
            "c" => PlTool::Slice,
            "e" => PlTool::Select,
            "z" => PlTool::Zoom,
            "y" => PlTool::Playback,
            _ => return None,
        })
    }

    pub fn hint(self) -> &'static str {
        match self {
            PlTool::Draw => "Draw (P) - click places the current clip, drag moves, edges resize, right-click deletes",
            PlTool::Paint => "Paint (B) - drag paints clips along the track",
            PlTool::Delete => "Delete (D) - click or drag deletes clips",
            PlTool::Mute => "Mute (T) - click or drag mutes / unmutes clips",
            PlTool::Slip => "Slip (S) - drag moves a clip's content inside it",
            PlTool::Slice => "Slice (C) - drag a line to cut clips",
            PlTool::Select => "Select (E) - drag a box to select (Ctrl adds, Shift toggles), right-click clears",
            PlTool::Zoom => "Zoom (Z) - drag a box to zoom, right-click toggles",
            PlTool::Playback => "Playback (Y) - hold to play from the mouse",
        }
    }
}

/// Snap settings (§4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Snap {
    None,
    #[default]
    Line,
    Cell,
    SixthStep,
    QuarterStep,
    ThirdStep,
    HalfStep,
    Step,
    SixthBeat,
    QuarterBeat,
    ThirdBeat,
    HalfBeat,
    Beat,
    Bar,
}

impl Snap {
    pub const MENU: [Snap; 14] = [
        Snap::Line,
        Snap::Cell,
        Snap::None,
        Snap::SixthStep,
        Snap::QuarterStep,
        Snap::ThirdStep,
        Snap::HalfStep,
        Snap::Step,
        Snap::SixthBeat,
        Snap::QuarterBeat,
        Snap::ThirdBeat,
        Snap::HalfBeat,
        Snap::Beat,
        Snap::Bar,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Snap::None => "(none)",
            Snap::Line => "Line",
            Snap::Cell => "Cell",
            Snap::SixthStep => "1/6 step",
            Snap::QuarterStep => "1/4 step",
            Snap::ThirdStep => "1/3 step",
            Snap::HalfStep => "1/2 step",
            Snap::Step => "Step",
            Snap::SixthBeat => "1/6 beat",
            Snap::QuarterBeat => "1/4 beat",
            Snap::ThirdBeat => "1/3 beat",
            Snap::HalfBeat => "1/2 beat",
            Snap::Beat => "Beat",
            Snap::Bar => "Bar",
        }
    }

    /// Snap unit in ticks at the zoom `bar_w` (Line / Cell = the drawn grid line).
    pub fn ticks(self, ppq: u32, bar_w: f32) -> u32 {
        let step = ppq / 4;
        match self {
            Snap::None => 1,
            Snap::Line | Snap::Cell => grid_ticks(ppq, bar_w),
            Snap::SixthStep => step / 6,
            Snap::QuarterStep => step / 4,
            Snap::ThirdStep => step / 3,
            Snap::HalfStep => step / 2,
            Snap::Step => step,
            Snap::SixthBeat => ppq / 6,
            Snap::QuarterBeat => ppq / 4,
            Snap::ThirdBeat => ppq / 3,
            Snap::HalfBeat => ppq / 2,
            Snap::Beat => ppq,
            Snap::Bar => ppq * 4,
        }
        .max(1)
    }
}

/// Ticks between the drawn grid lines: steps when a beat is wide, beats normally, bars when zoomed far out.
pub fn grid_ticks(ppq: u32, bar_w: f32) -> u32 {
    let beat_px = bar_w / 4.0;
    if beat_px >= 64.0 {
        ppq / 4
    } else if beat_px >= 6.0 {
        ppq
    } else {
        ppq * 4
    }
}

/// What a tool drag draws over the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Overlay {
    Marquee(Rect),
    ZoomBox(Rect),
    /// Slice line at a tick over a span of tracks.
    Slice { tick: u32, t0: u16, t1: u16 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mark {
    None,
    Check(bool),
    Radio(bool),
}

/// Commands of the playlist's popup menus (§10).
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Nothing,
    /// The tempo display menu's own part (spec: ui/tempo-menu.md).
    Tempo(crate::tempo_menu::TCmd),
    /// A knob menu's Remote control part (spec: ui/remote-control.md §1).
    Remote(crate::remote::RCmd),
    /// Settings > MIDI ▸ External clock sync: the device chosen (`None` = Off).
    MidiExt(Option<String>),
    /// Plugin window menu > Detached: rack row, new state (spec: ui/plugin-window.md "Docking and the window menu").
    #[cfg_attr(not(windows), allow(dead_code))]
    PluginDetach(usize, bool),
    /// Options ▸ Detached of the Mixer or the Channel rack: the window, its new state (spec: ui/mixer.md §6.2).
    Detach(crate::app::Win, bool),
    /// Change icon... ▸: a rack row or `fx_key`, and the index into `ICONS` (`None`: no icon).
    SetIcon(usize, Option<usize>),
    /// Plugin window menu > Channel: Save channel state as..., Browse channel states, and a channel state added.
    ChannelState(crate::channel_states::CsCmd),
    /// Plugin window menu > CPU: the window's channel row or `fx_key`, and which switch (`true` = Smart disable, else
    /// Allow threaded processing) to flip (spec: ui/plugin-window.md "CPU").
    PluginCpu(usize, bool),
    NotYet(&'static str),
    Tool(PlTool),
    /// The playlist's magnet setting (§4).
    Snap(EditorSnap),
    /// The main toolbar's global snap (spec: ui/global-snap.md §2).
    GlobalSnap(Snap),
    Undo,
    Cut,
    Copy,
    Paste,
    Duplicate,
    Delete,
    ShiftTime(i32),
    ShiftTracks(i32),
    Mute(bool),
    MakeUnique,
    InsertSpace,
    DeleteSpace,
    /// Shift+G / Alt+G (§3a): group the selected clips / take their groups apart.
    GroupClips,
    UngroupClips,
    /// Shift+Tab: the next common snap setting (§4).
    CycleSnap,
    Consolidate,
    SelectAll,
    Deselect,
    InvertSelection,
    SelectMuted,
    SelectSource,
    SelectTime,
    ZoomIn,
    ZoomOut,
    ZoomAll,
    ZoomSelection,
    /// Time markers (§7a). The ▸ menu's Time markers items: Add one... (the name box at the song position), Add auto,
    /// Add jump to next bar, Add one every ▸ (its list, then the base-name box for every n bars), Add time signature
    /// change... (the dialog), Place loop (a Loop marker on or off), Delete (in the time selection), Change to marker
    /// loop.
    AddMarker,
    AddAutoMarker,
    AddJumpMarker,
    MarkerEveryMenu,
    MarkerEvery(u32),
    /// Add two... (§7a): the base-name box, then "<base> -  start" and "<base> -  end" at the time selection's ends.
    AddTwoMarkers,
    /// Add key marker ▸ (§7a): its two-column list as a menu of its own, a root note (the list stays open) and a scale
    /// (`os_model::SCALES` index, −1 Default, −2 Black notes), which adds the key marker at the song position.
    KeyMarkerMenu,
    KeyRoot(u8),
    AddKeyMarker(i32),
    AddSignature,
    PlaceLoop,
    DeleteMarkers,
    ToMarkerLoop,
    /// The marker row's menus, at the clicked tick: Add marker..., Add time signature..., Place loop.
    MarkerAddAt(u32),
    MarkerSigAt(u32),
    PlaceLoopAt(u32),
    DeleteMarker(usize),
    RenameMarker(usize),
    /// Move content left (false) or right (true) of a marker's section.
    MoveContent(usize, bool),
    /// A marker's action: its kind (`TimeMarker::PLAIN` …); Time signature asks for the signature first.
    MarkerAction(usize, u8),
    ClipMute(usize),
    ClipDelete(usize),
    /// Edit ▸ Pitch selected audio clips one semitone down / up (7 / 8), Reverse selected audio clips (9) (spec:
    /// ui/playlist-clip-properties.md §1).
    PitchSelected(i32),
    ReverseSelected,
    /// Alt+7 / Alt+8: the selected audio clips one cent down / up (spec: ui/audio-clip-pitch-reverse.md).
    PitchSelectedCents(i32),
    /// The clip menu's pitch and Reverse entries: the clip, and the semitones (0 = Reverse).
    ClipPitch(usize, i32),
    ClipReverse(usize),
    /// The clip menu's Reset pitch.
    ClipResetPitch(usize),
    /// A fade, tension or gain handle's menu entry (spec: ui/playlist-fades-gain.md).
    Handle(usize, crate::clip_handles::HCmd),
    /// Edit ▸ Automatic crossfades (spec: ui/playlist-fades-gain.md §3).
    AutoCrossfades,
    /// The audio clip menu's Chop into ▸ entries, on the clip (spec: ui/playlist-chop.md §1).
    Chop(usize, crate::clip_chop::Unit),
    /// Edit ▸ Merge pattern clips (false) / Merge similar pattern clips (true); the track menu's Merge pattern clips
    /// (spec: ui/playlist-merge-tracks.md §1, §2).
    MergeClips(bool),
    MergeTrack(u16),
    /// Edit ▸ Merge automation clips (Ctrl+Alt+G; spec: ui/playlist-merge-tracks.md §2).
    MergeAutomation,
    /// Tools ▸ Clone selected playlist track(s); the track menu's Clone... (spec: ui/playlist-merge-tracks.md §3).
    CloneTracks,
    CloneTrack(u16),
    /// The ▸ menu's Collapse all grouped tracks (true) / Expand all grouped tracks (spec: ui/playlist-merge-tracks.md
    /// §4).
    CollapseAll(bool),
    ClipUnique(usize),
    /// An audio clip as heard (trims, fades, gain, the channel's settings) rendered to a new sample, which it then plays.
    ClipUniqueSample(usize),
    /// Audio clip ▸ Automate ▸ Volume (false) / Panning (true): an automation clip over it (`crate::auto_targets`).
    ClipAutomate(usize, bool),
    ClipEditSource(usize),
    ClipSelectSimilar(usize),
    ClipRename(usize),
    ClipRandomColor(usize),
    ClipPreview(usize),
    /// A picker item's menu (§10a) on an audio or automation clip source: the command and the source's channel index.
    Pick(PickCmd, u16),
    PointDelete(u16, usize),
    /// The point menu's Copy value / Paste value (the clipboard every control shares).
    PointCopy(u16, usize),
    PointPaste(u16, usize),
    PointMode(u16, usize, AutoMode),
    PointValue(u16, usize),
    TrackRename(u16),
    TrackMute(u16),
    TrackSolo(u16),
    /// Group the track with the one above it, or take it out of its group (§6a).
    TrackGroup(u16),
    /// Track mode ▸ (§6c): unassigned, an audio track, an instrument track.
    TrackMode(u16, crate::track_links::Mode),
    /// Arrangements (§12): show arrangement `n`, add an empty one, clone / rename / delete the current one, copy
    /// arrangement `n`'s clips into the current one.
    ArrSelect(u16),
    ArrAdd,
    ArrClone,
    ArrRename,
    ArrDelete,
    ArrMerge(u16),
    /// Tools (§10): render every track to its own file; move clip starts onto the snap grid.
    ExportTracks,
    QuantizeStarts,
    /// Shift+M: resizing audio clips stretches them (§9b).
    StretchMode,
    /// Collapse / expand the group the track leads or belongs to (§6a).
    GroupCollapse(u16),
    TrackUp(u16),
    TrackDown(u16),
    TrackInsert(u16),
    TrackDelete(u16),
    TrackColor(u16, Option<Rgb>),
    TrackMuteClips(u16, bool),
    /// "Create automation clip" on a control: target, name, current value 0..1.
    CreateAutomation(u32, String, f64),
    /// "Edit automation" on a control: target, name, current value 0..1, a plugin parameter's range (`crate::events`).
    EditEvents(u32, String, f64, Option<(f64, f64)>),
    /// Edit automation in a window: a second event editor window (`App::edit_events_window`).
    EditEventsWindow(u32, String, f64, Option<(f64, f64)>),
    /// An entry of the event editor's menu.
    Events(crate::events::EvCmd),
    /// "Set as song start value" on a control: target, current value 0..1; "Remove start value": target
    /// (`crate::init`).
    InitControl(u32, f64),
    DeleteInit(u32),
    ResetEmptyTracks,
    /// TOOLS ▸ Lock all tracks to their clips (true) / Unlock all tracks from their clips (false) (`lock_tracks`).
    LockClips(bool),
    /// The ▸ menu's Prepare for performance mode and Performance mode (Ctrl+P) (spec: ui/performance-mode.md §1).
    PerfPrepare,
    /// A pick in Marker settings' Spacing list (true) or Marker count list.
    PerfMarkerPick(bool, u8),
    PerfToggle,
    /// Performance mode's view and scene checks (§3, §3a).
    PerfClipProgress,
    PerfTrackProgress,
    PerfPlusScene,
    PerfVelocitySubclips,
    /// A track's Performance settings ▸ entry (§4): track, which list (0 Press, 1 Motion, 2 Trigger sync, 3 Position
    /// sync, 4 Queue, 5 Tolerant), the choice.
    PerfSet(u16, u8, u8),
    /// Quantize song jumps ▸ (`PlaylistState::jump_quantize`).
    JumpQuantize(u8),
    /// Browser options menu (spec: ui/browser.md §4).
    Browser(crate::browser::BCmd),
    /// Plugin menus (spec: ui/plugin-menu.md).
    Plugin(crate::plugin_menu::PlugCmd),
    /// The project picker (spec: ui/project-picker.md).
    Project(crate::project_picker::ProjCmd),
    /// Channel rack menus (spec: ui/channel-rack.md §17-21).
    Rack(crate::rack::RCmd),
    /// Mixer menus (spec: ui/mixer.md §6-7).
    Mixer(crate::mixer::MCmd),
    /// A slot command from the plugin window menu of mixer track `.0`'s slot (a mixer or plugin menu command): the
    /// track is the selected one for the command only.
    SlotWin(u16, Box<Cmd>),
    /// Plugin parameter menus (spec: plugins/plugin-parameters.md §5-6).
    Param(crate::params::PCmd),
    /// "Enter value..." of a knob or parameter menu (spec: ui/type-in-value.md).
    TypeIn(crate::typein::Target),
    /// "Reset" of a knob, fader or slider menu: back to its default (spec: ui/mixer.md §6.3).
    Reset(crate::knobs::Control),
    /// Plugin presets (spec: plugins/presets.md).
    #[cfg_attr(not(windows), allow(dead_code))]
    Preset(crate::presets::PCmd),
    /// A Misc tab list entry: rack row, value, new value (spec: ui/plugin-window.md "Misc tab").
    #[cfg_attr(not(windows), allow(dead_code))]
    Misc(usize, crate::misc_page::M, f32),
    /// An entry of a menu a hosted plugin asked the host to pop up (VST 3 context menu): its `hosted` key, the menu,
    /// the entry (spec: plugins/vst3-hosting.md §9).
    PluginMenu(usize, u64, usize),
    /// Piano roll Tools menu (spec: ui/piano-roll.md §11).
    Piano(crate::piano_tools::NCmd),
    /// FILE ▸ Import ▸ MIDI file... and the piano roll's Import MIDI file... (true), Export MIDI... and Export as MIDI
    /// file... (spec: ui/midi-files.md §1).
    MidiImport(bool),
    MidiExport(bool),
    /// The Arpeggiate dialog's menus (spec: ui/piano-arpeggiate.md §1).
    Arp(crate::arpeggiate::ACmd),
    /// FILE ▸ Recent projects ▸ More: open recent project `n` (spec: ui/recent-projects.md §2).
    OpenRecent(usize),
    /// HELP ▸ Tutorials ▸: open a page in the web browser (`crate::help_links`).
    Web(&'static str),
    /// The Flam dialog's Options ▸ presets (spec: ui/piano-flam.md §5).
    FlamPreset(crate::flam::Preset),
    /// The Limit dialog's Key, scale and Snap ▸ menus (spec: ui/piano-limit.md §1).
    Limit(crate::piano_dlg::LCmd),
    /// The Claw machine dialog's Period and Trash every ▸ menus (spec: ui/piano-claw.md §1).
    Claw(crate::piano_dlg::CCmd),
    /// The LFO dialog's Shape ▸ menu (spec: ui/piano-lfo.md §1).
    LfoShape(crate::lfo::Shape),
    /// The Quantize dialog's template ▸ and duration menus (spec: ui/piano-quantize.md §1, §2).
    Quant(crate::quantize::QCmd),
    /// The Chop dialog's pattern ▸ menu (spec: ui/piano-chop.md §1): a pattern file, None for the built-in Default.
    ChopPattern(Option<std::path::PathBuf>),
    /// Settings > Audio menus: device, sample rate, buffer length (spec: ui/settings.md "Audio").
    Audio(crate::audio_cfg::Set),
    /// The toolbar CPU panel's menu (spec: ui/main-window.md §13).
    Cpu(crate::cpu::CpuCmd),
    /// The metronome button's menu: the click sound (spec: ui/metronome.md §2).
    MetronomeSound(os_engine::metronome::Sound),
    /// The metronome button's menu: the volume in dB (spec: ui/metronome.md §2).
    MetronomeVolume(i8),
    /// The Record button's menu checks (spec: ui/recording.md §2).
    Record(crate::record::Opt),
    /// Recording precount's length in bars (spec: ui/recording.md §3).
    RecPrecountBars(u32),
    /// One-click audio recording's input, and whether the take goes into the audio editor rather than the playlist
    /// (spec: ui/one-click-recording.md §2).
    OneClick(crate::capture::Input, bool),
    /// One-click audio recording into the audio editor: asks for the input (spec: ui/one-click-recording.md §2).
    OneClickEditor,
    /// The record popups: what to record, the metronome menu's precount, the score logger (spec: ui/recording.md).
    Rec(crate::record::RecCmd),
    /// Settings > Project ▸ Numerator / Denominator: the project's bar, beats per bar and steps per beat (events 17,
    /// 18; spec: ui/settings-choices.md "Project").
    Bar(u16, u16),
    /// Settings > Project ▸ Set as: time signature (true) or time division (event 35).
    TimeMode(bool),
    /// Settings > Project ▸ Timebase (PPQ).
    Timebase(u16),
    /// Settings > Project ▸ Advanced ▸ Panning law: event 23's value (0 Circular, 2 Triangular).
    PanningLaw(u8),
    /// Settings > General ▸ Language: the interface's language (`crate::language`).
    Language(os_lang::Language),
    /// The auto-scrolling button's menu (spec: ui/auto-scrolling.md §2).
    ContinuousScrolling,
    /// A PATTERNS command from a pattern's right-click menu in the picker (spec: ui/pattern-menu.md §3).
    Pattern(crate::patterns::Cmd),
    /// The time display's mode, and its middle unit (Beat when true) (spec: ui/time-display.md §1).
    ClockMode(crate::clock::Mode),
    ClockBeat(bool),
    /// A Toolbars menu switch (spec: ui/toolbar-menu.md §8).
    Toolbar(crate::views::toolbar::Switch),
    /// VIEW ▸ Arrange windows ▸ (`crate::arrange`).
    Arrange(crate::arrange::Layout),
    /// VIEW ▸ Background ▸ Set image wallpaper... (`crate::wallpaper`).
    Wallpaper,
    /// VIEW > Background > Set background color... > a colour (`None`: the theme shows its picture again).
    BackColor(Option<os_model::Rgb>),
    /// A toolbar preset picked (spec: ui/toolbar-menu.md §8).
    ToolbarPreset(crate::toolbar::PresetId),
    /// The toolbar editor's Save preset as... and Delete preset.
    ToolbarSave,
    ToolbarDelete,
    /// A value picked in a list of the time signature dialog: denominator (true) or numerator (spec:
    /// ui/pattern-time-signature.md §1).
    TimeSig(bool, u8),
    /// A settings page combo declared in `crate::prefs`: that entry of its choices.
    Pref(&'static crate::prefs::Combo, usize),
    /// Settings > Info ▸ the genre menu: a genre, None for "(none)" (spec: ui/settings-choices.md "Info").
    Genre(Option<&'static str>),
    /// Settings > Theme ▸ a Themes tile's right-click menu (`crate::theme_library`).
    Theme(ThemeCmd),
    /// Settings > General ▸ Default template: "Empty" or "<category>/<template>" (`crate::templates`).
    Template(String),
    /// FILE ▸ New from template ▸: "Empty" or "<category>/<template>" (`crate::project_files`).
    NewTemplate(String),
    /// Settings > General ▸ Hints and warnings ▸ the Manage messages menu (`crate::messages`).
    Messages(crate::messages::Pick),
    /// Settings > Project ▸ Data folder's menus and the forms' lists (`crate::data_folder`).
    DataFolder(crate::data_folder::DCmd),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PItem {
    pub label: Cow<'static, str>,
    pub key: &'static str,
    pub cmd: Cmd,
    pub mark: Mark,
    pub enabled: bool,
    /// Drawn dim though it works (Manage messages: an entry that is off).
    pub dim: bool,
    /// Section header (not clickable).
    pub head: bool,
    pub sep: bool,
    /// Column break: the following items start a new column (not drawn).
    pub col: bool,
    pub children: Vec<PItem>,
}

impl PItem {
    pub fn new(label: impl Into<Cow<'static, str>>, cmd: Cmd) -> Self {
        PItem { label: label.into(), key: "", cmd, mark: Mark::None, enabled: true, dim: false, head: false, sep: false, col: false, children: Vec::new() }
    }
    pub fn key(mut self, k: &'static str) -> Self {
        self.key = k;
        self
    }
    /// Its text as the popup draws it: a label written in the code (`&'static str`) in the interface's language
    /// (`os_lang`); text made at run time (a name, a device, or text already translated with `os_lang::tr!`) as it is.
    pub fn text(&self) -> &str {
        match &self.label {
            Cow::Borrowed(l) => os_lang::t(l),
            Cow::Owned(l) => l,
        }
    }
    pub fn mark(mut self, m: Mark) -> Self {
        self.mark = m;
        self
    }
    pub fn off(mut self) -> Self {
        self.enabled = false;
        self
    }
    pub fn dim(mut self, on: bool) -> Self {
        self.dim = on;
        self
    }
    pub fn head(label: impl Into<Cow<'static, str>>) -> Self {
        PItem { head: true, ..PItem::new(label, Cmd::Nothing) }
    }
    pub fn sep() -> Self {
        PItem { sep: true, ..PItem::new("", Cmd::Nothing) }
    }
    pub fn col() -> Self {
        PItem { col: true, ..PItem::new("", Cmd::Nothing) }
    }
    pub fn sub(label: impl Into<Cow<'static, str>>, children: Vec<PItem>) -> Self {
        PItem { children, ..PItem::new(label, Cmd::Nothing) }
    }
    pub fn not_yet(label: &'static str) -> Self {
        PItem::new(label, Cmd::NotYet(label)).off()
    }
}

/// A popup menu (the playlist ▸ menu, the snap menu, clip / point / track / knob menus).
#[derive(Debug, Clone, PartialEq)]
pub struct Popup {
    pub x: f32,
    pub y: f32,
    pub items: Vec<PItem>,
    /// Open submenu: index of its parent item.
    pub sub: Option<usize>,
    /// The first column shown of the list and of its open submenu, when they are wider than the window (spec:
    /// ui/menus.md "Menus wider than the window"; `views::playlist::popup_list`).
    pub scroll: [usize; 2],
}

/// A Themes tile's menu (Settings > Theme; `App::theme_cmd`): the tile's index in `SettingsUi::themes`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ThemeCmd {
    Duplicate(usize),
    Rename(usize),
    Delete(usize),
    Show(usize),
}

/// What an inline text box edits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EditTarget {
    TrackName(u16),
    MarkerName(usize),
    NewMarker(u32),
    /// Add one every n bars: the base name of "<base> #1", "<base> #2" … (§7a).
    MarkerBase(u32),
    /// Add two...: the base name of the markers at the time selection's start and end (§7a).
    MarkerTwo(u32, u32),
    PointValue(u16, usize),
    PatternName(u16),
    /// Mixer track name (spec: ui/mixer.md §2) and a mixer slot's plugin name (§7).
    MixerName(u16),
    SlotName(u16, u8),
    /// The name of member `.2` (its id) of the container at place (`.0`, `.1`): a track and slot, or a rack row and
    /// `container::CHANNEL` (Lemon Studio's design, `crate::container_ui::rename`).
    MemberName(u16, u8, u32),
    /// The mixer track menu's Insert multiple...: how many tracks to insert in front of this one.
    MixerInsert(u16),
    /// The mixer track menu's Create group...: the track's name, then the group's separators (`mixer::create_group`).
    MixerGroup(u16),
    /// The track routing menu's Create submix...: the name of its sources and, with " master", of the track
    /// (`mixer::name_submix`).
    MixerSubmix(u16),
    /// TOOLS > Chord progression tool...: the progression written into the piano roll (`chord_tool::write`).
    Chords,
    /// The current arrangement's name (§12).
    ArrangementName,
    /// The value box of "Enter value..." and whether it reads normalized values (spec: ui/type-in-value.md).
    TypeIn(crate::typein::Target, bool),
    /// A clip handle's Type in value... (spec: ui/playlist-fades-gain.md §2).
    Handle(usize, Handle),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextEdit {
    pub target: EditTarget,
    pub text: String,
    /// Where the box is drawn (screen).
    pub at: (f32, f32),
    /// The whole text is selected: typing replaces it (the value box opens so, spec: ui/type-in-value.md §1).
    pub sel: bool,
}

pub struct PlaylistState {
    /// The automation points' edit or drag under way (`auto_begin`): its step's name, the channel and its points before.
    pub auto_before: Option<(&'static str, u16, Vec<AutoPoint>)>,
    /// Commands `arr_commit` applies before the clips' (`arr_commit_first`).
    pub arr_first: Vec<Command>,
    /// The edit or drag under way (`arr_begin`): its step's name and the shown arrangement's clips and markers before.
    pub arr_before: Option<(&'static str, Vec<Clip>, Vec<TimeMarker>)>,
    pub tool: PlTool,
    /// The magnet's setting (§4); Main follows the global snap (spec: ui/global-snap.md).
    pub snap: EditorSnap,
    /// The current clip source (what Draw / Paint place); `None` = the current pattern.
    pub source: Option<ClipSource>,
    pub picker: PickKind,
    /// Picker list scroll, pixels.
    pub pick_scroll: f32,
    /// Picker item pitch of each list (patterns, audio clips, automation clips), pixels: a right-drag on the picker's
    /// scroll bar resizes the shown list's (`set_pick_row`).
    pub pick_rows: [f32; 3],
    /// Selected clips (indices into the first arrangement's clips).
    pub sel: Vec<usize>,
    /// Selected track (Ctrl+Up / Down, header click).
    pub track: u16,
    /// The ▸ menu's Quantize song jumps (§7a): a move of the song position while the song plays waits for the next
    /// beat (1), bar (2), 2, 4 or 8 bars (3 to 5); 0 = Off. Kept for the session only (Lemon Studio's choice).
    pub jump_quantize: u8,
    /// Add key marker ▸ (§7a): the Root note radio (0 = C) and the scale last added (a place in `os_model::SCALES`,
    /// −1 Default, −2 Black notes), which the list checks. Kept for the session only (Lemon Studio's choice).
    pub key_root: u8,
    pub key_scale: i32,
    /// Time selection (ticks).
    pub range: Option<(u32, u32)>,
    pub clipboard: Vec<Clip>,
    pub overlay: Option<Overlay>,
    pub popup: Option<Popup>,
    pub edit: Option<TextEdit>,
    /// The value box's mode last accepted: normalized (spec: ui/type-in-value.md §3).
    pub typein_norm: bool,
    /// Soloed track: its own state and the others' before the solo.
    pub solo: Option<(u16, Vec<bool>)>,
    /// Zoom tool: the view before "zoom out" (bar width, scroll x, scroll y).
    pub zoom_back: Option<(f32, f32, f32)>,
    /// Automation or audio clip under the mouse (its points / handles are drawn).
    pub hover_clip: Option<usize>,
    /// The audio clip handle under the mouse (drawn highlighted).
    pub hover_handle: Option<Handle>,
    /// Where the arrangement name sits in the title bar (its rename box opens there).
    pub arr_anchor: (f32, f32),
    /// The step of the arrangement just added or cloned, whose name box is open: the name typed joins that step, one
    /// step as in FL (spec: ui/undo-steps.md).
    pub arr_added: Option<u64>,
    /// Stretch mode (Shift+M, §9b): resizing an audio clip stretches it; while a resize runs, how many beats each
    /// audio clip's channel's whole sample lasted when it started.
    pub stretch: bool,
    pub stretch_base: Vec<(u16, f64)>,
    /// The clip brush (spec: ui/playlist.md §3, issue #381): the last clip clicked or resized. New clips of its source
    /// are placed / painted as copies of it (length, window, fades, gain), not of its mute ([`place`]); picking its
    /// source in the picker keeps only its length and window ([`pick_source`]).
    pub brush: Option<Clip>,
    /// The brush showed its whole source: new clips take the source's length as it is then (a pattern that grew).
    pub brush_whole: bool,
    /// Track row pitch (vertical zoom: Alt+wheel; saved in the project's playlist view).
    pub row_h: f32,
    /// Last header click (track, time) for double-click rename.
    pub last_header: Option<(u16, std::time::Instant)>,
    /// Last left click on an audio clip (clip, time): a second one soon after opens its sampler.
    pub last_clip: Option<(usize, std::time::Instant)>,
    /// Last left click in the ruler: a second one soon after clears the time selection.
    pub last_ruler: Option<std::time::Instant>,
    /// Performance mode's progress displays on the zone's clips and in the track headers, and whether Ctrl+click
    /// triggers a +Scene instead of a Scene (spec: ui/performance-mode.md §3, §3a).
    pub perf_clip_progress: bool,
    pub perf_track_progress: bool,
    pub perf_plus_scene: bool,
    /// A Performance mode MIDI note's velocity picks the slot's sub-clip (§3a).
    pub perf_velocity_subclips: bool,
}

/// Icon keys from here up to `plugins::FX_KEY` are mixer tracks: `TRACK_ICON_KEY + track` (no rack has that many rows).
pub const TRACK_ICON_KEY: usize = 1 << 23;

/// The owner of an icon `key`: a rack row, a mixer track (`TRACK_ICON_KEY + track`) or an `fx_key`.
fn icon_owner(p: &os_model::Project, key: usize) -> Option<IconOwner> {
    match crate::plugins::fx_of(key) {
        Some((t, k)) => Some(IconOwner::Slot(t, k)),
        None if key >= TRACK_ICON_KEY => Some(IconOwner::Track((key - TRACK_ICON_KEY) as u16)),
        None => p.channels.get(key).map(|c| IconOwner::Channel(c.id.0)),
    }
}

/// The icon chosen for `key` (a rack row, a mixer track's `TRACK_ICON_KEY + track` or an `fx_key`), if any.
pub fn window_icon(p: &os_model::Project, key: usize) -> Option<crate::icons::Icon> {
    icon_of(p, icon_owner(p, key)?)
}

/// Every icon chosen, by owner.
#[cfg(test)]
pub fn icons(p: &os_model::Project) -> HashMap<IconOwner, crate::icons::Icon> {
    let mut v = HashMap::new();
    for c in &p.channels {
        if let Some(i) = icon_of(p, IconOwner::Channel(c.id.0)) {
            v.insert(IconOwner::Channel(c.id.0), i);
        }
    }
    for m in &p.mixer {
        if let Some(i) = icon_of(p, IconOwner::Track(m.index)) {
            v.insert(IconOwner::Track(m.index), i);
        }
        for k in 0..10u8 {
            if let Some(i) = icon_of(p, IconOwner::Slot(m.index, k)) {
                v.insert(IconOwner::Slot(m.index, k), i);
            }
        }
    }
    v
}

/// Sets (or with `None` clears) the icon of `key`. A container member's icon is part of its container's state: one undo
/// step.
fn set_icon(s: &mut State, key: usize, icon: Option<usize>) {
    if let Some((t, k, id)) = crate::edit::container::of_key(&s.session, key) {
        let icon = icon.and_then(|i| ICONS.get(i)).map(|&(_, i)| i);
        crate::container_ui::edit_own(s, t, k, id, crate::container::ICON, |m| m.icon = icon);
        return;
    }
    let Some(owner) = icon_owner(&s.session.project, key) else { return };
    put_icon(&mut s.session, owner, icon.and_then(|i| ICONS.get(i)).map(|&(_, i)| i));
}

impl Default for PlaylistState {
    fn default() -> Self {
        PlaylistState {
            auto_before: None,
            arr_first: Vec::new(),
            arr_before: None,
            tool: PlTool::Draw,
            snap: EditorSnap::Main,
            source: None,
            picker: PickKind::Pattern,
            pick_scroll: 0.0,
            pick_rows: [PICK_ROW; 3],
            sel: Vec::new(),
            track: 0,
            jump_quantize: 0,
            key_root: 0,
            key_scale: -2,
            range: None,
            clipboard: Vec::new(),
            overlay: None,
            popup: None,
            edit: None,
            typein_norm: false,
            solo: None,
            zoom_back: None,
            hover_clip: None,
            hover_handle: None,
            arr_anchor: (300.0, 90.0),
            arr_added: None,
            stretch: false,
            stretch_base: Vec::new(),
            brush: None,
            brush_whole: false,
            row_h: ROW_H,
            last_header: None,
            last_clip: None,
            last_ruler: None,
            perf_clip_progress: true,
            perf_track_progress: false,
            perf_plus_scene: false,
            perf_velocity_subclips: true,
        }
    }
}

impl PlaylistState {
    /// Forget everything tied to the previous project (keeps tool, snap and the picker's item sizes; the track height
    /// comes with the project, `load_view`).
    pub fn reset(&mut self) {
        let (tool, snap, pick_rows) = (self.tool, self.snap, self.pick_rows);
        *self = PlaylistState { tool, snap, pick_rows, ..PlaylistState::default() };
    }

    /// The shown picker list's item pitch.
    pub fn pick_row(&self) -> f32 {
        self.pick_rows[self.picker as usize]
    }
}


// ---------------------------------------------------------------------------------------------------------
// Geometry

/// Height of a member row of a collapsed group: a thin strip showing its clips as bars (§6a).
pub const STRIP_H: f32 = 6.0;

/// Vertical layout of the tracks (§6a): every track's top in content pixels. Rows are `row_h` tall (`ROW_H` unless
/// zoomed); members of a collapsed group are `STRIP_H` strips.
#[derive(Debug, Clone, PartialEq)]
pub struct Rows {
    top: Vec<f32>,
    pub row_h: f32,
}

impl Rows {
    pub fn new(s: &State) -> Rows {
        let tracks = s.session.project.arrangement().map(|a| a.tracks.as_slice()).unwrap_or(&[]);
        // On the drawing grid, so tops and heights add up exactly (`PGeom::xs64`).
        let row_h = snap(f64::from(s.playlist.row_h.clamp(ROW_MIN, ROW_MAX)));
        let mut top = Vec::with_capacity(usize::from(TRACKS) + 1);
        let (mut y, mut collapsed) = (0.0, false);
        for t in 0..usize::from(TRACKS) {
            top.push(y);
            let tr = tracks.get(t);
            let grouped = t > 0 && tr.is_some_and(|x| x.grouped);
            if !grouped {
                collapsed = tr.is_some_and(|x| x.collapsed);
            }
            y += if grouped && collapsed { STRIP_H } else { row_h };
        }
        top.push(y);
        Rows { top, row_h }
    }

    /// A clip's height: its row less the 3 px gap.
    pub fn clip_h(&self) -> f32 {
        self.row_h - 3.0
    }

    pub fn top(&self, t: u16) -> f32 {
        self.top[usize::from(t.min(TRACKS))]
    }

    pub fn height(&self, t: u16) -> f32 {
        let i = usize::from(t.min(TRACKS - 1));
        self.top[i + 1] - self.top[i]
    }

    /// A collapsed group's member: drawn as a strip.
    pub fn strip(&self, t: u16) -> bool {
        self.height(t) < self.row_h - 0.5
    }

    /// The track at content height `y`.
    pub fn at(&self, y: f32) -> u16 {
        self.top.partition_point(|&v| v <= y).saturating_sub(1).min(usize::from(TRACKS) - 1) as u16
    }

    pub fn total(&self) -> f32 {
        self.top[usize::from(TRACKS)]
    }
}

/// Mapping between grid pixels and ticks / tracks for one frame.
#[derive(Debug, Clone)]
pub struct PGeom {
    pub grid: Rect,
    /// Pixels per tick.
    pub ppt: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub ppq: u32,
    pub bar_w: f32,
    pub rows: std::rc::Rc<Rows>,
}

/// `v` on the grid of 1/256 px that scrolled positions are drawn at (`PGeom::xs`).
pub fn snap64(v: f64) -> f64 {
    (v * 256.0 + 0.5).floor() / 256.0
}

/// [`snap64`] as a drawing coordinate.
pub fn snap(v: f64) -> f32 {
    snap64(v) as f32
}

impl PGeom {
    pub fn new(s: &State, grid: Rect) -> PGeom {
        let ppq = u32::from(s.session.project.ppq.max(4));
        let bar_w = s.playlist_bar_w;
        let rows = std::rc::Rc::new(Rows::new(s));
        PGeom { grid, ppt: bar_w / (ppq * 4) as f32, scroll_x: s.playlist_scroll.0, scroll_y: s.playlist_scroll.1, ppq, bar_w, rows }
    }

    /// Screen x of content x `px` (pixels from the song start), exact on the 1/256 px grid. Every position the
    /// playlist draws is such a point plus a fixed offset, computed in f64: a scroll by whole device pixels then moves
    /// every shape by exactly that much, so moving the drawn pixels (`App::playlist_scrolled`) equals a repaint.
    pub fn xs64(&self, px: f64) -> f64 {
        snap64(f64::from(self.grid.x) - f64::from(self.scroll_x) + px)
    }

    pub fn xs(&self, px: f64) -> f32 {
        self.xs64(px) as f32
    }

    /// Screen x of `tick`, unrounded to f32 (see [`PGeom::xs64`]).
    pub fn x64(&self, tick: f64) -> f64 {
        self.xs64(tick * f64::from(self.ppt))
    }

    pub fn x_of(&self, tick: f32) -> f32 {
        self.x64(f64::from(tick)) as f32
    }

    pub fn tick_at(&self, x: f32) -> f32 {
        (x - self.grid.x + self.scroll_x) / self.ppt
    }

    pub fn y_of(&self, track: u16) -> f32 {
        snap(f64::from(self.grid.y) - f64::from(self.scroll_y) + f64::from(self.rows.top(track)))
    }

    pub fn track_at(&self, y: f32) -> u16 {
        self.rows.at(y - self.grid.y + self.scroll_y)
    }

    /// A clip's rectangle: the row less its 3 px gap, or a thin bar on a collapsed group's strip (§6a).
    pub fn clip_rect(&self, c: &Clip) -> Rect {
        let x = self.x64(f64::from(c.position));
        let w = ((self.x64(f64::from(c.position) + f64::from(c.length)) - x) as f32).max(3.0);
        let x = x as f32;
        if self.rows.strip(c.track) {
            return Rect::new(x, self.y_of(c.track) + 1.0, w, STRIP_H - 2.0);
        }
        Rect::new(x, self.y_of(c.track), w, self.rows.clip_h())
    }

    /// `clip_rect` for drawing: an edge further than 2048 px outside the grid is pulled in to that distance, so every
    /// drawn position stays small and exact on the drawing grid (`PGeom::xs64`); nothing drawn from an edge reaches
    /// that far. Also the clip's left edge in f64, where the content is measured from.
    pub fn clip_draw_rect(&self, c: &Clip) -> (Rect, f64) {
        const FAR: f64 = 2048.0;
        let r = self.clip_rect(c);
        let x = self.x64(f64::from(c.position));
        let x0 = x.max(f64::from(self.grid.x) - FAR);
        let x1 = (x + f64::from(r.w)).min(f64::from(self.grid.right()) + FAR);
        (Rect::new(x0 as f32, r.y, (x1 - x0).max(0.0) as f32, r.h), x)
    }

    /// The body of a clip below its title strip (automation curves, notes, waveforms).
    pub fn body(&self, c: &Clip) -> Rect {
        let r = self.clip_rect(c);
        Rect::new(r.x, r.y + TITLE_H, r.w, (self.rows.clip_h() - TITLE_H - 1.0).max(1.0))
    }
}

// ---------------------------------------------------------------------------------------------------------
// Time markers (§7a)

/// Add one every `n` bars (§7a): "<base> #1", "<base> #2" … every `n` bars from the time selection's start until its
/// end, over the whole song without one (OS).
fn add_every(s: &mut State, n: u32, base: &str) {
    let end = clips(&s.session).iter().map(|c| c.end()).max().unwrap_or(0);
    let (a, b) = s.playlist.range.unwrap_or((0, end));
    let step = (bar(&s.session) * n).max(1);
    let all = (a..b).step_by(step as usize).enumerate().map(|(k, t)| TimeMarker::new(t, &format!("{base} #{}", k + 1))).collect();
    add_markers(s, all);
}

/// Markers `all` added, one step.
fn add_markers(s: &mut State, all: Vec<TimeMarker>) {
    let commands = all.iter().map(|m| Command::AddMarker { marker: crate::control::command::MarkerIn::of(m) }).collect();
    if let Some(e) = arr_apply(s, ARRANGER_EDIT, commands) {
        s.message = Some(e);
    }
}

/// Marker `i`'s id, for a command.
fn marker_id(s: &mut State, i: usize) -> Option<u32> {
    if markers(&s.session).iter().any(|m| m.id.is_none()) {
        crate::control_ui::settle_ids(s);
    }
    markers(&s.session).get(i).map(|m| m.id.0)
}

/// `Command::SetMarker` on marker `i` setting nothing yet.
fn marker_cmd(s: &mut State, i: usize) -> Option<Command> {
    Some(Command::SetMarker { marker: marker_id(s, i)?, position: None, name: None, kind: None, numerator: None, denominator: None })
}

/// Track `t`'s name as drawn: the user's, else its default ("Track 3") in the language chosen. `track_name` is the
/// English one, for files and the session's own text.
pub fn track_shown(s: &crate::session::Session, t: u16) -> String {
    track_info(s, t).and_then(|t| t.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| os_lang::tr!("Track {}", t + 1))
}

/// A clip source's name as drawn: the user's, else its default ("Pattern 2", "Channel 4") in the language chosen.
pub fn source_shown(s: &crate::session::Session, src: ClipSource) -> String {
    match src {
        ClipSource::Pattern(n) => s.project.pattern(n).and_then(|p| p.name.clone()).unwrap_or_else(|| os_lang::tr!("Pattern {}", n)),
        ClipSource::Channel(c) => channel_of(s, c).and_then(|ch| ch.name.clone()).unwrap_or_else(|| os_lang::tr!("Channel {}", c + 1)),
    }
}

/// The current arrangement's name as drawn: the user's, else "Arrangement" in the language chosen.
pub fn arrangement_shown(s: &crate::session::Session) -> String {
    s.project.arrangement().and_then(|a| a.name.clone()).unwrap_or_else(|| os_lang::owned("Arrangement"))
}

/// The current clip source (the current pattern unless another was picked).
pub fn source(s: &State) -> ClipSource {
    s.playlist.source.unwrap_or(ClipSource::Pattern(s.pattern().max(1)))
}

/// The source Draw and Paint place on `track`: the one it is locked to, else the current one (`source`).
pub fn source_for(s: &State, track: u16) -> ClipSource {
    track_info(&s.session, track).and_then(|t| t.clip_lock).unwrap_or_else(|| source(s))
}

/// What clips sharing source `src` are (`crate::motion::key`): they flash together (spec: ui/animations.md §4.7).
pub fn source_key(src: ClipSource) -> u64 {
    crate::motion::key(match src {
        ClipSource::Pattern(n) => (0u8, n),
        ClipSource::Channel(ch) => (1u8, ch),
    })
}

/// The playlist's snap setting with Main read as the global snap (§4); Events and Markers have no unit, as (none).
pub fn grid_snap(s: &State) -> Snap {
    s.playlist.snap.grid(s.global_snap.now).unwrap_or(Snap::None)
}

/// `sn`'s unit in ticks in the playlist: as [`Snap::ticks`], but a bar is the project's (its time signature).
pub fn snap_ticks(s: &State, sn: Snap, bar_w: f32) -> u32 {
    match sn {
        Snap::Bar => s.session.project.bar_ticks(),
        sn => sn.ticks(ppq(&s.session), bar_w),
    }
}

/// The playlist's current snap unit in ticks at the zoom `bar_w` ([`snap_ticks`]).
pub fn snap_unit(s: &State, bar_w: f32) -> u32 {
    snap_ticks(s, grid_snap(s), bar_w)
}

/// Events and Markers catch a target this close: in FL's playlist a click 6.4 px from a marker landed on it, 7.6 and
/// 8.4 px away on the tick under the pointer (ui/playlist.md §4).
const CATCH_PX: f32 = 7.0;

/// What Events and Markers catch in the playlist: its time markers (measured), or the starts and ends of the
/// arrangement's clips (`skip`: clips being dragged; Lemon Studio's reading of the piano roll's rule); the one nearest
/// `tick` within 7 px.
fn catch(s: &State, g: &PGeom, tick: f32, skip: &[usize]) -> Option<u32> {
    let targets: Vec<u32> = match s.playlist.snap {
        EditorSnap::Events => clips(&s.session).iter().enumerate().filter(|(i, _)| !skip.contains(i)).flat_map(|(_, c)| [c.position, c.end()]).collect(),
        EditorSnap::Markers => markers(&s.session).iter().map(|m| m.position).collect(),
        _ => return None,
    };
    targets.into_iter().map(|t| (t, (t as f32 - tick).abs() * g.ppt)).filter(|&(_, px)| px <= CATCH_PX).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(t, _)| t)
}

/// Where a click at `tick` lands (§4): the nearest unit (Cell: the start of the cell it is in), the tick under the
/// pointer for (none); under Events and Markers a clip edge or marker within 7 px, else the tick. Alt: no snapping.
pub fn snap_place(s: &State, g: &PGeom, tick: f32, alt: bool) -> u32 {
    let t = tick.max(0.0);
    if !alt && let Some(c) = catch(s, g, t, &[]) {
        return c;
    }
    let sn = grid_snap(s);
    if alt || sn == Snap::None {
        return t as u32;
    }
    let bars = Bars::new(&s.session);
    if sn == Snap::Bar {
        return bars.nearest(t);
    }
    // Units count from the start of the bar the tick is in (the same as from 0 while every bar is a multiple of it).
    let u = snap_ticks(s, sn, g.bar_w);
    let o = bars.floor(t as u32);
    let r = t - o as f32;
    o + if sn == Snap::Cell { r as u32 / u * u } else { (r / u as f32).round() as u32 * u }
}

/// The song position set on the ruler: down to the unit (Alt: the tick under the pointer).
fn snap_down(s: &State, g: &PGeom, tick: f32, alt: bool) -> u32 {
    let t = tick.max(0.0) as u32;
    if alt {
        return t;
    }
    if let Some(c) = catch(s, g, tick.max(0.0), &[]) {
        return c;
    }
    let o = Bars::new(&s.session).floor(t);
    let u = snap_unit(s, g.bar_w);
    t - (t - o) % u
}

/// A drag's delta for the edge at `from` (a moved clip's start, a resized edge): under Events and Markers the edge goes
/// to a clip edge or marker within 7 px (`skip`: the dragged clips); otherwise [`snap_delta`].
fn snap_edge(s: &State, g: &PGeom, from: u32, dt: f32, alt: bool, skip: &[usize]) -> i64 {
    match catch(s, g, from as f32 + dt, skip) {
        Some(c) if !alt => i64::from(c) - i64::from(from),
        _ => snap_delta(s, g, dt, alt),
    }
}

/// Snap a tick delta to the nearest snap unit.
pub fn snap_delta(s: &State, g: &PGeom, dt: f32, alt: bool) -> i64 {
    if alt {
        return dt.round() as i64;
    }
    let u = snap_unit(s, g.bar_w) as f32;
    ((dt / u).round() * u) as i64
}

/// Place a clip of the current source on `track` at `tick`; returns its index. With a brush of that source the clip
/// is a copy of it (§3): every property but its place, mute, group and selection.
pub fn place(s: &mut State, track: u16, tick: u32) -> usize {
    let src = source_for(s, track);
    let brush = brush(s);
    place_in(&mut s.session, src, track, tick, brush)
}

/// The clip brush as the session's `place_in` takes it.
pub fn brush(s: &State) -> Option<crate::edit::playlist::Brush> {
    s.playlist.brush.map(|c| (c, s.playlist.brush_whole))
}

/// The brush's source and the length its next clip gets (the one-click take, `one_click::tick_in`).
pub fn brush_len(s: &State) -> Option<(ClipSource, u32)> {
    let b = s.playlist.brush?;
    Some((b.source, if s.playlist.brush_whole { source_len(&s.session, b.source) } else { b.length }))
}

/// Clip `c` becomes the brush (§3).
pub fn set_brush(s: &mut State, c: Clip) {
    s.playlist.brush_whole = c.window.is_none() && c.length == source_len(&s.session, c.source);
    s.playlist.brush = Some(c);
}

/// A source picked in the picker becomes the current one. The brush keeps only its length and window when it is of
/// that source (no fades, no gain), and goes when it is of another (FL, measured for issue #381; spec:
/// ui/playlist.md §3).
pub fn pick_source(s: &mut State, src: ClipSource) {
    s.playlist.source = Some(src);
    if let ClipSource::Pattern(n) = src {
        s.set_pattern(n);
    }
    s.playlist.brush = match s.playlist.brush {
        Some(b) if b.source == src => Some(Clip { window: b.window, ..fresh_clip(&s.session, src, b.length) }),
        _ => None,
    };
}

/// Delete clips by index (selection indices are remapped). They ripple away (spec: ui/animations.md §4.10).
pub fn delete(s: &mut State, mut idx: Vec<usize>) {
    idx.sort_unstable();
    idx.dedup();
    let arrangement = s.session.project.current_arrangement;
    for &i in &idx {
        if let Some(c) = clips(&s.session).get(i).copied() {
            let selected = s.playlist.sel.contains(&i);
            s.motion.borrow_mut().ripple(c, selected, arrangement);
        }
    }
    remove(s, idx);
}

/// Delete clips by index with no ripple, for edits that move what is around them too. `idx` is sorted, without
/// duplicates.
fn remove(s: &mut State, idx: Vec<usize>) {
    let a = arr_mut(&mut s.session);
    for &i in idx.iter().rev() {
        if i < a.clips.len() {
            a.clips.remove(i);
        }
    }
    let sel = std::mem::take(&mut s.playlist.sel);
    s.playlist.sel = sel.into_iter().filter(|i| !idx.contains(i)).map(|i| i - idx.iter().filter(|&&d| d < i).count()).collect();
    s.playlist.hover_clip = None;
    s.session.dirty = true;
}

/// Clips an edit applies to: the selection, else all.
pub fn targets(s: &State) -> Vec<usize> {
    if s.playlist.sel.is_empty() { (0..clips(&s.session).len()).collect() } else { s.playlist.sel.clone() }
}

/// Shift+G: put the selected clips (and the groups they belong to) into one new group. Returns how many.
pub fn group_clips(s: &mut State) -> usize {
    let idx = with_groups(&s.session, s.playlist.sel.clone());
    if idx.len() < 2 {
        return 0;
    }
    // The selected clips' own groups count as used (FL: group 1 + loose clips regrouped became group 2).
    let used: Vec<u16> = clips(&s.session).iter().map(Clip::group).collect();
    let g = free_group(&used);
    let arr = arr_mut(&mut s.session);
    for &i in &idx {
        if let Some(c) = arr.clips.get_mut(i) {
            c.set_group(g);
        }
    }
    s.playlist.sel = idx.clone();
    s.session.dirty = true;
    idx.len()
}

/// Alt+G / Alt+U: take the selected clips' groups apart and deselect them, as FL does. Returns how many clips
/// left a group.
pub fn ungroup_clips(s: &mut State) -> usize {
    let idx = with_groups(&s.session, s.playlist.sel.clone());
    let arr = arr_mut(&mut s.session);
    let mut n = 0;
    for &i in &idx {
        if let Some(c) = arr.clips.get_mut(i).filter(|c| c.group() != 0) {
            c.set_group(0);
            n += 1;
        }
    }
    if n > 0 {
        s.playlist.sel.retain(|i| !idx.contains(i));
        s.session.dirty = true;
    }
    n
}

/// Alt+wheel: change the track height by FL's 6 px steps around the track under the mouse (§6).
pub fn zoom_rows(s: &mut State, grid: Rect, y: f32, notches: f32) {
    let row = s.playlist.row_h + ROW_STEP * notches.round();
    set_row_h(s, grid, y, row);
}

/// Set the track height (clamped to [`ROW_MIN`]..[`ROW_MAX`], whole 2 px steps like the saved view's 16 + 2h),
/// keeping the track at window y `y` in place.
pub fn set_row_h(s: &mut State, grid: Rect, y: f32, row: f32) {
    let rows = Rows::new(s);
    let cy = s.playlist_scroll.1 + (y - grid.y);
    let t = rows.at(cy.max(0.0));
    let frac = ((cy - rows.top(t)) / rows.height(t).max(1.0)).clamp(0.0, 1.0);
    s.playlist.row_h = ((row / 2.0).round() * 2.0).clamp(ROW_MIN, ROW_MAX);
    let rows = Rows::new(s);
    s.playlist_scroll.1 = (rows.top(t) + frac * rows.height(t) - (y - grid.y)).max(0.0);
}

/// Set the shown picker list's item pitch (clamped to [`PICK_ROW`]..[`PICK_ROW_MAX`], whole pixels), keeping the item at
/// the middle of the list's `view` (its height) in place.
pub fn set_pick_row(s: &mut State, view: f32, row: f32) {
    // The list's content: 3 px down, the items, 1 px under them (`views::playlist::picker`).
    let n = crate::views::playlist::pick_items(s).len() as f32;
    let max = |pitch: f32| (n * pitch + 4.0 - view).max(0.0);
    let old = s.playlist.pick_row();
    let scroll = s.playlist.pick_scroll.min(max(old));
    let mid = ((scroll + view / 2.0 - 3.0) / old).clamp(0.0, n);
    let new = row.round().clamp(PICK_ROW, PICK_ROW_MAX);
    s.playlist.pick_rows[s.playlist.picker as usize] = new;
    s.playlist.pick_scroll = (3.0 + mid * new - view / 2.0).clamp(0.0, max(new));
}

/// Take the project's stored playlist view (event 242): track height, time zoom and scroll (spec:
/// flp/events/playlist.md "Arranger view"). A project without one gets the default height. The song position starts
/// at the Start marker (§7a).
pub fn load_view(s: &mut State) {
    s.session.song_pos = start_marker(&s.session).unwrap_or(0);
    s.playlist.row_h = ROW_H;
    let Some(v) = s.session.project.playlist_view else { return };
    s.playlist.row_h = (v.row_px() as f32).clamp(ROW_MIN, ROW_MAX);
    let tpp = v.ticks_per_px();
    if tpp.is_finite() && tpp > 0.0 {
        s.playlist_bar_w = (f64::from(ref_bar(&s.session)) / tpp).clamp(4.0, 600.0) as f32;
        let left = v.left();
        let tpp = f64::from(ref_bar(&s.session)) / f64::from(s.playlist_bar_w);
        s.playlist_scroll.0 = if left.is_finite() { (left / tpp).max(0.0) as f32 } else { 0.0 };
    }
    s.playlist_scroll.1 = v.scroll_y() as f32;
}

/// Write the playlist's track height, time zoom and scroll into the project for saving (event 242).
pub fn store_view(s: &mut State) {
    let mut v = s.session.project.playlist_view.unwrap_or_else(|| os_model::PlaylistView::new(s.session.project.ppq));
    let tpp = f64::from(ref_bar(&s.session)) / f64::from(s.playlist_bar_w.max(1.0));
    v.set_ticks_per_px(tpp);
    v.set_left(f64::from(s.playlist_scroll.0) * tpp);
    v.set_scroll_y(s.playlist_scroll.1.max(0.0).round() as u32);
    v.set_height(((s.playlist.row_h.clamp(ROW_MIN, ROW_MAX) - ROW_MIN) / 2.0).round() as u32);
    crate::edit::playlist::put_view(&mut s.session, v);
}

/// Shift+Tab: the next of the common snap settings (Line, Cell, Beat, Bar, none); from any other setting, Line.
pub fn next_snap(p: EditorSnap) -> EditorSnap {
    const CYCLE: [Snap; 5] = [Snap::Line, Snap::Cell, Snap::Beat, Snap::Bar, Snap::None];
    let at = match p {
        EditorSnap::Grid(sn) => CYCLE.iter().position(|&x| x == sn),
        _ => None,
    };
    EditorSnap::Grid(at.map_or(Snap::Line, |i| CYCLE[(i + 1) % CYCLE.len()]))
}

/// Stretch mode (§9b): an audio clip resized to `len` ticks at `pos` keeps showing the same part of its sample: its
/// channel's stretch time becomes the whole sample's stretched length times the new / old clip length, the multiplier
/// back at 1, the method and pitch kept (FL does this). False when not stretching.
pub fn stretch_clip(s: &mut State, i: usize, orig: &Clip, pos: u32, len: u32) -> bool {
    let ClipSource::Channel(ch) = orig.source else { return false };
    let Some(&(_, base)) = s.playlist.stretch_base.iter().find(|b| b.0 == ch) else { return false };
    // Up to Lemon Sampler's longest TIME.
    let beats = (base * f64::from(len) / f64::from(orig.length.max(1))).clamp(1.0 / 192.0, 4096.0);
    crate::edit::playlist::set_stretch_time(&mut s.session, ch, beats);
    // The length that time allows (clamped), the window unchanged.
    let len = (f64::from(orig.length) * beats / base).round().max(1.0) as u32;
    let end = orig.position + orig.length;
    if let Some(c) = arr_mut(&mut s.session).clips.get_mut(i) {
        c.length = len;
        c.position = if pos != orig.position { end.saturating_sub(len) } else { pos };
    }
    s.session.dirty = true;
    true
}

/// What clip `i` of `count` is known by as it glides (`Motion::clip_glide`). Clips deleted or added change the count,
/// so a glide doesn't pass to the clip that takes the index.
pub fn glide_key(i: usize, count: usize) -> u64 {
    crate::motion::key(("clip glide", i, count))
}

/// Ctrl+B: duplicate the selection (or all clips) right after itself, or by the time selection's length.
pub fn duplicate(s: &mut State) {
    let idx = targets(s);
    let cs: Vec<Clip> = idx.iter().filter_map(|&i| clips(&s.session).get(i).copied()).collect();
    let (Some(a), Some(b)) = (cs.iter().map(|c| c.position).min(), cs.iter().map(Clip::end).max()) else { return };
    let span = match s.playlist.range {
        Some((r0, r1)) if r1 > r0 => r1 - r0,
        _ => {
            // Whole bars, as FL duplicates sections.
            let bar = bar(&s.session);
            (b - a).div_ceil(bar) * bar
        }
    };
    let arr = arr_mut(&mut s.session);
    let first = arr.clips.len();
    for c in cs {
        let mut n = c;
        n.position += span;
        n.set_id(0);
        arr.clips.push(n);
    }
    let n = arr.clips.len();
    regroup_copies(&mut s.session, first);
    s.playlist.sel = (first..n).collect();
    if let Some((r0, r1)) = s.playlist.range {
        s.playlist.range = Some((r0 + span, r1 + span));
    }
    s.session.dirty = true;
}

pub fn copy(s: &mut State) {
    let idx = if s.playlist.sel.is_empty() { Vec::new() } else { s.playlist.sel.clone() };
    s.playlist.clipboard = idx.iter().filter_map(|&i| clips(&s.session).get(i).copied()).collect();
}

/// Paste at the song position, keeping the clips' tracks and spacing.
pub fn paste(s: &mut State) {
    let cb = s.playlist.clipboard.clone();
    let Some(first) = cb.iter().map(|c| c.position).min() else { return };
    let at = s.session.song_pos;
    let arr = arr_mut(&mut s.session);
    let start = arr.clips.len();
    for c in cb {
        let mut n = c;
        n.position = at + (c.position - first);
        n.set_id(0);
        arr.clips.push(n);
    }
    let n = arr.clips.len();
    regroup_copies(&mut s.session, start);
    s.playlist.sel = (start..n).collect();
    s.session.dirty = true;
}

/// Ctrl+Insert, and Ctrl+Alt+Insert (Slice and insert space, spec: ui/playlist-chop.md §2): insert the time
/// selection's length of empty space at its start (all tracks), slicing the clips that cross it; without a time
/// selection, one bar at the song position (§5, OS).
pub fn insert_space(s: &mut State) -> (u32, u32) {
    let (r0, r1) = s.playlist.range.filter(|r| r.1 > r.0).unwrap_or_else(|| (s.session.song_pos, s.session.song_pos + bar(&s.session)));
    let len = r1 - r0;
    let ids: Vec<usize> = clips(&s.session).iter().enumerate().filter(|(_, c)| c.position < r0 && c.end() > r0).map(|(i, _)| i).collect();
    for i in ids {
        split(&mut s.session, i, r0);
    }
    let arr = arr_mut(&mut s.session);
    for c in &mut arr.clips {
        if c.position >= r0 {
            c.position += len;
        }
    }
    for m in &mut arr.markers {
        if m.position >= r0 {
            m.position += len;
        }
    }
    s.session.dirty = true;
    (r0, r1)
}

/// Ctrl+Delete: remove the time selection and pull later clips left.
pub fn delete_space(s: &mut State) -> bool {
    let Some((r0, r1)) = s.playlist.range.filter(|r| r.1 > r.0) else { return false };
    let len = r1 - r0;
    // Cut clips at both edges, drop what lies inside, move the rest.
    for t in [r0, r1] {
        let ids: Vec<usize> = clips(&s.session).iter().enumerate().filter(|(_, c)| c.position < t && c.end() > t).map(|(i, _)| i).collect();
        for i in ids {
            split(&mut s.session, i, t);
        }
    }
    let inside: Vec<usize> = clips(&s.session).iter().enumerate().filter(|(_, c)| c.position >= r0 && c.end() <= r1).map(|(i, _)| i).collect();
    remove(s, inside);
    let arr = arr_mut(&mut s.session);
    for c in &mut arr.clips {
        if c.position >= r1 {
            c.position -= len;
        }
    }
    arr.markers.retain(|m| m.position < r0 || m.position >= r1);
    for m in &mut arr.markers {
        if m.position >= r1 {
            m.position -= len;
        }
    }
    s.playlist.sel.clear();
    s.session.dirty = true;
    true
}

/// Shift+Up / Down: move the selected clips' tracks (or the selected track) and their clips by `d`, swapping with
/// the neighbours (track names, colours and states go along).
pub fn shift_tracks(s: &mut State, d: i32) {
    let sel = s.playlist.sel.clone();
    if !sel.is_empty() {
        clip_ids(s);
        let all = clips(&s.session);
        let lo = sel.iter().filter_map(|&i| all.get(i)).map(|c| i32::from(c.track)).min().unwrap_or(0);
        let hi = sel.iter().filter_map(|&i| all.get(i)).map(|c| i32::from(c.track)).max().unwrap_or(0);
        if lo + d < 0 || hi + d >= i32::from(TRACKS) {
            return;
        }
        // The playlist's tracks are 1-based in commands.
        let commands = sel
            .iter()
            .filter_map(|&i| all.get(i))
            .map(|c| Command::SetClip { clip: c.id.0, position: None, track: Some((i32::from(c.track) + d) as u16 + 1), length: None, muted: None })
            .collect();
        if let Some(e) = arr_apply(s, ARRANGER_EDIT, commands) {
            s.message = Some(e);
        }
        return;
    }
    let t = i32::from(s.playlist.track);
    let u = t + d;
    if u < 0 || u >= i32::from(TRACKS) {
        return;
    }
    if let Some(e) = arr_apply(s, ARRANGER_EDIT, vec![Command::SwapPlaylistTracks { track: t as u16 + 1, with: u as u16 + 1 }]) {
        s.message = Some(e);
    }
    s.playlist.track = u as u16;
}

/// Delete track `t` with its clips (the rest move up).
pub fn delete_track(s: &mut State, t: u16) {
    let gone: Vec<usize> = clips(&s.session).iter().enumerate().filter(|(_, c)| c.track == t).map(|(i, _)| i).collect();
    remove(s, gone);
    let arr = arr_mut(&mut s.session);
    for c in &mut arr.clips {
        if c.track > t {
            c.track -= 1;
        }
    }
    let n = arr.tracks.len();
    for k in usize::from(t)..n - 1 {
        let next = arr.tracks[k + 1].clone();
        arr.tracks[k] = PlaylistTrack { number: arr.tracks[k].number, ..next };
    }
    arr.tracks[n - 1] = PlaylistTrack::new(n as u32);
    s.session.dirty = true;
}

/// Track LED: mute / unmute only this track. During a solo the other tracks stay as they are and the solo is over (its
/// saved states are forgotten), with "Restore previous state after solo" on or off, as in the channel rack and the
/// mixer: unmuting a second track after a solo leaves both on.
pub fn toggle_track(s: &mut State, t: u16) {
    s.playlist.solo = None;
    let mut on = tracks_on(s);
    if let Some(v) = on.get_mut(usize::from(t)) {
        *v = !*v;
    }
    put_tracks_on(s, on);
}

/// Ctrl+click / right-click on the LED: solo the track (others muted); again ends the solo (see [`end_solo`]). A solo
/// moved to another track keeps the states from before the first one.
pub fn toggle_solo(s: &mut State, t: u16) {
    // A solo no longer in effect (another arrangement shown, tracks moved or an undo since) is over: its saved states
    // belong to the tracks as they were, as in the channel rack and the mixer.
    if !solo_in_effect(s) {
        s.playlist.solo = None;
    }
    let mut states = tracks_on(s);
    if let Some((was, _)) = s.playlist.solo {
        states = end_solo(s);
        if was == t {
            return put_tracks_on(s, states);
        }
    }
    let on = (0..states.len()).map(|k| k == usize::from(t)).collect();
    s.playlist.solo = Some((t, states));
    put_tracks_on(s, on);
}

/// Whether the last solo still holds: its track alone on, in a playlist of as many tracks as when it started.
fn solo_in_effect(s: &mut State) -> bool {
    let Some((t, states)) = s.playlist.solo.clone() else { return false };
    let on = tracks_on(s);
    on.len() == states.len() && on.iter().enumerate().all(|(k, &v)| v == (k == usize::from(t)))
}

/// Unsolo: every track on, or, with "Restore previous state after solo" on, the states from before the solo (spec:
/// ui/settings-choices.md "Miscellaneous").
/// The states the solo ends with (the solo is over); the states now without one.
fn end_solo(s: &mut State) -> Vec<bool> {
    let now = tracks_on(s);
    match s.playlist.solo.take() {
        Some((_, states)) => {
            let back = crate::prefs::check(&crate::prefs::RESTORE_AFTER_SOLO);
            now.iter().enumerate().map(|(k, &v)| !back || states.get(k).copied().unwrap_or(v)).collect()
        }
        None => now,
    }
}

/// Make unique: a pattern clip gets its own copy of the pattern (§5).
pub fn make_unique(s: &mut State, idx: &[usize]) -> Vec<u16> {
    // Each pattern clip gets a copy of its pattern, numbered after the last; one step.
    arr_begin(s, ARRANGER_EDIT);
    let mut top = s.session.project.patterns.iter().map(|p| p.number).max().unwrap_or(0);
    let (mut made, mut copies) = (Vec::new(), Vec::new());
    for &i in idx {
        let Some(c) = clips(&s.session).get(i).copied() else { continue };
        let ClipSource::Pattern(n) = c.source else { continue };
        let next = top.max(n) + 1;
        top = next;
        let base = s.session.project.pattern(n).and_then(|p| p.name.clone()).unwrap_or_else(|| format!("Pattern {n}"));
        copies.push(Command::CopyPattern { from: n, to: next, name: Some(format!("{base} #2")) });
        if let Some(cl) = arr_mut(&mut s.session).clips.get_mut(i) {
            cl.source = ClipSource::Pattern(next);
        }
        made.push(next);
    }
    // The copies first, so the clips name patterns the project holds.
    if !arr_commit_first(s, copies) {
        return Vec::new();
    }
    if let Some(&next) = made.last() {
        s.playlist.source = Some(ClipSource::Pattern(next));
        s.set_pattern(next);
    }
    made
}

/// Make unique on an audio clip: the clip gets a copy of its channel (sample and settings), named as a clone, so a
/// change to one channel no longer reaches the other's clips. One undo step.
pub fn make_unique_audio(s: &mut State, i: usize) -> Option<String> {
    let ClipSource::Channel(ch) = clips(&s.session).get(i)?.source else { return None };
    crate::mixer::track_ids(s);
    clip_ids(s);
    let channel = s.session.project.channels.iter().find(|c| c.index == ch)?.id.0;
    let clip = clips(&s.session).get(i)?.id.0;
    // The copy, last in the rack, then the clip on it: one step.
    let then = move |s: &State, r: &[serde_json::Value]| -> Vec<Command> {
        let id = r.first().and_then(|v| v["channel"].as_u64()).unwrap_or(0) as u32;
        let p = &s.session.project;
        let list = clips(&s.session)
            .iter()
            .map(|x| {
                let mut c = crate::control::command::ClipIn::of(x, p);
                if x.id.0 == clip {
                    (c.pattern, c.channel) = (None, Some(id));
                }
                c
            })
            .collect();
        vec![Command::SetClips { clips: list }]
    };
    let r = crate::control_ui::command_then(s, "Make unique", vec![Command::CloneChannel { channel, at_end: true }], then);
    if let Err(e) = r {
        return Some(e);
    }
    let made = s.session.project.channels.last()?;
    let (index, name) = (made.index, made.name.clone().unwrap_or_default());
    s.playlist.source = Some(ClipSource::Channel(index));
    Some(os_lang::tr!("Made unique: {}", name))
}

/// Make unique as sample on an audio clip: the clip as it sounds alone (its part of the sample, fades, gain and the
/// channel's settings) is rendered to a new WAV file beside the project (`Rendered/`, as Consolidate), with a channel of
/// its own; the clip plays all of it from then on, with no trims, fades or gain of its own. One undo step.
pub fn make_unique_sample(s: &mut State, i: usize) -> String {
    let Some(c) = clips(&s.session).get(i).copied() else { return "Make unique as sample: no clip".into() };
    let ClipSource::Channel(ch) = c.source else { return "Make unique as sample: not an audio clip".into() };
    let Some(row) = s.session.project.channels.iter().position(|x| x.index == ch) else { return "Make unique as sample: the clip's channel is gone".into() };
    // The clip alone, at the start of a playing track; a fade the automatic crossfades derived from its neighbours
    // (no handle bit) is theirs, not the clip's.
    let mut p = s.session.project.clone();
    p.tempo = Some(s.tempo());
    let mut alone = c;
    alone.position = 0;
    alone.track = 0;
    alone.muted = false;
    if !alone.fade_in_set() {
        alone.set_fade_in_length(0.0);
    }
    if !alone.fade_out_set() {
        alone.set_fade_out_length(0.0);
    }
    if let Some(arr) = p.arrangement_mut() {
        arr.clips = vec![alone];
        for t in &mut arr.tracks {
            t.enabled = true;
        }
    }
    let rate = 44100;
    let mut lib = os_engine::SampleLibrary::new(crate::factory_folder::dir(&s.session.settings));
    let mut e = os_engine::Engine::new(&p, &mut lib, rate, os_engine::PlayMode::Song);
    let mut audio = e.render_all(512);
    let want = (os_engine::laws::tick_to_frame(f64::from(c.length), p.ppq, p.tick_tempo(s.tempo()), rate) as usize) * 2;
    audio.resize(want.max(2), 0.0);
    let dir = render_dir(s);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return format!("Make unique as sample: {e}");
    }
    let base: String = crate::edit::rack::channel_name(&s.session, row).chars().map(|c| if r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    let file = (1..).map(|k| dir.join(if k == 1 { format!("{base} (unique).wav") } else { format!("{base} (unique {k}).wav") })).find(|f| !f.exists()).expect("unbounded");
    let written = std::fs::File::create(&file).and_then(|f| {
        let mut w = std::io::BufWriter::new(f);
        os_engine::wav::write_f32_stereo(&mut w, rate, &audio)
    });
    if let Err(e) = written {
        return format!("Make unique as sample: {e}");
    }
    let path = file.to_string_lossy().into_owned();
    if s.session.samples.wave(&s.session.settings, &path).is_none() {
        return format!("Make unique as sample: could not read back {}", file.display());
    }
    // A plain audio clip channel for the new sample, on the old one's mixer track and in its colour, and the clip
    // playing all of it: one step.
    crate::mixer::track_ids(s);
    clip_ids(s);
    let old = &s.session.project.channels[row];
    let add = Command::AddChannel {
        name: std::path::Path::new(&path).file_stem().map(|n| n.to_string_lossy().into_owned()),
        plugin: None,
        sample: Some(path.clone()),
        track: crate::edit::mixer::track(&s.session, old.mixer_track).map(|m| m.id.0),
        kind: Some("audio_clip".into()),
        color: crate::control::command::color_text(old.color),
        target: None,
        points: Vec::new(),
        children: Vec::new(),
        state: None,
    };
    let clip = clips(&s.session)[i].id.0;
    let then = move |s: &State, r: &[serde_json::Value]| -> Vec<Command> {
        let id = r.first().and_then(|v| v["channel"].as_u64()).unwrap_or(0) as u32;
        let p = &s.session.project;
        let list = clips(&s.session)
            .iter()
            .map(|x| {
                if x.id.0 != clip {
                    return crate::control::command::ClipIn::of(x, p);
                }
                let mut cl = *x;
                cl.window = None;
                cl.set_gain(1.0);
                cl.set_fade_in(None);
                cl.set_fade_out(None);
                cl.set_fade_in_tension(0.0);
                cl.set_fade_out_tension(0.0);
                // Its pitch, pan and reverse are in the new sample too.
                cl.props = Default::default();
                let mut c = crate::control::command::ClipIn::of(&cl, p);
                (c.pattern, c.channel) = (None, Some(id));
                c
            })
            .collect();
        vec![Command::SetClips { clips: list }]
    };
    if let Err(e) = crate::control_ui::command_then(s, "Make unique as sample", vec![add], then) {
        return format!("Make unique as sample: {e}");
    }
    if let Some(index) = s.session.project.channels.last().map(|c| c.index) {
        s.playlist.source = Some(ClipSource::Channel(index));
    }
    format!("Made unique as sample: {}", file.display())
}

/// First track at or below `from` with no clips overlapping `[a, b)`.
pub fn free_track(s: &State, from: u16, a: u32, b: u32) -> u16 {
    (from..TRACKS).find(|&t| !clips(&s.session).iter().any(|c| c.track == t && c.position < b && c.end() > a)).unwrap_or(from)
}

/// The track below the last one that has clips.
pub fn track_after_used(s: &State) -> u16 {
    clips(&s.session).iter().map(|c| c.track + 1).max().unwrap_or(0).min(TRACKS - 1)
}

/// Create an automation clip for `target` (§8): a new type-5 channel named `name` (its colour from
/// `State::clip_colors`), two flat points at `value`,
/// a clip over the time selection, else `automation_span` (spec: plugins/plugin-parameters.md §5), on the first free
/// track below the last used one. The channel becomes the rack's only selected one, in the filter group "Automation"
/// with the filter on it, as the original's rack shows after every Create automation clip (spec: ui/channel-rack.md
/// §19, measured 2026-11-02).
pub fn create_automation(s: &mut State, tgt: u32, name: &str, value: f64) -> u16 {
    create_automation_over(s, tgt, name, value, None)
}

/// `create_automation` with the clip from tick `a` to `b`, on the first free track from `track` on, when `over` gives
/// them (Audio clip ▸ Automate, spec: ui/automation-targets.md §1).
pub fn create_automation_over(s: &mut State, tgt: u32, name: &str, value: f64, over: Option<(u32, u32, u16)>) -> u16 {
    // One undo step, "Create automation clip": the channel, its group and the filter, the clip and the control's start
    // value while "Initialize controls automatically" is on (spec: ui/settings-choices.md "Advanced: Initialize
    // controls automatically").
    let value = value.clamp(0.0, 1.0);
    let init = crate::init::automatic(&s.session.settings, tgt, value).is_some();
    crate::control_ui::settle_ids(s);
    crate::follow::keep_rack_view(s);
    let name = unique_channel_name(&s.session, name);
    let index = s.session.project.channels.iter().map(|c| c.index + 1).max().unwrap_or(0);
    let (a, b) = match (over, s.playlist.range) {
        (Some((a, b, _)), _) => (a, b),
        (None, Some((r0, r1))) if r1 > r0 => (r0, r1),
        _ => automation_span(s),
    };
    let beats = f64::from(b - a) / f64::from(ppq(&s.session));
    let points = os_flp::project::new_automation(index, tgt, value, beats).points.iter().map(crate::control::command::PointIn::of).collect();
    // Spec: ui/settings-choices.md "Light mode and clip note colours (2026-10-16)" (`clip_colors`).
    let color = crate::control::command::color_text(Some(s.session.clip_colors.new_channel(index)));
    let first = vec![Command::AddChannel { name: Some(name), plugin: None, sample: None, track: None, kind: Some("automation".into()), color, target: Some(tgt), points, children: Vec::new(), state: None }];
    let track = free_track(s, over.map_or_else(|| track_after_used(s), |o| o.2), a, b);
    let made = crate::control_ui::command_then(s, crate::history::CREATE_AUTOMATION, first, |s, r| {
        let id = r.first().and_then(|v| v["channel"].as_u64()).map(|id| id as u32);
        let Some(row) = s.session.project.channels.iter().position(|c| Some(c.id.0) == id) else { return Vec::new() };
        let mut v: Vec<Command> = crate::rack::join_group_cmd(s, row, "Automation").into_iter().collect();
        v.push(Command::AddClip { track: track + 1, position: a, length: Some(b - a), pattern: None, channel: id });
        if init {
            v.push(Command::SetStartValue { target: tgt, value: Some(value) });
        }
        v
    });
    if let Err(e) = made {
        s.message = Some(e);
        return index;
    }
    if let Some(row) = s.session.project.channels.iter().position(|c| c.index == index) {
        s.selected_channel = row;
        s.rack.select_only(row);
    }
    if let Some(i) = clips(&s.session).iter().rposition(|c| c.source == ClipSource::Channel(index)) {
        s.playlist.sel = vec![i];
    }
    s.playlist.source = Some(ClipSource::Channel(index));
    s.playlist.picker = PickKind::Automation;
    index
}

/// Turn into automation clip (spec: ui/event-editor.md §5): an automation clip channel at the end of the rack named
/// `name` (made unique), linked to `target`, with `points`, in the rack group "Automation" and the playlist's clip
/// source, as ADD > Automation clip makes one; the control's events leave the selected pattern. One undo step.
/// Returns its rack row.
pub fn automation_channel(s: &mut State, target: u32, name: &str, points: Vec<os_model::AutoPoint>) -> usize {
    crate::control_ui::settle_ids(s);
    crate::follow::keep_rack_view(s);
    let name = unique_channel_name(&s.session, name);
    let index = s.session.project.channels.iter().map(|c| c.index + 1).max().unwrap_or(0);
    let color = crate::control::command::color_text(Some(s.session.clip_colors.new_channel(index)));
    let points = points.iter().map(crate::control::command::PointIn::of).collect();
    let first = vec![Command::AddChannel { name: Some(name), plugin: None, sample: None, track: None, kind: Some("automation".into()), color, target: Some(target), points, children: Vec::new(), state: None }];
    let n = s.pattern();
    let made = crate::control_ui::command_then(s, crate::events::TURN_INTO_CLIP, first, |s, r| {
        let id = r.first().and_then(|v| v["channel"].as_u64()).map(|id| id as u32);
        let Some(row) = s.session.project.channels.iter().position(|c| Some(c.id.0) == id) else { return Vec::new() };
        let mut v: Vec<Command> = crate::rack::join_group_cmd(s, row, "Automation").into_iter().collect();
        // The control's events leave the pattern: the clip drives it now.
        if let Some(p) = s.session.project.pattern(n).filter(|p| p.controls.iter().any(|c| c.kind == target)) {
            let kept = p.controls.iter().filter(|c| c.kind != target);
            let controls = kept.map(|c| crate::control::command::ControlIn { position: c.position, value: c.value, channel: None, param: None, kind: Some(c.kind), id: (c.id.0 != 0).then_some(c.id.0) }).collect();
            v.push(Command::SetControls { pattern: p.id.0, controls });
        }
        v
    });
    if let Err(e) = made {
        s.message = Some(e);
    }
    s.playlist.source = Some(ClipSource::Channel(index));
    s.playlist.picker = PickKind::Automation;
    s.session.project.channels.iter().position(|c| c.index == index).unwrap_or(0)
}

/// Where a new automation clip goes without a time selection (spec: ui/settings-choices.md "Miscellaneous: seven
/// more checks, Default template and Startup project", "Create automation clips at the playback position"): from the
/// song position with the check on, from bar 1 with it off; to the song's end (the largest end of a clip that is not
/// muted, audio/song-structure.md) when that lies after the start, else for the current pattern's length.
pub fn automation_span(s: &State) -> (u32, u32) {
    let a = if crate::prefs::check(&crate::prefs::AUTOMATION_AT_PLAYBACK_POSITION) { s.session.song_pos } else { 0 };
    let end = clips(&s.session).iter().filter(|c| !c.muted).map(|c| c.end()).max().unwrap_or(0);
    let b = if end > a { end } else { a + source_len(&s.session, ClipSource::Pattern(s.pattern())).max(1) };
    (a, b)
}

/// ADD > Audio clip and ADD > Automation clip (spec: ui/add-clip-channels.md §3): a channel of `kind` at the end of
/// the rack named "Audio Clip" / "Automation Clip" (made unique), on the master, the only selected channel, in the
/// rack filter group "Audio" / "Automation" with the filter on it, and the playlist's clip source; no clip is
/// placed. An audio clip has no sample and the default stretch and declick settings; an automation clip has FL's
/// two default points and no target. One undo step. Returns the rack row.
pub fn add_clip_channel(s: &mut State, kind: ChannelKind) -> usize {
    let audio = kind == ChannelKind::AudioClip;
    let name = unique_channel_name(&s.session, if audio { "Audio Clip" } else { "Automation Clip" });
    let color = (!audio).then(|| Rgb::new(0x5a, 0x74, 0x4c));
    let group = if audio { "Audio" } else { "Automation" };
    let row = add_kind_channel(s, if audio { "Add audio clip" } else { "Add automation clip" }, if audio { "audio_clip" } else { "automation" }, name, color, Vec::new(), Some(group));
    s.selected_channel = row;
    s.rack.select_only(row);
    crate::rack::autosize(s);
    let index = s.session.project.channels.get(row).map_or(0, |c| c.index);
    s.playlist.source = Some(ClipSource::Channel(index));
    s.playlist.picker = if audio { PickKind::Audio } else { PickKind::Automation };
    row
}

/// A channel of kind `kind` (`Command::AddChannel`) named `name`, in filter group `group` (made when the project has
/// none, and shown), one step `step`; the rack's selection and the clip source before it go back with its undo
/// (`follow::RackView`). Its row.
fn add_kind_channel(s: &mut State, step: &'static str, kind: &str, name: String, color: Option<Rgb>, children: Vec<u32>, group: Option<&str>) -> usize {
    let view = crate::follow::RackView::now(s);
    let c = Command::AddChannel {
        name: Some(name),
        plugin: None,
        sample: None,
        track: None,
        kind: Some(kind.into()),
        color: crate::control::command::color_text(color),
        target: None,
        points: Vec::new(),
        children,
        state: None,
    };
    let join = |s: &State, r: &[serde_json::Value]| -> Vec<Command> {
        let id = r.first().and_then(|v| v["channel"].as_u64()).unwrap_or(0) as u32;
        let row = s.session.project.channels.iter().position(|c| c.id.0 == id);
        group.zip(row).and_then(|(g, row)| crate::rack::join_group_cmd(s, row, g)).into_iter().collect()
    };
    let id = match crate::control_ui::command_then(s, step, vec![c], join) {
        Ok(r) => r.first().and_then(|v| v["channel"].as_u64()).unwrap_or(0) as u32,
        Err(e) => {
            s.message = Some(e);
            return s.session.project.channels.len().saturating_sub(1);
        }
    };
    if let Some(step) = s.session.history.newest_id() {
        s.rack_views.insert(step, view);
    }
    s.session.project.channels.iter().position(|c| c.id.0 == id).unwrap_or(s.session.project.channels.len().saturating_sub(1))
}

/// ADD > Layer (spec: ui/add-clip-channels.md §4, Lemon Studio's design): a layer channel at the end of the rack named
/// "Layer" (made unique), on the master, at full volume so its children keep their levels; its children are the
/// channels selected in the rack, in rack order (FL's Set children, done at once). It becomes the only selected
/// channel. One undo step. Returns the rack row.
pub fn add_layer_channel(s: &mut State) -> usize {
    crate::mixer::track_ids(s);
    let children: Vec<u32> = s.rack.sel.iter().filter_map(|&r| s.session.project.channels.get(r)).map(|c| c.id.0).collect();
    let name = unique_channel_name(&s.session, "Layer");
    let row = add_kind_channel(s, "Add layer", "layer", name, None, children, None);
    s.selected_channel = row;
    s.rack.select_only(row);
    row
}

/// Add an audio clip channel for a sample file and place it at `tick` on `track` (§9). The channel's colour comes from
/// `State::clip_colors`.
pub fn add_audio_clip(s: &mut State, path: &str, track: u16, tick: u32) -> Option<usize> {
    add_audio_clip_as(s, path, track, tick, "Arranger edit")
}

/// `add_audio_clip` as the undo step `name` (One-click audio recording's "Recorded items").
pub fn add_audio_clip_as(s: &mut State, path: &str, track: u16, tick: u32, name: &'static str) -> Option<usize> {
    s.session.samples.wave(&s.session.settings, path)?;
    let c = Command::AddAudioClip { path: path.to_string(), track: track + 1, position: tick, mixer: None };
    let r = crate::control_ui::command(s, name, None, vec![c]).ok()?;
    let clip = r.first().and_then(|v| v["clip"].as_u64())? as u32;
    clips(&s.session).iter().position(|c| c.id.0 == clip)
}

/// `add_audio_clip` for several (file, track) pairs at `tick`, as one undo step; files that are not audio are left out.
/// The clips placed, as arrangement indices.
pub fn add_audio_clips(s: &mut State, files: &[(&str, u16)], tick: u32) -> Vec<usize> {
    let mut cmds = Vec::new();
    for &(path, track) in files {
        if s.session.samples.wave(&s.session.settings, path).is_some() {
            cmds.push(Command::AddAudioClip { path: path.to_string(), track: track + 1, position: tick, mixer: None });
        }
    }
    if cmds.is_empty() {
        return Vec::new();
    }
    let Ok(r) = crate::control_ui::command(s, "Arranger edit", None, cmds) else { return Vec::new() };
    let ids: Vec<u32> = r.iter().filter_map(|v| v["clip"].as_u64()).map(|c| c as u32).collect();
    clips(&s.session).iter().enumerate().filter(|(_, c)| ids.contains(&c.id.0)).map(|(i, _)| i).collect()
}

/// `add_audio_clip_as` with no undo step of its own (the caller took one), its channel on mixer track `mixer` (`None`:
/// the track after the highest any channel uses).
pub fn add_audio_clip_in(s: &mut State, path: &str, track: u16, tick: u32, mixer: Option<u16>) -> Option<usize> {
    let brush = brush(s);
    crate::follow::around(s, |s| add_audio_clip_on(&mut s.session, path, track, tick, mixer, brush))
}

// ---------------------------------------------------------------------------------------------------------
// Automation points (§8)

/// Height of a value in a clip body.
pub fn value_y(body: Rect, v: f64) -> f32 {
    snap(f64::from(body.bottom()) - 2.0 - v * f64::from(body.h - 4.0))
}

pub fn value_at_y(body: Rect, y: f32) -> f64 {
    f64::from(((body.bottom() - 2.0 - y) / (body.h - 4.0).max(1.0)).clamp(0.0, 1.0))
}

/// The tempo an automation value stands for: `(10000 + Round(single(v) * 512000)) / 1000` BPM, 10 to 522 (spec:
/// audio/timing.md "Tempo that changes").
pub fn auto_tempo(v: f64) -> f64 {
    (10000.0 + (f64::from(v as f32) * 512000.0).round_ties_even()) / 1000.0
}

/// The text shown for an automation value: the target's own unit where known (spec: audio/voice-levels.md "Values
/// from automation").
pub fn value_text(s: &State, ch: u16, v: f64) -> String {
    let tgt = s.session.project.automation(ch).and_then(|a| a.target()).map(target::decode);
    match tgt {
        Some(target::Target::Tempo) => format!("{:.3} BPM", auto_tempo(v)),
        Some(target::Target::ChannelPan(_) | target::Target::MixerPan(_)) => crate::knobs::pan_text(((v - 0.5) * 2.0) as f32),
        Some(target::Target::ChannelPitch(_)) => format!("{:+} cents", os_engine::laws::auto_pitch_cents(v)),
        Some(target::Target::MixerVolume(_)) => crate::views::mixer::fader_db_text(v),
        // The rack's swing knob, mixer box and LED as they show the value (spec: flp/events/automation.md "Targets").
        Some(target::Target::MainSwing) => format!("{:.0}%", f64::from(target::swing_of(v)) / 1.28),
        Some(target::Target::MainPitch) => format!("{:+} cents", target::main_pitch_of(v)),
        Some(target::Target::ChannelMixerTrack(_)) => crate::views::rack::insert_name(target::mixer_track_of(v, crate::mixer::max_insert(&s.session.project))),
        Some(target::Target::ChannelOn(_)) => (if target::channel_on(v) { "On" } else { "Off" }).into(),
        Some(t @ (target::Target::ChannelParam(..) | target::Target::SlotParam(..))) => {
            crate::params_ui::value_text(s, t, v).unwrap_or_else(|| format!("{:.0}%", v * 100.0))
        }
        _ => format!("{:.0}%", v * 100.0),
    }
}

// ---------------------------------------------------------------------------------------------------------
// Menus (§10)

pub fn options_menu(s: &State, x: f32, y: f32) -> Popup {
    let snap_items = snap_items(s);
    let tools = PlTool::ALL.iter().map(|&t| PItem::new(format!("{t:?}"), Cmd::Tool(t)).mark(Mark::Radio(s.playlist.tool == t))).collect();
    let items = vec![
        PItem::sub(
            "Edit",
            vec![
                PItem::new("Undo", Cmd::Undo).key("Ctrl+Z"),
                PItem::new("Cut", Cmd::Cut).key("Ctrl+X"),
                PItem::new("Copy", Cmd::Copy).key("Ctrl+C"),
                PItem::new("Paste", Cmd::Paste).key("Ctrl+V"),
                PItem::new("Duplicate", Cmd::Duplicate).key("Ctrl+B"),
                PItem::new("Delete", Cmd::Delete).key("Del"),
                PItem::sep(),
                PItem::new("Shift left", Cmd::ShiftTime(-1)).key("Shift+Left"),
                PItem::new("Shift right", Cmd::ShiftTime(1)).key("Shift+Right"),
                PItem::new("Shift up", Cmd::ShiftTracks(-1)).key("Shift+Up"),
                PItem::new("Shift down", Cmd::ShiftTracks(1)).key("Shift+Down"),
                PItem::new("Make unique", Cmd::MakeUnique).key("Shift+Ctrl+C"),
                PItem::sep(),
                PItem::new("Mute", Cmd::Mute(true)).key("Alt+M"),
                PItem::new("Unmute", Cmd::Mute(false)).key("Shift+Alt+M"),
                PItem::sep(),
                PItem::new("Insert space", Cmd::InsertSpace).key("Ctrl+Ins"),
                // FL's two entries; Lemon Studio's Insert space already slices, so both do the same (what FL's plain
                // Insert space does with a crossing clip is not measured: ui/playlist-chop.md §3).
                PItem::new("Slice and insert space", Cmd::InsertSpace).key("Ctrl+Alt+Ins"),
                PItem::new("Delete space", Cmd::DeleteSpace).key("Ctrl+Del"),
                PItem::new("Merge pattern clips", Cmd::MergeClips(false)).key("Ctrl+G"),
                PItem::new("Merge similar pattern clips", Cmd::MergeClips(true)).key("Shift+Ctrl+G"),
                PItem::new("Merge automation clips", Cmd::MergeAutomation).key("Ctrl+Alt+G"),
                PItem::sep(),
                PItem::new("Pitch selected audio clips one semitone down", Cmd::PitchSelected(-1)).key("7"),
                PItem::new("Pitch selected audio clips one semitone up", Cmd::PitchSelected(1)).key("8"),
                PItem::new("Reverse selected audio clips", Cmd::ReverseSelected).key("9"),
                PItem::sep(),
                PItem::new("Automatic crossfades", Cmd::AutoCrossfades).mark(Mark::Check(s.session.project.auto_crossfades.unwrap_or(false))),
            ],
        ),
        PItem::sub(
            "Tools",
            vec![
                PItem::new("Consolidate arranger selection", Cmd::Consolidate).key("Ctrl+Alt+C"),
                PItem::new("Export all arranger tracks", Cmd::ExportTracks),
                PItem::new("Quick quantize start times", Cmd::QuantizeStarts),
                PItem::new("Clone selected playlist track(s)", Cmd::CloneTracks).key("Shift+Ctrl+B"),
            ],
        ),
        PItem::sub("Tool", tools),
        PItem::sub("Snap", snap_items),
        PItem::sub(
            "Select",
            vec![
                PItem::new("Deselect", Cmd::Deselect).key("Ctrl+D"),
                PItem::new("Select all", Cmd::SelectAll).key("Ctrl+A"),
                PItem::new("Select by selected source", Cmd::SelectSource).key("Shift+C"),
                PItem::new("Select muted", Cmd::SelectMuted),
                PItem::new("Invert selection", Cmd::InvertSelection).key("Shift+I"),
                PItem::sep(),
                PItem::new("Select time around selection", Cmd::SelectTime).key("Ctrl+Enter"),
            ],
        ),
        PItem::sub(
            "Group",
            vec![PItem::new("Group", Cmd::GroupClips).key("Shift+G"), PItem::new("Ungroup", Cmd::UngroupClips).key("Alt+G")],
        ),
        PItem::sub(
            "Zoom",
            vec![
                PItem::new("Zoom in", Cmd::ZoomIn).key("PgUp"),
                PItem::new("Zoom out", Cmd::ZoomOut).key("PgDn"),
                PItem::new("Zoom out far", Cmd::ZoomAll).key("Shift+4"),
                PItem::new("Zoom on selection", Cmd::ZoomSelection).key("Shift+5"),
            ],
        ),
        PItem::sub("Time markers", time_marker_items(s)),
        PItem::sub("Quantize song jumps", jump_items(s)),
        PItem::sep(),
        PItem::new("Reset empty tracks", Cmd::ResetEmptyTracks),
        PItem::new("Collapse all grouped tracks", Cmd::CollapseAll(true)),
        PItem::new("Expand all grouped tracks", Cmd::CollapseAll(false)),
        PItem::sep(),
        PItem::new("Prepare for performance mode", Cmd::PerfPrepare),
        PItem::new("Performance mode", Cmd::PerfToggle).key("Ctrl+P").mark(Mark::Check(crate::perform_ui::on(s))),
        PItem::new("Performance clip progress", Cmd::PerfClipProgress).mark(Mark::Check(s.playlist.perf_clip_progress)),
        PItem::new("Performance track progress", Cmd::PerfTrackProgress).mark(Mark::Check(s.playlist.perf_track_progress)),
        PItem::new("Ctrl+click triggers +Scene", Cmd::PerfPlusScene).mark(Mark::Check(s.playlist.perf_plus_scene)),
        PItem::new("Velocity picks sub-clips", Cmd::PerfVelocitySubclips).mark(Mark::Check(s.playlist.perf_velocity_subclips)),
    ];
    Popup { x, y, items, sub: None, scroll: [0; 2] }
}

/// The ▸ menu's Time markers submenu (§7a), in FL's order. FL's Ctrl+T for Add auto is not bound: in Lemon Studio
/// Ctrl+T switches the typing keyboard. Add two... is greyed without a time selection, as in FL. Add one every and
/// Add key marker open their lists as menus of their own (a submenu holds no submenus here).
fn time_marker_items(s: &State) -> Vec<PItem> {
    let two = PItem::new("Add two...", Cmd::AddTwoMarkers);
    vec![
        PItem::new("Add one...", Cmd::AddMarker).key("Alt+T"),
        PItem::new("Add auto", Cmd::AddAutoMarker),
        if s.playlist.range.is_some() { two } else { two.off() },
        PItem { children: every_items(), ..PItem::new("Add one every", Cmd::MarkerEveryMenu) },
        PItem::new("Add jump to next bar", Cmd::AddJumpMarker),
        PItem::new("Add time signature change...", Cmd::AddSignature).key("Shift+Alt+T"),
        PItem { children: key_items(s), ..PItem::new("Add key marker", Cmd::KeyMarkerMenu) },
        PItem::new("Place loop", Cmd::PlaceLoop).key("Shift+T"),
        PItem::new("Delete", Cmd::DeleteMarkers),
        PItem::new("Change to marker loop", Cmd::ToMarkerLoop),
    ]
}

/// Quantize song jumps ▸ (§7a): Off, Beats, Bars, 2, 4 or 8 bars.
fn jump_items(s: &State) -> Vec<PItem> {
    JUMP_UNITS.iter().enumerate().map(|(k, l)| PItem::new(*l, Cmd::JumpQuantize(k as u8)).mark(Mark::Radio(s.playlist.jump_quantize == k as u8))).collect()
}

const JUMP_UNITS: [&str; 6] = ["Off", "Beats", "Bars", "2 bars", "4 bars", "8 bars"];

/// The unit a song position move waits for while the song plays (Quantize song jumps), in ticks; `None` = Off. Bars
/// are the project's (time signature markers do not change them).
pub fn jump_unit(s: &State) -> Option<u32> {
    let bar = s.session.project.bar_ticks();
    match s.playlist.jump_quantize {
        1 => Some(u32::from(s.session.project.ppq.max(1))),
        2 => Some(bar),
        3 => Some(bar * 2),
        4 => Some(bar * 4),
        5 => Some(bar * 8),
        _ => None,
    }
}

/// Add key marker ▸ (§7a), FL's two columns: "Root note" with C … B (radio), then "Scale" with Default, Black notes
/// and the scale list; the scale last added is checked.
pub fn key_items(s: &State) -> Vec<PItem> {
    let pl = &s.playlist;
    let mut items = vec![PItem::head("Root note")];
    items.extend(os_model::NOTE_NAMES.iter().enumerate().map(|(k, n)| PItem::new(*n, Cmd::KeyRoot(k as u8)).mark(Mark::Radio(pl.key_root == k as u8))));
    items.extend([PItem::col(), PItem::head("Scale")]);
    let check = |k: i32| Mark::Check(pl.key_scale == k);
    items.extend([PItem::new("Default", Cmd::AddKeyMarker(-1)).mark(check(-1)), PItem::new("Black notes", Cmd::AddKeyMarker(-2)).mark(check(-2)), PItem::sep()]);
    items.extend(os_model::SCALES.iter().enumerate().map(|(k, (n, _))| PItem::new(*n, Cmd::AddKeyMarker(k as i32)).mark(check(k as i32))));
    items
}

/// Add one every ▸ (§7a): every bar, 2, 4 or 8 bars.
fn every_items() -> Vec<PItem> {
    [(1, "Bar"), (2, "2 bars"), (4, "4 bars"), (8, "8 bars")].into_iter().map(|(n, l)| PItem::new(l, Cmd::MarkerEvery(n))).collect()
}

/// The magnet's Snap menu and the ▸ menu's Snap submenu (§4): Main, Line, Cell, (none) to Bar, Events and Markers.
fn snap_items(s: &State) -> Vec<PItem> {
    let now = s.playlist.snap;
    let radio = |p: EditorSnap| PItem::new(p.label(), Cmd::Snap(p)).mark(Mark::Radio(now == p));
    let mut items = vec![radio(EditorSnap::Main), PItem::sep(), radio(EditorSnap::Grid(Snap::Line)), radio(EditorSnap::Grid(Snap::Cell)), PItem::sep()];
    items.extend(Snap::MENU.iter().filter(|sn| !matches!(sn, Snap::Line | Snap::Cell)).map(|&sn| radio(EditorSnap::Grid(sn))));
    items.extend([PItem::sep(), radio(EditorSnap::Events), radio(EditorSnap::Markers)]);
    items
}

pub fn snap_menu(s: &State, x: f32, y: f32) -> Popup {
    Popup { x, y, items: snap_items(s), sub: None, scroll: [0; 2] }
}

/// The commands of a picker item's menu (§10a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickCmd {
    Preview,
    SelectInPlaylist,
    Group,
    Rename,
    ChangeColor,
    RandomColor,
    LoadSample,
    EditSample,
    CutItself,
    Clone,
    Delete,
}

/// Runs a picker item's command on the channel with index `ch` (§10a).
fn pick(app: &mut App, c: PickCmd, ch: u16) -> Option<String> {
    let row = app.state.session.project.channels.iter().position(|x| x.index == ch)?;
    let src = ClipSource::Channel(ch);
    let at = crate::patterns::box_at_mouse(app.mouse);
    let s = &mut app.state;
    match c {
        PickCmd::Preview => {
            // The source as one clip of its own length (the fitted length, else that of a clip of it).
            let fit = audio_fits(&s.session).and_then(|f| f.get(&ch).copied().flatten()).map(|(t, _)| t.round().max(1.0) as u32);
            let len = fit.or_else(|| clips(&s.session).iter().find(|c| c.source == src).map(|c| c.length))?;
            app.preview_clip(&Clip::new(0, len, 0, src));
        }
        PickCmd::SelectInPlaylist => s.playlist.sel = clips(&s.session).iter().enumerate().filter(|(_, c)| c.source == src).map(|(i, _)| i).collect(),
        PickCmd::Group => crate::rack::open_box(s, crate::rack::RBox::GroupSel, at),
        PickCmd::Rename => crate::rack::open_box(s, crate::rack::RBox::Channel(row), at),
        PickCmd::ChangeColor => {
            crate::rack::open_box(s, crate::rack::RBox::Channel(row), at);
            if let Some(b) = s.pat_ui.name_box.as_mut() {
                b.palette = true;
            }
        }
        PickCmd::RandomColor => {
            crate::edit::rack::random_color(&mut s.session, row, u64::from(ch));
            s.session.dirty = true;
        }
        PickCmd::LoadSample => return crate::rack::run(app, crate::rack::RCmd::LoadSample(row)),
        PickCmd::EditSample => return edit_sample(app, row),
        // Through the rack's command, so it is one undo step there too.
        PickCmd::CutItself => return crate::rack::run(app, crate::rack::RCmd::CutItself(row)),
        PickCmd::Clone => crate::rack::clone_rows(app, &[row]),
        PickCmd::Delete => crate::rack::ask_delete(s, vec![row]),
    }
    None
}

/// Edit sample... of a picker item (Lemon Studio's design; the original opens its audio editor): rack row `row`'s
/// sample goes into Tesla on the master track, its first Tesla when that holds no sample, else a new one in the first
/// free slot, as Open capture in audio editor puts the retro audio capture there (spec: plugins/tesla/README.md
/// "Recording into Tesla from Lemon Studio"). Tesla keeps the file's path; the channel keeps its sample as it was.
fn edit_sample(app: &mut App, row: usize) -> Option<String> {
    let path = app.state.session.project.channels.get(row)?.sample_path.clone().filter(|p| !p.is_empty())?;
    let file = std::path::PathBuf::from(crate::plugins::resolve_sample(&app.state.session.settings, &path));
    let name = file.file_name().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
    // A WAV keeps its own sample format; other files are decoded as the engine plays them.
    let sample = match std::fs::read(&file).map_err(|e| e.to_string()).and_then(|b| tesla::wav::read(&b)) {
        Ok(s) => s,
        Err(_) => match os_engine::sample::load(&file) {
            Ok(s) => tesla::sample::Sample::from_channels(s.rate, vec![s.left, s.right], tesla::sample::Format::Float32),
            Err(e) => return Some(os_lang::tr!("{} could not be read: {}", name, e)),
        },
    };
    let text = file.to_string_lossy().into_owned();
    if app.tesla_for_recording(0, |s| {
        s.sample = sample;
        s.path = text;
    }) {
        Some(os_lang::tr!("{} is in the audio editor", name))
    } else {
        app.state.message.take()
    }
}

/// "Edit automation clip..." of a parameter menu (spec: plugins/plugin-parameters.md §5.2, a Lemon Studio choice): the
/// playlist comes to the front with automation clip channel `ch` as the current clip source, its clips in the shown
/// arrangement selected, and the first of them in view (its start at the left edge, its track at the top). Whether the
/// arrangement has one.
pub fn reveal_source(s: &mut State, ch: u16) -> bool {
    let src = ClipSource::Channel(ch);
    s.playlist.source = Some(src);
    s.playlist.picker = PickKind::Automation;
    s.playlist.sel = clips(&s.session).iter().enumerate().filter(|(_, c)| c.source == src).map(|(i, _)| i).collect();
    s.raise(crate::app::Win::Playlist);
    let Some(first) = clips(&s.session).iter().filter(|c| c.source == src).min_by_key(|c| (c.position, c.track)).copied() else { return false };
    s.playlist_scroll.0 = first.position as f32 / ref_bar(&s.session) as f32 * s.playlist_bar_w;
    s.playlist_scroll.1 = Rows::new(s).top(first.track);
    true
}

pub fn point_menu(s: &State, ch: u16, i: usize, x: f32, y: f32) -> Popup {
    let a = s.session.project.automation(ch);
    let n = a.map_or(0, |a| a.points.len());
    let mode = a.and_then(|a| a.points.get(i)).map(|p| p.mode);
    let title = PItem { head: true, ..PItem::new(format!("Point {}/{}", i + 1, n), Cmd::Nothing) };
    let mut items = vec![title, PItem::new("Delete", Cmd::PointDelete(ch, i))];
    items.push(PItem::head("Mode"));
    for m in AutoMode::MENU {
        items.push(PItem::new(m.name(), Cmd::PointMode(ch, i, m)).mark(Mark::Radio(mode == Some(m))));
    }
    items.push(PItem::sep());
    items.push(PItem::new("Copy value", Cmd::PointCopy(ch, i)));
    items.push(if s.value_clip.is_some() { PItem::new(paste_label(s), Cmd::PointPaste(ch, i)) } else { PItem::new("Paste value", Cmd::Nothing).off() });
    items.push(PItem::new("Enter value...", Cmd::PointValue(ch, i)));
    Popup { x, y, items, sub: None, scroll: [0; 2] }
}

/// "Paste value" with the copied value as a percentage, as FL writes it ("Paste value (23%)").
pub fn paste_label(s: &State) -> String {
    match s.value_clip {
        Some(v) => format!("Paste value ({}%)", (v * 100.0).round()),
        None => "Paste value".to_string(),
    }
}

pub fn track_menu(s: &State, t: u16, x: f32, y: f32) -> Popup {
    let on = track_on(&s.session, t);
    let colors: Vec<PItem> = [
        ("Default", None),
        ("Red", Some(Rgb::new(0xa0, 0x40, 0x40))),
        ("Orange", Some(Rgb::new(0xb0, 0x6c, 0x34))),
        ("Green", Some(Rgb::new(0x5a, 0x8c, 0x4a))),
        ("Teal", Some(Rgb::new(0x3c, 0x7c, 0x78))),
        ("Blue", Some(Rgb::new(0x48, 0x6c, 0xa4))),
        ("Purple", Some(Rgb::new(0x80, 0x52, 0x84))),
    ]
    .into_iter()
    .map(|(n, c)| PItem::new(n, Cmd::TrackColor(t, c)))
    .collect();
    let items = vec![
        PItem::head("Track"),
        PItem::new("Rename...", Cmd::TrackRename(t)),
        PItem::sub("Color", colors),
        PItem::sub("Track mode", crate::track_links_ui::mode_items(s, t, |m| Cmd::TrackMode(t, m))),
        PItem::sep(),
        PItem::new("Mute", Cmd::TrackMute(t)).mark(Mark::Check(!on)),
        PItem::new("Solo", Cmd::TrackSolo(t)).mark(Mark::Check(s.playlist.solo.as_ref().is_some_and(|x| x.0 == t))),
        PItem::new("Mute all clips", Cmd::TrackMuteClips(t, true)),
        PItem::new("Unmute all clips", Cmd::TrackMuteClips(t, false)),
        PItem::sep(),
        PItem::new("Group with above track", Cmd::TrackGroup(t)).mark(Mark::Check(track_info(&s.session, t).is_some_and(|x| x.grouped))),
        PItem::new("Collapse group", Cmd::GroupCollapse(t))
            .mark(Mark::Check(group_track(&s.session, t).or(Some(t)).and_then(|g| track_info(&s.session, g)).is_some_and(|x| x.collapsed))),
        PItem::new("Merge pattern clips", Cmd::MergeTrack(t)),
        PItem::sep(),
        PItem::new("Insert one", Cmd::TrackInsert(t)),
        PItem::new("Delete one", Cmd::TrackDelete(t)),
        PItem::new("Move up", Cmd::TrackUp(t)),
        PItem::new("Move down", Cmd::TrackDown(t)),
        PItem::new("Clone...", Cmd::CloneTrack(t)),
        PItem::sep(),
        PItem::sub("Performance settings", perf_items(&s.session, t)),
    ];
    Popup { x, y, items, sub: None, scroll: [0; 2] }
}

/// The actions a time marker can take, as its menu lists them (§7a), with their kinds (spec: flp/events/playlist.md
/// "Marker kinds").
pub const MARKER_ACTIONS: [(&str, u8); 9] = [
    ("None", TimeMarker::PLAIN),
    ("Start", TimeMarker::START),
    ("Loop", TimeMarker::LOOP),
    ("Marker loop", TimeMarker::MARKER_LOOP),
    ("Marker skip", TimeMarker::SKIP),
    ("Marker pause", TimeMarker::PAUSE),
    ("Time signature", TimeMarker::SIGNATURE),
    ("Start recording", TimeMarker::PUNCH_IN),
    ("Stop recording", TimeMarker::PUNCH_OUT),
];

/// The marker row's own items (§7a), acting at `tick`: away from the markers they are its whole menu.
pub fn lane_items(tick: u32) -> Vec<PItem> {
    vec![
        PItem::new("Add marker...", Cmd::MarkerAddAt(tick)),
        PItem::new("Add time signature...", Cmd::MarkerSigAt(tick)),
        PItem::new("Place loop", Cmd::PlaceLoopAt(tick)),
    ]
}

pub fn lane_menu(tick: u32, x: f32, y: f32) -> Popup {
    Popup { x, y, items: lane_items(tick), sub: None, scroll: [0; 2] }
}

/// The short right-click menu of the toolbar's and the mixer's knobs and faders: "Reset" for a knob or fader,
/// "Create automation clip" (§8) and the initial value's items (`crate::init_ui::items`) when the control can be automated,
/// "Enter value..." when it takes one (spec: ui/type-in-value.md §8).
pub fn knob_menu(s: &State, auto: Option<(u32, String, f64)>, typein: Option<crate::typein::Target>, x: f32, y: f32) -> Popup {
    // Reset first, as on the rack's and the mixer's knobs (spec: ui/mixer.md §6.3, ui/channel-rack.md §19).
    let reset = match typein {
        Some(crate::typein::Target::Knob(k)) => Some(crate::knobs::Control::Knob(k)),
        Some(crate::typein::Target::Fader(t)) => Some(crate::knobs::Control::Fader(t)),
        _ => None,
    };
    let mut items: Vec<PItem> = reset.map(|c| PItem::new("Reset", Cmd::Reset(c))).into_iter().collect();
    let events = crate::events::menu_item(auto.as_ref(), None);
    if let Some((tgt, name, value)) = auto {
        let [init, delete] = crate::init_ui::items(s, Some((tgt, value)));
        items.extend([
            PItem::head("Automation"),
            PItem::new("Create automation clip", Cmd::CreateAutomation(tgt, name, value)),
            init,
            delete,
            events,
        ]);
    }
    if typein.is_some() {
        items.extend(crate::remote_ui::menu_items(typein));
    }
    if let Some(t) = typein {
        items.extend([PItem::head("Value"), PItem::new("Enter value...", Cmd::TypeIn(t))]);
    }
    Popup { x, y, items, sub: None, scroll: [0; 2] }
}

// ---------------------------------------------------------------------------------------------------------
// Mouse

/// Drags inside the playlist.
#[derive(Debug, Clone)]
pub enum PlDrag {
    /// `fresh` = the clip was just placed (its undo step stays even without a move).
    Move { x0: f32, y0: f32, orig: Vec<(usize, Clip)>, fresh: bool },
    ResizeL { x0: f32, orig: Vec<(usize, Clip)> },
    ResizeR { x0: f32, orig: Vec<(usize, Clip)> },
    Slip { x0: f32, i: usize, orig: Clip },
    Erase,
    Mute { on: bool },
    Paint { track: u16, start: u32, len: u32 },
    /// A box from (x0, y0): the clips it touches join `base`, or with `toggle` (Shift, the Select tool) change from how
    /// they are in `base`.
    Marquee { x0: f32, y0: f32, base: Vec<usize>, toggle: bool },
    Slice { y0: f32 },
    /// Right button held on empty grid: a horizontal drag turns into a slice (§3).
    RightPending { x0: f32, y0: f32 },
    ZoomBox { x0: f32, y0: f32 },
    Playback,
    SongPos,
    /// A slot held with the mouse in performance mode (Press Hold & stop, Hold & motion).
    Perform,
    TimeSel { t0: u32 },
    Marker { i: usize, dt: i64, t0: u32 },
    Point { ch: u16, clip: usize, i: usize, x0: f32, y0: f32, beat0: f64, v0: f64, lock: Option<bool> },
    Tension { ch: u16, i: usize, y0: f32, t0: f32 },
    /// An audio clip's fade-in (`out` false) or fade-out handle (§9a).
    Fade { clip: usize, out: bool },
    FadeTension { clip: usize, out: bool, y0: f32, t0: f32 },
    /// An audio clip's gain handle: dB from where the drag started.
    Gain { clip: usize, y0: f32, db0: f32 },
    /// A crossfade's handle (§9a): later clip `b`, earlier clip `a`, `b`'s gain at the middle when the drag started.
    Crossfade { a: usize, b: usize, y0: f32, m0: f64 },
}

/// The handles an audio clip shows while the mouse is over it (§9a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    FadeIn,
    FadeOut,
    TensionIn,
    TensionOut,
    Gain,
    /// The handle in the middle of a crossfade (on the later clip).
    Crossfade,
}

/// Tension per logical pixel of a tension-handle drag, and dB per pixel of a gain drag (§9a, OS: FL's per-pixel
/// steps at 150 %).
const TENSION_PER_PX: f32 = 0.28;
const DB_PER_PX: f32 = 0.15;
/// Logical pixels of a crossfade-handle drag per unit of the later clip's gain at the middle (§9a, OS: 1/120 per
/// pixel).
const XFADE_PX: f64 = 120.0;

/// A crossfade as drawn (§9a): later clip `b`'s fade-in and earlier clip `a`'s fade-out across their overlap, from `x0`
/// to `x1` on `b`'s body, and the two tensions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Xfade {
    pub a: usize,
    pub b: usize,
    pub x0: f32,
    pub x1: f32,
    pub t_in: f32,
    pub t_out: f32,
}

/// The crossfade handle (§9a), drawn and grabbed alike: its x at the overlap's middle, the y of the later clip's gain
/// there (the big circle) and of the earlier clip's (the small ring), on `b`'s body.
pub fn xfade_handle(g: &PGeom, b: &Clip, x: &Xfade) -> (f32, f32, f32) {
    let body = g.body(b);
    let y = |v: f64| body.bottom() - v as f32 * body.h;
    ((x.x0 + x.x1) / 2.0, y(os_model::fade_curve(0.5, f64::from(x.t_in))), y(os_model::fade_curve(0.5, f64::from(x.t_out))))
}

/// Radius of the crossfade handle's big circle, and how far from its middle a press grabs it.
pub const XFADE_R: f32 = 4.5;
const XFADE_GRAB: f32 = 6.0;

/// The middle of a fade curve drawn across `body` from `x0` to `x1` (the same height for a fade-in and a fade-out).
pub fn fade_mid(body: Rect, x0: f32, x1: f32, tension: f32, _out: bool) -> (f32, f32) {
    let v = os_model::fade_curve(0.5, f64::from(tension)) as f32;
    ((x0 + x1) / 2.0, body.bottom() - v * body.h)
}

/// The handle of audio clip `i` under (x, y), if any (§9a).
pub fn handle_at(s: &State, g: &PGeom, i: usize, x: f32, y: f32) -> Option<Handle> {
    let c = clips(&s.session).get(i)?;
    if !is_audio_clip(&s.session, g, c) || c.muted || !matches!(s.playlist.tool, PlTool::Draw | PlTool::Paint | PlTool::Select) {
        return None;
    }
    let body = g.body(c);
    let (fx_in, fx_out) = fade_xs(&s.session, g, c);
    let near = |hx: f32, hy: f32, r: f32| (x - hx).abs() <= r && (y - hy).abs() <= r;
    // A crossfade's handle, on the later clip (§9a).
    if let Some(xf) = crossfade(&s.session, g, i).filter(|xf| xf.x1 - xf.x0 > 10.0) {
        let (hx, hy, _) = xfade_handle(g, c, &xf);
        if near(hx, hy, XFADE_GRAB) {
            return Some(Handle::Crossfade);
        }
    }
    if let Some((_, t)) = c.stored_fade_in().filter(|_| !managed(&s.session, c, false)) {
        let (mx, my) = fade_mid(body, body.x, fx_in, t, false);
        if fx_in - body.x > 10.0 && near(mx, my, 5.0) {
            return Some(Handle::TensionIn);
        }
    }
    if let Some((_, t)) = c.stored_fade_out().filter(|_| !managed(&s.session, c, true)) {
        let (mx, my) = fade_mid(body, fx_out, body.right(), t, true);
        if body.right() - fx_out > 10.0 && near(mx, my, 5.0) {
            return Some(Handle::TensionOut);
        }
    }
    if near(fx_in + 3.0, body.y + 3.0, 5.0) {
        return Some(Handle::FadeIn);
    }
    if near(fx_out - 3.0, body.y + 3.0, 5.0) {
        return Some(Handle::FadeOut);
    }
    if near(body.cx(), body.bottom() - 2.0, 6.0) {
        return Some(Handle::Gain);
    }
    None
}

/// Hint text of a clip handle.
pub fn handle_hint(c: &Clip, h: Handle) -> String {
    match h {
        Handle::FadeIn => format!("Fade in: {:.0} ms", c.stored_fade_in().map_or(0.0, |f| f.0)),
        Handle::FadeOut => format!("Fade out: {:.0} ms", c.stored_fade_out().map_or(0.0, |f| f.0)),
        Handle::TensionIn => format!("Fade in tension: {:+.2}", c.fade_in_tension()),
        Handle::TensionOut => format!("Fade out tension: {:+.2}", c.fade_out_tension()),
        Handle::Gain => format!("Clip gain: {:+.1} dB", 20.0 * c.gain().log10()),
        Handle::Crossfade => format!("Crossfade tension: {:+.2}", c.fade_in_tension()),
    }
}

/// Edge of a clip under x: -1 left, 1 right, 0 body.
fn edge(r: Rect, x: f32) -> i32 {
    let z = EDGE.min(r.w / 4.0);
    if x <= r.x + z {
        -1
    } else if x >= r.right() - z {
        1
    } else {
        0
    }
}

/// Mouse press on the grid. `right` = the right button.
pub fn press_grid(app: &mut App, grid: Rect, right: bool) {
    let (x, y) = app.mouse;
    let s = &mut app.state;
    s.playlist.popup = None;
    let g = PGeom::new(s, grid);
    let track = g.track_at(y);
    let tick = g.tick_at(x).max(0.0);
    let hit = clip_at(&s.session, &g, x, y);
    let tool = s.playlist.tool;
    let alt = app.alt;

    // Performance mode: a click on a clip in the zone launches it, a right click stops its track (spec:
    // ui/performance-mode.md §3).
    if let Some((ci, (t, _))) = hit.and_then(|ci| crate::perform_ui::slot_of(s, ci).map(|slot| (ci, slot))) {
        let now = app.state.session.transport.playing().then(|| app.state.session.transport.tick().max(0.0) as u32);
        let s = &mut app.state;
        if right {
            crate::perform_ui::stop(s, t, now, alt);
            s.message = Some(os_lang::tr!("{}: stopping", track_shown(&s.session, t)));
        } else if app.ctrl {
            // Ctrl+click: the clip's clip group, track group or column as a scene (§3a).
            let plus = s.playlist.perf_plus_scene;
            s.message = crate::perform_ui::trigger_clip_scene(s, ci, now, alt, plus);
        } else {
            s.message = crate::perform_ui::trigger(s, ci, now, alt, app.shift);
            if s.session.perform.held.is_some() {
                app.drag = Some(Drag::Pl(PlDrag::Perform));
            }
        }
        return app.invalidate();
    }

    // Audio clip handles: Alt+click resets one, a right click opens its menu (spec: ui/playlist-fades-gain.md §1, §2).
    if let Some((ci, h)) = hit.and_then(|ci| handle_at(s, &g, ci, x, y).map(|h| (ci, h))) {
        if right {
            s.playlist.popup = Some(crate::clip_handles::menu(s, ci, h, x, y));
            return;
        }
        if alt {
            crate::clip_handles::reset(s, ci, h);
            app.invalidate();
            return;
        }
    }
    // Audio clip handles: fades, fade tensions, gain (§9a).
    if let (Some(ci), false) = (hit, right) {
        if let Some(h) = handle_at(s, &g, ci, x, y) {
            arr_begin(s, ARRANGER_EDIT);
            let c = clips(&s.session)[ci];
            app.drag = Some(Drag::Pl(match h {
                Handle::FadeIn => PlDrag::Fade { clip: ci, out: false },
                Handle::FadeOut => PlDrag::Fade { clip: ci, out: true },
                Handle::TensionIn => PlDrag::FadeTension { clip: ci, out: false, y0: y, t0: c.fade_in_tension() },
                Handle::TensionOut => PlDrag::FadeTension { clip: ci, out: true, y0: y, t0: c.fade_out_tension() },
                Handle::Gain => PlDrag::Gain { clip: ci, y0: y, db0: 20.0 * c.gain().log10() },
                Handle::Crossfade => {
                    let a = crossfade(&s.session, &g, ci).map_or(ci, |xf| xf.a);
                    PlDrag::Crossfade { a, b: ci, y0: y, m0: os_model::fade_curve(0.5, f64::from(c.fade_in_tension())) }
                }
            }));
            app.hint = Cow::Owned(handle_hint(&c, h));
            app.invalidate();
            return;
        }
    }

    // Automation points: drag, add, menu (Draw / Paint / Select tools) (§8).
    if let Some(ci) = hit {
        let c = clips(&s.session)[ci];
        // Double-clicking an audio clip opens its channel's sampler and selects that channel in the rack (§9); a
        // pattern clip makes its pattern the current one and opens the piano roll (§2b, as FL does). Which modifier
        // opens what on an audio clip is General ▸ Input ▸ Manage shortcuts' (`crate::shortcuts::clip_double_click`):
        // Show clip properties does nothing yet (no clip properties window); with neither row's modifier (a row set to
        // "(disabled)"), the second click is a plain one.
        if !right && matches!(tool, PlTool::Draw | PlTool::Paint | PlTool::Select) {
            let audio = audio_clip_row(&s.session, &c);
            // An automation clip opens its settings, unless the press is on one of its points (spec:
            // ui/automation-targets.md §2).
            let auto = match c.source {
                ClipSource::Channel(ch) if s.session.project.automation(ch).is_some() && point_near(&s.session, &g, ci, x, y).is_none() => {
                    s.session.project.channels.iter().position(|k| k.index == ch)
                }
                _ => None,
            };
            if audio.is_some() || auto.is_some() || matches!(c.source, ClipSource::Pattern(_)) {
                let now = crate::anim::now();
                let double = s.playlist.last_clip.is_some_and(|(i, t)| i == ci && now.duration_since(t).as_millis() < 450);
                s.playlist.last_clip = (!double).then_some((ci, now));
                let opens = audio.map(|_| crate::shortcuts::clip_double_click(alt));
                if double && opens != Some(None) {
                    // The clips sharing its source flash (spec: ui/animations.md §4.7).
                    s.motion.get_mut().flash(source_key(c.source));
                    if let Some(row) = audio {
                        if opens == Some(Some(crate::shortcuts::ClipOpen::Channel)) {
                            s.rack.select_only(row);
                            s.session.pending_open = Some(row);
                            app.focus_channel(row);
                        }
                    } else if let Some(row) = auto {
                        // Not a hosted plugin: its window is the channel window, opened now.
                        s.rack.select_only(row);
                        app.focus_channel(row);
                        app.open_channel_window(row);
                    } else {
                        run(app, Cmd::ClipEditSource(ci));
                    }
                    app.invalidate();
                    return;
                }
            }
        }
        let auto_clip = matches!(c.source, ClipSource::Channel(ch) if s.session.project.automation(ch).is_some());
        if auto_clip && matches!(tool, PlTool::Draw | PlTool::Paint | PlTool::Select) && !app.ctrl && g.body(&c).contains(x, y) {
            let ClipSource::Channel(ch) = c.source else { return };
            if let Some(i) = point_near(&s.session, &g, ci, x, y) {
                if right {
                    s.playlist.popup = Some(point_menu(s, ch, i, x, y));
                    return;
                }
                auto_begin(s, ch, ARRANGER_EDIT);
                let p = s.session.project.automation(ch).map(|a| a.points[i]).unwrap_or(AutoPoint::new(0.0, 0.0));
                app.drag = Some(Drag::Pl(PlDrag::Point { ch, clip: ci, i, x0: x, y0: y, beat0: p.beat, v0: p.value, lock: None }));
                app.hint = Cow::Owned(value_text(s, ch, p.value));
                return;
            }
            if !right {
                if let Some(i) = handle_near(&s.session, &g, ci, x, y) {
                    auto_begin(s, ch, ARRANGER_EDIT);
                    let t0 = s.session.project.automation(ch).map_or(0.0, |a| a.points[i].tension);
                    app.drag = Some(Drag::Pl(PlDrag::Tension { ch, i, y0: y, t0 }));
                    return;
                }
            }
            if edge(g.clip_rect(&c), x) == 0 && curve_dist(&s.session, &g, ci, x, y).is_some_and(|d| d <= 6.0) {
                // Left-click on the curve adds a point (owner); FL's right-click adds one too.
                auto_begin(s, ch, ARRANGER_EDIT);
                let beat = beat_at(&s.session, &g, &c, x);
                let v = value_at_y(g.body(&c), y);
                if let Some(i) = add_point(&mut s.session, ch, beat, v) {
                    app.drag = Some(Drag::Pl(PlDrag::Point { ch, clip: ci, i, x0: x, y0: y, beat0: beat, v0: v, lock: None }));
                    app.hint = Cow::Owned(value_text(s, ch, v));
                }
                app.invalidate();
                return;
            }
        }
        // The title strip's icon opens the clip menu (§10).
        let r = g.clip_rect(&c);
        if !right && x < r.x + 14.0 && y < r.y + TITLE_H && r.w > 20.0 {
            s.playlist.popup = Some(clip_menu(&s.session, ci, r.x, r.y + TITLE_H));
            return;
        }
    }

    // Ctrl+drag selects in any tool; Ctrl+click toggles a clip (§3).
    if app.ctrl && !right {
        match hit {
            Some(i) => {
                // A grouped clip toggles with its group.
                let group = with_groups(&s.session, vec![i]);
                if s.playlist.sel.contains(&i) {
                    s.playlist.sel.retain(|j| !group.contains(j));
                } else {
                    s.playlist.sel.extend(group.into_iter().filter(|j| !s.playlist.sel.contains(j)).collect::<Vec<_>>());
                }
            }
            None => {
                let base = s.playlist.sel.clone();
                app.drag = Some(Drag::Pl(PlDrag::Marquee { x0: x, y0: y, base, toggle: false }));
            }
        }
        app.invalidate();
        return;
    }

    // A right click on empty grid clears the selection, in any tool (as FL's).
    if right && hit.is_none() && !app.state.playlist.sel.is_empty() {
        app.state.playlist.sel.clear();
        app.invalidate();
    }
    let s = &mut app.state;
    if right {
        match tool {
            // Alt+right plays the clip as its menu's Preview does, in any tool that deletes with this button.
            _ if alt && hit.is_some() && !matches!(tool, PlTool::Select | PlTool::Zoom) => {
                if let Some(c) = hit.and_then(|ci| clips(&s.session).get(ci).copied()) {
                    app.preview_clip(&c);
                }
                return;
            }
            PlTool::Select => return,
            PlTool::Zoom => {
                zoom_toggle(app);
                return;
            }
            // The Slice tool's right button on empty grid still draws a slice line.
            PlTool::Slice if hit.is_none() => {
                app.drag = Some(Drag::Pl(PlDrag::RightPending { x0: x, y0: y }));
                return;
            }
            // Any other tool: the right button is the Delete tool while held (also starting on empty grid).
            _ => {
                arr_begin(s, "Arranger delete clip");
                app.drag = Some(Drag::Pl(PlDrag::Erase));
                erase_at(app, grid);
                return;
            }
        }
    }

    match tool {
        PlTool::Delete => {
            arr_begin(s, "Arranger delete clip");
            app.drag = Some(Drag::Pl(PlDrag::Erase));
            erase_at(app, grid);
        }
        PlTool::Mute => {
            let Some(i) = hit else { return };
            arr_begin(s, ARRANGER_EDIT);
            let on = !clips(&s.session)[i].muted;
            app.drag = Some(Drag::Pl(PlDrag::Mute { on }));
            mute_at(app, grid, on);
        }
        PlTool::Slip => {
            let Some(i) = hit else { return };
            arr_begin(s, ARRANGER_EDIT);
            let orig = clips(&s.session)[i];
            app.drag = Some(Drag::Pl(PlDrag::Slip { x0: x, i, orig }));
        }
        PlTool::Slice => {
            app.drag = Some(Drag::Pl(PlDrag::Slice { y0: y }));
            let t = snap_round(s, &g, tick, alt);
            s.playlist.overlay = Some(Overlay::Slice { tick: t, t0: track, t1: track });
        }
        PlTool::Zoom => app.drag = Some(Drag::Pl(PlDrag::ZoomBox { x0: x, y0: y })),
        PlTool::Playback => {
            let t = snap_down(s, &g, tick, true);
            s.session.song_pos = t;
            app.drag = Some(Drag::Pl(PlDrag::Playback));
            app.play_song_from(t);
        }
        // The Select tool's drag is a box wherever it starts, on a clip too (it moves nothing, as FL's): plain, the box
        // is the selection; with Shift, the clips it touches change from selected to not and back.
        PlTool::Select => {
            let toggle = app.shift;
            let base = if toggle { s.playlist.sel.clone() } else { Vec::new() };
            let under = hit.map(|i| with_groups(&s.session, vec![i])).unwrap_or_default();
            s.playlist.sel = base.clone();
            for i in under {
                match s.playlist.sel.iter().position(|&j| j == i) {
                    Some(k) if toggle => {
                        s.playlist.sel.remove(k);
                    }
                    Some(_) => {}
                    None => s.playlist.sel.push(i),
                }
            }
            app.drag = Some(Drag::Pl(PlDrag::Marquee { x0: x, y0: y, base, toggle }));
        }
        PlTool::Draw | PlTool::Paint => match hit {
            // Right-Shift+drag on empty grid with Draw / Paint: a quick slice line, as the Slice tool (§3).
            None if app.rshift => {
                app.drag = Some(Drag::Pl(PlDrag::Slice { y0: y }));
                let t = snap_round(s, &g, tick, alt);
                s.playlist.overlay = Some(Overlay::Slice { tick: t, t0: track, t1: track });
            }
            // An instrument track takes no audio clips (§6c).
            None if !crate::track_links::fits(&s.session, source_for(s, track), track) => {
                s.message = Some(crate::track_links::NOT_FOR_AUDIO.into());
            }
            None => {
                // FL's name for placing the current source's clip (spec: ui/settings-choices.md "Undo history").
                arr_begin(s, "Arranger fill paint clip");
                s.playlist.sel.clear();
                let start = snap_place(s, &g, tick, alt);
                let i = place(s, track, start);
                let c = clips(&s.session)[i];
                if tool == PlTool::Paint {
                    app.drag = Some(Drag::Pl(PlDrag::Paint { track, start, len: c.length.max(1) }));
                } else {
                    app.drag = Some(Drag::Pl(PlDrag::Move { x0: x, y0: y, orig: vec![(i, c)], fresh: true }));
                }
            }
            Some(i) => {
                // Stretch mode: a resize also changes the clip's channel (its stretch), which the whole playlist's
                // snapshot holds.
                if s.playlist.stretch {
                    snapshot(&mut s.session);
                } else {
                    arr_begin(s, ARRANGER_EDIT);
                }
                let c = clips(&s.session)[i];
                // Clicking a clip makes its source current (§3).
                s.playlist.source = Some(c.source);
                if let ClipSource::Pattern(n) = c.source {
                    s.set_pattern(n);
                }
                s.playlist.picker = source_kind(&s.session, c.source);
                // The clicked clip is the brush the next clips of its source copy (issue #381).
                set_brush(s, c);
                // Grouped clips go along (§3a); clicking one selects its whole group.
                let grouped = clips(&s.session)[i].group() != 0;
                let mut group = with_groups(&s.session, if s.playlist.sel.contains(&i) { s.playlist.sel.clone() } else { vec![i] });
                if !s.playlist.sel.contains(&i) {
                    s.playlist.sel = if grouped { group.clone() } else { Vec::new() };
                }
                // The clicked clip first.
                group.retain(|&j| j != i);
                group.insert(0, i);
                let r = g.clip_rect(&c);
                let e = edge(r, x);
                if app.shift && e == 0 {
                    // Shift+drag copies: the copies move, the originals stay.
                    let arr = arr_mut(&mut s.session);
                    let first = arr.clips.len();
                    let copies: Vec<Clip> = group.iter().filter_map(|&j| arr.clips.get(j).copied()).collect();
                    for mut cp in copies {
                        cp.set_id(0);
                        arr.clips.push(cp);
                    }
                    group = (first..arr.clips.len()).collect();
                    regroup_copies(&mut s.session, first);
                    s.session.dirty = true;
                }
                let orig: Vec<(usize, Clip)> = group.iter().filter_map(|&j| clips(&s.session).get(j).map(|c| (j, *c))).collect();
                s.playlist.stretch_base = if s.playlist.stretch && e != 0 {
                    orig.iter()
                        .filter_map(|(_, c)| match c.source {
                            ClipSource::Channel(ch) if source_kind(&s.session, c.source) == PickKind::Audio => {
                                // The whole sample's length in beats as the clip shows it (unknown until its waveform is
                                // in): its stretched length, and the channel's pitch where that applies (OS: the clip then
                                // stays under the mouse).
                                let x = channel_of(&s.session, ch)?;
                                let secs = sample_secs(&s.session, x);
                                let k = to_src(&s.session, c.source, 1.0);
                                (secs > 0.0 && k > 0.0).then(|| (ch, secs * 1000.0 / k / f64::from(ppq(&s.session))))
                            }
                            _ => None,
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                app.drag = Some(Drag::Pl(match e {
                    -1 => PlDrag::ResizeL { x0: x, orig },
                    1 => PlDrag::ResizeR { x0: x, orig },
                    _ => PlDrag::Move { x0: x, y0: y, orig, fresh: app.shift },
                }));
                // Held without a move, the clips are cloned (Click-and-hold & special gesture functions).
                if e == 0 && !app.shift {
                    app.hold_start(crate::hold::Kind::Clips);
                }
            }
        },
    }
    app.invalidate();
}

/// Round a tick to the nearest snap line (Slice tool).
fn snap_round(s: &State, g: &PGeom, tick: f32, alt: bool) -> u32 {
    if alt {
        return tick.max(0.0).round() as u32;
    }
    let u = snap_unit(s, g.bar_w) as f32;
    ((tick / u).round() * u).max(0.0) as u32
}

fn erase_at(app: &mut App, grid: Rect) {
    let (x, y) = app.mouse;
    let g = PGeom::new(&app.state, grid);
    if let Some(i) = clip_at(&app.state.session, &g, x, y) {
        delete(&mut app.state, vec![i]);
        app.invalidate();
    }
}

fn mute_at(app: &mut App, grid: Rect, on: bool) {
    let (x, y) = app.mouse;
    let g = PGeom::new(&app.state, grid);
    if let Some(i) = clip_at(&app.state.session, &g, x, y) {
        let s = &mut app.state;
        if let Some(c) = arr_mut(&mut s.session).clips.get_mut(i) {
            if c.muted != on {
                c.muted = on;
                s.session.dirty = true;
                app.invalidate();
            }
        }
    }
}

/// Mouse moved during a playlist drag.
pub fn drag_move(app: &mut App, d: PlDrag, grid: Rect) {
    // Drags that only move, resize or select things inside the playlist repaint just the playlist.
    let inside = matches!(
        d,
        PlDrag::Move { .. }
            | PlDrag::ResizeL { .. }
            | PlDrag::ResizeR { .. }
            | PlDrag::Slip { .. }
            | PlDrag::Marquee { .. }
            | PlDrag::ZoomBox { .. }
            | PlDrag::TimeSel { .. }
            | PlDrag::Marker { .. }
            | PlDrag::Point { .. }
            | PlDrag::Tension { .. }
    );
    // Moving, resizing or slipping clips changes only those clips and the overview's miniature; an audio clip's fade,
    // tension or gain handle only that clip (and the hint bar). A stretch-mode resize changes every clip of the
    // stretched channels: the whole window.
    let stretching = !app.state.playlist.stretch_base.is_empty() && matches!(d, PlDrag::ResizeL { .. } | PlDrag::ResizeR { .. });
    let handle = matches!(d, PlDrag::Fade { .. } | PlDrag::FadeTension { .. } | PlDrag::Gain { .. } | PlDrag::Crossfade { .. });
    let moved: Option<Vec<usize>> = match &d {
        _ if stretching => None,
        PlDrag::Move { orig, .. } | PlDrag::ResizeL { orig, .. } | PlDrag::ResizeR { orig, .. } => Some(orig.iter().map(|&(i, _)| i).collect()),
        PlDrag::Slip { i, .. } => Some(vec![*i]),
        PlDrag::Fade { clip, .. } | PlDrag::FadeTension { clip, .. } | PlDrag::Gain { clip, .. } => Some(vec![*clip]),
        PlDrag::Crossfade { a, b, .. } => Some(vec![*a, *b]),
        _ => None,
    };
    let rects = |s: &State, idx: &[usize]| -> Vec<Rect> {
        let g = PGeom::new(s, grid);
        idx.iter().filter_map(|&i| clips(&s.session).get(i)).map(|c| g.clip_rect(c).outset(6.0).intersect(&grid)).collect()
    };
    let before = moved.as_deref().map(|idx| rects(&app.state, idx));
    let (x, y) = app.mouse;
    let alt = app.alt;
    let shift = app.shift;
    let s = &mut app.state;
    let g = PGeom::new(s, grid);
    // Where what the magnet may move was: it is drawn on its way from there (spec: ui/animations.md §4.10).
    let glide_from: Vec<(usize, Rect)> = match &d {
        PlDrag::Move { .. } | PlDrag::ResizeL { .. } | PlDrag::ResizeR { .. } => {
            moved.iter().flatten().filter_map(|&i| clips(&s.session).get(i).map(|c| (i, g.clip_rect(c)))).collect()
        }
        _ => Vec::new(),
    };
    match d {
        PlDrag::Move { x0, y0, orig, .. } => {
            let skip: Vec<usize> = orig.iter().map(|&(i, _)| i).collect();
            let mut dt = orig.first().map_or(0, |(_, c)| snap_edge(s, &g, c.position, (x - x0) / g.ppt, alt, &skip));
            let min_pos = orig.iter().map(|(_, c)| i64::from(c.position)).min().unwrap_or(0);
            dt = dt.max(-min_pos);
            let dk = i32::from(g.track_at(y)) - i32::from(g.track_at(y0));
            let lo = orig.iter().map(|(_, c)| i32::from(c.track)).min().unwrap_or(0);
            let hi = orig.iter().map(|(_, c)| i32::from(c.track)).max().unwrap_or(0);
            let dk = dk.clamp(-lo, i32::from(TRACKS) - 1 - hi);
            // A clip an instrument track can't take (an audio clip) stays on its own track (§6c).
            let to: Vec<u16> = orig
                .iter()
                .map(|(_, o)| {
                    let t = (i32::from(o.track) + dk) as u16;
                    if crate::track_links::fits(&s.session, o.source, t) { t } else { o.track }
                })
                .collect();
            let arr = arr_mut(&mut s.session);
            for (&(i, o), t) in orig.iter().zip(to) {
                if let Some(c) = arr.clips.get_mut(i) {
                    c.position = (i64::from(o.position) + dt) as u32;
                    c.track = t;
                }
            }
            s.session.dirty = true;
        }
        PlDrag::ResizeR { x0, orig } => {
            let skip: Vec<usize> = orig.iter().map(|&(i, _)| i).collect();
            let dt = orig.first().map_or(0, |(_, c)| snap_edge(s, &g, c.end(), (x - x0) / g.ppt, alt, &skip));
            let min = if alt { 1 } else { snap_unit(s, g.bar_w) } as i64;
            for &(i, o) in &orig {
                let len = (i64::from(o.length) + dt).max(min) as u32;
                if !stretch_clip(s, i, &o, o.position, len) {
                    resize_right(&mut s.session, i, &o, len);
                }
            }
        }
        PlDrag::ResizeL { x0, orig } => {
            let skip: Vec<usize> = orig.iter().map(|&(i, _)| i).collect();
            let dt = orig.first().map_or(0, |(_, c)| snap_edge(s, &g, c.position, (x - x0) / g.ppt, alt, &skip));
            for &(i, o) in &orig {
                let dt = dt.clamp(-i64::from(o.position), i64::from(o.length) - 1);
                let (pos, len) = ((i64::from(o.position) + dt) as u32, (i64::from(o.length) - dt) as u32);
                if !stretch_clip(s, i, &o, pos, len) {
                    resize_left(&mut s.session, i, &o, dt);
                }
            }
        }
        PlDrag::Slip { x0, i, orig } => {
            let dt = snap_delta(s, &g, (x - x0) / g.ppt, alt);
            slip(&mut s.session, i, &orig, dt);
        }
        PlDrag::Erase => return erase_at(app, grid),
        PlDrag::Mute { on } => return mute_at(app, grid, on),
        PlDrag::Paint { track, start, len } => {
            // Clips back to back along the track from the first, up to the mouse (either direction).
            let t = g.tick_at(x).max(0.0) as i64;
            let k = (t - i64::from(start)).div_euclid(i64::from(len));
            let src = source_for(s, track);
            for j in k.min(0)..=k.max(0) {
                let pos = i64::from(start) + j * i64::from(len);
                if pos < 0 {
                    continue;
                }
                let pos = pos as u32;
                let taken = clips(&s.session).iter().any(|c| c.track == track && c.position < pos + len && c.end() > pos);
                if !taken {
                    arr_mut(&mut s.session).clips.push(Clip::new(pos, len, track, src));
                    s.session.dirty = true;
                }
            }
        }
        PlDrag::Marquee { x0, y0, base, toggle } => {
            let r = Rect::span(x0.min(x), x0.max(x), y0.min(y), y0.max(y));
            s.playlist.overlay = Some(Overlay::Marquee(r));
            let mut sel = base.clone();
            for (i, c) in clips(&s.session).iter().enumerate() {
                let cr = g.clip_rect(c).intersect(&r);
                if cr.w <= 0.0 || cr.h <= 0.0 {
                    continue;
                }
                match sel.iter().position(|&j| j == i) {
                    Some(k) if toggle && base.contains(&i) => {
                        sel.remove(k);
                    }
                    Some(_) => {}
                    None => sel.push(i),
                }
            }
            s.playlist.sel = sel;
        }
        PlDrag::Slice { y0 } => {
            let t = snap_round(s, &g, g.tick_at(x), alt);
            let (a, b) = (g.track_at(y0.min(y)), g.track_at(y0.max(y)));
            s.playlist.overlay = Some(Overlay::Slice { tick: t, t0: a, t1: b });
        }
        PlDrag::RightPending { x0, y0 } => {
            if (x - x0).abs() > 4.0 || (y - y0).abs() > 4.0 {
                // From now on it is a slice line that follows the mouse.
                let t = snap_round(s, &g, g.tick_at(x), alt);
                let (a, b) = (g.track_at(y0.min(y)), g.track_at(y0.max(y)));
                s.playlist.overlay = Some(Overlay::Slice { tick: t, t0: a, t1: b });
                app.drag = Some(Drag::Pl(PlDrag::Slice { y0 }));
            }
        }
        PlDrag::ZoomBox { x0, y0 } => {
            s.playlist.overlay = Some(Overlay::ZoomBox(Rect::span(x0.min(x), x0.max(x), y0.min(y), y0.max(y))));
        }
        PlDrag::Playback | PlDrag::Perform => {}
        PlDrag::SongPos => {
            s.session.song_pos = snap_down(s, &g, g.tick_at(x), alt);
            crate::init::apply(&mut s.session);
        }
        PlDrag::TimeSel { t0 } => {
            let t = snap_round(s, &g, g.tick_at(x), alt);
            s.playlist.range = (t != t0).then(|| (t0.min(t), t0.max(t)));
        }
        PlDrag::Marker { i, t0, .. } => {
            let t = snap_round(s, &g, g.tick_at(x), alt);
            let _ = t0;
            if let Some(m) = arr_mut(&mut s.session).markers.get_mut(i) {
                m.position = t;
            }
        }
        PlDrag::Point { ch, clip, i, x0, y0, beat0, v0, lock } => {
            let Some(c) = clips(&s.session).get(clip).copied() else { return };
            let body = g.body(&c);
            // Shift locks the axis that moved most first (owner, §8).
            let lock = if shift { lock.or_else(|| ((x - x0).abs() > 3.0 || (y - y0).abs() > 3.0).then(|| (x - x0).abs() >= (y - y0).abs())) } else { None };
            app.drag = Some(Drag::Pl(PlDrag::Point { ch, clip, i, x0, y0, beat0, v0, lock }));
            let s = &mut app.state;
            let mut beat = beat0 + f64::from((x - x0) / g.ppt) / f64::from(g.ppq);
            if !alt {
                let u = f64::from(snap_unit(s, g.bar_w)) / f64::from(g.ppq);
                let (w0, _) = window(&s.session, &c);
                beat = w0 + ((beat - w0) / u).round() * u;
            }
            let mut v = v0 + f64::from((y0 - y) / (body.h - 4.0).max(1.0));
            match lock {
                Some(true) => v = v0,
                Some(false) => beat = beat0,
                None => {}
            }
            move_point(&mut s.session, ch, i, beat, v);
            let v = s.session.project.automation(ch).and_then(|a| a.points.get(i)).map_or(v, |p| p.value);
            app.hint = Cow::Owned(value_text(&app.state, ch, v));
        }
        PlDrag::Tension { ch, i, y0, t0 } => {
            crate::edit::playlist::set_point_tension(&mut s.session, ch, i, t0 + (y0 - y) / 80.0);
        }
        PlDrag::Fade { clip, out } => {
            let Some(c) = clips(&s.session).get(clip).copied() else { return };
            let body = g.body(&c);
            let (fx_in, fx_out) = fade_xs(&s.session, &g, &c);
            // A fade reaches at most to where the other one starts.
            let px = if out { (body.right() - x).clamp(0.0, body.right() - fx_in) } else { (x - body.x).clamp(0.0, fx_out - body.x) };
            let ms = (f64::from(px / g.ppt) * fade_ms_per_tick(&s.session)) as f32;
            let c = &mut arr_mut(&mut s.session).clips[clip];
            let on = (px >= 2.0).then_some(ms);
            // A fade set with its handle gets its bit (and leaves the automatic crossfades); dragged to nothing, the
            // edge is theirs again (spec: audio/audio-clips.md "Automatic crossfades").
            if out {
                let t = c.fade_out_tension();
                c.set_fade_out(on.map(|ms| (ms, t)));
            } else {
                let t = c.fade_in_tension();
                c.set_fade_in(on.map(|ms| (ms, t)));
            }
            let c = *c;
            app.hint = Cow::Owned(handle_hint(&c, if out { Handle::FadeOut } else { Handle::FadeIn }));
            app.state.session.dirty = true;
        }
        PlDrag::FadeTension { clip, out, y0, t0 } => {
            let t = (t0 + (y0 - y) * TENSION_PER_PX).clamp(-40.0, 40.0);
            let c = &mut arr_mut(&mut s.session).clips[clip];
            // The tension alone: the length and the bit stay (a stored fade without its bit plays with the switch off).
            if out {
                if c.stored_fade_out().is_some() {
                    c.set_fade_out_tension(t);
                }
            } else if c.stored_fade_in().is_some() {
                c.set_fade_in_tension(t);
            }
            let c = *c;
            app.hint = Cow::Owned(handle_hint(&c, if out { Handle::TensionOut } else { Handle::TensionIn }));
            app.state.session.dirty = true;
        }
        PlDrag::Gain { clip, y0, db0 } => {
            let db = (db0 + (y0 - y) * DB_PER_PX).clamp(-60.0, 24.0);
            let c = &mut arr_mut(&mut s.session).clips[clip];
            c.set_gain(10f32.powf(db / 20.0));
            let c = *c;
            app.hint = Cow::Owned(handle_hint(&c, Handle::Gain));
            app.state.session.dirty = true;
        }
        PlDrag::Crossfade { a, b, y0, m0 } => {
            // The later clip's gain at the middle moves 1/120 per logical pixel; its fade-in takes the tension that
            // gives it, the earlier clip's fade-out the negative (§9a).
            let t = os_model::crossfade::tension_for_mid(m0 + f64::from(y0 - y) / XFADE_PX) as f32;
            let arr = arr_mut(&mut s.session);
            if a < arr.clips.len() && b < arr.clips.len() {
                arr.clips[b].set_fade_in_tension(t);
                arr.clips[a].set_fade_out_tension(os_model::crossfade::opposite(t));
                let c = arr.clips[b];
                app.hint = Cow::Owned(handle_hint(&c, Handle::Crossfade));
                app.state.session.dirty = true;
            }
        }
    }
    let glided = clips_jumped(&app.state, &g, grid, alt, glide_from);
    match (moved, before) {
        (Some(idx), Some(mut dirty)) => {
            dirty.extend(rects(&app.state, &idx));
            dirty.extend(glided);
            if !handle {
                dirty.push(crate::views::playlist::overview_rect(&app.state, grid).outset(1.0));
            }
            for r in dirty {
                app.damage_rect(r);
            }
            if handle {
                app.damage_band(crate::app::HINT_RECT);
            }
        }
        _ if inside || stretching => app.damage_win(crate::app::Win::Playlist),
        _ => app.invalidate(),
    }
}

/// A drag moved the clips of `from` (each with where it was): those the magnet moved are drawn on their way. With no
/// magnet (Alt, or a step too small to see) a clip stays with the mouse sideways; a track is always a step. Returns
/// what to paint for their drawings.
fn clips_jumped(s: &State, g: &PGeom, grid: Rect, alt: bool, from: Vec<(usize, Rect)>) -> Vec<Rect> {
    /// A magnet's step this small (px) is no step.
    const NO_STEP: f32 = 3.0;
    let stepped = !alt && snap_unit(s, g.bar_w) as f32 * g.ppt >= NO_STEP;
    let count = clips(&s.session).len();
    let mut dirty = Vec::new();
    for (i, r0) in from {
        let Some(c) = clips(&s.session).get(i) else { continue };
        let r1 = g.clip_rect(c);
        let (left, right, down) = (r0.x - r1.x, r0.right() - r1.right(), r0.y - r1.y);
        let (left, right) = if stepped { (left, right) } else { (0.0, 0.0) };
        if left == 0.0 && right == 0.0 && down == 0.0 {
            continue;
        }
        let far = s.motion.borrow_mut().clip_jumped(glide_key(i, count), left, right, down);
        if let Some((l, r, d)) = far {
            let drawn = Rect::span(r1.x + l, r1.right() + r, r1.y + d, r1.bottom() + d);
            dirty.push(drawn.union(&r1).outset(6.0).intersect(&grid));
        }
    }
    dirty
}

/// Button released.
pub fn drag_end(app: &mut App, d: PlDrag, grid: Rect) {
    let s = &mut app.state;
    let g = PGeom::new(s, grid);
    let overlay = s.playlist.overlay.take();
    // A resized clip, as it is now, is the brush the next clips of its source copy.
    if let PlDrag::ResizeL { orig, .. } | PlDrag::ResizeR { orig, .. } = &d
        && let Some(&c) = orig.first().and_then(|&(i, _)| clips(&s.session).get(i))
    {
        set_brush(s, c);
    }
    // Audio clips that land on an audio track play through its mixer track (§6c), in the drag's step.
    let mut extra = Vec::new();
    if let PlDrag::Move { orig, .. } = &d {
        let idx: Vec<usize> = orig.iter().map(|&(i, _)| i).collect();
        crate::mixer::track_ids(s);
        for (ch, m) in crate::track_links::route_moves(&s.session, &idx) {
            let id = s.session.project.channels.iter().find(|c| c.index == ch).map(|c| c.id.0);
            let track = s.session.project.mixer.iter().find(|x| x.index == m).map(|x| x.id.0);
            if let (Some(id), Some(track)) = (id, track) {
                let mut c = Command::set_channel(id);
                if let Command::SetChannel { track: t, .. } = &mut c {
                    *t = Some(track);
                }
                extra.push(c);
            }
        }
    }
    // A drag of automation points (`auto_begin` at the press) as one step.
    auto_commit(s);
    // The drag's edit of the clips (`arr_begin` at the press) as one step; a click that changed nothing makes none.
    let begun = s.playlist.arr_before.is_some();
    if !begun {
        if let PlDrag::Move { orig, .. } = &d {
            let idx: Vec<usize> = orig.iter().map(|&(i, _)| i).collect();
            crate::track_links::route_clips(&mut s.session, &idx);
        }
    }
    arr_commit(s, extra);
    match d {
        PlDrag::Perform => {
            let now = app.state.session.transport.playing().then(|| app.state.session.transport.tick().max(0.0) as u32);
            crate::perform_ui::release(&mut app.state, now);
        }
        PlDrag::Slice { .. } => {
            // Nothing sliced: no step.
            if let Some(Overlay::Slice { tick, t0, t1 }) = overlay {
                if arr_edit(s, ARRANGER_EDIT, |s| slice(&mut s.session, tick, t0, t1)) == 0 {
                    crate::history::unrecord(&mut s.session);
                }
            }
        }
        PlDrag::ZoomBox { x0, y0 } => zoom_to(app, grid, x0, y0),
        PlDrag::Playback => app.state.session.transport.stop(),
        PlDrag::SongPos => {
            // The song jumps to the new position; a running pattern goes on as the song from there, a paused one
            // stops, as with the PAT / SONG switch (§7, audio/transport.md).
            if app.state.session.transport.playing() {
                if app.state.session.transport.song() || !app.state.session.transport.paused() {
                    let p = app.state.session.song_pos;
                    app.play_song_from(p);
                } else {
                    app.state.session.transport.stop();
                }
            }
        }
        PlDrag::ResizeL { .. } | PlDrag::ResizeR { .. } if !s.playlist.stretch_base.is_empty() => {
            // Stretched channels: their Lemon Sampler takes the new stretch settings (§9b).
            for (ch, _) in std::mem::take(&mut s.playlist.stretch_base) {
                let Some(row) = s.session.project.channels.iter().position(|c| c.index == ch) else { continue };
                s.session.plugins.set_sampler_stretch(row, &s.session.project.channels[row].sound);
            }
        }
        // A drag on the snapshot (stretch mode): a click that changed nothing leaves no undo step.
        PlDrag::Move { orig, fresh: false, .. } | PlDrag::ResizeL { orig, .. } | PlDrag::ResizeR { orig, .. } if !begun => {
            let same = orig.iter().all(|(i, o)| clips(&s.session).get(*i) == Some(o));
            if same && !app.shift {
                crate::history::unrecord(&mut s.session);
            }
        }
        // A drag on the snapshot (stretch mode): a click that changed nothing leaves no undo step.
        PlDrag::Move { orig, fresh: false, .. } | PlDrag::ResizeL { orig, .. } | PlDrag::ResizeR { orig, .. } if !begun => {
            let same = orig.iter().all(|(i, o)| clips(&s.session).get(*i) == Some(o));
            if same && !app.shift {
                crate::history::unrecord(&mut s.session);
            }
        }
        // A moved marker went back in position order with its step (`set_markers`, above).
        PlDrag::Marker { .. } => {
            // The song position went to the marker: playback follows, as from the ruler (§7a).
            if app.state.session.transport.playing() && (app.state.session.transport.song() || !app.state.session.transport.paused()) {
                let p = app.state.session.song_pos;
                app.play_song_from(p);
            }
        }
        _ => {}
    }
    let _ = g;
    app.invalidate();
}

/// Zoom tool / Ctrl+right-drag: zoom the time axis to the dragged box (a click zooms in 2x).
fn zoom_to(app: &mut App, grid: Rect, x0: f32, y0: f32) {
    let (x1, y1) = app.mouse;
    let s = &mut app.state;
    let g = PGeom::new(s, grid);
    s.playlist.zoom_back = Some((s.playlist_bar_w, s.playlist_scroll.0, s.playlist_scroll.1));
    let bar = (g.ppq * 4) as f32;
    if (x1 - x0).abs() < 4.0 {
        let t = g.tick_at(x1);
        s.playlist_bar_w = (s.playlist_bar_w * 2.0).min(600.0);
        s.playlist_scroll.0 = (t / bar * s.playlist_bar_w - (x1 - grid.x)).max(0.0);
    } else {
        let (t0, t1) = (g.tick_at(x0.min(x1)).max(0.0), g.tick_at(x0.max(x1)).max(0.0));
        s.playlist_bar_w = (grid.w / ((t1 - t0).max(1.0) / bar)).clamp(4.0, 600.0);
        s.playlist_scroll.0 = t0 / bar * s.playlist_bar_w;
        s.playlist_scroll.1 = (s.playlist_scroll.1 + y0.min(y1) - grid.y).max(0.0);
    }
}

/// Zoom tool right-click: the default zoom <-> the last zoom.
fn zoom_toggle(app: &mut App) {
    let s = &mut app.state;
    let normal = crate::views::playlist::BAR_W;
    if (s.playlist_bar_w - normal).abs() > 0.01 {
        s.playlist.zoom_back = Some((s.playlist_bar_w, s.playlist_scroll.0, s.playlist_scroll.1));
        s.playlist_bar_w = normal;
        s.playlist_scroll.0 = 0.0;
    } else if let Some((z, sx, sy)) = s.playlist.zoom_back {
        s.playlist.zoom_back = Some((s.playlist_bar_w, s.playlist_scroll.0, s.playlist_scroll.1));
        s.playlist_bar_w = z;
        s.playlist_scroll = (sx, sy);
    }
    app.invalidate();
}

/// Zoom so the clips `idx` (or all) fill the view (Shift+Z, "Zoom on selection").
pub fn zoom_on(s: &mut State, grid: (f32, f32), idx: &[usize]) {
    let cs: Vec<Clip> = idx.iter().filter_map(|&i| clips(&s.session).get(i).copied()).collect();
    let (Some(a), Some(b)) = (cs.iter().map(|c| c.position).min(), cs.iter().map(|c| c.end()).max()) else { return };
    let bar = ref_bar(&s.session) as f32;
    let span = ((b - a) as f32 / bar).max(1.0);
    s.playlist_bar_w = (grid.0 / span).clamp(4.0, 600.0);
    s.playlist_scroll.0 = a as f32 / bar * s.playlist_bar_w;
    let top = cs.iter().map(|c| c.track).min().unwrap_or(0);
    // The selected tracks fill the view's height, on FL's 2 px height steps (§5; FL measured only at the maximum).
    let n = f32::from(cs.iter().map(|c| c.track).max().unwrap_or(0) - top + 1);
    let fit = ROW_MIN + ((grid.1 / n - ROW_MIN) / 2.0).floor() * 2.0;
    s.playlist.row_h = fit.clamp(ROW_MIN, ROW_MAX);
    s.playlist_scroll.1 = Rows::new(s).top(top);
}

fn cmd_is_clone(c: &Cmd) -> bool {
    matches!(c, Cmd::ArrClone)
}

/// Shows arrangement number `n` (event 100, spec: flp/events/playlist.md): selection and undo belong to the one
/// left; a playing song continues with the new one.
pub fn show_arrangement(s: &mut State, n: u16) {
    crate::edit::playlist::show_arrangement_in(&mut s.session, n);
    s.playlist.sel.clear();
    s.playlist.hover_clip = None;
    s.playlist.hover_handle = None;
    crate::history::forget_playlist(&mut s.session);
    s.session.dirty = true;
}

/// The arrangement menu of the playlist title (§12, as FL 26 shows it): the arrangements (the current one ticked),
/// then Clone, Rename, Delete, Merge with, Add one.
pub fn arrangement_menu(s: &State, x: f32, y: f32) -> Popup {
    let cur = s.session.project.arrangement().map(|a| a.number);
    let mut items = vec![PItem::head("Arrangements")];
    for a in &s.session.project.arrangements {
        let name = a.name.clone().unwrap_or_else(|| "Arrangement".into());
        items.push(PItem::new(name, Cmd::ArrSelect(a.number)).mark(Mark::Radio(Some(a.number) == cur)));
    }
    let others: Vec<PItem> = s
        .session.project
        .arrangements
        .iter()
        .filter(|a| Some(a.number) != cur)
        .map(|a| PItem::new(a.name.clone().unwrap_or_else(|| "Arrangement".into()), Cmd::ArrMerge(a.number)))
        .collect();
    items.push(PItem::head("Current Arrangement"));
    items.push(PItem::new("Clone...", Cmd::ArrClone));
    items.push(PItem::new("Rename...", Cmd::ArrRename));
    let delete = PItem::new("Delete", Cmd::ArrDelete);
    items.push(if s.session.project.arrangements.len() > 1 { delete } else { delete.off() });
    items.push(if others.is_empty() { PItem::new("Merge with...", Cmd::Nothing).off() } else { PItem::sub("Merge with...", others) });
    items.push(PItem::sep());
    items.push(PItem::new("Add one...", Cmd::ArrAdd));
    Popup { x, y, items, sub: None, scroll: [0; 2] }
}

/// Ruler press: left moves the song position (playback follows), right starts a time selection (§7).
pub fn press_ruler(app: &mut App, grid: Rect, right: bool) {
    let x = app.mouse.0;
    let alt = app.alt;
    let s = &mut app.state;
    s.playlist.popup = None;
    let g = PGeom::new(s, grid);
    let t = snap_round(s, &g, g.tick_at(x), alt);
    if right {
        s.playlist.range = None;
        s.playlist.last_ruler = None;
        app.drag = Some(Drag::Pl(PlDrag::TimeSel { t0: t }));
    } else {
        // A double click clears the time selection (a Lemon Studio choice, besides FL's right click).
        let now = crate::anim::now();
        let double = s.playlist.last_ruler.is_some_and(|t| now.duration_since(t).as_millis() < 450);
        s.playlist.last_ruler = (!double).then_some(now);
        if double {
            s.playlist.range = None;
        }
        s.session.song_pos = snap_down(s, &g, g.tick_at(x), alt);
        // Moving the song position switches to SONG mode; a time selection does not (§7). The initial values follow
        // (spec: ui/settings-choices.md "Advanced: Initialize controls automatically").
        s.set_song_mode(true);
        crate::init::apply(&mut s.session);
        app.drag = Some(Drag::Pl(PlDrag::SongPos));
    }
    app.invalidate();
}

/// The marker under x in the marker lane.
pub fn marker_at(s: &State, g: &PGeom, x: f32) -> Option<usize> {
    markers(&s.session).iter().enumerate().rev().find(|(_, m)| {
        let mx = g.x_of(m.position as f32);
        x >= mx - marker_icon(m.kind).1.max(2.0) && x <= mx + marker_w(s, m)
    }).map(|(i, _)| i)
}

/// Width of a marker tab: its action's icon and its label.
pub fn marker_w(s: &State, m: &TimeMarker) -> f32 {
    let n = crate::perform_ui::pad_name(s, m).map_or_else(|| m.name.chars().count(), |p| p.chars().count());
    (n as f32 * 7.0 + 18.0 + marker_icon(m.kind).0).max(24.0)
}

/// How far a marker's name sits right of where it would without an action icon, and how far the icon reaches left of
/// the marker's tick, in pixels (§7a "Look"): the Start bracket moves the name 8 px; the Loop arrow's tip and the
/// Marker loop arrow stand on the tick, half of them left of it.
pub fn marker_icon(kind: u8) -> (f32, f32) {
    match kind {
        TimeMarker::START => (8.0, 0.0),
        TimeMarker::LOOP => (3.0, 5.0),
        TimeMarker::MARKER_LOOP => (4.0, 5.0),
        TimeMarker::SKIP => (9.0, 0.0),
        TimeMarker::PAUSE => (8.0, 0.0),
        TimeMarker::PUNCH_IN | TimeMarker::PUNCH_OUT => (14.0, 0.0),
        TimeMarker::SIGNATURE => (14.0, 0.0),
        TimeMarker::KEY => (10.0, 0.0),
        _ => (0.0, 0.0),
    }
}

/// Marker row press (§7a): left on a marker moves the song position to it and drags it; right opens its menu, or
/// away from the markers the row's menu, whose items act at the clicked tick (snapped).
pub fn press_markers(app: &mut App, grid: Rect, right: bool) {
    let (x, y) = app.mouse;
    let alt = app.alt;
    let s = &mut app.state;
    s.playlist.popup = None;
    let g = PGeom::new(s, grid);
    let hit = marker_at(s, &g, x);
    if right {
        let tick = snap_round(s, &g, g.tick_at(x), alt);
        s.playlist.popup = Some(match hit {
            Some(i) => marker_menu(&s.session, i, tick, x, y),
            None => lane_menu(tick, x, y),
        });
    } else if let Some(i) = hit {
        // The drag's step is made at the release (`drag_end`), none for a click.
        arr_begin(s, ARRANGER_EDIT);
        let t0 = markers(&s.session)[i].position;
        // As a click on the ruler: SONG mode, the initial values follow (§7).
        s.session.song_pos = t0;
        s.set_song_mode(true);
        crate::init::apply(&mut s.session);
        app.drag = Some(Drag::Pl(PlDrag::Marker { i, dt: 0, t0 }));
    }
    app.invalidate();
}

/// Track header press (§6): name area selects (double-click renames); right-click opens the track menu.
pub fn press_header(app: &mut App, t: u16, right: bool, at: (f32, f32)) {
    let s = &mut app.state;
    s.playlist.popup = None;
    if right {
        s.playlist.popup = Some(track_menu(s, t, app.mouse.0, app.mouse.1));
        return app.invalidate();
    }
    // Performance mode: a click on a playing track's header stops it at the next sync point, with Alt at once (spec:
    // ui/performance-mode.md §3).
    if crate::perform_ui::zone(s).is_some() && s.session.perform.live.contains_key(&t) {
        let playing = app.state.session.transport.playing().then(|| app.state.session.transport.tick().max(0.0) as u32);
        crate::perform_ui::stop(&mut app.state, t, playing, app.alt);
    }
    let s = &mut app.state;
    let now = crate::anim::now();
    let double = s.playlist.last_header.is_some_and(|(lt, when)| lt == t && now.duration_since(when).as_millis() < 450);
    s.playlist.track = t;
    s.playlist.last_header = Some((t, now));
    if double {
        start_edit(s, EditTarget::TrackName(t), at);
    }
    app.invalidate();
}

/// Track LED: click mutes, Ctrl+click or right-click solos (§6).
pub fn press_led(app: &mut App, t: u16, right: bool) {
    // Alt: the whole group the track is in (its group track and the tracks grouped under it).
    let group = if app.alt { group_span(&app.state, t) } else { None };
    match group {
        Some(g) if right || app.ctrl => toggle_group_solo(&mut app.state, g),
        Some(g) => {
            let on = !track_on(&app.state.session, t);
            set_tracks_on(&mut app.state, g, on);
        }
        None if right || app.ctrl => toggle_solo(&mut app.state, t),
        None => toggle_track(&mut app.state, t),
    }
    app.invalidate();
}

/// The tracks of the group track `t` is in or leads (§6a): its group track to its last grouped track.
pub fn group_span(s: &State, t: u16) -> Option<(u16, u16)> {
    let lead = group_track(&s.session, t).or_else(|| is_group_track(&s.session, t).then_some(t))?;
    let mut last = lead;
    while track_info(&s.session, last + 1).is_some_and(|x| x.grouped) {
        last += 1;
    }
    Some((lead, last))
}

/// Alt+click on a group's LED: every track of the group on or off.
fn set_tracks_on(s: &mut State, (a, b): (u16, u16), on: bool) {
    s.playlist.solo = None;
    let mut v = tracks_on(s);
    for x in v.iter_mut().take(usize::from(b) + 1).skip(usize::from(a)) {
        *x = on;
    }
    put_tracks_on(s, v);
}

/// Alt+right-click on a group's LED: solo the group (its tracks on, the others muted); again ends the solo, as
/// [`toggle_solo`] does for one track.
fn toggle_group_solo(s: &mut State, (a, b): (u16, u16)) {
    let mut states = tracks_on(s);
    if let Some((was, _)) = s.playlist.solo {
        states = end_solo(s);
        if was == a {
            return put_tracks_on(s, states);
        }
    }
    let on = (0..states.len()).map(|k| (usize::from(a)..=usize::from(b)).contains(&k)).collect();
    s.playlist.solo = Some((a, states));
    put_tracks_on(s, on);
}

pub fn start_edit(s: &mut State, target: EditTarget, at: (f32, f32)) {
    let text = match target {
        EditTarget::TrackName(t) => track_shown(&s.session, t),
        EditTarget::ArrangementName => arrangement_shown(&s.session),
        EditTarget::MarkerName(i) => markers(&s.session).get(i).map(|m| m.name.clone()).unwrap_or_default(),
        EditTarget::NewMarker(_) | EditTarget::MarkerBase(_) | EditTarget::MarkerTwo(..) => String::new(),
        EditTarget::PointValue(ch, i) => {
            let v = s.session.project.automation(ch).and_then(|a| a.points.get(i)).map_or(0.0, |p| p.value);
            match s.session.project.automation(ch).and_then(|a| a.target()).map(target::decode) {
                Some(target::Target::Tempo) => format!("{:.3}", auto_tempo(v)),
                _ => format!("{:.1}%", v * 100.0),
            }
        }
        EditTarget::PatternName(n) => source_shown(&s.session, ClipSource::Pattern(n)),
        EditTarget::MixerName(n) => crate::edit::mixer::name(&s.session, n),
        EditTarget::SlotName(t, k) => crate::edit::mixer::slot_name(&s.session, t, k).unwrap_or_default(),
        EditTarget::MemberName(t, k, id) => crate::edit::container::member(&s.session, t, k, id).map(|m| m.shown().to_string()).unwrap_or_default(),
        EditTarget::MixerInsert(_) => "2".into(),
        EditTarget::MixerGroup(_) | EditTarget::MixerSubmix(_) => String::new(),
        EditTarget::Chords => crate::chord_tool::last(),
        EditTarget::TypeIn(t, norm) => crate::typein_ui::text(s, t, norm),
        EditTarget::Handle(i, h) => clips(&s.session).get(i).map(|c| crate::clip_handles::text(c, h)).unwrap_or_default(),
    };
    let sel = matches!(target, EditTarget::Handle(..));
    s.playlist.edit = Some(TextEdit { target, text, at, sel });
}

/// Enter in the text box.
pub fn commit_edit(s: &mut State) {
    let Some(e) = s.playlist.edit.take() else { return };
    // The name of an arrangement just added or cloned joins that step (`PlaylistState::arr_added`).
    let added = s.playlist.arr_added.take();
    if e.target == EditTarget::ArrangementName {
        let h = &s.session.history;
        if added.is_some() && added == h.newest_id() && h.done() == h.steps.len() {
            // Inside the add's step: its undo takes the arrangement away whatever its name.
            let text = e.text.trim().to_string();
            if let (false, Some(arrangement)) = (text.is_empty(), s.session.project.arrangement().map(|a| a.id.0)) {
                if let Err(err) = crate::control_ui::run(s, vec![Command::SetArrangement { arrangement, name: text }]) {
                    s.message = Some(err);
                }
                s.session.dirty = true;
            }
            return;
        }
    }
    // Create submix...'s names join its routing step (spec: ui/mixer-selection.md §1.1): no playlist step first.
    if let EditTarget::MixerSubmix(n) = e.target {
        crate::mixer::name_submix(s, n, &e.text);
        return;
    }
    snapshot(&mut s.session);
    let text = e.text.trim().to_string();
    match e.target {
        // Names aren't in the playlist's step (`capture`): their own steps, which drop the empty one above.
        EditTarget::ArrangementName => {
            if let (false, Some(arrangement)) = (text.trim().is_empty(), s.session.project.arrangement().map(|a| a.id.0)) {
                if let Err(err) = crate::control_ui::command(s, "Arrangement name", None, vec![Command::SetArrangement { arrangement, name: text.trim().to_string() }]) {
                    s.message = Some(err);
                }
            }
        }
        EditTarget::TrackName(t) => {
            // Its default, in English or in the language drawn, leaves it unnamed.
            let def = text == format!("Track {}", t + 1) || text == os_lang::tr!("Track {}", t + 1);
            let mut c = track_cmd(t);
            if let Command::SetPlaylistTrack { name, .. } = &mut c {
                *name = Some(if def { String::new() } else { text });
            }
            if let Some(e) = arr_apply(s, ARRANGER_EDIT, vec![c]) {
                s.message = Some(e);
            }
        }
        EditTarget::MarkerName(i) => {
            if let Some(mut c) = marker_cmd(s, i) {
                if let Command::SetMarker { name, .. } = &mut c {
                    *name = Some(text);
                }
                if let Some(e) = arr_apply(s, ARRANGER_EDIT, vec![c]) {
                    s.message = Some(e);
                }
            }
        }
        EditTarget::NewMarker(pos) => {
            let name = if text.is_empty() { format!("Marker {}", markers(&s.session).len() + 1) } else { text };
            add_markers(s, vec![TimeMarker::new(pos, &name)]);
        }
        EditTarget::MarkerBase(n) => {
            let base = if text.is_empty() { "Marker".to_string() } else { text };
            add_every(s, n, &base);
        }
        EditTarget::MarkerTwo(a, b) => {
            // FL's names, two spaces included: "Sec -  start", "Sec -  end" (measured).
            let base = if text.is_empty() { "Marker".to_string() } else { text };
            add_markers(s, vec![TimeMarker::new(a, &format!("{base} -  start")), TimeMarker::new(b, &format!("{base} -  end"))]);
        }
        EditTarget::Handle(i, h) => crate::clip_handles::commit(s, i, h, &text),
        EditTarget::PointValue(ch, i) => {
            if let Some(v) = parse_value(&s.session, ch, &text) {
                let beat = s.session.project.automation(ch).and_then(|a| a.points.get(i)).map_or(0.0, |p| p.beat);
                auto_edit(s, ch, |s| move_point(&mut s.session, ch, i, beat, v));
            }
        }
        EditTarget::MixerName(n) => {
            let def = if n == 0 { "Master".to_string() } else { format!("Bus {n}") };
            crate::mixer::track_ids(s);
            if let Some(m) = s.session.project.mixer.iter().find(|m| m.index == n) {
                let mut c = crate::control::command::Command::set_track(m.id.0);
                if let crate::control::command::Command::SetTrack { name, .. } = &mut c {
                    *name = Some(if text == def { String::new() } else { text });
                }
                let _ = crate::control_ui::command(s, "Mixer track name", None, vec![c]);
            }
        }
        EditTarget::SlotName(t, k) => {
            crate::mixer::track_ids(s);
            if let Some(m) = s.session.project.mixer.iter().find(|m| m.index == t) {
                let c = crate::control::command::Command::SetSlot { track: m.id.0, slot: k, enabled: None, mix: None, name: Some(text), color: None, sidechain: None, auto_bypass: None, threaded: None };
                let _ = crate::control_ui::command(s, "Slot name", None, vec![c]);
            }
        }
        EditTarget::MemberName(t, k, id) => crate::container_ui::rename(s, t, k, id, &text),
        EditTarget::TypeIn(t, norm) => crate::typein_ui::accept(s, t, norm, &text),
        // Their own steps too. Settled first: they renumber mixer tracks, which moves channels' mixer tracks, part of
        // the playlist's step since audio tracks (`capture`), so the step above would no longer be empty.
        EditTarget::MixerInsert(n) => {
            crate::history::settle(&mut s.session);
            s.message = crate::mixer::insert_many(s, n, &text);
        }
        EditTarget::MixerGroup(n) => {
            crate::history::settle(&mut s.session);
            crate::mixer::create_group(s, n, &text);
        }
        // Above, before the playlist step.
        EditTarget::MixerSubmix(_) => {}
        EditTarget::Chords => s.message = Some(crate::chord_tool::write(s, &text)),
        // A pattern number the project holds no pattern for gets one, named.
        EditTarget::PatternName(n) => {
            if s.session.project.patterns.iter().any(|p| p.id.is_none()) {
                crate::control_ui::settle_ids(s);
            }
            let c = match s.session.project.pattern(n).map(|p| p.id.0) {
                Some(pattern) => Some(Command::SetPattern { pattern, name: Some(text), color: None, length: None }),
                None => (!text.is_empty()).then(|| Command::AddPattern { name: Some(text), color: None, number: Some(n) }),
            };
            if let Some(Err(e)) = c.map(|c| crate::control_ui::command(s, "Pattern name", None, vec![c])) {
                s.message = Some(e);
            }
        }
    }
    s.session.dirty = true;
}

// ---------------------------------------------------------------------------------------------------------
// Commands

/// Run a menu / shortcut command. Returns a status message, if any.
pub fn run(app: &mut App, cmd: Cmd) -> Option<String> {
    let grid = app.pl_grid();
    let was = app.state.playlist.popup.take();
    // Commands that need the whole app.
    match cmd {
        Cmd::Browser(b) => return app.browser_cmd(b),
        // A handle's Type in value...: the box where its menu was (spec: ui/playlist-fades-gain.md §2).
        Cmd::Handle(i, crate::clip_handles::HCmd::TypeIn(h)) => {
            let at = was.as_ref().map_or(app.mouse, |p| (p.x, p.y));
            start_edit(&mut app.state, EditTarget::Handle(i, h), at);
            app.invalidate();
            return None;
        }
        Cmd::Plugin(c) => return crate::plugin_menu::run(app, c),
        Cmd::MergeAutomation => return crate::playlist_merge::merge_automation(app),
        Cmd::Project(c) => return crate::project_picker::run(app, c),
        Cmd::Rack(c) => return crate::rack::run(app, c),
        Cmd::Tempo(c) => return crate::tempo_menu::run(app, c),
        Cmd::Mixer(c) => return crate::mixer::run(app, c),
        Cmd::TrackMode(t, crate::track_links::Mode::NewInstrument(i)) => return crate::track_links_ui::new_instrument(app, t, i),
        Cmd::SlotWin(t, c) => {
            let was = std::mem::replace(&mut app.state.selected_mixer, t);
            let m = run(app, *c);
            app.state.selected_mixer = was;
            return m;
        }
        Cmd::Param(c) => return app.params_cmd(c),
        Cmd::EditEvents(tgt, name, v, range) => return app.edit_events(tgt, &name, v, range),
        Cmd::EditEventsWindow(tgt, name, v, range) => return app.edit_events_window(tgt, &name, v, range),
        Cmd::Events(c) => return app.events_cmd(c),
        Cmd::Pattern(c) => {
            let m = app.pattern_cmd(c);
            app.invalidate();
            return m;
        }
        Cmd::ClockMode(m) => {
            app.state.clock.mode = m;
            app.state.clock.save();
            app.invalidate();
            return None;
        }
        Cmd::Toolbar(sw) => {
            app.toolbar_switch(sw);
            return None;
        }
        Cmd::Arrange(l) => {
            app.arrange(l);
            return None;
        }
        Cmd::Wallpaper => {
            app.wallpaper_dialog();
            return None;
        }
        Cmd::BackColor(c) => {
            app.set_back_color(c);
            return None;
        }
        Cmd::ToolbarPreset(id) => {
            app.toolbar_preset(id);
            return None;
        }
        Cmd::ToolbarSave => {
            app.toolbar_save_as();
            return None;
        }
        Cmd::ToolbarDelete => {
            app.toolbar_delete();
            return None;
        }
        Cmd::ClockBeat(on) => {
            app.state.clock.beat = on;
            app.state.clock.save();
            app.invalidate();
            return None;
        }
        Cmd::TimeSig(den, v) => {
            app.sig_pick(den, v);
            return None;
        }
        // Prepare for performance mode asks first (spec: ui/performance-mode.md §1).
        Cmd::PerfPrepare => {
            app.ask_prepare();
            return None;
        }
        Cmd::PerfMarkerPick(spacing, v) => {
            app.marker_pick(spacing, v);
            return None;
        }
        // Time signature markers ask for their signature (§7a).
        Cmd::AddSignature | Cmd::MarkerSigAt(_) => {
            let pos = if let Cmd::MarkerSigAt(t) = cmd { t } else { app.state.session.song_pos };
            app.open_song_signature(crate::timesig::SongSig::At(pos));
            return None;
        }
        Cmd::MarkerAction(i, TimeMarker::SIGNATURE) => {
            app.open_song_signature(crate::timesig::SongSig::Marker(i));
            return None;
        }
        Cmd::MarkerEveryMenu => {
            let (x, y) = app.mouse;
            app.state.playlist.popup = Some(Popup { x, y, items: every_items(), sub: None, scroll: [0; 2] });
            app.invalidate();
            return None;
        }
        // The key marker list opens as a menu of its own; a root note keeps it open where it was, as in FL.
        Cmd::KeyMarkerMenu | Cmd::KeyRoot(_) => {
            if let Cmd::KeyRoot(r) = cmd {
                app.state.playlist.key_root = r % 12;
            }
            let (x, y) = match (&was, cmd) {
                (Some(p), Cmd::KeyRoot(_)) if p.sub.is_none() => (p.x, p.y),
                _ => app.mouse,
            };
            app.state.playlist.popup = Some(Popup { x, y, items: key_items(&app.state), sub: None, scroll: [0; 2] });
            app.invalidate();
            return None;
        }
        Cmd::Remote(c) => {
            app.remote_cmd(c);
            return None;
        }
        Cmd::MidiExt(d) => return app.set_ext_sync(d),
        Cmd::Reset(c) => {
            app.reset_control(c);
            return None;
        }
        Cmd::TypeIn(t) => {
            let at = app.mouse;
            crate::typein_ui::open(&mut app.state, t, at);
            app.invalidate();
            return None;
        }
        Cmd::Preset(c) => return crate::presets_ui::run(app, c),
        Cmd::Piano(c @ (crate::piano_tools::NCmd::ScaleMenu | crate::piano_tools::NCmd::ScaleRoot(_))) => {
            crate::piano_tools::scale_menu(app, c, was.as_ref());
            app.invalidate();
            return None;
        }
        Cmd::Piano(c) => {
            let m = crate::piano_tools::run(app, c);
            app.invalidate();
            return m;
        }
        Cmd::Arp(c) => {
            app.arp_command(c);
            return None;
        }
        Cmd::OpenRecent(n) => {
            app.open_recent(n);
            return None;
        }
        Cmd::Web(url) => {
            app.open_web(url);
            return None;
        }
        Cmd::MidiImport(piano) => {
            app.import_midi_dialog(piano);
            return None;
        }
        Cmd::MidiExport(piano) => {
            app.export_midi_dialog(piano);
            return None;
        }
        Cmd::FlamPreset(p) => {
            app.flam_preset(p);
            return None;
        }
        Cmd::Limit(c) => {
            crate::piano_dlg::limit_cmd(&mut app.state, c);
            app.invalidate();
            return None;
        }
        Cmd::Claw(c) => {
            crate::piano_dlg::claw_cmd(&mut app.state, c);
            app.invalidate();
            return None;
        }
        Cmd::LfoShape(w) => {
            crate::piano_dlg::lfo_shape(&mut app.state, w);
            app.invalidate();
            return None;
        }
        Cmd::Quant(c) => {
            app.quant_command(c);
            return None;
        }
        Cmd::ChopPattern(p) => {
            app.chop_command(p);
            return None;
        }
        Cmd::Misc(row, m, v) => {
            crate::misc_ui::set(app, row, m, v);
            return None;
        }
        Cmd::PluginMenu(key, id, pick) => {
            app.plugin_menu_pick(key, id, pick);
            return None;
        }
        Cmd::Audio(a) => {
            app.set_audio(a);
            return None;
        }
        Cmd::Cpu(c) => return app.cpu_cmd(c),
        Cmd::Pref(c, i) => return app.pref_choose(c, i),
        Cmd::Genre(g) => return app.set_genre(g),
        Cmd::Theme(c) => return app.theme_cmd(c),
        Cmd::Template(t) => return app.set_template(&t),
        Cmd::NewTemplate(t) => {
            app.pick_new_template(&t);
            return None;
        }
        Cmd::Messages(p) => {
            app.invalidate();
            return Some(crate::messages::pick(p));
        }
        Cmd::DataFolder(c) => return app.data_folder_cmd(c),
        Cmd::Record(o) => {
            o.toggle(&app.state.session.settings);
            app.invalidate();
            return None;
        }
        Cmd::OneClick(input, editor) => {
            app.one_click_start(input, editor);
            return None;
        }
        Cmd::OneClickEditor => {
            app.one_click_editor_prompt();
            return None;
        }
        Cmd::Rec(c) => return app.rec_cmd(c),
        Cmd::RecPrecountBars(bars) => {
            crate::record::set_precount_bars(&app.state.session.settings, bars);
            app.invalidate();
            return None;
        }
        Cmd::MetronomeSound(sound) => {
            crate::metronome::set_sound(sound);
            app.invalidate();
            return Some(os_lang::tr!("Metronome sound: {}", os_lang::t(sound.label())));
        }
        Cmd::MetronomeVolume(db) => {
            crate::metronome::set_volume(db);
            app.invalidate();
            return Some(os_lang::tr!("Metronome volume: {}", os_engine::metronome::volume_label(db)));
        }
        Cmd::Bar(beats, steps) => return app.set_bar(beats, steps),
        Cmd::TimeMode(signature) => return app.set_time_mode(signature),
        Cmd::Timebase(ppq) => return app.set_timebase(ppq),
        Cmd::PanningLaw(law) => return app.set_panning_law(law),
        Cmd::Language(l) => return app.choose_language(l),
        Cmd::ContinuousScrolling => {
            let on = crate::autoscroll::toggle_continuous();
            app.invalidate();
            return Some(if on { "Continuous scrolling on" } else { "Continuous scrolling off" }.into());
        }
        Cmd::Detach(w, on) => {
            app.set_detached(w, on);
            return None;
        }
        #[cfg(plugin_windows)]
        Cmd::PluginDetach(row, on) => {
            app.state.editor_host.set_detached(&mut app.state.session.plugins, row, on);
            app.state.raise(crate::app::Win::Hosted(row));
            app.invalidate();
            return None;
        }
        Cmd::SetIcon(key, icon) => {
            set_icon(&mut app.state, key, icon);
            app.invalidate();
            return None;
        }
        Cmd::ChannelState(c) => {
            let m = crate::channel_states::run(app, c);
            app.invalidate();
            return m;
        }
        Cmd::PluginCpu(key, smart) => {
            flip_plugin_cpu(&mut app.state, key, smart);
            app.invalidate();
            return None;
        }
        Cmd::Consolidate => {
            let m = consolidate(app);
            app.invalidate();
            return Some(m);
        }
        Cmd::ExportTracks => {
            let m = export_tracks(app);
            app.invalidate();
            return Some(m);
        }
        Cmd::QuantizeStarts => {
            let m = quantize_starts(&mut app.state);
            app.invalidate();
            return Some(m);
        }
        Cmd::PointValue(ch, i) => {
            let at = app.mouse;
            start_edit(&mut app.state, EditTarget::PointValue(ch, i), at);
            app.invalidate();
            return None;
        }
        Cmd::ClipPreview(i) => {
            if let Some(c) = clips(&app.state.session).get(i).copied() {
                app.preview_clip(&c);
            }
            return None;
        }
        Cmd::Pick(c, ch) => {
            let m = pick(app, c, ch);
            app.invalidate();
            return m;
        }
        _ => {}
    }
    let s = &mut app.state;
    let grid_w = grid.map_or(1400.0, |g| g.w);
    let grid_wh = grid.map_or((1400.0, 800.0), |g| (g.w, g.h));
    let msg = match cmd {
        Cmd::Nothing | Cmd::Pick(..) | Cmd::Browser(_) | Cmd::Plugin(_) | Cmd::Project(_) | Cmd::Rack(_) | Cmd::Tempo(_) | Cmd::Mixer(_) | Cmd::SlotWin(..) | Cmd::Param(_) | Cmd::EditEvents(..) | Cmd::EditEventsWindow(..) | Cmd::Events(_) | Cmd::Preset(_) | Cmd::Misc(..) | Cmd::PluginMenu(..) | Cmd::PluginDetach(..) | Cmd::Detach(..) | Cmd::PluginCpu(..) | Cmd::ChannelState(_) | Cmd::SetIcon(..) | Cmd::Piano(_) | Cmd::Audio(_) | Cmd::Cpu(_) | Cmd::MetronomeSound(_) | Cmd::MetronomeVolume(_) | Cmd::Record(_) | Cmd::RecPrecountBars(_) | Cmd::OneClick(..) | Cmd::OneClickEditor | Cmd::Rec(_) | Cmd::ContinuousScrolling | Cmd::Pattern(_) | Cmd::ClockMode(_) | Cmd::ClockBeat(_) | Cmd::Toolbar(_) | Cmd::ToolbarPreset(_) | Cmd::ToolbarSave | Cmd::ToolbarDelete | Cmd::Arrange(_) | Cmd::Wallpaper | Cmd::BackColor(_) | Cmd::TimeSig(..) | Cmd::AddSignature | Cmd::MarkerSigAt(_) | Cmd::MarkerEveryMenu | Cmd::Bar(..) | Cmd::PanningLaw(_) | Cmd::Language(_) | Cmd::TimeMode(_) | Cmd::Timebase(_) | Cmd::KeyMarkerMenu | Cmd::KeyRoot(_) | Cmd::PerfPrepare | Cmd::PerfMarkerPick(..) => None,
        Cmd::NotYet(name) => Some(crate::app::off_text(name)),
        Cmd::Tool(t) => {
            s.playlist.tool = t;
            None
        }
        Cmd::Snap(p) => {
            s.playlist.snap = p;
            crate::snap::save(s);
            Some(os_lang::tr!("Snap: {}", os_lang::t(p.label())))
        }
        Cmd::GlobalSnap(sn) => Some(crate::snap::set(s, sn)),
        Cmd::Undo => crate::history_ui::ctrl_z(s),
        Cmd::Copy => {
            copy(s);
            None
        }
        Cmd::Cut => {
            copy(s);
            let sel = s.playlist.sel.clone();
            arr_edit(s, ARRANGER_EDIT, |s| delete(s, sel));
            None
        }
        Cmd::Paste => {
            arr_edit(s, ARRANGER_EDIT, paste);
            None
        }
        Cmd::Duplicate => {
            arr_edit(s, ARRANGER_EDIT, duplicate);
            None
        }
        Cmd::Delete => {
            let sel = s.playlist.sel.clone();
            arr_edit(s, ARRANGER_EDIT, |s| delete(s, sel));
            None
        }
        Cmd::ShiftTime(d) => {
            let u = grid.map_or(ppq(&s.session), |g| snap_unit(s, PGeom::new(s, g).bar_w)) as i64;
            arr_edit(s, ARRANGER_EDIT, |s| {
                let idx = targets(s);
                let arr = arr_mut(&mut s.session);
                let min = idx.iter().filter_map(|&i| arr.clips.get(i)).map(|c| i64::from(c.position)).min().unwrap_or(0);
                let dt = (i64::from(d) * u).max(-min);
                for &i in &idx {
                    if let Some(c) = arr.clips.get_mut(i) {
                        c.position = (i64::from(c.position) + dt) as u32;
                    }
                }
            });
            None
        }
        Cmd::ShiftTracks(d) => {
            shift_tracks(s, d);
            None
        }
        Cmd::Mute(on) => {
            arr_edit(s, ARRANGER_EDIT, |s| {
                let idx = targets(s);
                let arr = arr_mut(&mut s.session);
                for i in idx {
                    if let Some(c) = arr.clips.get_mut(i) {
                        c.muted = on;
                    }
                }
            });
            None
        }
        Cmd::MakeUnique => {
            let sel = s.playlist.sel.clone();
            let made = make_unique(s, &sel);
            if made.is_empty() { Some("Make unique: select a pattern clip".into()) } else { None }
        }
        Cmd::InsertSpace => {
            arr_edit(s, ARRANGER_EDIT, insert_space);
            None
        }
        // Nothing to group: no step.
        Cmd::GroupClips => match arr_edit(s, ARRANGER_EDIT, group_clips) {
            0 => {
                crate::history::unrecord(&mut s.session);
                Some("Group: select two or more clips first".into())
            }
            n => Some(os_lang::tr!("Grouped {} clips", n)),
        },
        Cmd::UngroupClips => match arr_edit(s, ARRANGER_EDIT, ungroup_clips) {
            0 => {
                crate::history::unrecord(&mut s.session);
                Some("Ungroup: no grouped clip is selected".into())
            }
            n => Some(os_lang::tr!("Ungrouped {} clips", n)),
        },
        Cmd::CycleSnap => {
            s.playlist.snap = next_snap(s.playlist.snap);
            crate::snap::save(s);
            Some(os_lang::tr!("Snap: {}", os_lang::t(s.playlist.snap.label())))
        }
        Cmd::DeleteSpace => (!arr_edit(s, ARRANGER_EDIT, delete_space)).then(|| "Delete space: make a time selection first (right-drag the ruler)".into()),
        Cmd::Consolidate | Cmd::ExportTracks | Cmd::QuantizeStarts | Cmd::PointValue(..) | Cmd::ClipPreview(_) | Cmd::TypeIn(_) | Cmd::Reset(_) | Cmd::Remote(_) | Cmd::MidiExt(_) => None,
        Cmd::StretchMode => {
            s.playlist.stretch = !s.playlist.stretch;
            Some(if s.playlist.stretch { "Stretch mode on: resizing an audio clip stretches it".into() } else { "Stretch mode off".into() })
        }
        Cmd::SelectAll => {
            s.playlist.sel = (0..clips(&s.session).len()).collect();
            None
        }
        Cmd::Deselect => {
            s.playlist.sel.clear();
            s.playlist.range = None;
            None
        }
        Cmd::InvertSelection => {
            let sel = s.playlist.sel.clone();
            s.playlist.sel = (0..clips(&s.session).len()).filter(|i| !sel.contains(i)).collect();
            None
        }
        Cmd::SelectMuted => {
            s.playlist.sel = clips(&s.session).iter().enumerate().filter(|(_, c)| c.muted).map(|(i, _)| i).collect();
            None
        }
        Cmd::SelectSource => {
            let src = source(s);
            s.playlist.sel = clips(&s.session).iter().enumerate().filter(|(_, c)| c.source == src).map(|(i, _)| i).collect();
            None
        }
        Cmd::SelectTime => {
            let idx = targets(s);
            let a = idx.iter().filter_map(|&i| clips(&s.session).get(i)).map(|c| c.position).min();
            let b = idx.iter().filter_map(|&i| clips(&s.session).get(i)).map(Clip::end).max();
            s.playlist.range = a.zip(b);
            None
        }
        Cmd::ZoomIn | Cmd::ZoomOut => {
            let k = if cmd == Cmd::ZoomIn { 1.25 } else { 0.8 };
            let center = (s.playlist_scroll.0 + grid_w / 2.0) / s.playlist_bar_w;
            s.playlist_bar_w = (s.playlist_bar_w * k).clamp(4.0, 600.0);
            s.playlist_scroll.0 = (center * s.playlist_bar_w - grid_w / 2.0).max(0.0);
            None
        }
        Cmd::ZoomAll => {
            let idx: Vec<usize> = (0..clips(&s.session).len()).collect();
            zoom_on(s, grid_wh, &idx);
            None
        }
        Cmd::ZoomSelection => {
            let idx = targets(s);
            zoom_on(s, grid_wh, &idx);
            None
        }
        Cmd::AddMarker | Cmd::MarkerAddAt(_) => {
            let pos = if let Cmd::MarkerAddAt(t) = cmd { t } else { s.session.song_pos };
            let at = grid.map_or((600.0, 200.0), |g| (PGeom::new(s, g).x_of(pos as f32), g.y));
            start_edit(s, EditTarget::NewMarker(pos), at);
            None
        }
        Cmd::AddAutoMarker => {
            let pos = s.session.song_pos;
            add_markers(s, vec![TimeMarker::new(pos, "Auto")]);
            None
        }
        Cmd::AddJumpMarker => {
            // A Marker skip at the song position and its goal one bar later, both named with one space (§7a).
            let (pos, bar) = (s.session.song_pos, bar(&s.session));
            add_markers(s, vec![TimeMarker { kind: TimeMarker::SKIP, ..TimeMarker::new(pos, " ") }, TimeMarker::new(pos + bar, " ")]);
            None
        }
        Cmd::MarkerEvery(n) => {
            let at = grid.map_or((600.0, 200.0), |g| (g.x + 40.0, g.y));
            start_edit(s, EditTarget::MarkerBase(n), at);
            None
        }
        Cmd::AddTwoMarkers => {
            let (a, b) = s.playlist.range?;
            let at = grid.map_or((600.0, 200.0), |g| (PGeom::new(s, g).x_of(a as f32), g.y));
            start_edit(s, EditTarget::MarkerTwo(a, b), at);
            None
        }
        Cmd::AddKeyMarker(k) => {
            // At the song position (measured: with it at bar 5, and at a time selection's start, which the song
            // position follows), named after the root and scale; one undo step.
            s.playlist.key_scale = k;
            let pos = s.session.song_pos;
            add_markers(s, vec![TimeMarker::key(pos, s.playlist.key_root, k)]);
            None
        }
        Cmd::PlaceLoop | Cmd::PlaceLoopAt(_) => {
            let pos = if let Cmd::PlaceLoopAt(t) = cmd { t } else { s.playlist.range.map_or(0, |(a, _)| a) };
            // A loop marker there goes; else one comes (`place_loop`).
            match markers(&s.session).iter().position(|m| m.kind == TimeMarker::LOOP && m.position == pos) {
                Some(i) => {
                    let c = marker_id(s, i).map(|marker| Command::DeleteMarker { marker });
                    arr_apply(s, ARRANGER_EDIT, c.into_iter().collect())
                }
                None => {
                    add_markers(s, vec![TimeMarker { kind: TimeMarker::LOOP, ..TimeMarker::new(pos, " ") }]);
                    None
                }
            }
        }
        Cmd::DeleteMarkers | Cmd::ToMarkerLoop => {
            // The markers in the time selection (its start included, its end not); all of them without one.
            let range = s.playlist.range;
            let inside = |m: &TimeMarker| range.is_none_or(|(a, b)| m.position >= a && m.position < b);
            if !markers(&s.session).iter().any(inside) {
                return None;
            }
            let rows: Vec<usize> = markers(&s.session).iter().enumerate().filter(|(_, m)| inside(m)).map(|(i, _)| i).collect();
            let commands = rows
                .into_iter()
                .filter_map(|i| {
                    let marker = marker_id(s, i)?;
                    Some(if cmd == Cmd::DeleteMarkers {
                        Command::DeleteMarker { marker }
                    } else {
                        Command::SetMarker { marker, position: None, name: None, kind: Some(TimeMarker::MARKER_LOOP), numerator: None, denominator: None }
                    })
                })
                .collect();
            arr_apply(s, ARRANGER_EDIT, commands)
        }
        // Nothing to trade places with: no step.
        Cmd::MoveContent(i, right) => {
            let c = marker_id(s, i).map(|marker| Command::MoveContent { marker, right });
            let _ = arr_apply(s, ARRANGER_EDIT, c.into_iter().collect());
            None
        }
        Cmd::MarkerAction(i, kind) if markers(&s.session).get(i).is_some_and(|m| m.kind != kind) => {
            let c = marker_cmd(s, i).map(|mut c| {
                if let Command::SetMarker { kind: k, .. } = &mut c {
                    *k = Some(kind);
                }
                c
            });
            arr_apply(s, ARRANGER_EDIT, c.into_iter().collect())
        }
        Cmd::MarkerAction(..) => None,
        Cmd::DeleteMarker(i) => {
            let c = marker_id(s, i).map(|marker| Command::DeleteMarker { marker });
            arr_apply(s, ARRANGER_EDIT, c.into_iter().collect())
        }
        Cmd::RenameMarker(i) => {
            let at = grid.zip(markers(&s.session).get(i)).map_or((600.0, 200.0), |(g, m)| (PGeom::new(s, g).x_of(m.position as f32), g.y - MARKER_H));
            start_edit(s, EditTarget::MarkerName(i), at);
            None
        }
        Cmd::ClipMute(i) => {
            arr_edit(s, ARRANGER_EDIT, |s| {
                if let Some(c) = arr_mut(&mut s.session).clips.get_mut(i) {
                    c.muted = !c.muted;
                }
            });
            None
        }
        Cmd::ClipDelete(i) => {
            arr_edit(s, ARRANGER_EDIT, |s| delete(s, vec![i]));
            None
        }
        Cmd::PitchSelected(d) => {
            let idx = crate::clip_props::selected_audio(s);
            crate::clip_props::pitch(s, &idx, d);
            None
        }
        Cmd::ReverseSelected => {
            let idx = crate::clip_props::selected_audio(s);
            crate::clip_props::reverse(s, &idx);
            None
        }
        Cmd::ClipPitch(i, d) => {
            let idx = crate::clip_props::menu_targets(s, i);
            crate::clip_props::pitch(s, &idx, d);
            None
        }
        Cmd::ClipReverse(i) => {
            let idx = crate::clip_props::menu_targets(s, i);
            crate::clip_props::reverse(s, &idx);
            None
        }
        Cmd::PitchSelectedCents(d) => {
            let idx = crate::clip_props::selected_audio(s);
            crate::clip_props::pitch_cents(s, &idx, d);
            None
        }
        Cmd::ClipResetPitch(i) => {
            let idx = crate::clip_props::menu_targets(s, i);
            crate::clip_props::reset_pitch(s, &idx);
            None
        }
        Cmd::Handle(i, c) => crate::clip_handles::run(s, i, c),
        Cmd::AutoCrossfades => {
            let on = !s.session.project.auto_crossfades.unwrap_or(false);
            match crate::control_ui::command(s, "Automatic crossfades", None, vec![Command::SetAutoCrossfades { on }]) {
                Ok(_) => Some(os_lang::tr!("Automatic crossfades: {}", os_lang::t(if on { "on" } else { "off" }))),
                Err(e) => Some(e),
            }
        }
        Cmd::Chop(i, unit) => {
            let idx = crate::clip_chop::targets(s, i);
            let seed = s.session.song_pos as u64 ^ 0x9e37_79b9;
            crate::clip_chop::chop(s, &idx, unit, seed);
            None
        }

        Cmd::MergeClips(everywhere) => crate::playlist_merge::merge_selected(s, everywhere),
        Cmd::MergeTrack(t) => crate::playlist_merge::merge_track(s, t),
        // Run with the app above (it may ask a question).
        Cmd::MergeAutomation => None,
        Cmd::CloneTracks => {
            let tracks = crate::playlist_merge::selected_tracks(s);
            crate::playlist_merge::clone_tracks(s, &tracks)
        }
        Cmd::CloneTrack(t) => crate::playlist_merge::clone_tracks(s, &[t]),
        Cmd::CollapseAll(on) => {
            crate::playlist_merge::collapse_all(s, on);
            None
        }
        Cmd::ClipUnique(i) if clips(&s.session).get(i).is_some_and(|c| source_kind(&s.session, c.source) == PickKind::Audio) => make_unique_audio(s, i),
        Cmd::ClipUnique(i) => {
            make_unique(s, &[i]).first().map(|n| format!("Made unique: pattern {n}"))
        }
        Cmd::ClipUniqueSample(i) => Some(make_unique_sample(s, i)),
        Cmd::ClipAutomate(i, pan) => crate::auto_targets::automate_clip(s, i, pan),
        Cmd::ClipEditSource(i) => {
            if let Some(ClipSource::Pattern(n)) = clips(&s.session).get(i).map(|c| c.source) {
                s.set_pattern(n);
                // The piano roll shows the pattern's first channel with notes in it (in the rack's order), not the one
                // shown last.
                let notes = crate::piano::notes(&s.session);
                let first = s.session.project.channels.iter().position(|c| notes.iter().any(|nt| nt.channel == c.index));
                if let Some(row) = first {
                    crate::piano_tools::target(s, row);
                }
                s.raise(crate::app::Win::PianoRoll);
            }
            None
        }
        Cmd::ClipSelectSimilar(i) => {
            if let Some(src) = clips(&s.session).get(i).map(|c| c.source) {
                s.playlist.sel = clips(&s.session).iter().enumerate().filter(|(_, c)| c.source == src).map(|(i, _)| i).collect();
            }
            None
        }
        Cmd::ClipRename(i) => {
            let src = clips(&s.session).get(i).map(|c| c.source);
            let at = grid.zip(clips(&s.session).get(i)).map_or((600.0, 200.0), |(g, c)| {
                let r = PGeom::new(s, g).clip_rect(c);
                (r.x, r.y)
            });
            match src {
                Some(ClipSource::Pattern(n)) => start_edit(s, EditTarget::PatternName(n), at),
                // An audio or automation clip is named after its channel: the rack's Rename, color and icon... box
                // (spec: ui/playlist.md §10a, the picker's clip entries open their channel's menu).
                Some(ClipSource::Channel(ch)) => match s.session.project.channels.iter().position(|c| c.index == ch) {
                    Some(r) => crate::rack::open_box(s, crate::rack::RBox::Channel(r), at),
                    None => return Some("Rename: the clip's channel is not in the rack".into()),
                },
                None => {}
            }
            None
        }
        Cmd::ClipRandomColor(i) => {
            let Some(src) = clips(&s.session).get(i).map(|c| c.source) else { return None };
            let seed = (clips(&s.session).len() as u32).wrapping_mul(2654435761).wrapping_add(i as u32 * 40503);
            let rgb = hsl_rgb((seed % 360) as f32, 0.45, 0.45);
            let color = crate::control::command::color_text(Some(rgb));
            crate::mixer::track_ids(s);
            if s.session.project.patterns.iter().any(|p| p.id.is_none()) {
                crate::control_ui::settle_ids(s);
            }
            let r = match src {
                // A pattern number the project holds no pattern for gets one.
                ClipSource::Pattern(n) => match s.session.project.pattern(n).map(|p| p.id.0) {
                    Some(pattern) => crate::control_ui::command(s, "Clip color", None, vec![Command::SetPattern { pattern, name: None, color, length: None }]),
                    None => crate::control_ui::command(s, "Clip color", None, vec![Command::AddPattern { name: None, color, number: Some(n) }]),
                },
                ClipSource::Channel(ch) => match s.session.project.channels.iter().find(|c| c.index == ch).map(|c| c.id.0) {
                    Some(channel) => {
                        let mut c = Command::set_channel(channel);
                        if let Command::SetChannel { color: col, .. } = &mut c {
                            *col = color;
                        }
                        crate::control_ui::command(s, "Clip color", None, vec![c])
                    }
                    None => Ok(Vec::new()),
                },
            };
            r.err()
        }
        Cmd::PointDelete(ch, i) => {
            auto_edit(s, ch, |s| delete_point(&mut s.session, ch, i));
            None
        }
        Cmd::PointCopy(ch, i) => {
            s.value_clip = s.session.project.automation(ch).and_then(|a| a.points.get(i)).map(|p| p.value);
            None
        }
        Cmd::PointPaste(ch, i) => {
            let (Some(v), Some(beat)) = (s.value_clip, s.session.project.automation(ch).and_then(|a| a.points.get(i)).map(|p| p.beat)) else { return None };
            auto_edit(s, ch, |s| move_point(&mut s.session, ch, i, beat, v));
            None
        }
        Cmd::PointMode(ch, i, m) => {
            auto_edit(s, ch, |s| crate::edit::playlist::set_point_mode(&mut s.session, ch, i, m));
            None
        }
        Cmd::TrackRename(t) => {
            let at = grid.map_or((380.0, 160.0), |g| (g.x - 108.0, PGeom::new(s, g).y_of(t)));
            start_edit(s, EditTarget::TrackName(t), at);
            None
        }
        Cmd::TrackMute(t) => {
            toggle_track(s, t);
            None
        }
        Cmd::TrackSolo(t) => {
            toggle_solo(s, t);
            None
        }
        Cmd::TrackGroup(t) if t > 0 => {
            let on = !track_info(&s.session, t).is_some_and(|x| x.grouped);
            let mut c = track_cmd(t);
            if let Command::SetPlaylistTrack { grouped, .. } = &mut c {
                *grouped = Some(on);
            }
            arr_apply(s, ARRANGER_EDIT, vec![c])
        }
        Cmd::TrackGroup(_) => None,
        Cmd::TrackMode(t, m) => crate::track_links_ui::set_mode(s, t, m),
        Cmd::GroupCollapse(t) => {
            toggle_collapse(&mut s.session, t);
            None
        }
        Cmd::ArrSelect(n) => {
            show_arrangement(s, n);
            None
        }
        Cmd::ArrAdd | Cmd::ArrClone => {
            let copy = if cmd_is_clone(&cmd) {
                if s.session.project.arrangement().is_some_and(|a| a.id.is_none()) {
                    crate::control_ui::settle_ids(s);
                }
                s.session.project.arrangement().map(|a| a.id.0)
            } else {
                None
            };
            let name = cmd_is_clone(&cmd).then(|| format!("{} #2", arrangement_name(&s.session)));
            match crate::control_ui::command(s, "Add arrangement", None, vec![Command::AddArrangement { name, copy }]) {
                Ok(_) => {
                    // Shown (no step of its own: an undo of the add shows the one before), then FL's "Add one..." /
                    // "Clone..." ask for the name.
                    if let Some(n) = s.session.project.arrangements.last().map(|a| a.number) {
                        show_arrangement(s, n);
                    }
                    start_edit(s, EditTarget::ArrangementName, s.playlist.arr_anchor);
                    s.playlist.arr_added = s.session.history.newest_id();
                    None
                }
                Err(e) => Some(e),
            }
        }
        Cmd::ArrRename => {
            s.playlist.arr_added = None;
            start_edit(s, EditTarget::ArrangementName, s.playlist.arr_anchor);
            None
        }
        Cmd::ArrDelete if s.session.project.arrangements.len() > 1 => {
            if s.session.project.arrangement().is_some_and(|a| a.id.is_none()) {
                crate::control_ui::settle_ids(s);
            }
            let arrangement = s.session.project.arrangement()?.id.0;
            let r = crate::control_ui::command(s, "Delete arrangement", None, vec![Command::DeleteArrangement { arrangement }]).err();
            if let Some(n) = s.session.project.arrangement().map(|a| a.number) {
                show_arrangement(s, n);
            }
            r
        }
        Cmd::ArrDelete => Some("The only arrangement cannot be deleted".into()),
        Cmd::ArrMerge(n) => {
            let Some(other) = s.session.project.arrangements.iter().find(|a| a.number == n).cloned() else { return None };
            arr_edit(s, ARRANGER_EDIT, |s| {
                let a = arr_mut(&mut s.session);
                // Copies: the other arrangement keeps its clips.
                a.clips.extend(other.clips.iter().map(|c| Clip { id: os_model::Id::NONE, ..*c }));
                a.clips.sort_by_key(|c| c.position);
            });
            Some(os_lang::tr!("Merged the clips of {}", other.name.unwrap_or_else(|| "Arrangement".into())))
        }
        Cmd::TrackUp(t) if t > 0 => {
            s.playlist.track = t - 1;
            arr_apply(s, ARRANGER_EDIT, vec![Command::SwapPlaylistTracks { track: t + 1, with: t }])
        }
        Cmd::TrackDown(t) if t + 1 < TRACKS => {
            s.playlist.track = t + 1;
            arr_apply(s, ARRANGER_EDIT, vec![Command::SwapPlaylistTracks { track: t + 1, with: t + 2 }])
        }
        Cmd::TrackUp(_) | Cmd::TrackDown(_) => None,
        Cmd::TrackInsert(t) => arr_apply(s, ARRANGER_EDIT, vec![Command::InsertPlaylistTrack { at: t + 1 }]),
        Cmd::TrackDelete(t) => {
            s.playlist.hover_clip = None;
            arr_apply(s, ARRANGER_EDIT, vec![Command::DeletePlaylistTrack { track: t + 1 }])
        }
        Cmd::TrackColor(t, c) => {
            let mut cmd = track_cmd(t);
            if let Command::SetPlaylistTrack { color, name, .. } = &mut cmd {
                *color = Some(crate::control::command::color_text(c).unwrap_or_default());
                // FL writes the default name when a track is recoloured (flp playlist.md).
                if c.is_some() && track_info(&s.session, t).is_some_and(|x| x.name.is_none()) {
                    *name = Some(format!("Track {}", t + 1));
                }
            }
            arr_apply(s, ARRANGER_EDIT, vec![cmd])
        }
        Cmd::TrackMuteClips(t, on) => {
            clip_ids(s);
            let commands = clips(&s.session).iter().filter(|c| c.track == t && c.muted != on).map(|c| Command::SetClip { clip: c.id.0, position: None, track: None, length: None, muted: Some(on) }).collect();
            arr_apply(s, ARRANGER_EDIT, commands)
        }
        Cmd::CreateAutomation(tgt, name, v) => {
            create_automation(s, tgt, &name, v);
            s.raise(crate::app::Win::Playlist);
            Some(os_lang::tr!("Created automation clip \"{}\"", name))
        }
        // "Set as song start value": one undo step; "Remove start value": none (FL makes none). Nothing for a control
        // whose stored units aren't known (a plugin parameter).
        Cmd::InitControl(tgt, v) if os_model::InitControl::from_unit(tgt, v).is_some() => {
            let c = Command::SetStartValue { target: tgt, value: Some(v.clamp(0.0, 1.0)) };
            crate::control_ui::command(s, crate::init::INITIALIZED, None, vec![c]).err()
        }
        Cmd::InitControl(..) => None,
        Cmd::DeleteInit(tgt) => crate::control_ui::run(s, vec![Command::SetStartValue { target: tgt, value: None }]).err(),
        Cmd::JumpQuantize(q) => {
            s.playlist.jump_quantize = q;
            None
        }
        Cmd::PerfClipProgress | Cmd::PerfTrackProgress | Cmd::PerfPlusScene | Cmd::PerfVelocitySubclips => {
            let (flag, name) = match cmd {
                Cmd::PerfClipProgress => (&mut s.playlist.perf_clip_progress, "Performance clip progress"),
                Cmd::PerfTrackProgress => (&mut s.playlist.perf_track_progress, "Performance track progress"),
                Cmd::PerfVelocitySubclips => (&mut s.playlist.perf_velocity_subclips, "Velocity picks sub-clips"),
                _ => (&mut s.playlist.perf_plus_scene, "Ctrl+click triggers +Scene"),
            };
            *flag = !*flag;
            Some(format!("{name}: {}", if *flag { "on" } else { "off" }))
        }
        // No undo step, as in FL (spec: ui/undo-steps.md).
        Cmd::PerfToggle => Some(crate::perform_ui::toggle(s)),
        Cmd::PerfSet(t, which, v) => {
            let mut c = track_cmd(t);
            if let Command::SetPlaylistTrack { press, motion, trigger_sync, position_sync, queue, tolerant, .. } = &mut c {
                match which {
                    0 => *press = Some(v),
                    1 => *motion = Some(v),
                    2 => *trigger_sync = Some(v),
                    3 => *position_sync = Some(v),
                    4 => *queue = Some(v != 0),
                    _ => *tolerant = Some(v != 0),
                }
            }
            arr_apply(s, "Performance settings", vec![c])
        }
        Cmd::ResetEmptyTracks => {
            let used: Vec<u16> = clips(&s.session).iter().map(|c| c.track).collect();
            let n = s.session.project.arrangement().map_or(0, |a| a.tracks.len()) as u16;
            let commands = (0..n).filter(|t| !used.contains(t)).filter(|&t| track_info(&s.session, t).is_some_and(|x| *x != PlaylistTrack::new(x.number))).map(|t| Command::ResetPlaylistTrack { track: t + 1 }).collect();
            arr_apply(s, ARRANGER_EDIT, commands)
        }
        Cmd::LockClips(on) => {
            // What the locks become, worked out on the tracks as they are, applied by `set_playlist_track`.
            let now: Vec<Option<ClipSource>> = s.session.project.arrangement().map(|a| a.tracks.iter().map(|t| t.clip_lock).collect()).unwrap_or_default();
            let (want, m) = if on {
                let mut one: std::collections::BTreeMap<u16, Option<ClipSource>> = std::collections::BTreeMap::new();
                for c in clips(&s.session) {
                    one.entry(c.track).and_modify(|e| if *e != Some(c.source) { *e = None }).or_insert(Some(c.source));
                }
                let mut want = now.clone();
                let (mut n, mut k) = (0, 0);
                for (t, src) in one {
                    match (src, want.get_mut(usize::from(t))) {
                        (Some(src), Some(w)) => {
                            *w = Some(src);
                            n += 1;
                        }
                        (None, Some(_)) => k += 1,
                        _ => {}
                    }
                }
                let m = match (n, k) {
                    (0, 0) => "No track has clips to lock to".to_string(),
                    (n, 0) => format!("Locked {n} track(s) to their clips"),
                    (n, k) => format!("Locked {n} track(s) to their clips; {k} with clips of several sources left unlocked"),
                };
                (want, m)
            } else {
                let n = now.iter().filter(|l| l.is_some()).count();
                (vec![None; now.len()], if n == 0 { "No track is locked to a clip".to_string() } else { format!("Unlocked {n} track(s)") })
            };
            let p = &s.session.project;
            let commands = want
                .iter()
                .enumerate()
                .filter(|&(t, w)| now.get(t) != Some(w))
                .map(|(t, w)| {
                    let mut c = track_cmd(t as u16);
                    if let Command::SetPlaylistTrack { clip_lock, .. } = &mut c {
                        *clip_lock = Some(match w {
                            Some(ClipSource::Pattern(n)) => crate::control::command::LockIn { pattern: Some(*n), channel: None },
                            Some(ClipSource::Channel(i)) => crate::control::command::LockIn { pattern: None, channel: p.channels.iter().find(|c| c.index == *i).map(|c| c.id.0) },
                            None => crate::control::command::LockIn { pattern: None, channel: None },
                        });
                    }
                    c
                })
                .collect();
            if let Some(e) = arr_apply(s, if on { "Lock tracks to clips" } else { "Unlock tracks from clips" }, commands) {
                return Some(e);
            }
            Some(m)
        }
        // Run above.
        Cmd::Pref(..) => None,
        Cmd::Genre(_) => None,
        Cmd::Theme(_) => None,
        Cmd::Template(_) | Cmd::NewTemplate(_) => None,
        Cmd::Arp(_) | Cmd::MidiImport(_) | Cmd::MidiExport(_) | Cmd::OpenRecent(_) | Cmd::Web(_) => None,
        Cmd::FlamPreset(_) => None,
        Cmd::Limit(_) => None,
        Cmd::Claw(_) => None,
        Cmd::LfoShape(_) => None,
        Cmd::Quant(_) => None,
        Cmd::ChopPattern(_) => None,
        Cmd::Messages(_) => None,
        Cmd::DataFolder(_) => None,
    };
    app.invalidate();
    msg
}

/// An RGB colour from hue (degrees), saturation and lightness (0..1).
pub fn hsl_rgb(h: f32, s: f32, l: f32) -> Rgb {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let k = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Rgb::new(k(r), k(g), k(b))
}

/// Ctrl+Alt+C: render the selection (or the time selection) to a WAV file and put it on a new track as an audio
/// clip; the rendered clips are muted so the song sounds the same (OS choice, §5).
/// Tools > Quick quantize start times (§10, OS): every selected clip (every clip when none is selected) starts on the
/// nearest snap step (on the nearest beat when snapping is off); lengths stay. One undo step.
pub fn quantize_starts(s: &mut State) -> String {
    let p = ppq(&s.session);
    let unit = match snap_unit(s, s.playlist_bar_w) {
        0 | 1 => p,
        u => u,
    };
    let idx: Vec<usize> = if s.playlist.sel.is_empty() { (0..clips(&s.session).len()).collect() } else { s.playlist.sel.clone() };
    let moved = idx.iter().filter(|&&i| clips(&s.session).get(i).is_some_and(|c| c.position % unit != 0)).count();
    if moved == 0 {
        return "Quick quantize: every clip already starts on the grid".into();
    }
    arr_edit(s, ARRANGER_EDIT, |s| {
        let a = arr_mut(&mut s.session);
        for &i in &idx {
            if let Some(c) = a.clips.get_mut(i) {
                c.position = (c.position + unit / 2) / unit * unit;
            }
        }
    });
    format!("Quick quantize: moved {moved} clip start{}", if moved == 1 { "" } else { "s" })
}

/// A playlist render under way on the audio thread (`App::playlist_render`): what to do with the file(s) once written.
/// Both go through the export's path (`App::start_export_of`), so hosted instruments and effects play.
#[derive(Debug, Clone)]
pub enum Render {
    /// Consolidate: the clips `used` (arranger indices) over `a..b` render to `file` (claimed empty beforehand,
    /// `claim_consolidated`); they are muted and a clip of it goes on `track` at `a`.
    Consolidate { a: u32, b: u32, used: Vec<usize>, track: u16, file: PathBuf },
    /// Export all playlist tracks (and FILE ▸ Export all playlist track groups, `crate::group_export`): `todo` files
    /// are still to render, one at a time, from `audible` clips, into `dir`.
    Tracks { todo: Vec<Part>, audible: Vec<Clip>, dir: PathBuf, written: usize },
    /// Disk recording ▸ Render armed tracks: the files go on the playlist at `at` (`crate::disk_rec_menu::place`).
    Armed { at: u32 },
}

/// One file of a track export: the clips of `tracks`, ticks `0..end` (and what rings on past it with `ring`),
/// written as `name`.wav.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub tracks: Vec<u16>,
    pub name: String,
    pub end: u32,
    pub ring: bool,
}

/// A render's job: one 32-bit float WAV, `name` in `dir`, ticks `0..ticks` exactly (the span fixes the length, so
/// the files of a track export line up), or with `ring` on until the tail is quiet; insert and master effects as the
/// engine plays them.
pub(crate) fn render_job(s: &State, dir: &Path, name: &str, ticks: u32, ring: bool) -> crate::export::Job {
    let mut j = crate::pattern_render_ui::job(s, dir, name);
    j.options.tail = if ring { crate::export::Tail::Ring } else { crate::export::Tail::Cut };
    j.options.master_fx = true;
    j.span = Some((0, u64::from(ticks.max(1))));
    j.tempo = (s.session.project.tick_tempo(s.tempo()), f64::from(ticks) / f64::from(s.session.project.ppq.max(1)));
    j
}

pub(crate) fn render_dir(s: &State) -> PathBuf {
    s.session.path.as_ref().and_then(|p| p.parent()).map(|d| d.join("Rendered")).unwrap_or_else(|| std::env::temp_dir().join("Lemon Studio").join("Rendered"))
}

/// Tools > Export all playlist tracks (§10, OS): every track with unmuted clips on a playing track is rendered alone,
/// from the song's start, into `Rendered/<project> tracks` next to the project file (the temp folder for a new
/// project): "<NN> <track name>.wav", float, at least as long as the song so the files line up. Hosted instruments and
/// effects play (the render runs on the audio thread as an export does), one track after another.
pub fn export_tracks(app: &mut App) -> String {
    if app.state.session.export.is_some() {
        return "Export tracks: another render is running".into();
    }
    let s = &app.state;
    let audible: Vec<Clip> = clips(&s.session).iter().filter(|c| !c.muted && track_on(&s.session, c.track)).copied().collect();
    let Some(end) = audible.iter().map(|c| c.end()).max() else { return "Export tracks: the arranger has no clips to play".into() };
    let mut tracks: Vec<u16> = audible.iter().map(|c| c.track).collect();
    tracks.sort_unstable();
    tracks.dedup();
    let todo = tracks
        .into_iter()
        .map(|t| {
            let name = file_safe(&track_name(&s.session, t));
            Part { tracks: vec![t], name: format!("{:02} {name}", t + 1), end, ring: false }
        })
        .collect();
    let stem = s.session.path.as_ref().and_then(|p| p.file_stem()).map_or_else(|| "Untitled".to_string(), |n| n.to_string_lossy().into_owned());
    let dir = render_dir(s).join(format!("{stem} tracks"));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return format!("Export tracks: {e}");
    }
    start_parts(app, todo, audible, dir)
}

/// `name` with the characters a file name can't hold as "_".
pub fn file_safe(name: &str) -> String {
    name.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect()
}

/// Starts a track export of `todo` (in order) from the `audible` clips into `dir`.
pub fn start_parts(app: &mut App, mut todo: Vec<Part>, audible: Vec<Clip>, dir: PathBuf) -> String {
    todo.reverse(); // popped from the end: the first part first
    app.playlist_render = Some(Render::Tracks { todo, audible, dir, written: 0 });
    next_track(app)
}

/// Starts the next track of an Export all playlist tracks, or ends it.
fn next_track(app: &mut App) -> String {
    let Some(Render::Tracks { todo, audible, dir, written }) = &mut app.playlist_render else { return String::new() };
    let Some(part) = todo.pop() else {
        let m = format!("Exported {written} track{} to {}", if *written == 1 { "" } else { "s" }, dir.display());
        app.playlist_render = None;
        return m;
    };
    let (dir, mine): (PathBuf, Vec<Clip>) = (dir.clone(), audible.iter().filter(|c| part.tracks.contains(&c.track)).copied().collect());
    let s = &app.state;
    let t = part.tracks[0];
    let job = render_job(s, &dir, &part.name, part.end, part.ring);
    let mut p = crate::rack::play_project(s);
    if let Some(arr) = p.arrangement_mut() {
        arr.clips = mine;
        for tr in &mut arr.tracks {
            tr.enabled = true;
        }
    }
    app.start_export_of(job, p, true);
    format!("Exporting track {}...", t + 1)
}

/// Tools > Consolidate (§10): the selected clips (or the range's) rendered to one audio clip, with hosted instruments
/// and effects; the source clips are muted and the new clip goes on the first free track. The render runs as an
/// export; `App::playlist_render_done` places the clip.
pub fn consolidate(app: &mut App) -> String {
    if app.state.session.export.is_some() {
        return "Consolidate: another render is running".into();
    }
    let s = &mut app.state;
    let sel = s.playlist.sel.clone();
    let (a, b) = match (s.playlist.range, sel.is_empty()) {
        (Some((r0, r1)), _) if r1 > r0 => (r0, r1),
        (_, false) => {
            let cs: Vec<&Clip> = sel.iter().filter_map(|&i| clips(&s.session).get(i)).collect();
            (cs.iter().map(|c| c.position).min().unwrap_or(0), cs.iter().map(|c| c.end()).max().unwrap_or(0))
        }
        _ => return "Consolidate: select clips or a time range first".into(),
    };
    if b <= a {
        return "Consolidate: nothing to render".into();
    }
    let use_idx: Vec<usize> = if sel.is_empty() {
        clips(&s.session).iter().enumerate().filter(|(_, c)| c.position < b && c.end() > a).map(|(i, _)| i).collect()
    } else {
        sel.clone()
    };
    // A project with just those clips, shifted to start at 0 (clips crossing the start are cut there).
    let mut p = crate::rack::play_project(s);
    let mut parts = Vec::new();
    for &i in &use_idx {
        let Some(mut c) = clips(&s.session).get(i).copied() else { continue };
        if c.position < a {
            let w = window(&s.session, &c);
            let d = a - c.position;
            c.window = Some((w.0 + to_src(&s.session, c.source, f64::from(d)), w.1));
            c.length -= d.min(c.length);
            c.position = a;
        }
        c.position -= a;
        c.length = c.length.min(b - a - c.position.min(b - a));
        parts.push(c);
    }
    if let Some(arr) = p.arrangement_mut() {
        arr.clips = parts;
        for t in &mut arr.tracks {
            t.enabled = true;
        }
    }
    let dir = render_dir(s);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return format!("Consolidate: {e}");
    }
    let file = match claim_consolidated(&dir) {
        Ok(f) => f,
        Err(e) => return format!("Consolidate: {e}"),
    };
    let stem = file.file_stem().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let job = render_job(s, &dir, &stem, b - a, false);
    let track = free_track(s, track_after_used(s), a, b);
    app.playlist_render = Some(Render::Consolidate { a, b, used: use_idx, track, file });
    app.start_export_of(job, p, true);
    "Consolidating...".into()
}

/// The first free `Consolidated N.wav` in `dir`, created empty for the render to write into. A clip may still play
/// any earlier render, so the number is never taken from a count of the folder (a deleted render leaves a gap that
/// count lands on); the file is created only if it is not there, which also keeps two renders into the same folder at
/// once (two projects, two Lemon Studios) apart.
fn claim_consolidated(dir: &Path) -> std::io::Result<PathBuf> {
    let mut n = 1u32;
    loop {
        let path = dir.join(format!("Consolidated {n}.wav"));
        match std::fs::File::create_new(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < u32::MAX => n += 1,
            Err(e) => return Err(e),
        }
    }
}

/// Places a finished Consolidate's file: the source clips muted and a clip of the render on `track`, one undo step.
fn consolidate_place(s: &mut State, a: u32, b: u32, used: &[usize], track: u16, file: &Path) -> String {
    let path = file.to_string_lossy().into_owned();
    if s.session.samples.wave(&s.session.settings, &path).is_none() {
        return format!("Consolidate: could not read back {}", file.display());
    }
    crate::mixer::track_ids(s);
    clip_ids(s);
    let p = &s.session.project;
    let muted = clips(&s.session)
        .iter()
        .enumerate()
        .map(|(k, x)| {
            let mut c = crate::control::command::ClipIn::of(x, p);
            if used.contains(&k) {
                c.muted = Some(true);
            }
            c
        })
        .collect();
    let add = Command::AddAudioClip { path, track: track + 1, position: a, mixer: None };
    // The render's own length, exactly.
    let then = move |s: &State, r: &[serde_json::Value]| -> Vec<Command> {
        let clip = r.get(1).and_then(|v| v["clip"].as_u64()).unwrap_or(0) as u32;
        let p = &s.session.project;
        let list = clips(&s.session)
            .iter()
            .map(|x| {
                let mut c = crate::control::command::ClipIn::of(x, p);
                if x.id.0 == clip {
                    c.length = b - a;
                }
                c
            })
            .collect();
        vec![Command::SetClips { clips: list }]
    };
    match crate::control_ui::command_then(s, "Arranger edit", vec![Command::SetClips { clips: muted }, add], then) {
        Ok(_) => format!("Consolidated to {}", file.display()),
        Err(e) => format!("Consolidate: {e}"),
    }
}

impl App {
    /// A playlist render's export has finished (`App::export_tick`): Consolidate places its clip; Export all playlist
    /// tracks goes on to the next track.
    pub(crate) fn playlist_render_done(&mut self, r: Render, result: Result<(f64, Vec<PathBuf>), String>) {
        let msg = match (r, result) {
            // The claimed file holds nothing of use when the render failed: it goes, so it does not take a number.
            (Render::Consolidate { file, .. }, Err(e)) => {
                let _ = std::fs::remove_file(file);
                format!("Consolidate: {e}")
            }
            (Render::Tracks { .. }, Err(e)) => format!("Export tracks: {e}"),
            (Render::Armed { .. }, Err(e)) => format!("Render armed tracks: {e}"),
            (Render::Armed { at }, Ok((_, files))) => crate::disk_rec_menu::place(&mut self.state, at, &files),
            (Render::Consolidate { a, b, used, track, file }, Ok((_, files))) => match files.first() {
                Some(f) => consolidate_place(&mut self.state, a, b, &used, track, f),
                None => {
                    let _ = std::fs::remove_file(file);
                    "Consolidate: no file was written".into()
                }
            },
            (Render::Tracks { todo, audible, dir, written }, Ok(_)) => {
                self.playlist_render = Some(Render::Tracks { todo, audible, dir, written: written + 1 });
                next_track(self)
            }
        };
        self.state.message = Some(msg);
        self.invalidate();
    }
}

/// Keys while the playlist is focused. Returns true when handled.
pub fn key(app: &mut App, key: &crate::keys::Key, ctrl: bool, alt: bool) -> bool {
    use crate::keys::{Key, NamedKey};
    let shift = app.shift;
    // Inline text box first.
    if app.state.playlist.edit.is_some() {
        let e = app.state.playlist.edit.as_mut().expect("checked");
        match key {
            Key::Named(NamedKey::Enter) => commit_edit(&mut app.state),
            Key::Named(NamedKey::Escape) => app.state.playlist.edit = None,
            // A selected text goes as a whole (the value box, spec: ui/type-in-value.md §1, §8).
            Key::Named(NamedKey::Backspace) => {
                if std::mem::take(&mut e.sel) {
                    e.text.clear();
                } else {
                    e.text.pop();
                }
            }
            Key::Named(NamedKey::Space) | Key::Character(_) if !ctrl => {
                if std::mem::take(&mut e.sel) {
                    e.text.clear();
                }
                e.text.push_str(if let Key::Character(c) = key { c } else { " " });
            }
            Key::Character(c) if c.eq_ignore_ascii_case("a") && matches!(e.target, EditTarget::TypeIn(..)) => e.sel = !e.text.is_empty(),
            _ => {}
        }
        app.invalidate();
        return true;
    }
    if app.state.playlist.popup.is_some() && matches!(key, Key::Named(NamedKey::Escape)) {
        app.state.playlist.popup = None;
        app.invalidate();
        return true;
    }
    let cmd = match key {
        // Shift+4 and Shift+5 by the key, whatever the layout types with it (a Turkish Shift+4 is "+").
        _ if shift && !ctrl && !alt && app.shift_digit(key, 4) => Cmd::ZoomAll,
        _ if shift && !ctrl && !alt && app.shift_digit(key, 5) => Cmd::ZoomSelection,
        Key::Character(c) if ctrl && alt && c.eq_ignore_ascii_case("c") => Cmd::Consolidate,
        Key::Character(c) if ctrl && shift && c.eq_ignore_ascii_case("c") => Cmd::MakeUnique,
        // Performance mode, also with Shift (spec: ui/playlist.md, ui/performance-mode.md §1).
        Key::Character(c) if ctrl && !alt && c.eq_ignore_ascii_case("p") => Cmd::PerfToggle,
        Key::Character(c) if ctrl && c.eq_ignore_ascii_case("a") => Cmd::SelectAll,
        Key::Character(c) if ctrl && c.eq_ignore_ascii_case("d") => Cmd::Deselect,
        Key::Character(c) if ctrl && c.eq_ignore_ascii_case("c") => Cmd::Copy,
        Key::Character(c) if ctrl && c.eq_ignore_ascii_case("x") => Cmd::Cut,
        Key::Character(c) if ctrl && c.eq_ignore_ascii_case("v") => Cmd::Paste,
        Key::Character(c) if ctrl && shift && !alt && c.eq_ignore_ascii_case("b") => Cmd::CloneTracks,
        Key::Character(c) if ctrl && alt && !shift && c.eq_ignore_ascii_case("g") => Cmd::MergeAutomation,
        Key::Character(c) if ctrl && !alt && c.eq_ignore_ascii_case("g") => Cmd::MergeClips(shift),
        Key::Character(c) if ctrl && c.eq_ignore_ascii_case("b") => Cmd::Duplicate,
        Key::Character(c) if ctrl && c.eq_ignore_ascii_case("z") => Cmd::Undo,
        Key::Character(c) if alt && !ctrl && c.eq_ignore_ascii_case("m") => Cmd::Mute(!shift),
        Key::Character(c) if alt && !ctrl && shift && c.eq_ignore_ascii_case("t") => Cmd::AddSignature,
        Key::Character(c) if alt && !ctrl && c.eq_ignore_ascii_case("t") => Cmd::AddMarker,
        Key::Character(c) if shift && !ctrl && !alt && c.eq_ignore_ascii_case("t") => Cmd::PlaceLoop,
        Key::Character(c) if shift && !ctrl && !alt && c.eq_ignore_ascii_case("z") => Cmd::ZoomSelection,
        Key::Character(c) if shift && !ctrl && !alt && c.eq_ignore_ascii_case("m") => Cmd::StretchMode,
        Key::Character(c) if shift && !ctrl && !alt && c.eq_ignore_ascii_case("i") => Cmd::InvertSelection,
        Key::Character(c) if shift && !ctrl && !alt && c.eq_ignore_ascii_case("g") => Cmd::GroupClips,
        Key::Character(c) if alt && !ctrl && (c.eq_ignore_ascii_case("g") || c.eq_ignore_ascii_case("u")) => Cmd::UngroupClips,
        Key::Named(NamedKey::End) if !ctrl && !alt => Cmd::ZoomSelection,
        // 7 / 8 pitch the selected audio clips, 9 reverses them, while the typing keyboard is off (spec:
        // ui/playlist-clip-properties.md §1).
        // By the key's place (the digit row), whatever the layout types there. Alt+7 / Alt+8 move by a cent.
        Key::Character(_) if !ctrl && !shift && !app.typing_on() && [7, 8, 9].iter().any(|&d| app.digit_key(key, d)) => {
            match ([7, 8].into_iter().find(|&d| app.digit_key(key, d)), alt) {
                (Some(7), false) => Cmd::PitchSelected(-1),
                (Some(8), false) => Cmd::PitchSelected(1),
                (Some(7), true) => Cmd::PitchSelectedCents(-1),
                (Some(_), true) => Cmd::PitchSelectedCents(1),
                (_, false) => Cmd::ReverseSelected,
                (None, true) => return false,
            }
        }
        Key::Named(NamedKey::Tab) if shift && !ctrl && !alt => Cmd::CycleSnap,
        // The global snap on / off (spec: ui/global-snap.md §1).
        Key::Named(NamedKey::Backspace) if !ctrl && !alt => {
            app.state.message = Some(crate::snap::toggle(&mut app.state));
            app.invalidate();
            return true;
        }
        // Tool letters; with Shift too, which the typing keyboard leaves alone (it takes the plain letters as notes).
        // Shift+T and Shift+Z were taken above (as in the piano roll, spec: ui/piano-keys.md §4 rule 16).
        Key::Character(c) if !ctrl && !alt && (shift || !app.typing_on()) && PlTool::from_letter(c).is_some() => {
            Cmd::Tool(PlTool::from_letter(c).expect("checked"))
        }
        Key::Named(NamedKey::Delete) if ctrl => Cmd::DeleteSpace,
        // Ctrl+Alt+Ins (Slice and insert space) is Insert space here: it already slices (spec: ui/playlist-chop.md §2).
        Key::Named(NamedKey::Insert) if ctrl => Cmd::InsertSpace,
        Key::Named(NamedKey::Delete) => Cmd::Delete,
        Key::Named(NamedKey::PageUp) => Cmd::ZoomIn,
        Key::Named(NamedKey::PageDown) => Cmd::ZoomOut,
        Key::Named(NamedKey::ArrowLeft) if shift => Cmd::ShiftTime(-1),
        Key::Named(NamedKey::ArrowRight) if shift => Cmd::ShiftTime(1),
        Key::Named(NamedKey::ArrowUp) if shift => Cmd::ShiftTracks(-1),
        Key::Named(NamedKey::ArrowDown) if shift => Cmd::ShiftTracks(1),
        Key::Named(NamedKey::ArrowUp) if ctrl => {
            let s = &mut app.state;
            s.playlist.track = s.playlist.track.saturating_sub(1);
            app.invalidate();
            return true;
        }
        Key::Named(NamedKey::ArrowDown) if ctrl => {
            let s = &mut app.state;
            s.playlist.track = (s.playlist.track + 1).min(TRACKS - 1);
            app.invalidate();
            return true;
        }
        Key::Named(NamedKey::Enter) if ctrl => {
            // Play from the song start.
            app.state.set_song_mode(true);
            app.state.session.song_pos = 0;
            app.play_song_from(0);
            return true;
        }
        Key::Named(NamedKey::Escape) => {
            // Also closes menus and the picker (the global Escape).
            run(app, Cmd::Deselect);
            return false;
        }
        _ => return false,
    };
    if let Some(m) = run(app, cmd) {
        app.state.message = Some(m);
    }
    true
}

/// The timebase changed from `from` to `to` ticks per quarter (`Project::set_ppq` rescaled the project): the song
/// position, time selection, clipboard, clip brush and undo steps follow, so nothing of the old timebase comes
/// back (automation data stays, as in the project).
pub fn rescale(s: &mut State, from: u16, to: u16) {
    use os_model::rescale_tick;
    s.session.song_pos = rescale_tick(s.session.song_pos, from, to);
    let pl = &mut s.playlist;
    pl.range = pl.range.map(|(a, b)| (rescale_tick(a, from, to), rescale_tick(b, from, to)));
    pl.clipboard.iter_mut().for_each(|c| c.rescale(from, to));
    if let Some(c) = &mut pl.brush {
        c.rescale(from, to);
    }
}

/// The plugin window's ▸ menu (spec: ui/plugin-window.md "Docking and the window menu"): FL's entries; Detached and
/// Browse parameters work here, `fill_plugin_window_menu` and `presets::fill_window_menu` enable more. An effect slot's
/// window (`row` an `fx_key`) has no Piano roll and no Channel column, as in the original.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn plugin_window_menu(row: usize, detached: bool, x: f32, y: f32) -> Popup {
    // A container's effect has a slot effect's entries (Lemon Studio's design: spec plugins/patcher/README.md §4.3).
    let slot = crate::plugins::fx_of(row).is_some() || row >= crate::plugins::MEMBER_KEY;
    let mut items = vec![
        PItem::not_yet("Piano roll"),
        PItem::not_yet("Replace"),
        PItem::not_yet("Delete..."),
        PItem::head("Presets"),
        PItem::not_yet("Presets"),
        PItem::not_yet("Browse presets"),
        PItem::not_yet("Save preset as..."),
        PItem::not_yet("Add to favourites"),
        PItem::not_yet("Display preset name in preset selector").mark(Mark::Check(true)),
        PItem::head("A/B compare"),
        PItem::not_yet("Copy to B"),
        PItem::not_yet("Swap A / B"),
        PItem::head("Parameters"),
        PItem::new("Link all parameters...", Cmd::Remote(crate::remote::RCmd::LinkAll(row))),
        PItem::new("Show all parameters", Cmd::Param(crate::params::PCmd::Browse(row))),
        PItem::head("CPU"),
        PItem::not_yet("Allow threaded processing").mark(Mark::Check(true)),
        PItem::not_yet("Auto-bypass when silent").mark(Mark::Check(false)),
        PItem::sep(),
        PItem::not_yet("Rename, color and icon...").key("F2"),
        PItem::not_yet("Change color..."),
        PItem::not_yet("Random color"),
        PItem::not_yet("Change icon..."),
        // Named for what it does, not checked as in FL: Detach while docked, Attach while detached (owner, 2026-10-18).
        PItem::new(if detached { "Attach" } else { "Detach" }, Cmd::PluginDetach(row, !detached)),
        PItem::col(),
        PItem::head("Channel"),
        PItem::new("Save channel state as...", Cmd::ChannelState(crate::channel_states::CsCmd::Save(row))),
        PItem::new("Browse channel states", Cmd::ChannelState(crate::channel_states::CsCmd::Browse)),
        PItem::sep(),
        PItem::new("Route to free mixer track", Cmd::Rack(crate::rack::RCmd::AssignFree(row))).key("Ctrl+L"),
    ];
    if slot {
        items.remove(0);
        if let Some(c) = items.iter().position(|i| i.col) {
            items.truncate(c);
        }
    }
    Popup { x, y, items, sub: None, scroll: [0; 2] }
}

/// Plugin window menu > CPU (spec: ui/plugin-window.md "CPU"): flips Smart disable (`smart`) or Allow threaded processing
/// of the plugin in window `key`, one undo step. Saved with the plugin (event 212's flags); the engine renders the same.
pub fn flip_plugin_cpu(s: &mut State, key: usize, smart: bool) {
    if plugin_cpu(&s.session, key).is_none() {
        return;
    }
    let flip = |c: &mut os_model::PluginCpu| {
        let b = if smart { &mut c.smart_disable } else { &mut c.threaded };
        *b = !*b;
    };
    let name = if smart { "Auto-bypass when silent" } else { "Threaded processing" };
    if let Some((t, k, id)) = crate::edit::container::of_key(&s.session, key) {
        crate::container_ui::edit_own(s, t, k, id, name, |m| flip(&mut m.cpu));
        return;
    }
    crate::mixer::track_ids(s);
    let c = match crate::plugins::fx_of(key) {
        Some((t, k)) => crate::mixer::track(&s.session, t).map(|m| {
            let mut cpu = m.slot_cpu[usize::from(k)];
            flip(&mut cpu);
            Command::SetSlot { track: m.id.0, slot: k, enabled: None, mix: None, name: None, color: None, sidechain: None, auto_bypass: Some(cpu.smart_disable), threaded: Some(cpu.threaded) }
        }),
        None => s.session.project.channels.get(key).map(|ch| {
            let mut cpu = ch.misc.cpu;
            flip(&mut cpu);
            let mut c = Command::set_channel(ch.id.0);
            if let Command::SetChannel { auto_bypass, threaded, .. } = &mut c {
                (*auto_bypass, *threaded) = (Some(cpu.smart_disable), Some(cpu.threaded));
            }
            c
        }),
    };
    if let Some(Err(e)) = c.map(|c| crate::control_ui::command(s, name, None, vec![c])) {
        s.message = Some(e);
    }
}

/// Enables the window menu's entries that act on the window's channel or slot (`key`, a rack row or a `fx_key`; spec:
/// ui/plugin-window.md "Lemon Studio: the channel and slot entries"). A channel's window: Piano roll, Delete...,
/// Rename, color and icon..., Change color... and Random color are the rack's channel menu entries of those names
/// (ui/channel-rack.md §18), the boxes opening at the mouse as the picker's do. An effect slot's window: Replace ▸,
/// Delete... and Rename, color and icon... are the mixer slot menu's (ui/mixer.md §7.2), on that slot whichever track
/// is selected, and so are Change color... ▸ and Random color (the slot's colour). Both: the CPU entries (`fill_cpu`).
pub fn fill_plugin_window_menu(s: &State, key: usize, menu: &mut Popup) {
    use crate::mixer::MCmd;
    use crate::rack::RCmd;
    let set = |it: &mut PItem, cmd: Cmd| {
        it.cmd = cmd;
        it.enabled = true;
    };
    // Every command of a slot's entries runs with its track selected.
    fn on_track(t: u16, items: &mut [PItem]) {
        for it in items.iter_mut() {
            if it.cmd != Cmd::Nothing {
                it.cmd = Cmd::SlotWin(t, Box::new(std::mem::replace(&mut it.cmd, Cmd::Nothing)));
            }
            on_track(t, &mut it.children);
        }
    }
    // A container's effect: Replace ▸ puts another effect in its place (an instrument, another instrument), Delete...
    // removes it from the container. Its own name, colour, icon and CPU switches are a slot's entries on the member
    // (Lemon Studio's design, spec: plugins/patcher/README.md §4.5), each one undo step, saved with the container.
    if let Some(&(t, k, id)) = s.session.plugin_members.get(&key) {
        let Some(list) = crate::edit::container::members(&s.session, t, k) else { return };
        let Some(i) = list.iter().position(|m| m.id == id) else { return };
        let target = if list[i].instrument { crate::plugin_menu::Target::MemberInst(k, i) } else { crate::plugin_menu::Target::Member(k, i) };
        for it in menu.items.iter_mut() {
            match &*it.label {
                "Replace" => {
                    let mut replace = crate::plugin_menu::items(s, target, true);
                    on_track(t, &mut replace);
                    *it = PItem::sub("Replace", replace);
                }
                "Delete..." => set(it, Cmd::SlotWin(t, Box::new(Cmd::Mixer(MCmd::Member(k, i, crate::container::Op::Remove))))),
                "Rename, color and icon..." => set(it, Cmd::SlotWin(t, Box::new(Cmd::Mixer(MCmd::MemberRename(k, i))))),
                "Change color..." => {
                    let mut colors = crate::mixer::color_items(|c| Cmd::Mixer(MCmd::MemberColor(k, i, c)));
                    on_track(t, &mut colors);
                    *it = PItem::sub("Change color...", colors);
                }
                "Random color" => set(it, Cmd::SlotWin(t, Box::new(Cmd::Mixer(MCmd::MemberRandomColor(k, i))))),
                "Change icon..." => *it = PItem::sub("Change icon...", icon_items(&s.session, key)),
                _ => {}
            }
        }
        fill_cpu(&s.session, key, menu);
        return;
    }
    if let Some((t, k)) = crate::plugins::fx_of(key) {
        for it in menu.items.iter_mut() {
            match &*it.label {
                "Replace" => {
                    let mut replace = crate::plugin_menu::items(s, crate::plugin_menu::Target::Fx(Some(k)), true);
                    on_track(t, &mut replace);
                    *it = PItem::sub("Replace", replace);
                }
                "Delete..." => set(it, Cmd::SlotWin(t, Box::new(Cmd::Mixer(MCmd::SlotDelete(k))))),
                "Rename, color and icon..." => set(it, Cmd::SlotWin(t, Box::new(Cmd::Mixer(MCmd::SlotRename(k))))),
                "Change color..." => {
                    let mut colors = crate::mixer::color_items(|c| Cmd::Mixer(MCmd::SlotColor(k, c)));
                    on_track(t, &mut colors);
                    *it = PItem::sub("Change color...", colors);
                }
                "Random color" => set(it, Cmd::SlotWin(t, Box::new(Cmd::Mixer(MCmd::SlotRandomColor(k))))),
                "Change icon..." => *it = PItem::sub("Change icon...", icon_items(&s.session, key)),
                _ => {}
            }
        }
        fill_cpu(&s.session, key, menu);
        return;
    }
    let Some(ch) = s.session.project.channels.get(key).map(|c| c.index) else { return };
    for it in menu.items.iter_mut() {
        match &*it.label {
            "Piano roll" => set(it, Cmd::Rack(RCmd::PianoRoll(key))),
            "Delete..." => set(it, Cmd::Rack(RCmd::Delete(key))),
            "Rename, color and icon..." => set(it, Cmd::Pick(PickCmd::Rename, ch)),
            "Change color..." => set(it, Cmd::Pick(PickCmd::ChangeColor, ch)),
            "Random color" => set(it, Cmd::Rack(RCmd::RandomColor(key))),
            "Change icon..." => *it = PItem::sub("Change icon...", icon_items(&s.session, key)),
            _ => {}
        }
    }
    fill_cpu(&s.session, key, menu);
}

/// Change icon... ▸: None, then [`ICONS`], the current one ticked; each sets the icon of `key` (a rack row, a mixer
/// track's `TRACK_ICON_KEY + track` or an `fx_key`).
pub fn icon_items(s: &crate::session::Session, key: usize) -> Vec<PItem> {
    // A container's member: its own icon, saved with the container (`crate::container::Member::icon`).
    let cur = match crate::edit::container::of_key(s, key) {
        Some((t, k, id)) => crate::edit::container::member(s, t, k, id).and_then(|m| m.icon),
        None => window_icon(&s.project, key),
    };
    let mut v = vec![PItem::new("None", Cmd::SetIcon(key, None)).mark(Mark::Check(cur.is_none()))];
    v.extend(ICONS.iter().enumerate().map(|(i, &(name, icon))| PItem::new(name, Cmd::SetIcon(key, Some(i))).mark(Mark::Check(cur == Some(icon)))));
    v
}

/// Topmost clip under (x, y): the last one in the list (drawn on top).
pub fn clip_at(s: &crate::session::Session, g: &PGeom, x: f32, y: f32) -> Option<usize> {
    clips(s).iter().enumerate().rev().find(|(_, c)| g.clip_rect(c).contains(x, y)).map(|(i, _)| i)
}

/// `c` as drawn with its edges `left` and `right` px from where they are, for a resize on its way
/// (spec: ui/animations.md §4.10). The window goes with the edges, as in [`resize_left`] and [`resize_right`], so that
/// the content stays put.
pub fn with_edges(s: &crate::session::Session, g: &PGeom, c: &Clip, left: f32, right: f32) -> Clip {
    let dl = f64::from(left / g.ppt).round() as i64;
    let dr = f64::from(right / g.ppt).round() as i64;
    let end = (i64::from(c.end()) + dr).max(1);
    let pos = (i64::from(c.position) + dl).clamp(0, end - 1);
    let mut drawn = *c;
    drawn.position = pos as u32;
    drawn.length = (end - pos) as u32;
    if c.window.is_some() || dl != 0 {
        let (w0, w1) = window(s, c);
        let from = (w0 + to_src(s, c.source, (pos - i64::from(c.position)) as f64)).max(0.0);
        drawn.window = Some((from, w1 + to_src(s, c.source, dr as f64)));
    }
    drawn
}

/// Screen x of an automation point of clip `c`.
pub fn point_x(s: &crate::session::Session, g: &PGeom, c: &Clip, beat: f64) -> f32 {
    let (w0, _) = window(s, c);
    g.x_of(c.position as f32 + ((beat - w0) * f64::from(g.ppq)) as f32)
}

/// Beat in the automation under screen x for clip `c`.
pub fn beat_at(s: &crate::session::Session, g: &PGeom, c: &Clip, x: f32) -> f64 {
    let (w0, _) = window(s, c);
    w0 + f64::from(g.tick_at(x) - c.position as f32) / f64::from(g.ppq)
}

/// The point of an automation clip near (x, y) (8 px).
pub fn point_near(s: &crate::session::Session, g: &PGeom, ci: usize, x: f32, y: f32) -> Option<usize> {
    let c = clips(s).get(ci)?;
    let ClipSource::Channel(ch) = c.source else { return None };
    let a = s.project.automation(ch)?;
    let body = g.body(c);
    a.points
        .iter()
        .enumerate()
        .map(|(i, p)| (i, (point_x(s, g, c, p.beat) - x).hypot(value_y(body, p.value) - y)))
        .filter(|&(_, d)| d <= 8.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The tension handle (the segment's midpoint on the curve) near (x, y): index of the segment's end point.
pub fn handle_near(s: &crate::session::Session, g: &PGeom, ci: usize, x: f32, y: f32) -> Option<usize> {
    let c = clips(s).get(ci)?;
    let ClipSource::Channel(ch) = c.source else { return None };
    let a = s.project.automation(ch)?;
    let body = g.body(c);
    (1..a.points.len()).find(|&i| {
        let (p, q) = (a.points[i - 1], a.points[i]);
        if !q.mode.has_tension() || matches!(q.mode, AutoMode::Hold) {
            return false;
        }
        let mid = (p.beat + q.beat) / 2.0;
        let hx = point_x(s, g, c, mid);
        let hy = value_y(body, a.value_at(mid).unwrap_or(0.0));
        (hx - x).hypot(hy - y) <= 6.0 && (point_x(s, g, c, q.beat) - point_x(s, g, c, p.beat)) > 16.0
    })
}

/// Distance from (x, y) to the curve at x.
pub fn curve_dist(s: &crate::session::Session, g: &PGeom, ci: usize, x: f32, y: f32) -> Option<f32> {
    let c = clips(s).get(ci)?;
    let ClipSource::Channel(ch) = c.source else { return None };
    let a = s.project.automation(ch)?;
    let v = a.value_at(beat_at(s, g, c, x))?;
    Some((value_y(g.body(c), v) - y).abs())
}

pub fn clip_menu(s: &crate::session::Session, i: usize, x: f32, y: f32) -> Popup {
    let c = clips(s)[i];
    let head = match source_kind(s, c.source) {
        PickKind::Pattern => "Pattern clip",
        PickKind::Audio => "Audio clip",
        PickKind::Automation => "Automation clip",
    };
    let mut items = vec![
        PItem::head(head),
        PItem::new("Preview", Cmd::ClipPreview(i)),
        PItem::sep(),
        PItem::new("Muted", Cmd::ClipMute(i)).mark(Mark::Check(c.muted)),
        PItem::sep(),
        PItem::new("Rename...", Cmd::ClipRename(i)),
        PItem::new("Random color", Cmd::ClipRandomColor(i)),
        PItem::sep(),
    ];
    match source_kind(s, c.source) {
        PickKind::Pattern => {
            items.push(PItem::new("Edit pattern", Cmd::ClipEditSource(i)));
            items.push(PItem::new("Make unique", Cmd::ClipUnique(i)));
        }
        PickKind::Audio => {
            items.push(PItem::new("Make unique", Cmd::ClipUnique(i)));
            items.push(PItem::new("Make unique as sample", Cmd::ClipUniqueSample(i)));
            items.extend(crate::clip_props::menu_items(&c, i));
            items.extend(crate::clip_chop::menu_items(s, i));
            items.push(crate::auto_targets::automate_item(i));
        }
        PickKind::Automation => {}
    }
    items.push(PItem::new("Select all similar clips", Cmd::ClipSelectSimilar(i)));
    items.push(PItem::new("Delete", Cmd::ClipDelete(i)));
    Popup { x, y, items, sub: None, scroll: [0; 2] }
}

/// Right-click on an audio or automation clip in the picker (§10a): its channel's menu, as FL shows it there.
pub fn pick_menu(s: &crate::session::Session, ch: u16, x: f32, y: f32) -> Popup {
    let audio = source_kind(s, ClipSource::Channel(ch)) == PickKind::Audio;
    let it = |label: &'static str, c: PickCmd| PItem::new(label, Cmd::Pick(c, ch));
    let mut items = Vec::new();
    if audio {
        items.push(it("Preview", PickCmd::Preview));
    }
    items.extend([
        it("Select in arranger", PickCmd::SelectInPlaylist),
        it("Group selected...", PickCmd::Group),
        PItem::sep(),
        it("Rename, color and icon...", PickCmd::Rename),
        it("Change color...", PickCmd::ChangeColor),
        it("Random color", PickCmd::RandomColor),
        match s.project.channels.iter().position(|c| c.index == ch) {
            Some(row) => PItem::sub("Change icon...", icon_items(s, row)),
            None => PItem::not_yet("Change icon..."),
        },
        PItem::sep(),
    ]);
    if audio {
        // Greyed while the channel has no sample to open.
        let edit = it("Edit sample...", PickCmd::EditSample);
        let has = s.project.channel(ch).is_some_and(|c| c.sample_path.as_deref().is_some_and(|p| !p.is_empty()));
        items.extend([it("Load sample...", PickCmd::LoadSample), if has { edit } else { edit.off() }]);
    }
    // Ticked while the channel's cut and cut by are one group, as on the rack's channel menu (ui/channel-rack.md §18).
    let cuts = s.project.channel(ch).is_some_and(|c| crate::rack::cuts_itself(&c.misc));
    items.extend([it("Chokes itself", PickCmd::CutItself).mark(Mark::Check(cuts)), PItem::sep(), it("Clone", PickCmd::Clone)]);
    if !audio {
        items.push(it("Clone with links", PickCmd::Clone));
    }
    items.push(it("Delete...", PickCmd::Delete));
    Popup { x, y, items, sub: None, scroll: [0; 2] }
}

/// A track's Performance settings ▸ (spec: ui/performance-mode.md §4): Press, Motion, Trigger sync with Queue and
/// Tolerant, Position sync, a column each.
pub fn perf_items(s: &crate::session::Session, t: u16) -> Vec<PItem> {
    use os_model::PerfSettings as P;
    let p = track_info(s, t).map(|x| x.perf).unwrap_or_default();
    let list = |head: &'static str, which: u8, labels: &[&'static str], on: u8, col: bool| {
        let mut v = vec![PItem { col, ..PItem::head(head) }];
        v.extend(labels.iter().enumerate().map(|(k, l)| PItem::new(*l, Cmd::PerfSet(t, which, k as u8)).mark(Mark::Radio(on == k as u8))));
        v
    };
    let mut items = list("Press", 0, &P::PRESSES, p.press, false);
    items.extend(list("Motion", 1, &P::MOTIONS, p.motion, true));
    items.extend(list("Trigger sync", 2, &P::SYNCS, p.trigger_sync, true));
    items.push(PItem::new("Queue", Cmd::PerfSet(t, 4, u8::from(!p.queue))).mark(Mark::Check(p.queue)));
    items.push(PItem::new("Tolerant", Cmd::PerfSet(t, 5, u8::from(!p.tolerant))).mark(Mark::Check(p.tolerant)));
    items.extend(list("Position sync", 3, &P::SYNCS, p.position_sync, true));
    items
}

/// Marker `i`'s menu (§7a): the row's items at `tick`, a header "<name> at <bar>:<step>:<tick>", Delete, Rename...,
/// Move content left / right, then its action.
pub fn marker_menu(s: &crate::session::Session, i: usize, tick: u32, x: f32, y: f32) -> Popup {
    let Some(m) = markers(s).get(i) else { return lane_menu(tick, x, y) };
    let (b, st, t) = crate::views::toolbar::bst_ticks(f64::from(m.position) * 96.0 / f64::from(ppq(s)));
    let mut items = lane_items(tick);
    items.extend([
        PItem { head: true, ..PItem::new(format!("{} at {b}:{st:02}:{t:02}", m.name), Cmd::Nothing) },
        PItem::new("Delete", Cmd::DeleteMarker(i)),
        PItem::new("Rename...", Cmd::RenameMarker(i)),
        PItem::sep(),
        PItem::new("Move content left", Cmd::MoveContent(i, false)),
        PItem::new("Move content right", Cmd::MoveContent(i, true)),
        PItem::head("Action"),
    ]);
    items.extend(MARKER_ACTIONS.iter().map(|&(l, k)| PItem::new(l, Cmd::MarkerAction(i, k)).mark(Mark::Radio(m.kind == k))));
    Popup { x, y, items, sub: None, scroll: [0; 2] }
}

/// An audio clip (not a collapsed group's strip): the clips with fades and gain.
pub fn is_audio_clip(s: &crate::session::Session, g: &PGeom, c: &Clip) -> bool {
    source_kind(s, c.source) == PickKind::Audio && matches!(c.source, ClipSource::Channel(_)) && !g.rows.strip(c.track)
}

/// Pixels of `ms` milliseconds of an audio clip's fades: the song's time at the tempo, as the engine plays them
/// (spec: audio/audio-clips.md "Fades and clip gain"), whatever the channel's pitch or stretch.
pub fn ms_px(s: &crate::session::Session, g: &PGeom, ms: f32) -> f32 {
    (f64::from(ms) / fade_ms_per_tick(s)) as f32 * g.ppt
}

/// Where an audio clip's fades end on screen: (fade-in end x, fade-out start x). The fades the record holds, bits or
/// not: automatic crossfades keep them in step with the clips (`follow_crossfades`), and with the switch off every
/// stored fade plays.
pub fn fade_xs(s: &crate::session::Session, g: &PGeom, c: &Clip) -> (f32, f32) {
    let body = g.body(c);
    let fin = c.stored_fade_in().map_or(0.0, |f| ms_px(s, g, f.0)).min(body.w);
    let fout = c.stored_fade_out().map_or(0.0, |f| ms_px(s, g, f.0)).min(body.w);
    (snap(f64::from(body.x) + f64::from(fin)), snap(f64::from(body.right()) - f64::from(fout)))
}

/// The crossfade audio clip `b` makes with an earlier clip, when there is one to draw: the switch is on, both edges
/// belong to it and each is the other's longest overlap (`os_model::crossfade::partner_before`), neither clip is muted.
pub fn crossfade(s: &crate::session::Session, g: &PGeom, b: usize) -> Option<Xfade> {
    let all = clips(s);
    let c = all.get(b).filter(|c| !c.muted && is_audio_clip(s, g, c))?;
    let a = os_model::crossfade::partner_before(&s.project, all, b).filter(|&a| !all[a].muted)?;
    let (_, t_in) = c.stored_fade_in()?;
    let t_out = all[a].fade_out_tension();
    Some(Xfade { a, b, x0: g.body(c).x, x1: fade_xs(s, g, c).0, t_in, t_out })
}

/// The window menu's CPU entries, ticked from the plugin's switches; greyed (with the defaults' ticks) for a channel
/// hosting no plugin, as in the original.
pub fn fill_cpu(s: &crate::session::Session, key: usize, menu: &mut Popup) {
    let Some(c) = plugin_cpu(s, key) else { return };
    for it in menu.items.iter_mut() {
        let (on, smart) = match &*it.label {
            "Allow threaded processing" => (c.threaded, false),
            "Auto-bypass when silent" => (c.smart_disable, true),
            _ => continue,
        };
        it.cmd = Cmd::PluginCpu(key, smart);
        it.enabled = true;
        it.mark = Mark::Check(on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new(None);
        app.state.session.project = crate::locked::Locked::new(crate::projects::test_project());
        app
    }

    /// Consolidate's file takes the first free number, a gap left by a deleted render included, and never an existing
    /// file; renders claiming at the same moment each get their own.
    #[test]
    fn consolidate_claims_a_free_file() {
        let dir = std::env::temp_dir().join(format!("os-consolidate-claim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Consolidated 1.wav"), b"one").unwrap();
        std::fs::write(dir.join("Consolidated 3.wav"), b"three").unwrap();
        assert_eq!(claim_consolidated(&dir).unwrap(), dir.join("Consolidated 2.wav"));
        assert_eq!(claim_consolidated(&dir).unwrap(), dir.join("Consolidated 4.wav"));
        assert_eq!(std::fs::read(dir.join("Consolidated 1.wav")).unwrap(), b"one");
        assert_eq!(std::fs::read(dir.join("Consolidated 3.wav")).unwrap(), b"three");
        let start = std::sync::Barrier::new(8);
        let mut got: Vec<PathBuf> = std::thread::scope(|t| {
            let hs: Vec<_> = (0..8).map(|_| t.spawn(|| { start.wait(); claim_consolidated(&dir).unwrap() })).collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        got.sort();
        got.dedup();
        assert_eq!(got.len(), 8, "two renders claimed the same file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A solo belongs to the arrangement it was made in: shown another one, soloing there starts afresh rather than
    /// putting the first arrangement's track states on this one's tracks.
    #[test]
    fn a_solo_stays_with_its_arrangement() {
        use crate::prefs::{set_check, RESTORE_AFTER_SOLO};
        set_check(&RESTORE_AFTER_SOLO, true);
        let mut app = app();
        let s = &mut app.state;
        arr_mut(&mut s.session).tracks[3].enabled = false;
        toggle_solo(s, 0);
        let mut other = s.session.project.arrangement().cloned().expect("an arrangement");
        other.tracks.iter_mut().for_each(|t| t.enabled = true);
        other.number += 1;
        let n = other.number;
        s.session.project.get_mut().arrangements.push(other);
        show_arrangement(s, n);
        toggle_solo(s, 5);
        assert!(arr_mut(&mut s.session).tracks.iter().enumerate().all(|(k, t)| t.enabled == (k == 5)), "a fresh solo of track 5");
        toggle_solo(s, 5);
        assert!(arr_mut(&mut s.session).tracks.iter().all(|t| t.enabled), "this arrangement's own states come back, track 3 on");
    }

    fn sig(pos: u32, num: u8, den: u8) -> TimeMarker {
        TimeMarker { kind: TimeMarker::SIGNATURE, numerator: num, denominator: den, ..TimeMarker::new(pos, &format!("{num}/{den}")) }
    }

    fn lens(s: &State, to: u32) -> Vec<(i32, u32, u32)> {
        Bars::new(&s.session).lines(0, to)
    }

    /// The playlist's bars are the project's (3/8: 144 ticks at PPQ 96), not always four beats; Snap > Bar and the
    /// ruler's bar lines follow, and a time-signature marker of the arrangement starts bars of its own length.
    #[test]
    fn bars_follow_the_time_signature() {
        let mut app = app();
        let s = &mut app.state;
        assert_eq!(lens(s, 800), [(0, 0, 384), (1, 384, 384), (2, 768, 384)], "4/4");
        assert_eq!(snap_ticks(s, Snap::Bar, 0.0), 384);
        // The project's bar: 3 beats of 2 steps = 3/8.
        s.session.project.get_mut().bar = Some((3, 2));
        assert_eq!(snap_ticks(s, Snap::Bar, 0.0), 144);
        assert_eq!(lens(s, 300), [(0, 0, 144), (1, 144, 144), (2, 288, 144)], "3/8");
        let b = Bars::new(&s.session);
        assert_eq!((b.floor(300), b.index(300), b.nearest(200.0), b.nearest(230.0)), (288, 2, 144, 288));
        // The snap itself: the nearest bar line, a quarter-bar unit counted from the bar's start.
        s.playlist.snap = crate::snap::EditorSnap::Grid(Snap::Bar);
        let g = PGeom::new(s, Rect::new(0.0, 0.0, 1000.0, 500.0));
        assert_eq!(snap_place(s, &g, 200.0, false), 144);
        assert_eq!(snap_place(s, &g, 230.0, false), 288);
        assert_eq!(snap_down(s, &g, 300.0, false), 288);
        s.playlist.snap = crate::snap::EditorSnap::Grid(Snap::Step);
        assert_eq!(snap_place(s, &g, 300.0, false), 288 + 24 * 1, "a step counted from the bar's start (12 ticks off is half a step)");
        // 4/4 again, a 3/4 marker at bar 3 (tick 768): its bars are 288 ticks and count on from the 3rd.
        s.session.project.get_mut().bar = None;
        add_marker(&mut s.session, sig(768, 3, 4));
        assert_eq!(lens(s, 1400), [(0, 0, 384), (1, 384, 384), (2, 768, 288), (3, 1056, 288), (4, 1344, 288)]);
        let b = Bars::new(&s.session);
        assert_eq!((b.floor(800), b.index(1100), b.index(100)), (768, 3, 0));
        s.playlist.snap = crate::snap::EditorSnap::Grid(Snap::Bar);
        assert_eq!(snap_place(s, &g, 1000.0, false), 1056);
        // A marker inside a bar cuts it short and starts new bars there; one at 0 sets the first bar.
        s.session.project.get_mut().arrangement_mut().unwrap().markers.clear();
        add_marker(&mut s.session, sig(1000, 3, 4));
        assert_eq!(lens(s, 1290), [(0, 0, 384), (1, 384, 384), (2, 768, 232), (3, 1000, 288), (4, 1288, 288)]);
        s.session.project.get_mut().arrangement_mut().unwrap().markers.clear();
        add_marker(&mut s.session, sig(0, 5, 8));
        assert_eq!(lens(s, 500)[0], (0, 0, 240));
    }

    /// The clip brush (issue #381, as FL draws): a clicked clip is the template of the next clips of its source, its
    /// window, fades and gain too, not its mute, group or selection; a resized clip, as it ends up, is one too. Picking
    /// its source in the picker keeps only its length and window, and another source's clip is drawn fresh.
    #[test]
    fn drawn_clips_copy_the_last_clicked_clip() {
        let mut app = app();
        let grid = Rect::new(0.0, 0.0, 1000.0, 500.0);
        let s = &mut app.state;
        let ch = s.session.project.channels[1].index;
        let audio = ClipSource::Channel(ch);
        let mut t = Clip { window: Some((200.0, 1584.0)), muted: true, ..Clip::new(0, 288, 0, audio) };
        t.set_fade_in(Some((300.0, -4.8)));
        t.set_fade_out(Some((250.0, 0.0)));
        t.set_gain(1.3);
        t.set_group(2);
        t.raw[19] |= CLIP_SELECTED;
        let p = Clip { window: Some((96.0, 288.0)), ..Clip::new(0, 192, 2, ClipSource::Pattern(1)) };
        arr_mut(&mut s.session).clips = vec![t, p];
        s.playlist.tool = PlTool::Draw;
        let g = PGeom::new(s, grid);
        let bar = g.bar_w;
        let press = |app: &mut App, x: f32, y: f32| {
            app.mouse = (x, y);
            press_grid(app, grid, false);
            if let Some(Drag::Pl(d)) = app.drag.take() {
                drag_end(app, d, grid);
            }
            clips(&app.state.session).len() - 1
        };
        let on = |r: Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let empty = |track: u16| (bar * 4.0 + 2.0, g.y_of(track) + 4.0);

        let (x, y) = on(g.clip_rect(&t));
        press(&mut app, x, y);
        assert_eq!(app.state.playlist.source, Some(audio), "the clicked clip's source is current");
        let (x, y) = empty(1);
        let n = press(&mut app, x, y);
        let c = clips(&app.state.session)[n];
        assert_eq!((c.source, c.track, c.length, c.window), (audio, 1, 288, Some((200.0, 1584.0))), "its length and window");
        assert_eq!((c.fade_in(), c.fade_out(), c.gain()), (t.fade_in(), t.fade_out(), 1.3), "its fades and gain");
        assert!(!c.muted && c.group() == 0 && c.raw[19] & CLIP_SELECTED == 0, "not its mute, group or selection");
        assert_eq!(c.position, 4 * ref_bar(&app.state.session));

        // A clip showing its whole pattern: the clips drawn after the pattern grew show all of it as well.
        let whole = Clip::new(0, source_len(&app.state.session, ClipSource::Pattern(1)), 7, ClipSource::Pattern(1));
        arr_mut(&mut app.state.session).clips.push(whole);
        let (x, y) = on(g.clip_rect(&whole));
        press(&mut app, x, y);
        let two = 2 * ref_bar(&app.state.session).max(whole.length);
        let pat = app.state.session.project.get_mut().patterns.iter_mut().find(|p| p.number == 1).expect("pattern 1");
        pat.length = Some(two);
        let (x, y) = empty(8);
        let n = press(&mut app, x, y);
        assert_eq!(clips(&app.state.session)[n].length, two, "the pattern's new length");
        arr_mut(&mut app.state.session).clips.truncate(3);

        let (x, y) = on(g.clip_rect(&p));
        press(&mut app, x, y);
        let (x, y) = empty(3);
        let n = press(&mut app, x, y);
        let c = clips(&app.state.session)[n];
        assert_eq!((c.source, c.length, c.window), (ClipSource::Pattern(1), 192, Some((96.0, 288.0))), "a pattern clip's window");

        // The picker: the brush's source keeps its length and window; another source is drawn whole.
        pick_source(&mut app.state, audio);
        assert_eq!(app.state.playlist.brush, None, "another source's pick drops the brush");
        let (x, y) = empty(4);
        let n = press(&mut app, x, y);
        let c = clips(&app.state.session)[n];
        assert_eq!((c.length, c.window), (source_len(&app.state.session, audio), None), "a fresh clip");
        let (x, y) = on(g.clip_rect(&clips(&app.state.session)[2]));
        press(&mut app, x, y);
        pick_source(&mut app.state, audio);
        let (x, y) = empty(5);
        let n = press(&mut app, x, y);
        let c = clips(&app.state.session)[n];
        assert_eq!((c.length, c.window), (288, Some((200.0, 1584.0))), "the same source's pick keeps the length and window");
        assert_eq!((c.fade_in(), c.fade_out()), (None, None), "but not the fades");

        // A resize (its press made the clip's source current): the clip as it ends up.
        let i = 3;
        let r = clips(&app.state.session)[i];
        app.state.playlist.source = Some(r.source);
        arr_mut(&mut app.state.session).clips[i].length = 96;
        drag_end(&mut app, PlDrag::ResizeR { x0: 0.0, orig: vec![(i, r)] }, grid);
        let (x, y) = empty(6);
        let n = press(&mut app, x, y);
        let c = clips(&app.state.session)[n];
        assert_eq!((c.source, c.length), (ClipSource::Pattern(1), 96), "the resized clip's length");
    }

    /// Rename... on an audio or automation clip renames its channel in the rack's name box; a pattern clip still edits
    /// its pattern's name in place.
    #[test]
    fn renaming_a_channel_clip_renames_its_channel() {
        let mut app = app();
        let ch = app.state.session.project.channels[1].index;
        arr_mut(&mut app.state.session).clips.push(Clip::new(0, 96, 0, ClipSource::Channel(ch)));
        let i = clips(&app.state.session).len() - 1;
        assert_eq!(run(&mut app, Cmd::ClipRename(i)), None);
        let b = app.state.pat_ui.name_box.as_mut().expect("the channel's name box opens");
        assert_eq!(b.target, crate::patterns::BoxTarget::Rack(crate::rack::RBox::Channel(1)));
        b.text = "Vocals".into();
        crate::patterns::accept(&mut app.state);
        assert_eq!(app.state.session.project.channels[1].name.as_deref(), Some("Vocals"));
        assert_eq!(source_name(&app.state.session, ClipSource::Channel(ch)), "Vocals");
    }

    /// TOOLS ▸ Lock / Unlock all tracks (Lemon Studio's design): a track whose clips share one source is locked to it
    /// and Draw places that source there whatever is current; a track of mixed sources stays free; each is one undo
    /// step, and one that changes nothing makes none.
    #[test]
    fn lock_tracks_to_their_clips() {
        let mut app = app();
        let s = &mut app.state;
        arr_mut(&mut s.session).clips.clear();
        let (p1, p2) = (ClipSource::Pattern(1), ClipSource::Pattern(2));
        arr_mut(&mut s.session).clips.extend([Clip::new(0, 96, 0, p1), Clip::new(384, 96, 0, p1), Clip::new(0, 96, 1, p1), Clip::new(96, 96, 1, p2)]);
        s.playlist.source = Some(p2);
        let steps = s.session.history.len();
        assert_eq!(run(&mut app, Cmd::LockClips(true)).as_deref(), Some("Locked 1 track(s) to their clips; 1 with clips of several sources left unlocked"));
        let s = &mut app.state;
        assert_eq!((track_info(&s.session, 0).unwrap().clip_lock, track_info(&s.session, 1).unwrap().clip_lock), (Some(p1), None));
        assert_eq!((source_for(s, 0), source_for(s, 1), source_for(s, 2)), (p1, p2, p2));
        let i = place(s, 0, 768);
        assert_eq!(clips(&s.session)[i].source, p1, "Draw on a locked track places its source");
        let i = place(s, 2, 0);
        assert_eq!(clips(&s.session)[i].source, p2);
        assert_eq!(s.session.history.len(), steps + 1);
        assert_eq!(run(&mut app, Cmd::LockClips(false)).as_deref(), Some("Unlocked 1 track(s)"));
        assert!(track_info(&app.state.session, 0).unwrap().clip_lock.is_none());
        let steps = app.state.session.history.len();
        assert_eq!(run(&mut app, Cmd::LockClips(false)).as_deref(), Some("No track is locked to a clip"));
        assert_eq!(app.state.session.history.len(), steps, "nothing to unlock: no step");
        crate::history_ui::undo(&mut app.state);
        assert_eq!(track_info(&app.state.session, 0).unwrap().clip_lock, Some(p1), "undo brings the lock back");
    }

    fn entry<'a>(m: &'a Popup, label: &str) -> &'a PItem {
        m.items.iter().find(|i| i.label == label && !i.head).expect(label)
    }

    /// The picker's Chokes itself is the rack's (ui/channel-rack.md §18): ticked while the channel cuts itself, ticking
    /// takes the lowest free cut group, unticking clears it, and each is one undo step.
    #[test]
    fn picker_cut_itself() {
        let mut app = app();
        app.state.session.project.get_mut().channels[0].kind = os_model::ChannelKind::AudioClip;
        let ch = app.state.session.project.channels[0].index;
        let it = |app: &App| entry(&pick_menu(&app.state.session, ch, 0.0, 0.0), "Chokes itself").clone();
        assert!(it(&app).enabled);
        assert_eq!(it(&app).mark, Mark::Check(false));
        let cmd = it(&app).cmd;
        run(&mut app, cmd);
        let m = &app.state.session.project.channels[0].misc;
        assert_eq!((m.cut, m.cut_by), (1, 1));
        assert_eq!(it(&app).mark, Mark::Check(true));
        let cmd = it(&app).cmd;
        run(&mut app, cmd);
        let m = &app.state.session.project.channels[0].misc;
        assert_eq!((m.cut, m.cut_by), (0, 0));
        crate::history_ui::undo(&mut app.state);
        assert_eq!(it(&app).mark, Mark::Check(true), "one undo step");
    }

    /// Edit sample... (Lemon Studio's design): greyed without a sample; with one, the sample goes into Tesla on the
    /// master track.
    #[test]
    fn picker_edit_sample_opens_tesla() {
        let mut app = app();
        app.state.session.plugins.effects = crate::plugins::builtin_effects();
        app.state.session.project.get_mut().channels[0].kind = os_model::ChannelKind::AudioClip;
        app.state.session.project.get_mut().channels[0].sample_path = None;
        let ch = app.state.session.project.channels[0].index;
        assert!(!entry(&pick_menu(&app.state.session, ch, 0.0, 0.0), "Edit sample...").enabled, "no sample");
        let dir = std::env::temp_dir().join(format!("ls_edit_sample_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Tone.wav");
        let tone = tesla::sample::Sample::from_channels(44100, vec![vec![0.25; 4410], vec![-0.25; 4410]], tesla::sample::Format::Int16);
        std::fs::write(&file, tesla::wav::write(&tone, tesla::wav::Depth::Own)).unwrap();
        app.state.session.project.get_mut().channels[0].sample_path = Some(file.to_string_lossy().into_owned());
        let it = entry(&pick_menu(&app.state.session, ch, 0.0, 0.0), "Edit sample...").clone();
        assert!(it.enabled);
        assert_eq!(run(&mut app, it.cmd).as_deref(), Some("Tone.wav is in the audio editor"));
        let Some(crate::mixer::FxReq::Create { track: 0, state: Some(st), .. }) = app.state.session.fx_requests.last().cloned() else {
            panic!("{:?}", app.state.session.fx_requests)
        };
        let saved = tesla::state::from_plugin_state(&st).unwrap();
        assert_eq!((saved.sample.frames(), saved.sample.rate), (4410, 44100));
        assert_eq!(std::path::PathBuf::from(&saved.path), file);
        assert_eq!(app.state.session.project.channels[0].sample_path.as_deref(), Some(file.to_string_lossy().as_ref()), "the channel keeps its sample");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A channel's plugin window menu: Piano roll, Delete..., Rename, color and icon..., Change color... and Random
    /// color are the rack's channel entries.
    #[test]
    fn channel_window_menu_entries() {
        use crate::app::Win;
        let mut app = app();
        let mut m = plugin_window_menu(1, false, 0.0, 0.0);
        fill_plugin_window_menu(&app.state, 1, &mut m);
        for label in ["Piano roll", "Delete...", "Rename, color and icon...", "Change color...", "Random color"] {
            assert!(entry(&m, label).enabled, "{label}");
        }
        // Every entry of the menu's channel part works now.
        assert_eq!(entry(&m, "Link all parameters...").cmd, Cmd::Remote(crate::remote::RCmd::LinkAll(1)));
        assert_eq!(entry(&m, "Save channel state as...").cmd, Cmd::ChannelState(crate::channel_states::CsCmd::Save(1)));
        assert_eq!(entry(&m, "Browse channel states").cmd, Cmd::ChannelState(crate::channel_states::CsCmd::Browse));
        assert_eq!(entry(&m, "Change icon...").children.len(), 1 + ICONS.len());
        run(&mut app, entry(&m, "Piano roll").cmd.clone());
        assert!(app.state.shown(Win::PianoRoll));
        assert_eq!(app.state.selected_channel, 1);
        let before = app.state.session.project.channels[1].color;
        run(&mut app, entry(&m, "Random color").cmd.clone());
        assert_ne!(app.state.session.project.channels[1].color, before);
        run(&mut app, entry(&m, "Rename, color and icon...").cmd.clone());
        assert!(app.state.pat_ui.name_box.is_some(), "the name box opens");
        app.state.pat_ui.name_box = None;
        run(&mut app, entry(&m, "Change color...").cmd.clone());
        assert!(app.state.pat_ui.name_box.as_ref().is_some_and(|b| b.palette), "with its palette");
        app.state.pat_ui.name_box = None;
        run(&mut app, entry(&m, "Delete...").cmd.clone());
        assert!(app.state.rack.pending_delete.is_some() || app.state.rack.delete_now.is_some(), "asks first");
    }

    /// An effect slot's window menu: Replace ▸, Delete... and Rename, color and icon... act on that slot, whichever
    /// mixer track is selected; the channel entries stay greyed.
    #[test]
    fn slot_window_menu_entries() {
        let mut app = app();
        app.state.session.plugins.effects = crate::plugins::builtin_effects();
        app.state.plugdb.rebuild(&app.state.session.plugins);
        let (t, k) = (3u16, 2u8);
        crate::edit::mixer::track_mut(&mut app.state.session, t).unwrap().slots[usize::from(k)] = Some(crate::plugins::new_slot("Test FX"));
        app.state.selected_mixer = 5;
        let key = crate::plugins::fx_key(t, k);
        let mut m = plugin_window_menu(key, false, 0.0, 0.0);
        fill_plugin_window_menu(&app.state, key, &mut m);
        // As in the original: no Piano roll and no Channel column.
        for label in ["Piano roll", "Save channel state as...", "Browse channel states", "Route to free mixer track"] {
            assert!(!m.items.iter().any(|i| i.label == label), "{label}");
        }
        assert!(!m.items.iter().any(|i| i.col));
        assert_eq!(entry(&m, "Link all parameters...").cmd, Cmd::Remote(crate::remote::RCmd::LinkAll(key)));
        // Change icon... ▸: the slot's icon, its window's title draws it.
        let star = entry(&m, "Change icon...").children.iter().find(|i| i.label == "Star").unwrap().cmd.clone();
        run(&mut app, star);
        assert_eq!(window_icon(&app.state.session.project, key), Some(crate::icons::Icon::Star));
        // Change color... ▸ and Random color: the slot's colour, on that slot.
        let change = entry(&m, "Change color...");
        assert!(change.enabled && change.children.len() > 1);
        let red = change.children.iter().find(|i| i.cmd != Cmd::Nothing && i.label != change.children[0].label).unwrap().cmd.clone();
        run(&mut app, red);
        let c = crate::mixer::slot_colors_of(&app.state.session.project).get(&(t, k)).copied();
        assert!(c.is_some(), "a colour on slot {k} of track {t}");
        run(&mut app, entry(&m, "Random color").cmd.clone());
        assert!(crate::mixer::slot_colors_of(&app.state.session.project).get(&(t, k)).is_some_and(|&r| Some(r) != c));
        app.state.selected_mixer = 5;
        // Replace ▸: the effects, into this slot.
        fn leaf(items: &[PItem]) -> Option<&PItem> {
            items.iter().find_map(|i| if i.children.is_empty() { matches!(i.cmd, Cmd::SlotWin(..)).then_some(i) } else { leaf(&i.children) })
        }
        let replace = entry(&m, "Replace");
        assert!(replace.enabled && !replace.children.is_empty());
        let Some(Cmd::SlotWin(3, inner)) = leaf(&replace.children).map(|i| i.cmd.clone()) else { panic!("an effect to pick") };
        assert!(matches!(*inner, Cmd::Plugin(crate::plugin_menu::PlugCmd::Effect { slot: Some(2), .. })), "{inner:?}");
        run(&mut app, entry(&m, "Rename, color and icon...").cmd.clone());
        assert_eq!(app.state.playlist.edit.as_ref().map(|e| e.target.clone()), Some(EditTarget::SlotName(t, k)));
        app.state.playlist.edit = None;
        run(&mut app, entry(&m, "Delete...").cmd.clone());
        assert!(crate::edit::mixer::track(&app.state.session, t).unwrap().slots[usize::from(k)].is_none(), "the slot is cleared");
        assert_eq!(app.state.selected_mixer, 5, "the selection stays");
        crate::history_ui::undo(&mut app.state);
        assert!(crate::edit::mixer::track(&app.state.session, t).unwrap().slots[usize::from(k)].is_some(), "one undo step");
    }

    /// Change icon... (Lemon Studio's design, ui/plugin-window.md "Change icon"): the picker's and the window menu's
    /// submenu set the channel's icon, ticked there; the picker item and the clips draw it, it follows the channel when
    /// rows move, None clears it.
    #[test]
    fn change_icon() {
        let mut app = app();
        app.state.session.control.settle(app.state.session.project.get_mut());
        app.state.session.project.get_mut().channels[0].kind = os_model::ChannelKind::AudioClip;
        let ch = app.state.session.project.channels[0].index;
        let menu = |app: &App| entry(&pick_menu(&app.state.session, ch, 0.0, 0.0), "Change icon...").clone();
        let m = menu(&app);
        assert!(m.enabled && m.children[0].label == "None" && m.children[0].mark == Mark::Check(true));
        let keys = m.children.iter().find(|i| i.label == "Keys").unwrap().cmd.clone();
        run(&mut app, keys);
        assert_eq!(window_icon(&app.state.session.project, 0), Some(crate::icons::Icon::PianoRoll));
        assert_eq!(menu(&app).children.iter().find(|i| i.label == "Keys").unwrap().mark, Mark::Check(true));
        // The window menu shows the same choice.
        let mut w = plugin_window_menu(0, false, 0.0, 0.0);
        fill_plugin_window_menu(&app.state, 0, &mut w);
        assert_eq!(entry(&w, "Change icon...").children.iter().find(|i| i.label == "Keys").unwrap().mark, Mark::Check(true));
        // It belongs to the channel, not the row.
        app.state.session.project.get_mut().channels.swap(0, 1);
        assert_eq!(window_icon(&app.state.session.project, 1), Some(crate::icons::Icon::PianoRoll));
        assert_eq!(window_icon(&app.state.session.project, 0), None);
        run(&mut app, Cmd::SetIcon(1, None));
        assert!(crate::playlist::icons(&app.state.session.project).is_empty());
    }

    /// The window menu's CPU entries (ui/plugin-window.md "CPU"): ticked from the plugin's switches, each flip one undo
    /// step, for a plugin channel and an effect slot (whose switches follow it when it moves); greyed for a sampler.
    #[test]
    fn window_menu_cpu_switches() {
        let mut app = app();
        let menu = |app: &App, key: usize| {
            let mut m = plugin_window_menu(key, false, 0.0, 0.0);
            fill_plugin_window_menu(&app.state, key, &mut m);
            m
        };
        app.state.session.control.settle(app.state.session.project.get_mut());
        app.state.session.project.get_mut().channels[1].kind = os_model::ChannelKind::Sampler;
        for label in ["Allow threaded processing", "Auto-bypass when silent"] {
            assert!(!entry(&menu(&app, 1), label).enabled, "{label}: a sampler hosts no plugin");
        }
        app.state.session.project.get_mut().channels[1].kind = os_model::ChannelKind::Plugin;
        let m = menu(&app, 1);
        assert_eq!(entry(&m, "Allow threaded processing").mark, Mark::Check(true));
        assert_eq!(entry(&m, "Auto-bypass when silent").mark, Mark::Check(false));
        run(&mut app, entry(&m, "Auto-bypass when silent").cmd.clone());
        let cpu = app.state.session.project.channels[1].misc.cpu;
        assert_eq!((cpu.threaded, cpu.smart_disable), (true, true));
        assert_eq!(entry(&menu(&app, 1), "Auto-bypass when silent").mark, Mark::Check(true));
        assert!(crate::history::edit_label(&app.state.session, false).to_lowercase().contains("auto-bypass when silent"), "the step's name");
        crate::history_ui::undo(&mut app.state);
        assert!(!app.state.session.project.channels[1].misc.cpu.smart_disable, "one undo step");

        let (t, k) = (3u16, 2u8);
        crate::edit::mixer::track_mut(&mut app.state.session, t).unwrap().slots[usize::from(k)] = Some(crate::plugins::new_slot("Test FX"));
        let key = crate::plugins::fx_key(t, k);
        let cmd = entry(&menu(&app, key), "Allow threaded processing").cmd.clone();
        run(&mut app, cmd);
        assert!(!crate::edit::mixer::track(&app.state.session, t).unwrap().slot_cpu[usize::from(k)].threaded);
        assert_eq!(entry(&menu(&app, key), "Allow threaded processing").mark, Mark::Check(false));
        app.state.selected_mixer = t;
        run(&mut app, Cmd::Mixer(crate::mixer::MCmd::SlotMove(k, 1)));
        let m = crate::edit::mixer::track(&app.state.session, t).unwrap();
        assert_eq!((m.slot_cpu[2].threaded, m.slot_cpu[3].threaded), (true, false), "the switches follow the plugin");
        crate::history_ui::undo(&mut app.state);
        crate::history_ui::undo(&mut app.state);
        assert!(crate::edit::mixer::track(&app.state.session, t).unwrap().slot_cpu.iter().all(|c| c.threaded));
    }
}
