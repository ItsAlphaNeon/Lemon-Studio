// Copyright (C) 2026 ItsAlphaNeon
// Copyright (C) 2026 thacer13
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Lemon Studio project data model: channels, patterns, playlist, mixer, automation.
//! Pure data, no I/O. Populated by `os-flp` and (later) edited by the UI and engine.
//!
//! Units are the project's own: positions and lengths in ticks (see [`Project::ppq`]),
//! levels as normalized `f64`s. File encodings live in `os-flp`, not here.

pub mod clip_lfo;
pub mod crossfade;
pub mod curve;

/// A stable identity for a channel, pattern, mixer track, arrangement, playlist clip or mixer slot's plugin: it stays
/// with the thing through moves, renumbering and the deletion of others, so commands can name it (the control plane,
/// `os-app`'s `control`). [`Id::NONE`] until the app assigns one; project files don't store ids, so an opened project
/// gets new ones.
///
/// An id is who a thing is, not what it holds: two things compare equal whatever their ids (`==` on a project, a
/// channel, a clip compares their contents, as it did before ids). Compare ids by their numbers (`id.0`).
#[derive(Debug, Clone, Copy, Default)]
pub struct Id(pub u32);

impl Id {
    /// Not assigned yet.
    pub const NONE: Id = Id(0);

    pub fn is_none(self) -> bool {
        self.0 == 0
    }
}

impl PartialEq for Id {
    fn eq(&self, _: &Id) -> bool {
        true
    }
}

impl Eq for Id {}

/// An RGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Rgb { r, g, b }
    }

    /// As a channel's colour is kept: no component under 0x14, as FL saves channel colours, so a colour set darker
    /// shows as it will come back.
    pub const fn for_channel(self) -> Rgb {
        const MIN: u8 = 0x14;
        Rgb { r: if self.r < MIN { MIN } else { self.r }, g: if self.g < MIN { MIN } else { self.g }, b: if self.b < MIN { MIN } else { self.b } }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Project {
    /// Version string of the program that saved the file, e.g. `26.1.7.5653`.
    pub saved_by: String,
    /// Ticks per quarter note.
    pub ppq: u16,
    /// Tempo in beats per minute.
    pub tempo: Option<f64>,
    pub info: ProjectInfo,
    /// 1-based number of the pattern selected in the UI.
    pub current_pattern: Option<u16>,
    pub channels: Vec<Channel>,
    pub patterns: Vec<Pattern>,
    pub mixer: Vec<MixerTrack>,
    pub arrangements: Vec<Arrangement>,
    /// Number (event 99 value) of the arrangement the playlist shows (spec: flp/events/playlist.md, event 100).
    pub current_arrangement: Option<u16>,
    /// Automation clip data, one per automation channel (spec: flp/events/automation.md).
    pub automations: Vec<Automation>,
    /// Main swing, 0..=128 (spec: flp/events/project-info.md, event 11); `None` = not in the file.
    pub swing: Option<u8>,
    /// Channel rack filter group names in file order (event 231); a channel's [`ChannelRack::group`] indexes it.
    /// FL files always end with "Unsorted", the group of channels in no user group.
    pub groups: Vec<String>,
    /// Current display filter (event 146): a group index, `None` = All.
    pub current_group: Option<u32>,
    /// The bar (events 17 and 18; spec: flp/engine-events.md "Project"): beats per bar and steps per beat, a step
    /// being a sixteenth. A time signature n/d is (n, 16 / d): 4/4 = (4, 4), 3/8 = (3, 2). `None` = not in the file
    /// (4, 4). See [`Project::bar`].
    pub bar: Option<(u16, u16)>,
    /// How the Project page shows the bar (event 35): `true` = "Set as time signature", `false` = "Set as time
    /// division". `None` = not in the file (a time signature).
    pub bar_as_signature: Option<bool>,
    /// "Play truncated notes in clips" (event 30; spec: audio/song-structure.md): on when the file has the event
    /// with 1, off when it has none (spec: flp/engine-events.md "Event 30").
    pub play_truncated: bool,
    /// Song or pattern mode as saved (event 9: 1 = song, 0 = pattern; spec: flp/engine-events.md "Project"). `None` =
    /// not in the file, which FL opens in song mode.
    pub song_mode: Option<bool>,
    /// Project settings Lemon Studio shows but does not play yet, as the file holds them (spec: flp/engine-events.md
    /// "Project"): panning law (event 23: 0 Circular, 2 Triangular), fast declick for cut groups (event 40),
    /// automatic crossfades (event 44). `None` = not in the file. Saving leaves their events as they are.
    pub panning_law: Option<u8>,
    pub fast_declick: Option<bool>,
    pub auto_crossfades: Option<bool>,
    /// Performance mode (event 31: 1 = on; spec: ui/performance-mode.md §5). `None` = not in the file (off).
    pub performance: Option<bool>,
    /// Playlist scroll, time zoom and track height (event 242). `None` = not in the file.
    pub playlist_view: Option<PlaylistView>,
    /// The piano roll's scale highlighting (event 243; spec: ui/piano-scale-highlighting.md §5). `None` = not in the
    /// file (Black notes).
    pub scale_highlight: Option<ScaleHighlight>,
    /// Main volume 0..=16000, 12800 = unity (mixer record id 0 at place 0x4000; spec: audio/mixer.md "Main volume").
    /// `None` = not in the file (12800).
    pub main_volume: Option<u16>,
    /// Main pitch in cents, -1200..=1200 (event 80; spec: audio/voice-levels.md). `None` = not in the file (0).
    pub main_pitch: Option<i16>,
    /// When the project was started and the time spent working on it (event 237; spec: flp/events/project-info.md).
    /// `None` = not in the file.
    pub work_time: Option<WorkTime>,
    /// "Show info on opening" (event 10; spec: flp/events/project-info.md): opening the project shows its Song info
    /// box. `None` = not in the file (off).
    pub show_info: Option<bool>,
    /// The project's data folder: the Project page's choice and the folder (events 167 and 202; spec:
    /// ui/data-folder.md §2). `None` = neither event in the file (Don't use a data folder).
    pub data_folder: Option<DataFolder>,
    /// The project's initial values, in file order (event 216; spec: ui/settings-choices.md "Advanced: Initialize
    /// controls automatically"): controls that take a value when the song starts.
    pub init_controls: Vec<InitControl>,
    /// Internal controller links, in file order (event 227 with 0x8000 and up in its first field; spec:
    /// flp/events/automation.md "Controller links"): a controller plugin's output driving a target.
    pub controller_links: Vec<ControllerLink>,
    /// Mixer options ▸ Plugin delay compensation ▸ Automatic unticked: the plugins' delays are not compensated, only
    /// the tracks' latency settings are (spec: audio/delay-compensation.md "Automatic"). Not in the FLP (where the
    /// original keeps it was not found): a `.lemon` file keeps it in its own events (os-app `lemon_state`).
    pub pdc_off: bool,
}

/// One internal controller link (spec: flp/events/automation.md "Controller links"): output `output` of the controller
/// plugin at `source` drives `target`. The record's 20 bytes are kept as read, so the fields not understood are written
/// back as they were.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControllerLink {
    pub bytes: [u8; ControllerLink::LEN],
    /// The link's mapping formula (event 230 right after the link, e.g. "1-Input"); `None` = the value as it is.
    pub formula: Option<String>,
}

impl ControllerLink {
    /// The record's size (event 227).
    pub const LEN: usize = 20;
    /// Bit set in the first field of every controller link (an automation clip's link has 0 there).
    pub const FLAG: u16 = 0x8000;

    /// A record read from event 227's bytes, if it is a controller link.
    pub fn from_bytes(b: &[u8]) -> Option<ControllerLink> {
        let bytes: [u8; Self::LEN] = b.get(..Self::LEN)?.try_into().ok()?;
        (u16::from_le_bytes([bytes[0], bytes[1]]) & Self::FLAG != 0).then_some(ControllerLink { bytes, formula: None })
    }

    /// A new link from output `output` of the controller at place `source` to `target`, with the fields the original
    /// writes for a plain link (bytes 12..15 = 8, 16..19 = 0x1D5).
    pub fn new(source: u16, output: u16, target: u32) -> ControllerLink {
        let mut bytes = [0u8; Self::LEN];
        bytes[0..2].copy_from_slice(&(Self::FLAG | (output & 0x7FFF)).to_le_bytes());
        bytes[2..4].copy_from_slice(&source.to_le_bytes());
        bytes[8..12].copy_from_slice(&target.to_le_bytes());
        bytes[12..16].copy_from_slice(&8u32.to_le_bytes());
        bytes[16..20].copy_from_slice(&0x1D5u32.to_le_bytes());
        ControllerLink { bytes, formula: None }
    }

    /// The link's Smoothing option (bit 0x02 of bytes 12..15).
    pub fn smoothing(&self) -> bool {
        self.bytes[12] & 0x02 != 0
    }

    /// The controller's output (the first field without its flag bit).
    pub fn output(&self) -> u16 {
        u16::from_le_bytes([self.bytes[0], self.bytes[1]]) & 0x7FFF
    }

    /// The controller's place: a mixer place (`0x7000 + track * 64 + slot`) or a rack channel's index.
    pub fn source(&self) -> u16 {
        u16::from_le_bytes([self.bytes[2], self.bytes[3]])
    }

    /// The controller's mixer track and slot, when it sits in a mixer slot (FL 24.2 places).
    pub fn source_slot(&self) -> Option<(u16, u8)> {
        let s = self.source();
        (0x7000..0x7000 + 128 * 64).contains(&s).then(|| ((s - 0x7000) / 64, ((s - 0x7000) % 64) as u8)).filter(|&(_, k)| k < 10)
    }

    /// The driven target, as an automation target id ([`target`]).
    pub fn target(&self) -> u32 {
        u32::from_le_bytes([self.bytes[8], self.bytes[9], self.bytes[10], self.bytes[11]])
    }

    pub fn set_target(&mut self, t: u32) {
        self.bytes[8..12].copy_from_slice(&t.to_le_bytes());
    }

    pub fn set_source(&mut self, place: u16) {
        self.bytes[2..4].copy_from_slice(&place.to_le_bytes());
    }
}

/// One of the project's initial values: a control and the value it takes when the song starts (spec:
/// ui/settings-choices.md "Advanced: Initialize controls automatically"). A 12-byte record of event 216, kept as read,
/// so a record whose meaning isn't known (a plugin parameter's) is written back as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InitControl {
    /// Bytes 0..3 of the record: 0 in every record seen.
    pub head: u32,
    /// The control (bytes 4..7), as an automation target ([`target`]): the setting's id in the low 16 bits, its place
    /// (a channel index, a mixer place or 0x4000 for the project) in the high 16.
    pub target: u32,
    /// The value (bytes 8..11), in the units the setting is stored in.
    pub value: i32,
}

impl InitControl {
    /// The record's size in event 216.
    pub const LEN: usize = 12;

    /// The project's main volume (stored 0..=16000), main swing (0..=128) and main pitch (cents) at the project's place
    /// (spec: flp/layouts.md "Parameter ids in an automation link").
    pub const MAIN_VOLUME: u32 = 0x4000_0000;
    pub const MAIN_SWING: u32 = target::MAIN_SWING;
    pub const MAIN_PITCH: u32 = target::MAIN_PITCH;

    /// A record read from event 216's bytes.
    pub fn from_bytes(b: &[u8; Self::LEN]) -> InitControl {
        let word = |o: usize| [b[o], b[o + 1], b[o + 2], b[o + 3]];
        InitControl { head: u32::from_le_bytes(word(0)), target: u32::from_le_bytes(word(4)), value: i32::from_le_bytes(word(8)) }
    }

    /// The record's 12 bytes.
    pub fn to_bytes(self) -> [u8; Self::LEN] {
        let mut b = [0; Self::LEN];
        b[0..4].copy_from_slice(&self.head.to_le_bytes());
        b[4..8].copy_from_slice(&self.target.to_le_bytes());
        b[8..12].copy_from_slice(&self.value.to_le_bytes());
        b
    }

    /// Control `t` at the automation value `v` (0..1), in the setting's stored units; `None` for a control whose stored
    /// units aren't known (plugin parameters, see [`InitControl::unit`]). The channel rack's controls keep their own
    /// units (spec: flp/engine-events.md "Event 216", "Channel rack records"): the main swing event 11's 0..128, a
    /// channel's mixer track the track number, its switch 1 = on.
    pub fn from_unit(t: u32, v: f64) -> Option<InitControl> {
        use target::Target;
        let v = v.clamp(0.0, 1.0);
        let value = match target::decode(t) {
            Target::MainSwing => f64::from(target::swing_of(v)),
            Target::MainPitch => f64::from(target::main_pitch_of(v)),
            Target::ChannelMixerTrack(_) => f64::from(target::mixer_track_of(v, u16::MAX)),
            Target::ChannelOn(_) => f64::from(u8::from(target::channel_on(v))),
            Target::ChannelVolume(_) | Target::ChannelPan(_) | Target::SlotMix(..) => 12800.0 * v,
            Target::ChannelPitch(_) => 9600.0 * v - 4800.0,
            Target::MixerVolume(_) | Target::MixerSend(..) => 16000.0 * v,
            Target::MixerPan(_) => 12800.0 * v - 6400.0,
            Target::MixerSeparation(_) => 128.0 * v - 64.0,
            Target::MixerEq(_, _, 0) => 3600.0 * v - 1800.0,
            Target::MixerEq(..) => 65536.0 * v,
            Target::SlotOn(..) => v.round_ties_even(),
            Target::Tempo => 10000.0 + 512000.0 * v,
            _ => return None,
        };
        Some(InitControl { head: 0, target: t, value: value.round() as i32 })
    }

    /// The value as an automation clip hands it on (0..1), for the settings whose stored units are known: the inverse
    /// of [`InitControl::from_unit`] (spec: audio/voice-levels.md "Values from automation", audio/mixer.md "Changes
    /// while the song plays", audio/timing.md "Tempo that changes"). Plugin parameters, a channel's other levels and
    /// the project's main volume give `None`.
    pub fn unit(&self) -> Option<f64> {
        use target::Target;
        let v = f64::from(self.value);
        let unit = match target::decode(self.target) {
            Target::MainSwing => v / 128.0,
            Target::MainPitch => (v + 1200.0) / 2400.0,
            Target::ChannelMixerTrack(_) => target::mixer_track_level(self.value.clamp(0, 500) as u16),
            Target::ChannelOn(_) => f64::from(u8::from(self.value != 0)),
            Target::ChannelVolume(_) | Target::ChannelPan(_) | Target::SlotMix(..) => v / 12800.0,
            Target::ChannelPitch(_) => (v + 4800.0) / 9600.0,
            Target::MixerVolume(_) | Target::MixerSend(..) => v / 16000.0,
            Target::MixerPan(_) => (v + 6400.0) / 12800.0,
            Target::MixerSeparation(_) => (v + 64.0) / 128.0,
            Target::MixerEq(_, _, 0) => (v + 1800.0) / 3600.0,
            Target::MixerEq(..) => v / 65536.0,
            Target::SlotOn(..) => f64::from(u8::from(self.value != 0)),
            Target::Tempo => (v - 10000.0) / 512000.0,
            _ => return None,
        };
        Some(unit.clamp(0.0, 1.0))
    }
}

/// Event 237: two doubles in days (spec: flp/events/project-info.md).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WorkTime {
    /// When the project was started: days since 1899-12-30 00:00, local time.
    pub started: f64,
    /// The time spent working on it, in days.
    pub spent: f64,
}

impl WorkTime {
    /// Days in a minute.
    pub const MINUTE: f64 = 1.0 / 1440.0;
}

impl Project {
    /// Default main volume (unity).
    pub const MAIN_VOLUME_DEFAULT: u16 = 12800;

    /// The bar of a project without events 17 and 18: four beats of four steps (4/4).
    pub const BAR_DEFAULT: (u16, u16) = (4, 4);

    /// The bar: beats per bar and steps per beat, each at least 1 ([`Project::bar`] when set).
    pub fn bar(&self) -> (u16, u16) {
        self.bar.map_or(Self::BAR_DEFAULT, |(b, s)| (b.max(1), s.max(1)))
    }

    /// Ticks in a bar: beats per bar × steps per beat sixteenths, `17 × 18 × PPQ / 4` (spec: audio/timing.md
    /// "Time signature"; `PPQ * 4 * numerator / denominator` for a time signature). Right in either mode, also for
    /// steps that make no signature (3 steps per beat).
    pub fn bar_ticks(&self) -> u32 {
        let (beats, steps) = self.bar();
        (u32::from(self.ppq.max(1)) * u32::from(beats) * u32::from(steps) / 4).max(1)
    }

    /// Ticks in a beat, the unit the tempo counts: steps per beat sixteenths, `18 × PPQ / 4` (a quarter in x/4, an
    /// eighth in 3/8, a half in 3/2).
    pub fn beat_ticks(&self) -> u32 {
        (u32::from(self.ppq.max(1)) * u32::from(self.bar().1) / 4).max(1)
    }

    /// The tempo the ticks run at, in quarter notes a minute, for a project at `tempo`: the tempo counts the bar's
    /// beats ([`Project::beat_ticks`]), so ticks run at `tempo × steps per beat / 4` quarters a minute (spec:
    /// audio/timing.md "The tempo counts the bar's beats"). Every conversion between ticks and time goes through it;
    /// with 4 steps per beat it is `tempo`.
    pub fn tick_tempo(&self, tempo: f64) -> f64 {
        tempo * f64::from(self.bar().1) / 4.0
    }

    /// The bar as a time signature (numerator, denominator = 16 / steps per beat), when the steps divide 16.
    pub fn signature(&self) -> Option<(u16, u16)> {
        let (beats, steps) = self.bar();
        (16 % steps == 0).then(|| (beats, 16 / steps))
    }

    /// Whether the Project page shows the bar as a time signature (event 35; unset = yes).
    pub fn bar_is_signature(&self) -> bool {
        self.bar_as_signature.unwrap_or(true)
    }

    /// Changes the timebase to `ppq` and every tick count of the project with it: note positions and lengths,
    /// pattern control points, explicit pattern lengths and pattern markers, playlist clip positions, lengths and
    /// pattern-clip offsets, time markers; the stored playlist view keeps showing the same bars. Automation clip data
    /// (beats) and audio clip offsets (milliseconds) stay (spec: ui/settings-choices.md "Project", flp/engine-events.md
    /// "The project settings, measured": FL rescales at once and asks nothing).
    pub fn set_ppq(&mut self, ppq: u16) {
        let (from, to) = (self.ppq.max(1), ppq.max(1));
        if from == to {
            self.ppq = to;
            return;
        }
        for p in &mut self.patterns {
            p.notes.iter_mut().for_each(|n| n.rescale(from, to));
            p.controls.iter_mut().for_each(|c| c.rescale(from, to));
            p.markers.iter_mut().for_each(|m| m.rescale(from, to));
            p.length = p.length.map(|l| rescale_length(l, from, to));
        }
        for a in &mut self.arrangements {
            a.clips.iter_mut().for_each(|c| c.rescale(from, to));
            a.markers.iter_mut().for_each(|m| m.rescale(from, to));
        }
        if let Some(v) = &mut self.playlist_view {
            let k = f64::from(to) / f64::from(from);
            v.set_left(v.left() * k);
            v.set_ticks_per_px(v.ticks_per_px() * k);
        }
        self.ppq = to;
    }
}

/// A tick position at timebase `from` as one at `to`. How FL rounds a ratio that is not whole (96 to 72) was not
/// measured (spec: ui/settings-choices.md "Project", Timebase): to the nearest tick, halves up.
pub fn rescale_tick(t: u32, from: u16, to: u16) -> u32 {
    let (from, to) = (u64::from(from.max(1)), u64::from(to.max(1)));
    ((u64::from(t) * to + from / 2) / from).min(u64::from(u32::MAX)) as u32
}

/// A length in ticks at timebase `from` as one at `to` ([`rescale_tick`]); a length that was not 0 stays at least 1.
pub fn rescale_length(t: u32, from: u16, to: u16) -> u32 {
    if t == 0 { 0 } else { rescale_tick(t, from, to).max(1) }
}

/// The playlist view a project stores: scroll, time zoom and track height (event 242, 28 bytes; spec:
/// flp/events/playlist.md "Playlist view"). Pixels are FL's at 100 % UI scale.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlaylistView {
    pub raw: [u8; 28],
}

impl PlaylistView {
    /// Largest track height code: rows are `16 + 2 × h` px, `h` = 0..=132.
    pub const HEIGHT_MAX: u32 = 132;
    /// The default track height code (48 px rows).
    pub const HEIGHT_DEFAULT: u32 = 16;

    /// The template's view at `ppq`: left edge 0, a 4-beat bar 60 px wide, default track height.
    pub fn new(ppq: u16) -> Self {
        let mut v = PlaylistView::default();
        v.set_ticks_per_px(f64::from(ppq) * 4.0 / 60.0);
        v.set_height(Self::HEIGHT_DEFAULT);
        v
    }

    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        b.try_into().ok().map(|raw| PlaylistView { raw })
    }

    /// Left edge of the view, ticks.
    pub fn left(&self) -> f64 {
        f64::from_le_bytes(self.raw[4..12].try_into().unwrap())
    }

    pub fn set_left(&mut self, ticks: f64) {
        self.raw[4..12].copy_from_slice(&ticks.to_le_bytes());
    }

    /// Time zoom, ticks per pixel.
    pub fn ticks_per_px(&self) -> f64 {
        f64::from_le_bytes(self.raw[12..20].try_into().unwrap())
    }

    pub fn set_ticks_per_px(&mut self, v: f64) {
        self.raw[12..20].copy_from_slice(&v.to_le_bytes());
    }

    /// Vertical scroll, pixels.
    pub fn scroll_y(&self) -> u32 {
        u32::from_le_bytes(self.raw[20..24].try_into().unwrap())
    }

    pub fn set_scroll_y(&mut self, px: u32) {
        self.raw[20..24].copy_from_slice(&px.to_le_bytes());
    }

    /// Track height code `h` (rows are `16 + 2 × h` px).
    pub fn height(&self) -> u32 {
        u32::from_le_bytes(self.raw[24..28].try_into().unwrap())
    }

    pub fn set_height(&mut self, h: u32) {
        self.raw[24..28].copy_from_slice(&h.min(Self::HEIGHT_MAX).to_le_bytes());
    }

    /// Track row pitch in pixels.
    pub fn row_px(&self) -> u32 {
        16 + 2 * self.height().min(Self::HEIGHT_MAX)
    }
}

/// Name of the group of channels that are in no user filter group (spec: flp/events/project-info.md).
pub const UNSORTED_GROUP: &str = "Unsorted";

impl Project {
    /// The index the file gives channels in no group: the "Unsorted" entry of [`Project::groups`], or one past the end
    /// when the list has none.
    pub fn unsorted_group(&self) -> u32 {
        self.groups.iter().position(|g| g == UNSORTED_GROUP).unwrap_or(self.groups.len()) as u32
    }
}

impl Project {
    /// Index into `arrangements` of the current arrangement (the first when unset or not found).
    pub fn arrangement_index(&self) -> usize {
        self.current_arrangement.and_then(|n| self.arrangements.iter().position(|a| a.number == n)).unwrap_or(0)
    }

    /// The arrangement the playlist shows and Song mode plays.
    pub fn arrangement(&self) -> Option<&Arrangement> {
        self.arrangements.get(self.arrangement_index())
    }

    pub fn arrangement_mut(&mut self) -> Option<&mut Arrangement> {
        let i = self.arrangement_index();
        self.arrangements.get_mut(i)
    }

    pub fn automation(&self, channel: u16) -> Option<&Automation> {
        self.automations.iter().find(|a| a.channel == channel)
    }

    pub fn automation_mut(&mut self, channel: u16) -> Option<&mut Automation> {
        self.automations.iter_mut().find(|a| a.channel == channel)
    }

    pub fn pattern(&self, number: u16) -> Option<&Pattern> {
        self.patterns.iter().find(|p| p.number == number)
    }

    /// Ticks in a bar of `num` / `den`: `PPQ * 4 * num / den` (spec: audio/timing.md, "Settings").
    pub fn bar_of(&self, num: u16, den: u16) -> u32 {
        (u32::from(self.ppq.max(1)) * 4 * u32::from(num.max(1)) / u32::from(den.max(1))).max(1)
    }

    /// Pattern `number`'s own bar grid (spec: audio/song-structure.md, "Time signatures and a pattern's length"): one
    /// region per time-signature marker of the pattern, `(start, bar, signature)`, the project's bar ([`Project::bar`])
    /// from 0 until the first one. A region starts a bar at its marker. Markers of the arrangements play no part.
    pub fn pattern_bars(&self, number: u16) -> Vec<(u32, u32, (u16, u16))> {
        self.marker_bars(self.pattern(number).map_or(&[][..], |p| &p.markers))
    }

    /// The bar grid of a list of time markers (a pattern's or an arrangement's): one region per time-signature marker,
    /// `(start, bar, signature)`, the project's bar from 0 until the first one. A region starts a bar at its marker.
    pub fn marker_bars(&self, markers: &[TimeMarker]) -> Vec<(u32, u32, (u16, u16))> {
        // A bar that makes no signature (3 steps per beat) keeps its beats.
        let sig = self.signature().unwrap_or((self.bar().0, 4));
        let mut regions = vec![(0, self.bar_ticks(), sig)];
        let mut marks: Vec<&TimeMarker> = markers.iter().filter(|m| m.kind == TimeMarker::SIGNATURE).collect();
        marks.sort_by_key(|m| m.position);
        for m in marks {
            let sig = (u16::from(m.numerator), u16::from(m.denominator));
            let region = (m.position, self.bar_of(sig.0, sig.1), sig);
            match regions.last_mut() {
                Some(last) if last.0 == m.position => *last = region,
                _ => regions.push(region),
            }
        }
        regions
    }

    /// The first bar line of pattern `number`'s own grid at or after `tick` (past 0: at least one bar).
    pub fn pattern_bar_end(&self, number: u16, tick: u32) -> u32 {
        let regions = self.pattern_bars(number);
        let t = tick.max(1);
        for (i, &(start, bar, _)) in regions.iter().enumerate() {
            let next = regions.get(i + 1).map(|r| r.0);
            if next.is_some_and(|n| t > n) {
                continue;
            }
            let line = start.saturating_add((t - start).div_ceil(bar).max(1).saturating_mul(bar));
            return next.map_or(line, |n| line.min(n));
        }
        t
    }

    /// Pattern `number`'s length in ticks (spec: audio/song-structure.md, "Pattern mode" and "Time signatures and a
    /// pattern's length"): the channel rack's explicit length wins (ui/channel-rack.md §7); otherwise the end of its
    /// last note (a length of 0 counting as 1) rounded up to the next bar line of the pattern's own grid, at least one
    /// bar. Notes ending exactly on a bar line make it that long.
    pub fn pattern_length(&self, number: u16) -> u32 {
        let p = self.pattern(number);
        if let Some(l) = p.and_then(|p| p.length).filter(|&l| l > 0) {
            return l;
        }
        let last = p.and_then(|p| p.notes.iter().map(|n| n.position.saturating_add(n.length.max(1))).max()).unwrap_or(0);
        self.pattern_bar_end(number, last)
    }

    /// Channel by its index (rack position).
    pub fn channel(&self, index: u16) -> Option<&Channel> {
        self.channels.iter().find(|c| c.index == index)
    }

    /// A new channel order: `order[new] = old` rack position. An old position left out deletes that channel (its
    /// notes, control points, loop lengths and clips go too); a repeated one is a clone (a copy without notes that
    /// keeps the source's [`ChannelRack::origin`]). Every channel reference is renumbered: notes, control points,
    /// loop lengths, automation clips and their channel targets (a deleted target leaves the clip unlinked),
    /// playlist clips, layer children (spec: flp/events/channels.md "Deleting, cloning and moving channels").
    pub fn reorder_channels(&mut self, order: &[usize]) {
        let n = self.channels.len();
        let mut map: Vec<Option<u16>> = vec![None; n];
        for (new, &old) in order.iter().enumerate() {
            if old < n && map[old].is_none() {
                map[old] = Some(new as u16);
            }
        }
        let m = |c: u16| map.get(usize::from(c)).copied().flatten();
        let old = std::mem::take(&mut self.channels);
        self.channels = order
            .iter()
            .filter_map(|&o| old.get(o).cloned())
            .enumerate()
            .map(|(new, mut c)| {
                c.index = new as u16;
                c.layer_children = c.layer_children.iter().filter_map(|&k| m(k)).collect();
                c
            })
            .collect();
        for p in &mut self.patterns {
            p.notes.retain_mut(|x| m(x.channel).map(|c| x.channel = c).is_some());
            // Only channel parameters (0 volume, 1 pan, 4 pitch, 7 switch, 8 mixer track) hold a channel; other targets
            // stay as read.
            p.controls.retain_mut(|x| {
                !matches!(x.param(), 0 | 1 | 4 | 7 | 8) || m(x.channel()).map(|c| *x = ControlPoint::new(x.position, c, x.param(), x.value)).is_some()
            });
            p.loops.retain_mut(|l| m(l.0).map(|c| l.0 = c).is_some());
        }
        // A clone of an automation channel copies its points (they live in the channel block), not its link.
        let clones: Vec<Automation> = order
            .iter()
            .enumerate()
            .filter(|&(new, &o)| map.get(o).copied().flatten() != Some(new as u16))
            .filter_map(|(new, &o)| {
                let a = self.automations.iter().find(|a| usize::from(a.channel) == o)?;
                Some(Automation { channel: new as u16, targets: Vec::new(), ..a.clone() })
            })
            .collect();
        self.automations.retain_mut(|a| {
            let Some(c) = m(a.channel) else { return false };
            a.channel = c;
            // Channel targets follow their channel; a deleted channel's targets go (the file loses those links).
            a.targets.retain_mut(|t| {
                if *t >> 16 >= 0x4000 {
                    return true;
                }
                m((*t >> 16) as u16).map(|c| *t = target::channel(c, *t as u16)).is_some()
            });
            true
        });
        self.automations.extend(clones);
        self.automations.sort_by_key(|a| a.channel);
        for arr in &mut self.arrangements {
            arr.clips.retain_mut(|c| match c.source {
                ClipSource::Channel(ch) => m(ch)
                    .map(|n| {
                        c.source = ClipSource::Channel(n);
                        // The stored record holds the item index too (bytes 6..8, spec: flp/events/playlist.md).
                        c.raw[6..8].copy_from_slice(&n.to_le_bytes());
                    })
                    .is_some(),
                ClipSource::Pattern(_) => true,
            });
        }
    }
}

/// A project's data folder as the file keeps it (spec: ui/data-folder.md §2, flp/events/project-info.md): a folder of
/// its own for its backups and the copies of the samples it uses. An event the file lacks reads as its default.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DataFolder {
    /// Event 167, the Project page's choice: [`DataFolder::NONE`], [`DataFolder::RELATIVE`] or
    /// [`DataFolder::SPECIFIED`].
    pub choice: u32,
    /// Event 202, the folder the choice resolves to, as the file holds it: with a trailing backslash, empty for none.
    /// It is not always the data folder: with [`DataFolder::RELATIVE`] that is the project file's own folder.
    pub folder: String,
}

impl DataFolder {
    /// Don't use a data folder.
    pub const NONE: u32 = 0;
    /// Store data relative to the project file.
    pub const RELATIVE: u32 = 1;
    /// Store data in the specified folder.
    pub const SPECIFIED: u32 = 2;
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectInfo {
    pub title: Option<String>,
    pub author: Option<String>,
    pub genre: Option<String>,
    /// Lines separated by `\n`.
    pub comments: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelKind {
    Sampler,
    Plugin,
    Layer,
    AudioClip,
    Automation,
    /// A type value not (yet) known.
    Other(u8),
}

impl ChannelKind {
    /// Sampler and audio-clip channels: both are sampler channels with a sample (an audio clip channel is a sampler
    /// with audio-clip defaults; spec: plugins/lemon-sampler.md §7).
    pub fn is_sampler(self) -> bool {
        matches!(self, ChannelKind::Sampler | ChannelKind::AudioClip)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Channel {
    /// The channel's stable identity ([`Id`]).
    pub id: Id,
    /// Position in the Channel rack, 0-based.
    pub index: u16,
    pub kind: ChannelKind,
    pub name: Option<String>,
    /// Generator plugin name for [`ChannelKind::Plugin`].
    pub plugin: Option<String>,
    /// The plugin's saved state as the project file stores it (event 213), for plugin channels. `None` = not known
    /// (the file's state is kept as it is). spec: flp/events/plugins.md
    pub plugin_state: Option<Vec<u8>>,
    /// `None` = default color.
    pub color: Option<Rgb>,
    pub enabled: bool,
    /// 0.0..=1.0 (0.78125 is the default).
    pub volume: f64,
    /// -1.0 (left) ..= 1.0 (right).
    pub pan: f64,
    pub pitch_cents: i32,
    /// Target mixer track.
    pub mixer_track: u16,
    pub sample_path: Option<String>,
    /// Child channel references of a [`ChannelKind::Layer`].
    pub layer_children: Vec<u16>,
    /// The five envelope records (event 218), indexed by [`Envelope::VOLUME`] and friends.
    pub envelopes: [Envelope; 5],
    /// Channel rack state saved with the channel.
    pub rack: ChannelRack,
    /// The plugin window's Misc tab settings (polyphony, cut groups, arpeggiator, echo, root note...).
    pub misc: ChannelMisc,
    /// Sound settings the engine reads that have no other place in the model (filter, sampler flags, declick,
    /// stretch).
    pub sound: ChannelSound,
    /// Lemon Studio's icon for the channel (by name), kept in `.lemon`; FL's own is [`ChannelRack::icon`].
    pub lemon_icon: Option<String>,
}

impl Channel {
    /// Takes the channel's sample out, as the Sampler window's file box X does in FL: no sample path (event 196), no
    /// loop points (event 251), and Resample off among the sampler flags; the other flags stay (spec:
    /// flp/events/channels.md "Loop points (event 251)", "Sampler flags (event 143)").
    pub fn clear_sample(&mut self) {
        self.sample_path = None;
        self.sound.loop_points = None;
        self.sound.sampler_flags = self.sound.sampler_flags.map(|f| f & !ChannelSound::RESAMPLE);
    }
}

/// A channel's filter, sampler and declick settings as stored (spec: flp/engine-events.md "A channel",
/// audio/channel-filter.md, audio/sampler.md, audio/declick.md, audio/audio-clips.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelSound {
    /// Filter cutoff (mod X) and resonance (mod Y), 0..=256; filter type 0..=7 (event 219, ints 3..5).
    pub cutoff: i32,
    pub resonance: i32,
    pub filter_type: i32,
    /// Sampler flags (event 143): `RESAMPLE`, `LOAD_REGIONS`, `LOAD_SLICES`, `USE_LOOP`, `KEEP_ON_DISK`. `None` = not
    /// in the file.
    pub sampler_flags: Option<u32>,
    /// Declick mode 0..=6 (event 215, byte 83; spec: audio/declick.md); 7 and up are invalid in FL.
    pub declick: u8,
    /// Stretch settings as stored (event 215, ints 24..27): time, pitch, multiplier, mode. The time is a single in
    /// 1/192 beat (FL 24.2 on), kept as its bits.
    pub stretch: [u32; 4],
    /// The sample's start and length, loop options and precomputed effects (saving writes them for sampler
    /// channels).
    pub fx: SampleFx,
    /// Loop start and end in sample frames (event 251); -1 / `i64::MAX` = the sample's own ends. `None` = not in the
    /// file (the whole sample).
    pub loop_points: Option<[i64; 2]>,
    /// Sample start offset, a share of the sample (event 215, double at byte 144), kept as its bits.
    pub start_offset_bits: u64,
}

impl ChannelSound {
    /// Sampler flags (event 143) values.
    pub const RESAMPLE: u32 = 1;
    pub const LOAD_REGIONS: u32 = 2;
    pub const LOAD_SLICES: u32 = 4;
    pub const USE_LOOP: u32 = 8;
    pub const KEEP_ON_DISK: u32 = 0x100;
    /// Flags of a channel without event 143 (FL's new sampler channel).
    pub const DEFAULT_FLAGS: u32 = Self::LOAD_REGIONS | Self::USE_LOOP;
    /// Flags of FL's audio clip channels (258, spec: audio/audio-clips.md): no Use loop points, so a clip plays a
    /// file's `smpl` loop through once.
    pub const AUDIO_CLIP_FLAGS: u32 = Self::LOAD_REGIONS | Self::KEEP_ON_DISK;

    /// The sample start offset (share of the sample).
    pub fn start_offset(&self) -> f64 {
        f64::from_bits(self.start_offset_bits)
    }
}

/// A sample channel's start, length, loop options and precomputed effects as stored, in the file's units (spec:
/// audio/precomputed-effects.md "Settings"). Saving writes it back for sampler channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleFx {
    /// Event 70: `FADE_STEREO`, `REVERSE`, `CLIP`, `SWAP`.
    pub flags: u16,
    /// Event 74, 0..256.
    pub boost: u16,
    /// Events 75 and 76, 0..1024.
    pub fade_out: u16,
    pub fade_in: u16,
    /// Event 85, 0..4096, centre 2048 (above: the left side is late).
    pub stereo_delay: u16,
    /// Event 86, 0..512, centre 256.
    pub pogo: u16,
    /// Event 69: the one-pole feedback, 0..256, centre 128.
    pub feedback: u16,
    /// Events 71 and 83: the low-pass, cutoff 1024 = open, resonance 0..640 (a larger stored value plays as 640).
    pub cutoff: u16,
    pub resonance: u16,
    /// Event 131: ring modulation mix (0..256) and frequency word.
    pub ring_mix: u16,
    pub ring_freq: u16,
    /// Event 139: reverb amount (0..256, 0 = off) and type (0 or 1).
    pub reverb: u16,
    pub reverb_type: u16,
    /// Event 20: a ping-pong loop.
    pub ping_pong: bool,
    /// Event 215 bytes 9, 80, 81.
    pub remove_dc: bool,
    pub normalize: bool,
    pub polarity: bool,
    /// Event 215 bytes 84..87: the crossfade in 1/2048 of the loop's length.
    pub crossfade: u32,
    /// Event 215 bytes 88..91: the trim threshold in 1/32768 of full scale, 0 = off.
    pub trim: u32,
    /// Event 215 bytes 128..135 and 136..143 (doubles, kept as their bits): the start as a fraction of the sample, the
    /// length as a fraction of what follows the start.
    pub start_bits: u64,
    pub length_bits: u64,
    /// Event 215 byte 156: the loop points follow a reversal.
    pub loop_follows_reverse: bool,
}

impl SampleFx {
    pub const FADE_STEREO: u16 = 1;
    pub const REVERSE: u16 = 2;
    pub const CLIP: u16 = 4;
    pub const SWAP: u16 = 256;

    /// The start, a fraction of the sample.
    pub fn start(&self) -> f64 {
        f64::from_bits(self.start_bits)
    }

    /// The length, a fraction of what follows the start.
    pub fn length(&self) -> f64 {
        f64::from_bits(self.length_bits)
    }
}

impl Default for SampleFx {
    /// What a new channel stores (spec: audio/precomputed-effects.md "Settings", the defaults).
    fn default() -> Self {
        SampleFx {
            flags: 0,
            boost: 0,
            fade_out: 0,
            fade_in: 0,
            stereo_delay: 2048,
            pogo: 256,
            feedback: 128,
            cutoff: 1024,
            resonance: 0,
            ring_mix: 0,
            ring_freq: 128,
            reverb: 0,
            reverb_type: 1,
            ping_pong: false,
            remove_dc: false,
            normalize: false,
            polarity: false,
            crossfade: 0,
            trim: 0,
            start_bits: 0f64.to_bits(),
            length_bits: 1f64.to_bits(),
            loop_follows_reverse: false,
        }
    }
}

/// Stretch methods as event 215 int 27 stores them (spec: audio/time-stretch.md "Fields").
pub mod stretch_mode {
    /// Plays faster or slower, pitch and length together.
    pub const RESAMPLE: i32 = 0;
    /// The realtime stretchers: the note and the channel pitch move the pitch, not the length.
    pub const STRETCH: i32 = -1;
    pub const STRETCH_PRO: i32 = -2;
    /// The stretchers that stretch the sample once before it plays.
    pub const E3_GENERIC: i32 = 1;
    pub const E3_MONO: i32 = 2;
    pub const SLICE_STRETCH: i32 = 3;
    pub const SLICE_MAP: i32 = 4;
    /// Plain playback when there is nothing to do, else e3 generic.
    pub const AUTO: i32 = 5;
    pub const E2_GENERIC: i32 = 6;
    pub const E2_TRANSIENT: i32 = 7;
    pub const E2_MONO: i32 = 8;
    pub const E2_SPEECH: i32 = 9;

    /// A realtime method (the voice stretches while it plays).
    pub fn realtime(mode: i32) -> bool {
        matches!(mode, STRETCH | STRETCH_PRO)
    }
}

/// How a sample channel's stretch settings play (spec: audio/time-stretch.md "How each method plays").
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stretching {
    /// The sample plays as it is.
    None,
    /// Resample: the sample plays `speed` times as fast, pitch and length together.
    Resample { speed: f64 },
    /// Stretched once before it plays to `factor` times its length, its pitch moved by `cents`; notes then play the
    /// result like any sample (the key and the channel pitch resample it).
    Whole { factor: f64, cents: f64 },
    /// Stretched while it plays to `factor` times its length; the stretch's `cents`, the key and the channel pitch move
    /// the pitch, never the length.
    Realtime { factor: f64, cents: f64 },
}

impl ChannelSound {
    /// The stretch multiplier `2^(stored / 10000)` (event 215 int 26), 1.0 when none; at single precision, as FL
    /// keeps it.
    pub fn stretch_multiplier(&self) -> f64 {
        f64::from(2f64.powf(f64::from(self.stretch[2] as i32) / 10000.0) as f32)
    }

    /// The stretch time in beats the sample is fitted to (event 215 int 24, a single in 1/192 beat), `None` when
    /// not set.
    pub fn stretch_time(&self) -> Option<f64> {
        let t = f32::from_bits(self.stretch[0]);
        (t.is_finite() && t >= 1.0).then(|| f64::from(t) / 192.0)
    }

    /// The stretch's own pitch shift in cents (event 215 int 25).
    pub fn stretch_cents(&self) -> f64 {
        f64::from(self.stretch[1] as i32)
    }

    /// The stretch method (event 215 int 27, `stretch_mode`).
    pub fn stretch_mode(&self) -> i32 {
        self.stretch[3] as i32
    }

    /// Stretches by resampling with multiplier `m` and no fitted time (the clip plays `m` times as long).
    pub fn set_stretch_multiplier(&mut self, m: f64) {
        self.stretch[0] = 0;
        self.stretch[2] = (m.log2() * 10000.0).round() as i32 as u32;
        self.stretch[3] = 0;
    }

    /// Fits the sample to `beats` with the multiplier back at 1, the method and pitch kept: what resizing an audio
    /// clip in the playlist's stretch mode does (spec: ui/playlist.md §9b).
    pub fn set_stretch_time(&mut self, beats: f64) {
        self.stretch[0] = ((beats * 192.0) as f32).max(1.0).to_bits();
        self.stretch[2] = 0;
    }

    /// How many times its own length a sample of `duration` seconds lasts once stretched at `bpm` (the tempo the ticks
    /// run at, [`Project::tick_tempo`]: the stretch time counts quarter notes), in any method: the stretch time (or the
    /// sample's length when none) times the multiplier.
    pub fn stretch_factor(&self, duration: f64, bpm: f64) -> f64 {
        let m = self.stretch_multiplier();
        match self.stretch_time() {
            Some(beats) if duration > 0.0 => beats * 60.0 / bpm.max(1.0) * m / duration,
            _ => m,
        }
    }

    /// Whether the channel's pitch still moves the sample: not when a stretch time fits it, except in the realtime
    /// methods (spec: audio/time-stretch.md "Channel pitch").
    pub fn channel_pitch_applies(&self) -> bool {
        self.stretch_time().is_none() || stretch_mode::realtime(self.stretch_mode())
    }

    /// How a sample of `duration` seconds plays at `bpm` with these stretch settings.
    pub fn stretching(&self, duration: f64, bpm: f64) -> Stretching {
        if self.stretch == [0; 4] {
            return Stretching::None;
        }
        let factor = self.stretch_factor(duration, bpm);
        let cents = self.stretch_cents();
        let idle = (factor - 1.0).abs() < 1e-4 && cents == 0.0;
        match self.stretch_mode() {
            stretch_mode::RESAMPLE if (factor - 1.0).abs() < 1e-9 => Stretching::None,
            stretch_mode::RESAMPLE => Stretching::Resample { speed: 1.0 / factor },
            m if stretch_mode::realtime(m) => Stretching::Realtime { factor, cents },
            // Auto, the methods that stretch the sample first, and any value not known: nothing to do is plain playback.
            _ if idle => Stretching::None,
            _ => Stretching::Whole { factor, cents },
        }
    }
}

impl Default for ChannelSound {
    /// A new channel: filter open, no flags read, declick mode 0, not stretched.
    fn default() -> Self {
        ChannelSound {
            cutoff: 256,
            resonance: 0,
            filter_type: 0,
            sampler_flags: None,
            declick: 0,
            stretch: [0; 4],
            fx: SampleFx::default(),
            loop_points: None,
            start_offset_bits: 0,
        }
    }
}

/// A channel's Misc tab settings (spec: ui/plugin-window.md "Misc tab"; storage: flp/events/channels.md "Misc
/// settings"). Knobs are 0.0..=1.0; bipolar knobs (levels, tracking, echo pan / mod / pitch) are -1.0..=1.0 with 0
/// = centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChannelMisc {
    /// Levels adjustment: panning, volume, Mod X, Mod Y (bipolar).
    pub levels: [f32; 4],
    /// Maximum polyphony; 0 = unlimited.
    pub max_poly: u32,
    /// Slide time knob: the stored slide time / 1024 (spec: audio/note-rules.md).
    pub slide: f32,
    /// Portamento: every new note slides from the previous one.
    pub porta: bool,
    /// Mono: one voice at a time.
    pub mono: bool,
    /// Note gate, time shift and swing knobs (gate 1.0 = off).
    pub gate: f32,
    pub shift: f32,
    pub swing: f32,
    /// Truncate swing notes: a swung note keeps its end, so it gets shorter (channel event 48; the rule is Lemon
    /// Studio's design, spec: audio/swing.md "Truncate swing notes").
    pub truncate_swing: bool,
    /// Full portamento. Not saved: where the file keeps it is an open question (OpenStudio-specs REQUESTS.md #5).
    pub full_porta: bool,
    /// Tracking by volume (0) and by key (1) (spec: audio/channel-misc.md "Tracking").
    pub tracking: [Tracking; 2],
    /// Cut group this channel cuts, and the group that cuts it; 0 = none.
    pub cut: u32,
    pub cut_by: u32,
    pub arp: Arpeggio,
    pub echo: Echo,
    /// Root note (MIDI key, 60 = C5).
    pub root: u8,
    /// Follows the main (project) pitch.
    pub main_pitch: bool,
    /// Adds the root note to played keys.
    pub add_key: bool,
    /// Fine tuning, cents (-100..=100).
    pub fine: i32,
    /// Key zone: lowest and highest key that play (event 215 ints at bytes 68 and 72); 0 and 256 = no zone.
    pub key_range: [i32; 2],
    /// How a layer channel hands its notes to its children (stored with every channel; only a layer uses it).
    pub layer: LayerSettings,
    /// The pitch knob's range, semitones either way (1..=48; the plugin window's RANGE box). Not saved: where the file
    /// keeps it is not mapped yet (flp/events/channels.md).
    pub pitch_range: u8,
    /// The channel plugin's CPU switches (its window menu's CPU entries).
    pub cpu: PluginCpu,
}

/// A hosted plugin's CPU switches, its window menu's Allow threaded processing (on for a new plugin) and Smart disable
/// (off), as event 212 stores them (flags 0x40 and 0x20; spec: flp/events/plugins.md §3, ui/plugin-window.md "CPU").
/// Saved with the plugin. The engine passes a silent mixer slot by when its Smart disable is on (spec:
/// audio/auto-bypass.md); what is heard is the same either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginCpu {
    pub threaded: bool,
    pub smart_disable: bool,
}

impl Default for PluginCpu {
    fn default() -> Self {
        PluginCpu { threaded: true, smart_disable: false }
    }
}

/// A layer channel's settings besides its children (spec: audio/note-rules.md "Settings", "Layer channels").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LayerSettings {
    /// Event 144: [`LayerSettings::RANDOM`], [`LayerSettings::CROSSFADE`], [`LayerSettings::IN_TURN`].
    pub flags: u32,
    /// Crossfade position, 0..=256 (event 215, int at byte 76).
    pub crossfade: i32,
}

impl LayerSettings {
    /// One child per note, drawn at random.
    pub const RANDOM: u32 = 1;
    /// The children's volumes follow the crossfade position.
    pub const CROSSFADE: u32 = 2;
    /// One child per note, in turn.
    pub const IN_TURN: u32 = 4;
}

impl Default for ChannelMisc {
    /// A new channel's settings.
    fn default() -> Self {
        ChannelMisc {
            levels: [0.0; 4],
            max_poly: 0,
            slide: 500.0 / 1024.0,
            porta: false,
            mono: false,
            gate: 1.0,
            shift: 0.0,
            swing: 1.0,
            truncate_swing: false,
            full_porta: true,
            tracking: [Tracking { mid: 100, ..Tracking::default() }, Tracking::default()],
            cut: 0,
            cut_by: 0,
            arp: Arpeggio::default(),
            echo: Echo::default(),
            root: 60,
            main_pitch: true,
            add_key: false,
            fine: 0,
            key_range: [0, 256],
            layer: LayerSettings::default(),
            pitch_range: 2,
            cpu: PluginCpu::default(),
        }
    }
}

/// One tracking page of the Misc tab (by volume or by key; spec: audio/channel-misc.md "Settings").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tracking {
    /// Middle point: the mid volume (100 for a new channel) or the mid key (60).
    pub mid: u8,
    /// To panning, Mod X, Mod Y (bipolar; 1.0 = a stored amount of 256).
    pub pan: f32,
    pub mod_x: f32,
    pub mod_y: f32,
}

impl Default for Tracking {
    fn default() -> Self {
        Tracking { mid: 60, pan: 0.0, mod_x: 0.0, mod_y: 0.0 }
    }
}

/// The Misc tab's arpeggiator (spec: audio/channel-misc.md "Settings", "Arpeggiator").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arpeggio {
    /// 0 off, 1 up, 2 down, 3 up-down (bounce), 4 up-down (sticky), 5 random.
    pub direction: u8,
    /// Time knob: the stored time 450..=1447 as 0..=1; 1.0 (1447) = hold.
    pub time: f32,
    /// Gate knob: the stored gate 0..=48 as 0..=1; 1.0 = the whole step.
    pub gate: f32,
    /// Range in octaves, 0..=6; 0 puts every chord note an octave above the one before.
    pub range: u32,
    /// How often the whole chord plays inside each octave, 1..=6.
    pub repeat: u32,
    pub slide: bool,
    /// -1 = the held notes, 0 = the note alone, k >= 1 = entry k of the chords file.
    pub chord: i32,
}

impl Arpeggio {
    /// The time knob of a new channel (stored 1024, one step).
    pub const TIME_DEFAULT: f32 = (1024.0 - 450.0) / 997.0;
}

impl Default for Arpeggio {
    fn default() -> Self {
        Arpeggio { direction: 0, time: Arpeggio::TIME_DEFAULT, gate: 1.0, range: 1, repeat: 1, slide: false, chord: -1 }
    }
}

/// The Misc tab's echo delay (spec: audio/channel-misc.md "Settings", "Echo delay").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Echo {
    /// Feed knob: the stored feed 0..=25600 as 0..=1 (0.5 = 100 %, 0 = no echo).
    pub feed: f32,
    /// Time knob: the stored time 0..=384 as 0..=1 (48 = one step).
    pub time: f32,
    /// Pan step (bipolar; 1.0 = a stored 19200), Mod X and Mod Y moves (bipolar; 0 = the value stays) and pitch step
    /// (bipolar; 1.0 = 1200 cents) of each echo.
    pub pan: f32,
    pub mod_x: f32,
    pub mod_y: f32,
    pub pitch: f32,
    /// Number of echoes.
    pub echoes: u32,
    pub ping_pong: bool,
    pub fat: bool,
}

impl Echo {
    /// The time knob of a new channel (stored 144, three steps).
    pub const TIME_DEFAULT: f32 = 144.0 / 384.0;
}

impl Default for Echo {
    fn default() -> Self {
        Echo { feed: 0.0, time: Echo::TIME_DEFAULT, pan: 0.0, mod_x: 0.0, mod_y: 0.0, pitch: 0.0, echoes: 4, ping_pong: false, fat: false }
    }
}

/// Channel rack settings of one channel (spec: flp/events/channels.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChannelRack {
    /// Index of the file block this channel was loaded from (`None` = created in Lemon Studio). A clone keeps its
    /// source's origin, so the writer copies the source block (spec: channels.md "Deleting, cloning and moving").
    pub origin: Option<u16>,
    /// Lock active/mute state (event 32).
    pub locked: bool,
    /// Zipped row (event 15).
    pub zipped: bool,
    /// Filter group: an index into [`Project::groups`] (event 145); `None` in no group, which the file writes as the
    /// "Unsorted" entry's index ([`Project::unsorted_group`]).
    pub group: Option<u32>,
    /// The colour event 128 holds, whether or not it is a custom colour: the playlist draws audio and automation
    /// clips with it (spec: ui/playlist.md §2, "Channel-colour rule"). Display only; saving writes `Channel::color`.
    pub stored_color: Option<Rgb>,
    /// The icon number event 155 holds, 0 = none (spec: flp/events/channels.md, flp/events/mixer.md "Icon numbers").
    /// Read only: saving keeps the file's own event.
    pub icon: u32,
}

/// One channel envelope record, values as stored (spec: audio/channel-envelopes.md). Times are knob
/// values (100 = none), `sustain` is 0..=128, tensions are -128..=128.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Envelope {
    pub enabled: bool,
    pub delay: i32,
    pub attack: i32,
    pub hold: i32,
    pub decay: i32,
    pub sustain: i32,
    pub release: i32,
    /// Pitch record: cents. Cutoff record: -128..=128.
    pub amount: i32,
    pub attack_tension: i32,
    pub decay_tension: i32,
    pub release_tension: i32,
    /// Flags (int 0): 1 = envelope times follow the tempo, 2 = LFO times follow the tempo, 4 = the envelope's
    /// value is 1 while it is off (spec: audio/envelopes-and-lfos.md).
    pub flags: i32,
    /// The record's LFO (ints 9..13): delay, attack and speed are time knobs, amount -128..=128, shape 0 sine /
    /// 1 triangle / 2 square.
    pub lfo_delay: i32,
    pub lfo_attack: i32,
    pub lfo_amount: i32,
    pub lfo_speed: i32,
    pub lfo_shape: i32,
}

impl Envelope {
    /// Record indices.
    pub const PAN: usize = 0;
    pub const VOLUME: usize = 1;
    pub const CUTOFF: usize = 2;
    pub const RESONANCE: usize = 3;
    pub const PITCH: usize = 4;

    /// The record's 17 ints in stored order (spec: audio/channel-envelopes.md): flags, on (−1) / off (0), delay,
    /// attack, hold, decay, sustain, release, amount, the LFO's delay, attack, amount, speed and shape, then the
    /// attack, decay and release tensions.
    pub fn fields(&self) -> [i32; 17] {
        [
            self.flags,
            // FL writes -1 for an envelope that is on (spec: audio/envelopes-and-lfos.md).
            -i32::from(self.enabled),
            self.delay,
            self.attack,
            self.hold,
            self.decay,
            self.sustain,
            self.release,
            self.amount,
            self.lfo_delay,
            self.lfo_attack,
            self.lfo_amount,
            self.lfo_speed,
            self.lfo_shape,
            self.attack_tension,
            self.decay_tension,
            self.release_tension,
        ]
    }
}

impl Default for Envelope {
    /// A fresh channel's record: off, with the default knob positions.
    fn default() -> Self {
        Envelope {
            enabled: false,
            delay: 100,
            attack: 20000,
            hold: 20000,
            decay: 30000,
            sustain: 50,
            release: 20000,
            amount: 0,
            attack_tension: 0,
            decay_tension: 0,
            release_tension: 0,
            flags: 0,
            lfo_delay: 100,
            lfo_attack: 20000,
            lfo_amount: 0,
            lfo_speed: 32950,
            lfo_shape: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pattern {
    /// The pattern's stable identity ([`Id`]).
    pub id: Id,
    /// 1-based.
    pub number: u16,
    pub name: Option<String>,
    /// `None` = default color.
    pub color: Option<Rgb>,
    /// Sorted by position.
    pub notes: Vec<Note>,
    /// Channel control points drawn in the piano roll's event panel, ordered by position
    /// (spec: flp/events/patterns.md, "Control points").
    pub controls: Vec<ControlPoint>,
    /// Length set in the channel rack's pattern length box, in ticks; `None` = Auto (whole bars past the last
    /// note). Stored as metadata event 164 plus a "Length" marker (spec: flp/events/patterns.md).
    pub length: Option<u32>,
    /// Per-channel loop points `(channel, value)` in channel order (events 160/161 after the notes), as FL 24.1.1 writes
    /// them: a length in steps, 0 = no loop, or [`Pattern::LOOP_STEP`], [`Pattern::LOOP_BEAT`], [`Pattern::LOOP_BAR`]
    /// (Advanced looping's units; Bar is also what "Loop all channels" writes for a channel that loops).
    pub loops: Vec<(u16, u32)>,
    /// Loop mode on, with its type: event 162 after event 26 = 1 in the metadata block, 1 = Loop step channels, 2 = Loop
    /// all channels, 3 = Advanced looping. FL 24.1.1 writes them while loop mode is on (spec: flp/events/patterns.md
    /// "Loop settings on FL 24.1.1"; what FL 26 writes is REQUESTS #15). `None` = loop mode off.
    pub loop_mode: Option<u32>,
    /// The pattern's own time markers (piano-roll Alt+T markers, time signatures, kinds kept as read), sorted by
    /// position; the "Length" marker is not among them (it follows `length`). Metadata marker groups (spec:
    /// flp/events/patterns.md, metadata block).
    pub markers: Vec<TimeMarker>,
}

impl Pattern {
    /// Loop points of [`Pattern::loops`]: Advanced looping's Step, Beat and Bar (−1, −2, −3).
    pub const LOOP_STEP: u32 = 0xFFFF_FFFF;
    pub const LOOP_BEAT: u32 = 0xFFFF_FFFE;
    pub const LOOP_BAR: u32 = 0xFFFF_FFFD;
    /// What "Loop all channels" writes for a channel that loops: Bar.
    pub const LOOP_FOLLOW: u32 = Self::LOOP_BAR;
}

/// One point of a pattern's channel control lane (event 223 record). `kind` is
/// `channel << 16 | parameter`; only [`ControlPoint::VOLUME`], [`ControlPoint::PAN`] and
/// [`ControlPoint::PITCH`] are edited, other targets are kept as read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlPoint {
    pub position: u32,
    pub kind: u32,
    /// Volume and pan 0..=12800 (pan centre 6400); pitch in signed cents.
    pub value: i32,
    /// Who it is: given by the session (`os_session::control::ids`), not saved; `==` ignores it.
    pub id: Id,
}

impl ControlPoint {
    pub const VOLUME: u16 = 0;
    pub const PAN: u16 = 1;
    pub const PITCH: u16 = 4;

    pub fn new(position: u32, channel: u16, param: u16, value: i32) -> Self {
        ControlPoint { position, kind: u32::from(channel) << 16 | u32::from(param), value, id: Id::NONE }
    }

    pub fn channel(&self) -> u16 {
        (self.kind >> 16) as u16
    }

    pub fn param(&self) -> u16 {
        self.kind as u16
    }

    /// The point at timebase `to` instead of `from` ([`Project::set_ppq`]).
    pub fn rescale(&mut self, from: u16, to: u16) {
        self.position = rescale_tick(self.position, from, to);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Note {
    pub position: u32,
    /// 0 for a plain step.
    pub length: u32,
    pub channel: u16,
    /// MIDI-style key; 60 = C5.
    pub key: u16,
    /// 120 = centered.
    pub fine_pitch: u8,
    pub release: u8,
    /// 64 = centered.
    pub pan: u8,
    pub velocity: u8,
    pub mod_x: u8,
    pub mod_y: u8,
    /// Record flags (patterns.md: 0x4000 always, 0x0008 = slide); kept as read.
    pub flags: u16,
    /// Byte 19: colour group in the low nibble, `MUTED` bit; other bits kept as read.
    pub group: u8,
    /// Unknown record bytes 14–15, kept as read.
    pub unk14: u16,
    /// Note repeat index 0..=14 (byte 17; 0 = off; spec: flp/events/patterns.md).
    pub repeat: u8,
    /// Who it is: given by the session (`os_session::control::ids`), not saved; `==` ignores it.
    pub id: Id,
}

impl Note {
    /// Byte-19 bit of a muted note (spec: flp/events/patterns.md, note flags).
    pub const MUTED: u8 = 0x20;

    pub fn muted(&self) -> bool {
        self.group & Self::MUTED != 0
    }

    /// Flag of a slide note (spec: flp/events/patterns.md, note flags).
    pub const SLIDE: u16 = 0x0008;

    /// A slide note: it makes no sound and glides the channel's sounding voices (spec: audio/song-structure.md
    /// "Slide notes").
    pub fn slide(&self) -> bool {
        self.flags & Self::SLIDE != 0
    }

    /// The note's colour group, 0..=15 (the low nibble of byte 19).
    pub fn colour(&self) -> u8 {
        self.group & 0x0F
    }

    /// Byte-19 value of a note's own portamento switch (spec: audio/note-rules.md, "A note's own portamento switch").
    pub const PORTA: u8 = 0x10;

    /// The note's own portamento switch: it inverts the channel's portamento for this note (spec: as above).
    pub fn porta(&self) -> bool {
        self.group & Self::PORTA != 0
    }

    pub fn set_slide(&mut self, on: bool) {
        if on {
            self.flags |= Self::SLIDE;
        } else {
            self.flags &= !Self::SLIDE;
        }
    }

    pub fn set_porta(&mut self, on: bool) {
        if on {
            self.group |= Self::PORTA;
        } else {
            self.group &= !Self::PORTA;
        }
    }

    /// Highest repeat index (spec: flp/events/patterns.md, note repeat table).
    pub const MAX_REPEAT: u8 = 14;

    /// Spacing of the repeat in ticks at `ppq`, `None` when the note doesn't repeat. The table is the
    /// interval of each repeat name at PPQ 96 (derived from the names; the audible spacing is unverified).
    pub fn repeat_ticks(&self, ppq: u16) -> Option<u32> {
        const AT_96: [u32; 15] = [0, 96, 72, 64, 48, 36, 32, 24, 18, 16, 12, 9, 8, 6, 4];
        let base = *AT_96.get(usize::from(self.repeat))?;
        (base > 0).then(|| (base * u32::from(ppq) / 96).max(1))
    }

    pub fn set_muted(&mut self, on: bool) {
        if on {
            self.group |= Self::MUTED;
        } else {
            self.group &= !Self::MUTED;
        }
    }

    /// The note at timebase `to` instead of `from` ([`Project::set_ppq`]): position and length.
    pub fn rescale(&mut self, from: u16, to: u16) {
        self.position = rescale_tick(self.position, from, to);
        self.length = rescale_length(self.length, from, to);
    }

    /// A step-sequencer step with default parameters.
    pub fn step(channel: u16, position: u32) -> Self {
        Note { id: Id::NONE,
            position,
            length: 0,
            channel,
            key: 60,
            fine_pitch: 120,
            release: 64,
            pan: 64,
            velocity: 100,
            mod_x: 128,
            mod_y: 128,
            flags: 0x4000,
            group: 0,
            unk14: 0,
            repeat: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MixerTrack {
    /// The track's stable identity ([`Id`]).
    pub id: Id,
    /// 0 = Master.
    pub index: u16,
    pub name: Option<String>,
    pub color: Option<Rgb>,
    pub enabled: bool,
    /// Effects by slot (0..10); `None` = empty slot.
    pub slots: [Option<SlotPlugin>; 10],
    /// Destination tracks this track sends to.
    pub routes: Vec<u16>,
    /// Explicit send levels `(destination, level 0..=1)`; routes without an entry send at unity
    /// (0.8). A level of 0 is a sidechain-only route: no audio reaches the destination's mix.
    pub send_levels: Vec<(u16, f64)>,
    /// 0.0..=1.0 fader position; 0.8 = unity (the default).
    pub volume: Option<f64>,
    /// -1.0 ..= 1.0.
    pub pan: Option<f64>,
    /// -1.0 ..= 1.0 (stored / 64): above 0 merges toward mono (fully at 1), below 0 widens (spec: audio/mixer.md).
    pub stereo_separation: Option<f64>,
    /// Reverse polarity and swap left / right buttons (event 236 flags 0x01 / 0x02; spec: audio/mixer.md, ui/mixer.md §4).
    pub polarity: bool,
    pub swap: bool,
    /// The track's "effects enabled" switch (event 236 flag 0x04): when off no slot runs.
    pub slots_enabled: bool,
    /// The track menu's Separator (event 236 flag 0x0400: a gap before the strip; tracks from one separator to the
    /// next form a group), Dock to (flags 0x00C0: `DOCK_LEFT`, `DOCK_MIDDLE`, `DOCK_RIGHT`) and Allow threaded
    /// processing (flag 0x0010 clear). Separator and docking only change where the strip is drawn; a track without
    /// threading renders on the rendering thread (spec: ui/mixer.md §6.1, audio/multicore.md §5).
    pub separator: bool,
    pub dock: u8,
    pub threaded: bool,
    /// The mute lock (the LED's Shift+click, event 236 flag 0x0800): solo and unsolo leave the track on or muted as it
    /// is (spec: ui/mixer-selection.md §4).
    pub mute_lock: bool,
    /// Per slot: enabled (the slot LED) and mix level 0..=1 (spec: ui/mixer.md §7).
    pub slot_on: [bool; 10],
    pub slot_mix: [f64; 10],
    /// The three-band equaliser as stored, per band `[gain, frequency, width]`: gain -1800..=1800 in 0.01 dB,
    /// frequency and width 0..=65536 (spec: audio/mixer.md "Equaliser"). Band 1 low shelf, 2 peaking, 3 high shelf.
    pub eq: [[i32; 3]; 3],
    /// The track's output and input latency settings in milliseconds, either sign, 0 = none (event 236; spec:
    /// flp/layouts.md "A mixer track's record", audio/delay-compensation.md "Settings").
    pub latency_out: f32,
    pub latency_in: f32,
    /// The track latency menu's Delay audio output (event 236 flag 0x4000 clear; on by default): the track's direct
    /// output to a device pair is delayed to line up with the master (spec: flp/layouts.md "A mixer track's record",
    /// audio/track-io.md §2.6).
    pub delay_output: bool,
    /// The input latency menu's Adjust position of recorded audio (event 236 flag 0x8000 clear; on by default): a take
    /// is also moved earlier by the delay of the plugins on its recording path (spec: audio/track-io.md §2.5, §2.6).
    pub adjust_recorded: bool,
    /// The track's icon (event 95) as the file numbers it; `None` = no icon (spec: flp/events/mixer.md "Track blocks",
    /// flp/engine-events.md "The mixer"). It stays with its track; Lemon Studio does not draw it.
    pub icon: Option<u16>,
    /// The audio device input the track takes and the output pair it plays on directly, as stored (events 154 / 147):
    /// -1 = none, else the entry's place in the input menu (stereo pairs, then single inputs) or the output pair (spec:
    /// audio/track-io.md §1.6, §2.1). New tracks: none; the master: pair 0.
    pub audio_in: i32,
    pub audio_out: i32,
    /// What disk recording takes (event 165: 0 External input only .. 5 Post track, `REC_POST_EQ` new) and when the
    /// input is heard (event 166: `MONITOR_OFF`, `MONITOR_ARMED`, `MONITOR_ON`).
    pub rec_source: u8,
    pub monitor: u8,
    /// Per slot: the slot plugin's CPU switches (event 212 flags; they follow the plugin when it moves).
    pub slot_cpu: [PluginCpu; 10],
    /// Lemon Studio's own per slot: a name typed for it, its colour and its icon (by name), kept in `.lemon` (FL's file
    /// has none); they follow the slot's track when it moves.
    pub slot_names: [Option<String>; 10],
    pub slot_colors: [Option<Rgb>; 10],
    pub slot_icons: [Option<String>; 10],
    /// Lemon Studio's icon for the track (by name), kept in `.lemon`; FL's own is [`MixerTrack::icon`].
    pub lemon_icon: Option<String>,
    /// Armed for disk recording (the strip's record button). Not saved, and not part of the track: tracks that differ
    /// only here are equal (spec: audio/track-io.md §1.5).
    pub armed: bool,
    /// Position of the file's track block this track was loaded from (`None` = made in Lemon Studio). When tracks are
    /// moved, deleted or trimmed, the writer takes the track's effect-slot events from that block (spec:
    /// flp/events/mixer.md "Removing tracks"). Bookkeeping, not part of the track: tracks that differ only here are
    /// equal.
    pub origin: Option<u16>,
}

impl PartialEq for MixerTrack {
    fn eq(&self, o: &Self) -> bool {
        // Every field but `origin` (and `id`, which compares equal anyway), named so that a new field is not left out.
        let MixerTrack {
            id: _,
            index,
            name,
            color,
            enabled,
            slots,
            routes,
            send_levels,
            volume,
            pan,
            stereo_separation,
            polarity,
            swap,
            slots_enabled,
            separator,
            dock,
            threaded,
            mute_lock,
            slot_on,
            slot_mix,
            eq,
            latency_out,
            latency_in,
            delay_output,
            adjust_recorded,
            icon,
            audio_in,
            audio_out,
            rec_source,
            monitor,
            slot_cpu,
            slot_names,
            slot_colors,
            slot_icons,
            lemon_icon,
            armed: _,
            origin: _,
        } = self;
        *index == o.index
            && *name == o.name
            && *color == o.color
            && *enabled == o.enabled
            && *slots == o.slots
            && *routes == o.routes
            && *send_levels == o.send_levels
            && *volume == o.volume
            && *pan == o.pan
            && *stereo_separation == o.stereo_separation
            && *polarity == o.polarity
            && *swap == o.swap
            && *slots_enabled == o.slots_enabled
            && *separator == o.separator
            && *dock == o.dock
            && *threaded == o.threaded
            && *mute_lock == o.mute_lock
            && *slot_on == o.slot_on
            && *slot_mix == o.slot_mix
            && *eq == o.eq
            && *latency_out == o.latency_out
            && *latency_in == o.latency_in
            && *delay_output == o.delay_output
            && *adjust_recorded == o.adjust_recorded
            && *icon == o.icon
            && *audio_in == o.audio_in
            && *audio_out == o.audio_out
            && *rec_source == o.rec_source
            && *monitor == o.monitor
            && *slot_cpu == o.slot_cpu
            && *slot_names == o.slot_names
            && *slot_colors == o.slot_colors
            && *slot_icons == o.slot_icons
            && *lemon_icon == o.lemon_icon
    }
}

/// Monitor modes of a track's input (event 166; spec: audio/track-io.md §1.6).
pub const MONITOR_OFF: u8 = 0;
pub const MONITOR_ARMED: u8 = 1;
pub const MONITOR_ON: u8 = 3;
/// Record sources (event 165): External input only, and the default, Post EQ.
pub const REC_EXTERNAL: u8 = 0;
pub const REC_POST_EQ: u8 = 3;
/// Where a track's strip is docked ([`MixerTrack::dock`]): the master is on the left, new tracks in the middle.
pub const DOCK_LEFT: u8 = 0;
pub const DOCK_MIDDLE: u8 = 1;
pub const DOCK_RIGHT: u8 = 2;

/// A new track's equaliser: flat, at the default frequencies and widths.
pub const EQ_DEFAULT: [[i32; 3]; 3] = [[0, 5777, 17500], [0, 33145, 17500], [0, 55825, 17500]];

/// The range a track's latency setting takes, in ms, either sign (spec: audio/delay-compensation.md "Settings").
pub const LATENCY_MAX_MS: f64 = 1000.0;

impl MixerTrack {
    /// The output and input latency settings in their range: a file can hold any value (an infinite one, a NaN), and
    /// the delay compensation counts in samples with them.
    pub fn latency(&self) -> (f32, f32) {
        let max = LATENCY_MAX_MS as f32;
        let ok = |v: f32| if v.is_finite() { v.clamp(-max, max) } else { 0.0 };
        (ok(self.latency_out), ok(self.latency_in))
    }

    /// A default track: unnamed, enabled, unity volume, centred, empty slots, routed to the master (except the master).
    pub fn new(index: u16) -> Self {
        MixerTrack {
            id: Id::NONE,
            index,
            name: None,
            color: None,
            enabled: true,
            slots: Default::default(),
            routes: if index == 0 { Vec::new() } else { vec![0] },
            send_levels: Vec::new(),
            volume: Some(0.8),
            pan: Some(0.0),
            stereo_separation: Some(0.0),
            polarity: false,
            swap: false,
            slots_enabled: true,
            separator: false,
            dock: if index == 0 { DOCK_LEFT } else { DOCK_MIDDLE },
            threaded: true,
            mute_lock: false,
            slot_on: [true; 10],
            slot_mix: [1.0; 10],
            eq: EQ_DEFAULT,
            latency_out: 0.0,
            latency_in: 0.0,
            delay_output: true,
            adjust_recorded: true,
            icon: None,
            audio_in: -1,
            audio_out: if index == 0 { 0 } else { -1 },
            rec_source: REC_POST_EQ,
            monitor: MONITOR_ARMED,
            slot_cpu: [PluginCpu::default(); 10],
            slot_names: Default::default(),
            slot_colors: Default::default(),
            slot_icons: Default::default(),
            lemon_icon: None,
            armed: false,
            origin: None,
        }
    }

    /// The track's input is heard: one is chosen, and the monitor mode is On, or When armed with the track armed
    /// (spec: audio/track-io.md §2.2).
    pub fn monitored(&self) -> bool {
        self.audio_in >= 0 && (self.monitor == MONITOR_ON || (self.monitor == MONITOR_ARMED && self.armed))
    }
}

/// A plugin in a mixer slot: its name and its opaque saved state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotPlugin {
    /// The plugin instance's stable identity ([`Id`]).
    pub id: Id,
    pub name: String,
    pub state: Vec<u8>,
}

/// A third-party plugin (CLAP, VST3, VST2) as a project file names it: its format, identity and saved state.
/// spec: flp/events/plugins.md §4
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PluginRef {
    /// `clap`, `vst3` or `vst2`.
    pub format: String,
    /// VST3: the class id as 32 uppercase hex digits; VST2: the unique id as 8 hex digits; CLAP: empty when the file
    /// does not store it (the plugin is then found by path and name).
    pub id: String,
    pub name: String,
    pub vendor: String,
    /// The plugin file.
    pub path: String,
    /// The plugin's own saved state.
    pub state: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Arrangement {
    /// The arrangement's stable identity ([`Id`]).
    pub id: Id,
    pub number: u16,
    pub name: Option<String>,
    /// Sorted by position.
    pub clips: Vec<Clip>,
    pub tracks: Vec<PlaylistTrack>,
    /// Time markers in file order (spec: flp/events/playlist.md "Time markers").
    pub markers: Vec<TimeMarker>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipSource {
    /// 1-based pattern number.
    Pattern(u16),
    /// Channel index of an audio or automation clip.
    Channel(u16),
}

/// Length of a stored clip record (spec: flp/events/playlist.md).
pub const CLIP_RECORD_LEN: usize = 88;

/// A playlist clip. `start` / `end` are the clip's window into its source in the source's unit: pattern ticks,
/// audio milliseconds, automation beats (spec: flp/events/playlist.md "Clip offsets"); `None` = from the
/// source's start for the clip's length.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clip {
    /// The clip's stable identity ([`Id`]).
    pub id: Id,
    pub position: u32,
    pub length: u32,
    /// 0-based playlist track.
    pub track: u16,
    pub source: ClipSource,
    pub muted: bool,
    pub window: Option<(f64, f64)>,
    /// The stored record (fields not modeled are written back from here; a new clip gets FL's defaults).
    pub raw: [u8; CLIP_RECORD_LEN],
    /// An audio clip's own pitch, pan and reverse (Clip Properties; spec: ui/playlist-clip-properties.md). Not in the
    /// FLP record: where FL keeps them is not measured. A `.lemon` file keeps them in its own event.
    pub props: ClipProps,
}

/// An audio clip's own pitch, pan and reverse (spec: ui/playlist-clip-properties.md §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClipProps {
    /// Semitones from the channel's pitch (`Clip::PITCH_RANGE` either way).
    pub semitones: i8,
    /// Cents, −100..100 (Fine).
    pub cents: i8,
    /// −100 (left) .. 100 (right).
    pub pan: i8,
    pub reverse: bool,
}

impl Clip {
    /// A new clip record as FL 26 writes one (spec: flp/events/playlist.md).
    pub const TEMPLATE: [u8; CLIP_RECORD_LEN] = {
        let mut r = [0u8; CLIP_RECORD_LEN];
        r[4] = 0x00;
        r[5] = 0x50;
        r[16] = 0x78;
        r[18] = 0x40;
        r[20] = 0x40;
        r[21] = 0x64;
        r[22] = 0x80;
        r[23] = 0x80;
        let mut i = 24;
        while i < 32 {
            r[i] = 0xff;
            i += 1;
        }
        r[70] = 0xf0;
        r[71] = 0x3f;
        r[76] = 0xff;
        r[77] = 0xff;
        r[78] = 0xff;
        r[79] = 0xff;
        r
    };

    /// A clip showing its source from the start. Its offsets are "none" in its source's encoding: `ff ff ff ff`
    /// for a pattern clip (the template's), float −1.0 for any other (spec: flp/events/playlist.md, clip offsets).
    pub fn new(position: u32, length: u32, track: u16, source: ClipSource) -> Clip {
        let mut raw = Clip::TEMPLATE;
        if let ClipSource::Channel(_) = source {
            raw[24..28].copy_from_slice(&(-1.0f32).to_le_bytes());
            raw[28..32].copy_from_slice(&(-1.0f32).to_le_bytes());
        }
        Clip { id: Id::NONE, position, length, track, source, muted: false, window: None, raw, props: ClipProps::default() }
    }

    pub fn end(&self) -> u32 {
        self.position + self.length
    }

    /// The clip at timebase `to` instead of `from` ([`Project::set_ppq`]): position, length and, for a pattern clip,
    /// its window (pattern ticks; an audio clip's is in milliseconds, an automation clip's in beats).
    pub fn rescale(&mut self, from: u16, to: u16) {
        self.position = rescale_tick(self.position, from, to);
        self.length = rescale_length(self.length, from, to);
        if let (ClipSource::Pattern(_), Some((a, b))) = (self.source, self.window) {
            let k = f64::from(to.max(1)) / f64::from(from.max(1));
            self.window = Some(((a * k).round(), (b * k).round()));
        }
    }

    /// Clip id stored in the record (bytes 32..36).
    pub fn id(&self) -> u32 {
        u32::from_le_bytes([self.raw[32], self.raw[33], self.raw[34], self.raw[35]])
    }

    pub fn set_id(&mut self, id: u32) {
        self.raw[32..36].copy_from_slice(&id.to_le_bytes());
    }

    /// Clip group stored in the record (bytes 14..16, 0 = none; spec: flp/events/playlist.md).
    pub fn group(&self) -> u16 {
        u16::from_le_bytes([self.raw[14], self.raw[15]])
    }

    pub fn set_group(&mut self, group: u16) {
        self.raw[14..16].copy_from_slice(&group.to_le_bytes());
    }

    fn f32_at(&self, o: usize) -> f32 {
        f32::from_le_bytes([self.raw[o], self.raw[o + 1], self.raw[o + 2], self.raw[o + 3]])
    }

    fn set_f32(&mut self, o: usize, v: f32) {
        self.raw[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }

    /// An audio clip's fade-in: (milliseconds, tension) when it is on (bytes 36..44, flag bit 0 of byte 56; spec:
    /// flp/events/playlist.md).
    pub fn fade_in(&self) -> Option<(f32, f32)> {
        let ms = self.f32_at(36);
        (self.raw[56] & 1 != 0 && ms.is_finite() && ms > 0.0).then(|| (ms, self.f32_at(40)))
    }

    /// An audio clip's fade-out: (milliseconds, tension) when it is on (bytes 44..52, flag bit 1 of byte 56).
    pub fn fade_out(&self) -> Option<(f32, f32)> {
        let ms = self.f32_at(44);
        (self.raw[56] & 2 != 0 && ms.is_finite() && ms > 0.0).then(|| (ms, self.f32_at(48)))
    }

    /// Sets (or with `None` / a length of 0 removes) the fade-in.
    pub fn set_fade_in(&mut self, f: Option<(f32, f32)>) {
        let (ms, tension) = f.filter(|f| f.0 > 0.0).unwrap_or((0.0, self.f32_at(40)));
        self.set_f32(36, ms);
        self.set_f32(40, tension);
        self.raw[56] = if ms > 0.0 { self.raw[56] | 1 } else { self.raw[56] & !1 };
    }

    /// Sets (or removes) the fade-out.
    pub fn set_fade_out(&mut self, f: Option<(f32, f32)>) {
        let (ms, tension) = f.filter(|f| f.0 > 0.0).unwrap_or((0.0, self.f32_at(48)));
        self.set_f32(44, ms);
        self.set_f32(48, tension);
        self.raw[56] = if ms > 0.0 { self.raw[56] | 2 } else { self.raw[56] & !2 };
    }

    /// Whether the fade-in / fade-out was set with the clip's own handle (bits 0 and 1 of byte 56). A fade without
    /// its bit belongs to the project's automatic crossfades while they are on (spec: audio/audio-clips.md
    /// "Automatic crossfades", [`crossfade`]).
    pub fn fade_in_set(&self) -> bool {
        self.raw[56] & 1 != 0
    }

    pub fn fade_out_set(&self) -> bool {
        self.raw[56] & 2 != 0
    }

    /// The fade-in / fade-out as the record holds it, bit or not: (milliseconds, tension), `None` for a length of 0.
    /// Kept in step with the clips while automatic crossfades are on ([`crossfade::derive`]), this is the fade that
    /// plays (with them off, every stored fade plays).
    pub fn stored_fade_in(&self) -> Option<(f32, f32)> {
        let ms = self.f32_at(36);
        (ms.is_finite() && ms > 0.0).then(|| (ms, self.f32_at(40)))
    }

    pub fn stored_fade_out(&self) -> Option<(f32, f32)> {
        let ms = self.f32_at(44);
        (ms.is_finite() && ms > 0.0).then(|| (ms, self.f32_at(48)))
    }

    /// The stored tensions (bytes 40 and 48), whatever the lengths.
    pub fn fade_in_tension(&self) -> f32 {
        self.f32_at(40)
    }

    pub fn fade_out_tension(&self) -> f32 {
        self.f32_at(48)
    }

    /// Sets a tension alone: the length and the bit stay.
    pub fn set_fade_in_tension(&mut self, t: f32) {
        self.set_f32(40, t);
    }

    pub fn set_fade_out_tension(&mut self, t: f32) {
        self.set_f32(48, t);
    }

    /// Sets a length alone (milliseconds, 0 = none): the tension and the bit stay ([`crossfade`]).
    pub fn set_fade_in_length(&mut self, ms: f32) {
        self.set_f32(36, ms);
    }

    pub fn set_fade_out_length(&mut self, ms: f32) {
        self.set_f32(44, ms);
    }

    /// The clip's gain (bytes 52..56): 1.0 when the record holds no usable value.
    pub fn gain(&self) -> f32 {
        let g = self.f32_at(52);
        if g.is_finite() && g > 0.0 { g } else { 1.0 }
    }

    pub fn set_gain(&mut self, g: f32) {
        self.set_f32(52, g);
    }

    /// The semitones either way an audio clip's own pitch reaches (spec: ui/audio-clip-pitch-reverse.md "What the
    /// owner sees": -48..+48).
    pub const PITCH_RANGE: i32 = 48;

    pub fn pitch_semitones(&self) -> i32 {
        i32::from(self.props.semitones)
    }

    pub fn set_pitch_semitones(&mut self, v: i32) {
        self.props.semitones = v.clamp(-Clip::PITCH_RANGE, Clip::PITCH_RANGE) as i8;
    }

    pub fn fine_cents(&self) -> i32 {
        i32::from(self.props.cents)
    }

    pub fn set_fine_cents(&mut self, v: i32) {
        self.props.cents = v.clamp(-100, 100) as i8;
    }

    /// The clip's pitch from its channel's, in cents (semitones and Fine).
    pub fn pitch_cents(&self) -> i32 {
        self.pitch_semitones() * 100 + self.fine_cents()
    }

    /// Sets the pitch in cents, within the range: whole semitones and the cents left over (with the same sign).
    pub fn set_pitch_cents(&mut self, cents: i32) {
        let c = cents.clamp(-Clip::PITCH_RANGE * 100, Clip::PITCH_RANGE * 100);
        self.set_pitch_semitones(c / 100);
        self.set_fine_cents(c % 100);
    }

    /// The clip's own pan, −1 (left) .. 1 (right).
    pub fn clip_pan(&self) -> f32 {
        f32::from(self.props.pan) / 100.0
    }

    pub fn set_clip_pan(&mut self, pan: f32) {
        self.props.pan = (pan.clamp(-1.0, 1.0) * 100.0).round() as i8;
    }

    /// The clip plays backwards (Reverse).
    pub fn reversed(&self) -> bool {
        self.props.reverse
    }

    pub fn set_reversed(&mut self, on: bool) {
        self.props.reverse = on;
    }
}

/// The gain at `x` (0..1) through an audio clip's fade with tension `tension`: for a fade-in `x` is the time since
/// the clip's start over the fade's length, for a fade-out the time to the clip's end over its length, each with its
/// own tension (spec: audio/audio-clips.md "Fades and clip gain"). A raised cosine `s` bent by the tension: with
/// `q = 1 + |t|`, `(q - q^(1 - s)) / (q - 1)` for t > 0, `(q^s - 1) / (q - 1)` for t < 0, `s` itself for |t| below
/// 1e-6. A fade-in at `t` and a fade-out at `-t` over the same span add up to 1.
pub fn fade_curve(x: f64, tension: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    let s = 0.5 - 0.5 * (std::f64::consts::PI * x).cos();
    if !tension.is_finite() || tension.abs() < 1e-6 {
        return s;
    }
    let q = 1.0 + tension.abs();
    if tension > 0.0 {
        (q - q.powf(1.0 - s)) / (q - 1.0)
    } else {
        (q.powf(s) - 1.0) / (q - 1.0)
    }
}

/// A time marker (spec: flp/events/playlist.md "Time markers").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeMarker {
    pub position: u32,
    /// High byte of the stored position: the marker's action (the constants below; spec: flp/events/playlist.md
    /// "Marker kinds"). Kinds not listed there (6, 0xB) are kept as read.
    pub kind: u8,
    pub name: String,
    pub numerator: u8,
    pub denominator: u8,
    /// Event 101: a key marker's scale as the notes it leaves out, bit 11 − pitch class (C = bit 11); 0 for the
    /// other kinds (spec: flp/events/playlist.md "Key markers").
    pub scale: u16,
    /// Event 46: a key marker's root note, 0 = C … 11 = B.
    pub root: u8,
    /// Event 45: 1 on a "Default" key marker, else 0 (meaning not known; kept as read).
    pub flag: u8,
    /// Event 168: a key marker's place in [`SCALES`]; −1 Default, −2 Black notes.
    pub scale_index: i32,
    /// Who it is: given by the session (`os_session::control::ids`), not saved; `==` ignores it.
    pub id: Id,
}

/// The Add key marker list's scales in its order, each with the notes it leaves out at root C in event 101's bits
/// (bit 11 − pitch class; spec: flp/events/playlist.md "Key markers", read from the original's saves).
pub const SCALES: [(&str, u16); 37] = [
    ("Major (Ionian)", 0x52A),
    ("Major Bebop", 0x522),
    ("Major Bulgarian", 0x592),
    ("Major Hexatonic", 0x52B),
    ("Major Pentatonic", 0x56B),
    ("Major Persian", 0x316),
    ("Major Polymode", 0x494),
    ("Minor Harmonic", 0x4A6),
    ("Minor Hungarian", 0x4C6),
    ("Minor Melodic", 0x4AA),
    ("Minor Natural (Aeolian)", 0x4A5),
    ("Minor Neapolitan", 0x2A6),
    ("Minor Pentatonic", 0x6AD),
    ("Minor Polymode", 0x125),
    ("Minor Romanian", 0x4C9),
    ("Other Arabic", 0x326),
    ("Other Bebop Dominant", 0x528),
    ("Other Blues", 0x68D),
    ("Other Blues Nonatonic", 0x409),
    ("Other Diminished", 0x492),
    ("Other Dorian", 0x4A9),
    ("Other Eastern", 0x4A4),
    ("Other Egyptian", 0x5AD),
    ("Other Enigmatic", 0x354),
    ("Other Hirajoshi", 0x4E7),
    ("Other Iwato", 0x39D),
    ("Other Japanese Insen", 0x3AD),
    ("Other Locrian", 0x295),
    ("Other Locrian Super", 0x255),
    ("Other Lydian", 0x54A),
    ("Other Mixolydian", 0x529),
    ("Other Neapolitan", 0x2AA),
    ("Other Phrygian", 0x2A5),
    ("Other Phrygian Dominant", 0x325),
    ("Other Piongio", 0x5A9),
    ("Other Prometheus", 0x559),
    ("Other Whole Tone", 0x555),
];

/// The piano roll's scale highlighting as event 243 holds it (spec: ui/piano-scale-highlighting.md §5): `mode` is a
/// place in [`SCALES`] or one of the constants below, `root` a pitch class 0 = C … 11 = B. Both are kept as read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScaleHighlight {
    pub mode: i32,
    pub root: i32,
}

impl Default for ScaleHighlight {
    fn default() -> Self {
        ScaleHighlight { mode: Self::BLACK_NOTES, root: 0 }
    }
}

impl ScaleHighlight {
    /// Every row light.
    pub const DEFAULT: i32 = -1;
    /// Rows of C major's notes light: the piano look.
    pub const BLACK_NOTES: i32 = -2;
    /// The scale found from the pattern's notes.
    pub const AUTOMATIC: i32 = -3;

    pub fn from_bytes(d: &[u8]) -> Option<Self> {
        let mode = i32::from_le_bytes(d.get(0..4)?.try_into().ok()?);
        let root = i32::from_le_bytes(d.get(4..8)?.try_into().ok()?);
        Some(ScaleHighlight { mode, root })
    }

    pub fn to_bytes(self) -> Vec<u8> {
        let mut d = self.mode.to_le_bytes().to_vec();
        d.extend(self.root.to_le_bytes());
        d
    }

    /// A scale from [`SCALES`] (`mode` 0..=36).
    pub fn is_scale(self) -> bool {
        (0..SCALES.len() as i32).contains(&self.mode)
    }

    /// The root the keyboard labels sit on: the scale's root, else C (spec: ui/piano-scale-highlighting.md §4).
    pub fn label_root(self) -> u8 {
        if self.is_scale() { self.root.rem_euclid(12) as u8 } else { 0 }
    }

    /// The light rows' pitch classes, bit `pc` (C = bit 0); `None` for Automatic, which depends on the notes. A mode
    /// not in the list shades as Black notes.
    pub fn light_keys(self) -> Option<u16> {
        match self.mode {
            Self::DEFAULT => Some(0xFFF),
            Self::AUTOMATIC => None,
            m if self.is_scale() => Some(scale_keys(m as usize, self.root.rem_euclid(12) as u8)),
            _ => Some(scale_keys(0, 0)),
        }
    }
}

/// The notes of `SCALES[index]` at `root`, bit `pc` (C = bit 0).
pub fn scale_keys(index: usize, root: u8) -> u16 {
    keys_of_left_out(rotate_left_out(SCALES[index.min(SCALES.len() - 1)].1, root))
}

/// A left-out mask (bit 11 − pitch class) turned up by `root` semitones.
fn rotate_left_out(m: u16, root: u8) -> u16 {
    let m = u32::from(m);
    let r = u32::from(root % 12);
    ((m >> r | m << (12 - r)) & 0xFFF) as u16
}

/// The kept notes of a left-out mask (bit 11 − pitch class), as bit `pc`.
fn keys_of_left_out(m: u16) -> u16 {
    (0..12).filter(|&pc| m & (1 << (11 - pc)) == 0).fold(0, |k, pc| k | 1 << pc)
}

/// The scale [`ScaleHighlight::AUTOMATIC`] shades for notes of the pitch classes in `used` (bit `pc`), as a place in
/// [`SCALES`] and a root; `None` when there are none. Lemon Studio's own rule (FL's is not known beyond one case, spec:
/// ui/piano-scale-highlighting.md §2): the major or natural minor scale holding the most of the notes, ties to the
/// one whose root is the lowest used pitch class counted up from the first note's, then major before minor.
pub fn detect_scale(used: u16, first: u8) -> Option<(usize, u8)> {
    let used = used & 0xFFF;
    if used == 0 {
        return None;
    }
    let mut best: Option<(u32, u32, usize, u8)> = None;
    for root in 0..12u8 {
        for index in [0usize, 10] {
            let hits = (scale_keys(index, root) & used).count_ones();
            // Prefer a root that is one of the notes, nearest above the first note.
            let dist = if used & 1 << root != 0 { u32::from((root + 12 - first % 12) % 12) } else { 12 };
            let key = (hits, 12 - dist, usize::from(index != 0), root);
            let better = match best {
                None => true,
                Some((h, d, i, _)) => (key.0, key.1, std::cmp::Reverse(key.2)) > (h, d, std::cmp::Reverse(i)),
            };
            if better {
                best = Some((key.0, key.1, key.2, root));
            }
        }
    }
    best.map(|(_, _, i, root)| (if i == 0 { 0 } else { 10 }, root))
}

/// Root note names as the key markers write them.
pub const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

impl TimeMarker {
    /// None: a plain marker.
    pub const PLAIN: u8 = 0;
    pub const MARKER_LOOP: u8 = 1;
    pub const SKIP: u8 = 2;
    pub const PAUSE: u8 = 3;
    pub const LOOP: u8 = 4;
    pub const START: u8 = 5;
    pub const SIGNATURE: u8 = 8;
    /// Start recording (punch in) and Stop recording (punch out).
    pub const PUNCH_IN: u8 = 9;
    pub const PUNCH_OUT: u8 = 10;
    pub const KEY: u8 = 12;

    pub fn new(position: u32, name: &str) -> Self {
        TimeMarker { id: Id::NONE, position, kind: Self::PLAIN, name: name.into(), numerator: 4, denominator: 4, scale: 0, root: 0, flag: 0, scale_index: 0 }
    }

    /// The key marker Add key marker ▸ adds (spec: ui/playlist.md §7a): `scale` is a place in [`SCALES`], −1 for
    /// Default, −2 for Black notes. The name and events are the original's: "D Major (Ionian)" with the scale's notes
    /// turned to D; Default keeps the root, leaves out every note and sets event 45; Black notes is always C's major.
    pub fn key(position: u32, root: u8, scale: i32) -> Self {
        let root = root % 12;
        let (name, root, mask, flag) = match scale {
            -1 => ("Default".to_string(), root, 0xFFF, 1),
            -2 => ("Black notes".to_string(), 0, SCALES[0].1, 0),
            i => {
                let (label, m) = SCALES[i.clamp(0, SCALES.len() as i32 - 1) as usize];
                // A note n semitones up is bit 11 − n: turning the scale up rotates the bits down.
                (format!("{} {label}", NOTE_NAMES[usize::from(root)]), root, rotate_left_out(m, root), 0)
            }
        };
        TimeMarker { kind: Self::KEY, scale: mask, root, flag, scale_index: scale, ..TimeMarker::new(position, &name) }
    }

    /// The rows a key marker shades light from its tick on, bit `pc` (C = bit 0; spec: ui/piano-scale-highlighting.md
    /// §6): a Default marker every row, else the notes its event 101 keeps. `None` for the other kinds.
    pub fn light_keys(&self) -> Option<u16> {
        (self.kind == Self::KEY).then(|| if self.scale_index == -1 { 0xFFF } else { keys_of_left_out(self.scale) })
    }

    /// The marker at timebase `to` instead of `from` ([`Project::set_ppq`]).
    pub fn rescale(&mut self, from: u16, to: u16) {
        self.position = rescale_tick(self.position, from, to);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistTrack {
    /// 1-based.
    pub number: u32,
    pub name: Option<String>,
    pub color: Option<Rgb>,
    pub enabled: bool,
    /// Grouped with the track above: a member of the group led by the nearest ungrouped track above it (event 238
    /// byte 46; spec: flp/events/playlist.md, ui/playlist.md §6a).
    pub grouped: bool,
    /// On a group track: its group is collapsed (byte 61 = 0).
    pub collapsed: bool,
    /// Byte 47: FL draws a lock on such a group (meaning not measured; kept and drawn).
    pub locked: bool,
    /// Performance settings (bytes 22..46; spec: ui/performance-mode.md §4).
    pub perf: PerfSettings,
    /// The source this track is locked to: Draw and Paint place it here whatever the picker's current source is
    /// (TOOLS ▸ Lock all tracks to their clips). Lemon Studio's design: no FLP field stores it, a `.lemon`
    /// file's own events do (os-app `lemon_state`; spec: ui/playlist.md "Locking tracks to their clips").
    pub clip_lock: Option<ClipSource>,
    /// The track's link to a mixer track or a channel: the original's audio and instrument tracks (event 238 bytes 49 to
    /// 60; spec: flp/events/playlist.md, ui/playlist.md §6c).
    pub link: TrackLink,
    /// Who it is: given by the session (`os_session::control::ids`), not saved; `==` ignores it.
    pub id: Id,
}

impl PlaylistTrack {
    /// Track `number` as a new project has it: unnamed, default colour, on, not grouped, not linked.
    pub fn new(number: u32) -> Self {
        PlaylistTrack { id: Id::NONE,
            number,
            name: None,
            color: None,
            enabled: true,
            grouped: false,
            collapsed: false,
            locked: false,
            perf: PerfSettings::default(),
            clip_lock: None,
            link: TrackLink::NONE,
        }
    }
}

/// What a playlist track is linked to (spec: flp/events/playlist.md "Event 238 layout", bytes 49 to 60): an **audio
/// track** names a mixer track, an **instrument track** a channel (and sometimes a mixer track too). Kinds other than
/// the two known ones are kept as read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TrackLink {
    /// 0 unassigned, [`TrackLink::AUDIO`], [`TrackLink::INSTRUMENT`].
    pub kind: u32,
    /// The mixer track (an audio track's, 0 = master).
    pub mixer: Option<u16>,
    /// An instrument track's channel, by its index as clips name channels.
    pub channel: Option<u16>,
}

impl TrackLink {
    pub const AUDIO: u32 = 1;
    pub const INSTRUMENT: u32 = 3;
    pub const NONE: TrackLink = TrackLink { kind: 0, mixer: None, channel: None };

    pub fn audio(mixer: u16) -> Self {
        TrackLink { kind: Self::AUDIO, mixer: Some(mixer), channel: None }
    }

    pub fn instrument(channel: u16) -> Self {
        TrackLink { kind: Self::INSTRUMENT, mixer: None, channel: Some(channel) }
    }

    pub fn is_none(&self) -> bool {
        *self == Self::NONE
    }

    /// An audio track's mixer track.
    pub fn audio_mixer(&self) -> Option<u16> {
        self.mixer.filter(|_| self.kind == Self::AUDIO)
    }

    /// An instrument track's channel.
    pub fn instrument_channel(&self) -> Option<u16> {
        self.channel.filter(|_| self.kind == Self::INSTRUMENT)
    }
}

impl Project {
    /// Every track link's mixer track follows `m` (`None`: the track is gone, and a link to it goes with it), in every
    /// arrangement (mixer tracks deleted, moved or inserted).
    pub fn remap_link_mixers(&mut self, m: impl Fn(u16) -> Option<u16>) {
        for t in self.arrangements.iter_mut().flat_map(|a| a.tracks.iter_mut()) {
            if let Some(x) = t.link.mixer {
                t.link.mixer = m(x);
                if t.link.mixer.is_none() && t.link.kind == TrackLink::AUDIO {
                    t.link = TrackLink::NONE;
                }
            }
        }
    }

    /// The automation targets follow mixer places that moved ([`target::moved`]: `track` and `slot` give a place's new
    /// one, `None` for one that went): the automation clips', recorded pattern events', initial values' and controller
    /// links', and a controller's own place in a slot. A target whose place went goes (its clip stays), and so does a
    /// controller link whose controller went.
    pub fn follow_mixer_places(&mut self, track: &dyn Fn(u16) -> Option<u16>, slot: &dyn Fn(u16, u8) -> Option<(u16, u8)>) {
        let moved = |t: &mut u32| target::moved(*t, track, slot).map(|n| *t = n).is_some();
        for a in &mut self.automations {
            a.targets.retain_mut(moved);
        }
        for p in &mut self.patterns {
            p.controls.retain_mut(|c| moved(&mut c.kind));
        }
        self.init_controls.retain_mut(|c| moved(&mut c.target));
        self.controller_links.retain_mut(|l| {
            let mut t = l.target();
            if !moved(&mut t) {
                return false;
            }
            l.set_target(t);
            match l.source_slot() {
                Some((tr, k)) => slot(tr, k).map(|(tr, k)| l.set_source(0x7000 + tr * 64 + u16::from(k))).is_some(),
                None => true,
            }
        });
    }

    /// Every track link's channel follows `m` (`None`: the channel is gone, and an instrument track's link with it).
    pub fn remap_link_channels(&mut self, m: impl Fn(u16) -> Option<u16>) {
        for t in self.arrangements.iter_mut().flat_map(|a| a.tracks.iter_mut()) {
            if let Some(c) = t.link.channel {
                t.link.channel = m(c);
                if t.link.channel.is_none() && t.link.kind == TrackLink::INSTRUMENT {
                    t.link = TrackLink::NONE;
                }
            }
        }
    }
}

/// A playlist track's Performance settings (spec: ui/performance-mode.md §4, §5), as the track record stores them:
/// each an index into its list below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerfSettings {
    /// [`PerfSettings::MOTIONS`].
    pub motion: u8,
    /// [`PerfSettings::PRESSES`].
    pub press: u8,
    /// [`PerfSettings::SYNCS`].
    pub trigger_sync: u8,
    pub queue: bool,
    pub tolerant: bool,
    /// [`PerfSettings::SYNCS`].
    pub position_sync: u8,
}

impl Default for PerfSettings {
    /// A new project's tracks: Retrigger, Stay, Trigger sync 4 beats, Tolerant, Position sync Off.
    fn default() -> Self {
        PerfSettings { motion: 0, press: 0, trigger_sync: 5, queue: false, tolerant: true, position_sync: 0 }
    }
}

impl PerfSettings {
    pub const MOTIONS: [&str; 7] = ["Stay", "One shot", "March & wrap", "March & stay", "March & stop", "Random", "Exclusive random"];
    pub const PRESSES: [&str; 4] = ["Retrigger", "Hold & stop", "Hold & motion", "Latch"];
    pub const SYNCS: [&str; 7] = ["Off", "1/4 beat", "1/2 beat", "1 beat", "2 beats", "4 beats", "Auto"];
    pub const ONE_SHOT: u8 = 1;
    pub const AUTO: u8 = 6;

    /// A sync setting's length in ticks at `ppq`: `None` for Off, the clip's `len` capped at 4 beats for Auto (Trigger
    /// sync) or the clip's length (Position sync, `cap` false).
    pub fn sync_ticks(sync: u8, ppq: u32, len: u32, cap: bool) -> Option<u32> {
        match sync {
            1 => Some(ppq / 4),
            2 => Some(ppq / 2),
            3 => Some(ppq),
            4 => Some(2 * ppq),
            5 => Some(4 * ppq),
            Self::AUTO if cap => Some(len.clamp(1, 4 * ppq)),
            Self::AUTO => Some(len.max(1)),
            _ => None,
        }
    }
}

/// The data of an automation clip channel (spec: flp/events/automation.md): its points (event 234) and the
/// targets it moves (one event 227 each).
#[derive(Debug, Clone, PartialEq)]
pub struct Automation {
    /// Channel index of the automation clip channel.
    pub channel: u16,
    /// Target ids in file order (empty = not linked). A clip drives every one of them (spec: audio/automation.md
    /// "The link"); names and value texts follow the first.
    pub targets: Vec<u32>,
    /// Points with absolute positions in beats from the clip start, sorted.
    pub points: Vec<AutoPoint>,
    /// Stored header (21 bytes incl. the count) and tail of event 234, kept as read. On saving, the LFO's fields in
    /// them (header bytes 4..8 and 8, the envelope and the LFO's values behind it) are written from `lfo`.
    pub header: Vec<u8>,
    pub tail: Vec<u8>,
    /// The clip's LFO (spec: audio/automation.md "The LFO"). Its range is its channel's pan and volume
    /// (`clip_lfo::range`).
    pub lfo: clip_lfo::ClipLfo,
}

/// One automation point. `mode` shapes the segment that ends at this point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoPoint {
    pub beat: f64,
    /// Normalized 0..=1.
    pub value: f64,
    /// -1..=1.
    pub tension: f32,
    pub mode: AutoMode,
    /// Byte 23 of the record, kept as read.
    pub flag: u8,
    /// Who it is: given by the session (`os_session::control::ids`), not saved; `==` ignores it.
    pub id: Id,
}

impl AutoPoint {
    pub fn new(beat: f64, value: f64) -> Self {
        AutoPoint { beat, value, tension: 0.0, mode: AutoMode::Single, flag: 2, id: Id::NONE }
    }
}

/// Segment shapes, by stored value (spec: flp/events/automation.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoMode {
    Single,
    Double,
    Hold,
    Stairs,
    SmoothStairs,
    Pulse,
    Wave,
    Single2,
    Double2,
    HalfSine,
    Smooth,
    Single3,
    Double3,
    Other(u8),
}

impl AutoMode {
    pub fn from_byte(b: u8) -> Self {
        use AutoMode::*;
        match b {
            0 => Single,
            1 => Double,
            2 => Hold,
            3 => Stairs,
            4 => SmoothStairs,
            5 => Pulse,
            6 => Wave,
            7 => Single2,
            8 => Double2,
            9 => HalfSine,
            10 => Smooth,
            11 => Single3,
            12 => Double3,
            v => Other(v),
        }
    }

    pub fn byte(self) -> u8 {
        use AutoMode::*;
        match self {
            Single => 0,
            Double => 1,
            Hold => 2,
            Stairs => 3,
            SmoothStairs => 4,
            Pulse => 5,
            Wave => 6,
            Single2 => 7,
            Double2 => 8,
            HalfSine => 9,
            Smooth => 10,
            Single3 => 11,
            Double3 => 12,
            Other(v) => v,
        }
    }

    /// Modes whose curve the tension bends (byte 23 = 2 for these).
    pub fn has_tension(self) -> bool {
        use AutoMode::*;
        matches!(self, Single | Double | Single2 | Double2 | Single3 | Double3 | HalfSine | Stairs | SmoothStairs | Pulse | Wave)
    }

    /// Menu order (spec: ui/playlist.md §8).
    pub const MENU: [AutoMode; 13] = [
        AutoMode::Smooth,
        AutoMode::Hold,
        AutoMode::Single,
        AutoMode::Single2,
        AutoMode::Single3,
        AutoMode::Double,
        AutoMode::Double2,
        AutoMode::Double3,
        AutoMode::HalfSine,
        AutoMode::Stairs,
        AutoMode::SmoothStairs,
        AutoMode::Pulse,
        AutoMode::Wave,
    ];

    pub fn name(self) -> &'static str {
        use AutoMode::*;
        match self {
            Single => "Single curve",
            Double => "Double curve",
            Hold => "Hold",
            Stairs => "Stairs",
            SmoothStairs => "Smooth stairs",
            Pulse => "Pulse",
            Wave => "Wave",
            Single2 => "Single curve 2",
            Double2 => "Double curve 2",
            HalfSine => "Half sine",
            Smooth => "Smooth",
            Single3 => "Single curve 3",
            Double3 => "Double curve 3",
            Other(_) => "Other",
        }
    }
}

/// Automation targets (spec: flp/events/automation.md "Targets").
pub mod target {
    pub const CHANNEL_VOLUME: u16 = 0;
    pub const CHANNEL_PAN: u16 = 1;
    pub const CHANNEL_PITCH: u16 = 4;
    /// The channel's filter knobs and its level adjustments (event 229: pan offset, volume multiplier, mod X and mod
    /// Y offsets; spec: audio/voice-levels.md "Values from automation").
    pub const CHANNEL_CUTOFF: u16 = 2;
    pub const CHANNEL_RESONANCE: u16 = 3;
    pub const CHANNEL_PAN_OFFSET: u16 = 0x10;
    pub const CHANNEL_VOLUME_MULT: u16 = 0x11;
    pub const CHANNEL_MOD_X: u16 = 0x13;
    pub const CHANNEL_MOD_Y: u16 = 0x14;
    /// The channel's switch (the rack's LED) and the mixer track it plays into (the rack's mixer box) (spec:
    /// flp/events/automation.md "Targets", audio/voice-levels.md "The other ids of a channel").
    pub const CHANNEL_ON: u16 = 7;
    pub const CHANNEL_MIXER_TRACK: u16 = 8;
    pub const TEMPO: u32 = 0x4000_0005;
    /// The project's main swing, the channel rack's swing knob (event 11's unit 0..128).
    pub const MAIN_SWING: u32 = 0x4000_0001;
    /// The project's main pitch, the toolbar's master pitch knob (event 80's cents, -1200..1200).
    pub const MAIN_PITCH: u32 = 0x4000_0002;
    pub const MIXER_VOLUME: u8 = 0xC0;
    pub const MIXER_PAN: u8 = 0xC1;
    pub const MIXER_SEPARATION: u8 = 0xC2;
    /// Equaliser band `b` (0..3): gain `EQ_GAIN + b`, frequency `EQ_FREQ + b`, width `EQ_WIDTH + b`.
    pub const EQ_GAIN: u8 = 0xD0;
    pub const EQ_FREQ: u8 = 0xD8;
    pub const EQ_WIDTH: u8 = 0xE0;
    /// A slot's switch and mix level, at the slot's place.
    pub const SLOT_ON: u8 = 0;
    pub const SLOT_MIX: u8 = 1;
    /// Send levels from FL 24.2 on: `0x2000 + destination` at the sending track's place.
    pub const SEND: u16 = 0x2000;

    pub fn channel(ch: u16, param: u16) -> u32 {
        u32::from(ch) << 16 | u32::from(param)
    }

    pub fn mixer(track: u16, id: u8) -> u32 {
        u32::from(0x7000 + track * 64) << 16 | 0x1F00 | u32::from(id)
    }

    /// Setting `id` ([`SLOT_ON`], [`SLOT_MIX`]) of mixer track `track`'s slot `slot` (0..9).
    pub fn slot(track: u16, slot: u8, id: u8) -> u32 {
        u32::from(0x7000 + track * 64 + u16::from(slot)) << 16 | 0x1F00 | u32::from(id)
    }

    /// The level of track `track`'s send to track `dest`.
    pub fn send(track: u16, dest: u16) -> u32 {
        u32::from(0x7000 + track * 64) << 16 | u32::from(SEND + dest)
    }

    /// Plugin parameters are `0x8000 + k`, k = the parameter's index in the plugin's list
    /// (spec: plugins/plugin-parameters.md §3).
    pub const PLUGIN_PARAM: u16 = 0x8000;

    /// Parameter `k` of channel `ch`'s plugin.
    pub fn channel_param(ch: u16, k: u16) -> u32 {
        channel(ch, PLUGIN_PARAM | (k & 0x7FFF))
    }

    /// Parameter `k` of the plugin in mixer track `track`'s slot `slot` (0..9).
    pub fn slot_param(track: u16, slot: u8, k: u16) -> u32 {
        u32::from(0x7000 + track * 64 + u16::from(slot)) << 16 | u32::from(PLUGIN_PARAM | (k & 0x7FFF))
    }

    /// Lemon Studio's targets inside a container (spec: plugins/patcher/README.md §4.2): parameter `k` of a container
    /// slot packs the member's id (1..=[`MEMBER_IDS`]) times [`MEMBER_ITEMS`] plus an item, which is the member's
    /// parameter index (below [`MEMBER_WET`]), its wet level ([`MEMBER_WET`]) or its dry level ([`MEMBER_DRY`]).
    pub const MEMBER_ITEMS: u16 = 2048;
    pub const MEMBER_WET: u16 = 2046;
    pub const MEMBER_DRY: u16 = 2047;
    pub const MEMBER_IDS: u32 = 15;

    /// The container slot parameter of item `item` of member `id` (`None`: an id or item out of range).
    pub fn member_item(id: u32, item: u16) -> Option<u16> {
        ((1..=MEMBER_IDS).contains(&id) && item < MEMBER_ITEMS).then(|| id as u16 * MEMBER_ITEMS + item)
    }

    /// The member's id and the item that container slot parameter `k` names (`None` below the first member's).
    pub fn member_of(k: u16) -> Option<(u32, u16)> {
        let id = u32::from(k / MEMBER_ITEMS);
        (1..=MEMBER_IDS).contains(&id).then_some((id, k % MEMBER_ITEMS))
    }

    /// A plugin parameter's control point holds the plain value as the plugin states its range when that range runs
    /// between whole numbers at least 2 apart (FL's own plugins, and Lemon Studio's recreations of them, keep whole
    /// values in their own unit), else the normalized value times 65536 (a Lemon Studio choice: the unit FL keeps for
    /// other plugins is not measured). This is the level 0..1 such a value stands for.
    pub fn plugin_point_level(min: f64, max: f64, value: i32) -> f64 {
        let v = f64::from(value);
        let level = if whole_range(min, max) { (v - min) / (max - min) } else { v / 65536.0 };
        level.clamp(0.0, 1.0)
    }

    /// The control point value for normalized `level` of a parameter whose range is `min..max` (`plugin_point_level`).
    pub fn plugin_point_value(min: f64, max: f64, level: f64) -> i32 {
        let level = level.clamp(0.0, 1.0);
        if whole_range(min, max) { (min + level * (max - min)).round() as i32 } else { (level * 65536.0).round() as i32 }
    }

    /// The stored values a control point of `t` holds for automation levels 0 and 1, in the setting's own unit (spec:
    /// audio/automation.md "Pattern control points"); a level maps to them linearly, as a clip's value does. `None` for
    /// plugin parameters (their range is the plugin's: `plugin_point_value`) and the targets no point drives.
    pub fn point_range(t: Target) -> Option<(f64, f64)> {
        Some(match t {
            Target::ChannelVolume(_) | Target::ChannelPan(_) | Target::SlotMix(..) => (0.0, 12800.0),
            Target::ChannelPitch(_) => (-4800.0, 4800.0),
            Target::MixerVolume(_) => (0.0, 16000.0),
            Target::MixerPan(_) => (-6400.0, 6400.0),
            Target::MixerSeparation(_) => (-64.0, 64.0),
            Target::MixerEq(_, _, 0) => (-1800.0, 1800.0),
            Target::MixerEq(..) => (0.0, 65536.0),
            Target::SlotOn(..) | Target::ChannelOn(_) => (0.0, 1.0),
            Target::Tempo => (10000.0, 522000.0),
            Target::MainSwing => (0.0, 128.0),
            Target::MainPitch => (-1200.0, 1200.0),
            // The track number on a clip's scale (`mixer_track_of`): level 1 is track 500, past any project's last
            // insert, so events turned into a clip play the same tracks (Lemon Studio's design).
            Target::ChannelMixerTrack(_) => (0.0, 500.0),
            _ => return None,
        })
    }

    /// The main pitch (cents) an automation value `v` (0..1) gives: `-1200 + Round(2400 v)` (spec:
    /// audio/voice-levels.md "The main pitch").
    pub fn main_pitch_of(v: f64) -> i32 {
        -1200 + (v.clamp(0.0, 1.0) * 2400.0).round_ties_even() as i32
    }

    /// The main swing (0..=128, event 11's unit) an automation value `v` (0..1) gives: `v × 128` to the nearest step
    /// (spec: flp/events/automation.md "Targets": 0.25 → 32, 0.333 → 43, 0.01 → 1, 1 → 128).
    pub fn swing_of(v: f64) -> u8 {
        (v.clamp(0.0, 1.0) * 128.0).round() as u8
    }

    /// The mixer track (0 = Master) an automation value `v` (0..1) sends a channel to: `v × 500` to the nearest track,
    /// at most `last`, the project's last insert. The value is taken as a 32-bit float and the half rounds up (spec:
    /// flp/events/automation.md "Targets": 0.0029 → 1, 0.0031 → 2, 0.005 → 2, as a float just under 2.5).
    pub fn mixer_track_of(v: f64, last: u16) -> u16 {
        let track = (f64::from(v.clamp(0.0, 1.0) as f32) * 500.0 + 0.5).floor();
        (track as u16).min(last)
    }

    /// The automation value of mixer track `track` (a new clip on the rack's mixer box stores the current track: Insert
    /// 2 → 0.004).
    pub fn mixer_track_level(track: u16) -> f64 {
        (f64::from(track) / 500.0).min(1.0)
    }

    /// Whether automation value `v` switches a channel on: from 0.5 (spec: flp/events/automation.md "Targets": 0.5 and
    /// 0.5001 on, 0.4999 off).
    pub fn channel_on(v: f64) -> bool {
        v >= 0.5
    }

    fn whole_range(min: f64, max: f64) -> bool {
        min.fract() == 0.0 && max.fract() == 0.0 && max - min >= 2.0 && max.abs() < 1e9 && min.abs() < 1e9
    }

    /// What a target id names.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Target {
        ChannelVolume(u16),
        ChannelPan(u16),
        ChannelPitch(u16),
        /// Channel, one of its filter knobs or level adjustments ([`CHANNEL_CUTOFF`], [`CHANNEL_RESONANCE`],
        /// [`CHANNEL_PAN_OFFSET`], [`CHANNEL_VOLUME_MULT`], [`CHANNEL_MOD_X`], [`CHANNEL_MOD_Y`]).
        ChannelLevel(u16, u16),
        /// Channel: its switch (the rack's LED, [`CHANNEL_ON`]) / the mixer track it plays into (the rack's mixer box,
        /// [`CHANNEL_MIXER_TRACK`]).
        ChannelOn(u16),
        ChannelMixerTrack(u16),
        MixerVolume(u16),
        MixerPan(u16),
        MixerSeparation(u16),
        /// Mixer track, equaliser band (0..3), setting (0 gain, 1 frequency, 2 width).
        MixerEq(u16, u8, u8),
        /// Mixer track, destination track: the send level.
        MixerSend(u16, u16),
        /// Mixer track, slot: the slot's switch / its mix level.
        SlotOn(u16, u8),
        SlotMix(u16, u8),
        Tempo,
        /// The main swing ([`MAIN_SWING`]).
        MainSwing,
        /// The main pitch ([`MAIN_PITCH`]).
        MainPitch,
        /// Channel, parameter index of its plugin.
        ChannelParam(u16, u16),
        /// Mixer track, slot, parameter index of the slot's plugin.
        SlotParam(u16, u8, u16),
        Other(u32),
    }

    pub fn decode(t: u32) -> Target {
        if t == TEMPO {
            return Target::Tempo;
        }
        if t == MAIN_SWING {
            return Target::MainSwing;
        }
        if t == MAIN_PITCH {
            return Target::MainPitch;
        }
        let hi = (t >> 16) as u16;
        let lo = t as u16;
        if (0x7000..0x7000 + 128 * 64).contains(&hi) && lo >= PLUGIN_PARAM {
            let loc = hi - 0x7000;
            if loc % 64 < 10 {
                return Target::SlotParam(loc / 64, (loc % 64) as u8, lo - PLUGIN_PARAM);
            }
        }
        if hi < 0x4000 && lo >= PLUGIN_PARAM {
            return Target::ChannelParam(hi, lo - PLUGIN_PARAM);
        }
        // Mixer places from FL 24.2 on (spec: flp/layouts.md "Mixer places", "Parameter ids in an automation link").
        if (0x7000..0x7000 + 127 * 64).contains(&hi) && (hi - 0x7000) % 64 < 10 {
            let (track, slot) = ((hi - 0x7000) / 64, ((hi - 0x7000) % 64) as u8);
            let id = lo as u8;
            return match lo >> 8 {
                0x1F if id == SLOT_ON => Target::SlotOn(track, slot),
                0x1F if id == SLOT_MIX => Target::SlotMix(track, slot),
                _ if slot != 0 => Target::Other(t),
                // Send levels: 0x2000 + d, and 0x1F00 + 64 + d as in the mixer's records.
                0x20 if lo - SEND < 127 => Target::MixerSend(track, lo - SEND),
                0x1F => match id {
                    64..=190 => Target::MixerSend(track, u16::from(id - 64)),
                    MIXER_VOLUME => Target::MixerVolume(track),
                    MIXER_PAN => Target::MixerPan(track),
                    MIXER_SEPARATION => Target::MixerSeparation(track),
                    EQ_GAIN..=0xD2 => Target::MixerEq(track, id - EQ_GAIN, 0),
                    EQ_FREQ..=0xDA => Target::MixerEq(track, id - EQ_FREQ, 1),
                    EQ_WIDTH..=0xE2 => Target::MixerEq(track, id - EQ_WIDTH, 2),
                    _ => Target::Other(t),
                },
                _ => Target::Other(t),
            };
        }
        if hi < 0x4000 {
            return match lo {
                CHANNEL_VOLUME => Target::ChannelVolume(hi),
                CHANNEL_PAN => Target::ChannelPan(hi),
                CHANNEL_PITCH => Target::ChannelPitch(hi),
                CHANNEL_ON => Target::ChannelOn(hi),
                CHANNEL_MIXER_TRACK => Target::ChannelMixerTrack(hi),
                CHANNEL_CUTOFF | CHANNEL_RESONANCE | CHANNEL_PAN_OFFSET | CHANNEL_VOLUME_MULT | CHANNEL_MOD_X | CHANNEL_MOD_Y => {
                    Target::ChannelLevel(hi, lo)
                }
                _ => Target::Other(t),
            };
        }
        Target::Other(t)
    }

    /// Target `t` after mixer places moved: `track` gives a track's new index (its own settings: volume, pan, stereo
    /// separation, equaliser, sends, and a send's destination), `slot` a slot's new track and slot (its switch, mix
    /// level and plugin parameters). `None` from either: the place is gone, and so is the target. Other targets stay.
    pub fn moved(t: u32, track: &dyn Fn(u16) -> Option<u16>, slot: &dyn Fn(u16, u8) -> Option<(u16, u8)>) -> Option<u32> {
        let place = |track: u16| u32::from(0x7000 + track * 64) << 16;
        Some(match decode(t) {
            Target::SlotParam(tr, k, p) => slot(tr, k).map(|(tr, k)| slot_param(tr, k, p))?,
            Target::SlotOn(tr, k) => slot(tr, k).map(|(tr, k)| self::slot(tr, k, SLOT_ON))?,
            Target::SlotMix(tr, k) => slot(tr, k).map(|(tr, k)| self::slot(tr, k, SLOT_MIX))?,
            Target::MixerVolume(tr) | Target::MixerPan(tr) | Target::MixerSeparation(tr) | Target::MixerEq(tr, ..) => place(track(tr)?) | (t & 0xFFFF),
            // Both forms of a send keep theirs: 0x2000 + d, or 0x1F00 + 64 + d.
            Target::MixerSend(tr, d) => {
                let d = track(d)?;
                place(track(tr)?) | u32::from(if (t >> 8) as u8 == 0x20 { SEND + d } else { 0x1F00 | (64 + d) })
            }
            _ => t,
        })
    }

    /// Target `t` after channels moved: `ch` gives a channel's new index (channel targets keep the channel in the high
    /// half, spec: flp/events/automation.md "Targets"); `None`: the channel is gone, and so is the target. The tempo and
    /// other places stay.
    pub fn moved_channel(t: u32, ch: impl Fn(u16) -> Option<u16>) -> Option<u32> {
        let hi = (t >> 16) as u16;
        if t == TEMPO || hi >= 0x4000 {
            return Some(t);
        }
        ch(hi).map(|n| channel(n, t as u16))
    }

    /// Bipolar targets centre at 0.5.
    pub fn bipolar(t: u32) -> bool {
        matches!(
            decode(t),
            Target::ChannelPan(_)
                | Target::ChannelPitch(_)
                | Target::ChannelLevel(_, CHANNEL_PAN_OFFSET | CHANNEL_VOLUME_MULT | CHANNEL_MOD_X | CHANNEL_MOD_Y)
                | Target::MixerPan(_)
                | Target::MixerSeparation(_)
                | Target::MixerEq(_, _, 0)
                | Target::MainPitch
        )
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Targets follow mixer places that move: a slot's to its new track and slot, a track's own (and a send's
        /// destination) to its new index; a place that goes takes its targets with it; other targets stay.
        #[test]
        fn targets_follow_moved_mixer_places() {
            // Track 3 and 5 swap; slot 2 of track 3 moves to slot 7 of track 4; track 6 goes.
            let track = |t: u16| match t {
                3 => Some(5),
                5 => Some(3),
                6 => None,
                t => Some(t),
            };
            let slot = |t: u16, k: u8| if (t, k) == (3, 2) { Some((4, 7)) } else { track(t).map(|t| (t, k)) };
            let m = |t: u32| moved(t, &track, &slot);
            assert_eq!(m(slot_param(3, 2, 40)), Some(slot_param(4, 7, 40)));
            assert_eq!(m(self::slot(3, 2, SLOT_MIX)), Some(self::slot(4, 7, SLOT_MIX)));
            assert_eq!(m(self::slot(3, 0, SLOT_ON)), Some(self::slot(5, 0, SLOT_ON)), "slot 0 is a slot, not the track");
            assert_eq!(m(self::slot(5, 9, SLOT_ON)), Some(self::slot(3, 9, SLOT_ON)));
            assert_eq!(m(mixer(3, MIXER_VOLUME)), Some(mixer(5, MIXER_VOLUME)));
            assert_eq!(m(mixer(5, EQ_FREQ + 1)), Some(mixer(3, EQ_FREQ + 1)));
            assert_eq!(m(send(3, 5)), Some(send(5, 3)), "the send's destination too");
            let old_send = u32::from(0x7000 + 3 * 64u16) << 16 | 0x1F00 | (64 + 1);
            assert_eq!(decode(m(old_send).unwrap()), Target::MixerSend(5, 1));
            assert_eq!(m(mixer(6, MIXER_PAN)), None);
            assert_eq!(m(send(1, 6)), None);
            assert_eq!(m(slot_param(6, 1, 0)), None);
            for t in [channel(3, CHANNEL_VOLUME), channel_param(5, 2), TEMPO, mixer(1, MIXER_VOLUME)] {
                assert_eq!(m(t), Some(t));
            }
        }

        // spec: plugins/plugin-parameters.md §3
        #[test]
        fn plugin_parameter_targets() {
            assert_eq!(channel_param(2, 5), 0x0002_8005);
            assert_eq!(decode(0x0002_8005), Target::ChannelParam(2, 5));
            // Insert 1, slot 0: location 0x7040; slot 9 of the master: 0x7009.
            assert_eq!(slot_param(1, 0, 13), 0x7040_800D);
            assert_eq!(decode(0x7040_800D), Target::SlotParam(1, 0, 13));
            assert_eq!(decode(slot_param(0, 9, 0)), Target::SlotParam(0, 9, 0));
            assert_eq!(decode(slot_param(125, 3, 0x7FFF)), Target::SlotParam(125, 3, 0x7FFF));
            // A container's members (Lemon Studio's): id times 2048 plus the item.
            assert_eq!(member_item(1, 0), Some(2048));
            assert_eq!(member_item(15, MEMBER_DRY), Some(0x7FFF));
            assert_eq!(member_item(16, 0), None);
            assert_eq!(member_item(0, 3), None);
            assert_eq!(member_item(2, MEMBER_ITEMS), None);
            assert_eq!(member_of(2 * 2048 + 7), Some((2, 7)));
            assert_eq!(member_of(2047), None);
            assert_eq!(decode(slot_param(3, 1, member_item(15, MEMBER_WET).unwrap())), Target::SlotParam(3, 1, 15 * 2048 + MEMBER_WET));
            // The mixer track's own controls are not slot parameters.
            assert_eq!(decode(mixer(1, MIXER_VOLUME)), Target::MixerVolume(1));
            assert_eq!(decode(channel(3, CHANNEL_PAN)), Target::ChannelPan(3));
            assert!(!bipolar(slot_param(1, 0, 0)));
        }

        // spec: flp/events/automation.md "Targets"; flp/layouts.md "Parameter ids in an automation link"
        #[test]
        fn mixer_targets() {
            assert_eq!(decode(0x7001_1F01), Target::SlotMix(0, 1), "master slot 1 mix");
            assert_eq!(slot(0, 1, SLOT_MIX), 0x7001_1F01);
            assert_eq!(decode(slot(3, 9, SLOT_ON)), Target::SlotOn(3, 9));
            assert_eq!(decode(slot(3, 0, SLOT_ON)), Target::SlotOn(3, 0));
            assert_eq!(decode(0x7280_1FC0), Target::MixerVolume(10), "Insert 10 volume");
            assert_eq!(decode(mixer(4, MIXER_SEPARATION)), Target::MixerSeparation(4));
            assert_eq!(decode(mixer(2, EQ_GAIN + 1)), Target::MixerEq(2, 1, 0));
            assert_eq!(decode(mixer(2, EQ_FREQ + 2)), Target::MixerEq(2, 2, 1));
            assert_eq!(decode(mixer(2, EQ_WIDTH)), Target::MixerEq(2, 0, 2));
            assert_eq!(decode(mixer(2, 0xD3)), Target::Other(mixer(2, 0xD3)));
            // Send to track 85: 0x2055 at the sending track's place; the records' 0x1F00 + 64 + d form too.
            assert_eq!(decode(send(5, 85)), Target::MixerSend(5, 85));
            assert_eq!(send(5, 85) & 0xFFFF, 0x2055);
            assert_eq!(decode(mixer(5, 64 + 126)), Target::MixerSend(5, 126));
            // Track settings at a slot's place are nothing.
            assert_eq!(decode(slot(1, 2, MIXER_VOLUME)), Target::Other(slot(1, 2, MIXER_VOLUME)));
            assert!(bipolar(mixer(1, MIXER_SEPARATION)) && bipolar(mixer(1, EQ_GAIN)) && !bipolar(mixer(1, EQ_FREQ)));
            // spec: audio/voice-levels.md "Values from automation"
            assert_eq!(decode(channel(3, CHANNEL_CUTOFF)), Target::ChannelLevel(3, 2));
            assert_eq!(decode(channel(3, CHANNEL_MOD_Y)), Target::ChannelLevel(3, 0x14));
            assert_eq!(decode(channel(3, 0x12)), Target::Other(0x0003_0012));
            assert!(bipolar(channel(0, CHANNEL_VOLUME_MULT)) && !bipolar(channel(0, CHANNEL_CUTOFF)));
        }

        /// The channel rack's swing knob, mixer box and LED as targets (spec: flp/events/automation.md "Targets", measured
        /// 2026-11-02): ids, names in both directions, and the values a clip's level gives, with the measured examples.
        #[test]
        fn rack_targets_and_their_scales() {
            assert_eq!(decode(0x4000_0001), Target::MainSwing);
            assert_eq!(MAIN_SWING, 0x4000_0001);
            assert_eq!(channel(3, CHANNEL_MIXER_TRACK), 0x0003_0008);
            assert_eq!(decode(0x0003_0008), Target::ChannelMixerTrack(3));
            assert_eq!(channel(2, CHANNEL_ON), 0x0002_0007);
            assert_eq!(decode(0x0002_0007), Target::ChannelOn(2));
            // Neighbours stay what they were.
            assert_eq!(decode(0x4000_0003), Target::Other(0x4000_0003));
            assert_eq!(decode(channel(2, 9)), Target::Other(0x0002_0009));
            for t in [MAIN_SWING, channel(0, CHANNEL_ON), channel(0, CHANNEL_MIXER_TRACK)] {
                assert!(!bipolar(t), "{t:#010x}");
            }
            assert_eq!(point_range(Target::MainSwing), Some((0.0, 128.0)));
            assert_eq!(point_range(Target::ChannelOn(0)), Some((0.0, 1.0)));
            assert_eq!(point_range(Target::ChannelMixerTrack(0)), Some((0.0, 500.0)));

            // Main swing: v × 128 to the nearest step.
            for (v, swing) in [(0.25, 32), (0.333, 43), (0.01, 1), (1.0, 128), (0.0, 0), (0.5, 64)] {
                assert_eq!(swing_of(v), swing, "{v}");
            }
            // The mixer track: v × 500 as a 32-bit float, half up, at most the last insert.
            for (v, track) in [(0.001, 1), (0.0029, 1), (0.0031, 2), (0.004, 2), (0.005, 2), (0.0051, 3), (0.01, 5), (0.0, 0)] {
                assert_eq!(mixer_track_of(v, 125), track, "{v}");
            }
            assert_eq!(mixer_track_of(0.05, 16), 16, "0.05 and more: the last insert of a 16-insert project");
            assert_eq!(mixer_track_of(1.0, 16), 16);
            assert_eq!(mixer_track_level(2), 0.004, "a new clip at Insert 2");
            for track in 0..=125 {
                assert_eq!(mixer_track_of(mixer_track_level(track), 125), track);
            }
            // The switch: on from 0.5.
            for (v, on) in [(0.5, true), (0.5001, true), (0.4999, false), (0.0, false), (1.0, true)] {
                assert_eq!(channel_on(v), on, "{v}");
            }
        }

        /// Initial values in stored units and back (spec: ui/settings-choices.md "Advanced: Initialize controls
        /// automatically"): the measured record is channel 0's volume at 10000, the knob's default.
        #[test]
        fn initial_values_convert_to_and_from_automation_values() {
            use crate::InitControl;
            let vol = InitControl::from_unit(channel(0, CHANNEL_VOLUME), 10000.0 / 12800.0).unwrap();
            assert_eq!(vol, InitControl { head: 0, target: 0, value: 10000 });
            let bytes = vol.to_bytes();
            assert_eq!(bytes, [0, 0, 0, 0, 0, 0, 0, 0, 0x10, 0x27, 0, 0]);
            assert_eq!(InitControl::from_bytes(&bytes), vol);
            for (t, stored) in [
                (channel(3, CHANNEL_PAN), 3200),
                (channel(3, CHANNEL_PITCH), -1200),
                (mixer(2, MIXER_VOLUME), 12800),
                (mixer(2, MIXER_PAN), -6400),
                (mixer(2, MIXER_SEPARATION), 32),
                (mixer(2, EQ_GAIN + 1), -900),
                (mixer(2, EQ_FREQ), 33145),
                (send(2, 5), 8000),
                (slot(1, 3, SLOT_ON), 0),
                (slot(1, 3, SLOT_MIX), 6400),
                (TEMPO, 140000),
            ] {
                let c = InitControl { head: 0, target: t, value: stored };
                let v = c.unit().unwrap();
                assert_eq!(InitControl::from_unit(t, v), Some(c), "{t:#010x}");
            }
            // The channel rack's controls in their own units (spec: flp/engine-events.md "Channel rack records"): the main
            // swing 0..128 as event 11 keeps it (swing 64 → 64), the mixer box's track number (Insert 2 → 2), the LED's
            // 1 = on.
            assert_eq!(InitControl::from_unit(InitControl::MAIN_SWING, 0.5), Some(InitControl { head: 0, target: InitControl::MAIN_SWING, value: 64 }));
            assert_eq!(InitControl::from_unit(channel(1, CHANNEL_MIXER_TRACK), 0.004).map(|c| c.value), Some(2));
            assert_eq!(InitControl::from_unit(channel(1, CHANNEL_ON), 1.0).map(|c| c.value), Some(1));
            assert_eq!(InitControl::from_unit(channel(1, CHANNEL_ON), 0.4999).map(|c| c.value), Some(0));
            for (t, stored) in [(MAIN_SWING, 64), (MAIN_SWING, 128), (channel(1, CHANNEL_MIXER_TRACK), 2), (channel(1, CHANNEL_MIXER_TRACK), 125), (channel(1, CHANNEL_ON), 1), (channel(1, CHANNEL_ON), 0)] {
                let c = InitControl { head: 0, target: t, value: stored };
                assert_eq!(InitControl::from_unit(t, c.unit().unwrap()), Some(c), "{t:#010x} {stored}");
            }
            assert_eq!(InitControl { head: 0, target: channel(1, CHANNEL_MIXER_TRACK), value: 2 }.unit(), Some(0.004));
            // Units not known: kept, not converted.
            for t in [channel_param(0, 4), slot_param(1, 0, 2), InitControl::MAIN_VOLUME, channel(0, CHANNEL_CUTOFF)] {
                assert_eq!(InitControl::from_unit(t, 0.5), None);
                assert_eq!(InitControl { head: 0, target: t, value: 7 }.unit(), None);
            }
        }
    }
}

impl Automation {
    /// The first target: the one the clip is named after and whose values the playlist shows.
    pub fn target(&self) -> Option<u32> {
        self.targets.first().copied()
    }

    /// The curve's value at `beat` (clamped to the first / last point), shaped per segment mode as the walk plays it
    /// (spec: audio/automation.md "Segment shapes"). At a point's own beat it is that point's level.
    pub fn value_at(&self, beat: f64) -> Option<f64> {
        curve::value_at(&self.points, beat)
    }
}

// spec: audio/audio-clips.md "Fades and clip gain"
#[cfg(test)]
mod bar_tests {
    use super::Project;

    fn bar(ppq: u16, bar: Option<(u16, u16)>) -> Project {
        Project { ppq, bar, ..Project::default() }
    }

    #[test]
    fn the_beat_is_the_bars_steps() {
        assert_eq!(bar(96, None).beat_ticks(), 96);
        assert_eq!(bar(96, Some((3, 2))).beat_ticks(), 48, "an eighth in 3/8");
        assert_eq!(bar(96, Some((3, 8))).beat_ticks(), 192, "a half in 3/2");
        assert_eq!(bar(192, Some((5, 3))).beat_ticks(), 144, "3 steps make no signature");
        assert_eq!(bar(96, Some((3, 2))).bar_ticks(), 3 * 48);
    }

    #[test]
    fn the_ticks_run_at_the_tempo_times_the_steps_over_four() {
        assert_eq!(bar(96, None).tick_tempo(140.0), 140.0);
        assert_eq!(bar(96, Some((7, 4))).tick_tempo(140.0), 140.0);
        assert_eq!(bar(96, Some((3, 2))).tick_tempo(140.0), 70.0);
        assert_eq!(bar(96, Some((3, 8))).tick_tempo(140.0), 280.0);
        assert_eq!(bar(96, Some((5, 3))).tick_tempo(140.0), 105.0);
        // A beat lasts 60 / tempo seconds whatever the bar.
        for b in [None, Some((3, 2)), Some((3, 8)), Some((5, 3))] {
            let p = bar(96, b);
            let secs = f64::from(p.beat_ticks()) / 96.0 * 60.0 / p.tick_tempo(140.0);
            assert!((secs - 60.0 / 140.0).abs() < 1e-12, "{b:?}: {secs}");
        }
    }
}

#[cfg(test)]
mod fade_tests {
    use super::fade_curve;

    const TENSIONS: [f64; 13] = [-64.0, -32.0, -8.0, -4.736, -1.0, -0.5, 0.0, 0.5, 1.0, 2.289, 3.36, 8.0, 64.0];

    #[test]
    fn ends_and_rise() {
        for t in TENSIONS {
            assert_eq!(fade_curve(0.0, t), 0.0, "t {t}");
            assert!((fade_curve(1.0, t) - 1.0).abs() < 1e-15, "t {t}");
            // Rises for any tension (and stays put outside 0..1).
            let v: Vec<f64> = (0..=1000).map(|k| fade_curve(f64::from(k) / 1000.0, t)).collect();
            assert!(v.windows(2).all(|w| w[1] > w[0]), "t {t}");
            assert_eq!((fade_curve(-0.5, t), fade_curve(1.5, t)), (fade_curve(0.0, t), fade_curve(1.0, t)));
        }
    }

    #[test]
    fn tension_zero_is_the_raised_cosine() {
        for k in 0..=100 {
            let x = f64::from(k) / 100.0;
            let s = 0.5 - 0.5 * (std::f64::consts::PI * x).cos();
            assert_eq!(fade_curve(x, 0.0), s);
            // The formula's limit near 0, and below 1e-6 the cosine itself.
            assert!((fade_curve(x, 1e-5) - s).abs() < 1e-5 && (fade_curve(x, -1e-5) - s).abs() < 1e-5);
            assert_eq!((fade_curve(x, 9e-7), fade_curve(x, -9e-7)), (s, s));
        }
    }

    #[test]
    fn the_middle() {
        for t in TENSIONS.into_iter().filter(|&t| t != 0.0) {
            let r = (1.0 + t.abs()).sqrt();
            let want = if t > 0.0 { r / (1.0 + r) } else { 1.0 / (1.0 + r) };
            assert!((fade_curve(0.5, t) - want).abs() < 1e-12, "t {t}");
        }
        // The two values measured (spec): +3.36 gives 0.676, -4.83 gives 0.293.
        assert!((fade_curve(0.5, 3.36) - 0.676).abs() < 5e-4);
        assert!((fade_curve(0.5, -4.83) - 0.293).abs() < 5e-4);
    }

    #[test]
    fn negative_tension_is_the_positive_turned_half_a_turn() {
        for t in TENSIONS {
            for k in 0..=100 {
                let x = f64::from(k) / 100.0;
                assert!((fade_curve(x, -t) - (1.0 - fade_curve(1.0 - x, t))).abs() < 1e-12, "t {t} x {x}");
            }
        }
    }

    #[test]
    fn a_fade_in_at_t_and_a_fade_out_at_minus_t_add_up_to_one() {
        // Over one span: x into it is x for the fade-in and 1 - x (the time to the end) for the fade-out.
        for t in TENSIONS {
            for k in 0..=1000 {
                let x = f64::from(k) / 1000.0;
                let sum = fade_curve(x, t) + fade_curve(1.0 - x, -t);
                assert!((sum - 1.0).abs() < 1e-12, "t {t} x {x}: {sum}");
            }
        }
    }
}

#[cfg(test)]
mod scale_tests {
    use super::*;

    /// Bit `pc` for each named pitch class.
    fn keys(pcs: &[u8]) -> u16 {
        pcs.iter().fold(0, |k, &pc| k | 1 << pc)
    }

    /// The scales FL shaded (spec: ui/piano-scale-highlighting.md §2).
    #[test]
    fn scales_at_a_root_are_the_measured_rows() {
        assert_eq!(scale_keys(0, 0), keys(&[0, 2, 4, 5, 7, 9, 11]), "C Major: the piano's white keys");
        assert_eq!(scale_keys(0, 3), keys(&[3, 5, 7, 8, 10, 0, 2]), "D# Major");
        assert_eq!(scale_keys(0, 2), keys(&[2, 4, 6, 7, 9, 11, 1]), "D Major");
        assert_eq!(scale_keys(9, 5), keys(&[5, 7, 8, 10, 0, 2, 4]), "F Minor Melodic");
        assert_eq!(scale_keys(12, 9), keys(&[9, 0, 2, 4, 7]), "A Minor Pentatonic");
    }

    #[test]
    fn modes_and_their_rows_and_labels() {
        let h = |mode, root| ScaleHighlight { mode, root };
        assert_eq!(ScaleHighlight::default(), h(ScaleHighlight::BLACK_NOTES, 0), "a project without event 243");
        assert_eq!(h(-1, 0).light_keys(), Some(0xFFF), "Default: every row light");
        assert_eq!(h(-2, 7).light_keys(), Some(scale_keys(0, 0)), "Black notes ignores the root");
        assert_eq!(h(-3, 0).light_keys(), None, "Automatic depends on the notes");
        assert_eq!(h(0, 2).light_keys(), Some(scale_keys(0, 2)));
        assert_eq!(h(99, 4).light_keys(), Some(scale_keys(0, 0)), "an unknown mode shades as Black notes");
        assert_eq!((h(0, 2).label_root(), h(-2, 5).label_root(), h(-3, 5).label_root()), (2, 0, 0), "labels on a scale's root, else C");
        let d = h(9, 5);
        assert_eq!(d.to_bytes(), [9, 0, 0, 0, 5, 0, 0, 0]);
        assert_eq!(ScaleHighlight::from_bytes(&[0xfd, 0xff, 0xff, 0xff, 0, 0, 0, 0]), Some(h(-3, 0)));
        assert_eq!(ScaleHighlight::from_bytes(&[1, 2, 3]), None);
    }

    /// FL's one measured case: D5, E5, F#5 and A5 gave D Major. The rule beyond it is Lemon Studio's own.
    #[test]
    fn automatic_finds_d_major_from_d_e_f_sharp_a() {
        assert_eq!(detect_scale(keys(&[2, 4, 6, 9]), 2), Some((0, 2)));
        assert_eq!(detect_scale(0, 0), None, "no notes, no scale");
        assert_eq!(detect_scale(keys(&[9, 0, 4]), 9), Some((10, 9)), "A C E from A: the minor on A beats C major");
        assert_eq!(detect_scale(keys(&[0, 4, 7]), 0), Some((0, 0)), "C E G from C: C major");
    }

    /// A key marker shades as its event 101 says; a Default marker shades nothing; other markers are not keys.
    #[test]
    fn key_markers_light_rows() {
        assert_eq!(TimeMarker::key(0, 9, 12).light_keys(), Some(scale_keys(12, 9)));
        assert_eq!(TimeMarker::key(0, 4, -2).light_keys(), Some(scale_keys(0, 0)));
        assert_eq!(TimeMarker::key(0, 4, -1).light_keys(), Some(0xFFF));
        assert_eq!(TimeMarker::new(0, "x").light_keys(), None);
    }
}
