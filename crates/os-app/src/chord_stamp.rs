// Copyright (C) 2026 ItsAlphaNeon
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The piano roll's Chord Stamp: a chord or scale picked from the toolbar's stamp menu; a click in the grid draws all
//! its notes from the clicked key, as a selected group. Also the chord name of the selected notes.
// spec: ui/piano-chord-stamp.md

use os_model::Note;

use crate::chords;

/// What the stamp menu picked (§1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pick {
    /// "(none)" (Shift+N): single notes.
    #[default]
    None,
    /// One of "Melodic - chords" (a place in `NAMED`).
    Named(usize),
    /// Advanced ▸: an entry of the chords file (1..FIRST_SCALE).
    Advanced(usize),
    /// One of "Melodic - scales" (a place in `os_model::SCALES`).
    Scale(usize),
    /// One of "Percussions" (a place in `PERCUSSIONS`).
    Perc(usize),
    /// "Special" ▸ Slide up.
    SlideUp,
}

/// What a "Percussions" entry draws (§3a, measured on FL in 4/4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Perc {
    /// Fill each n steps: sixteen steps of one-step notes from the click, every n steps.
    Fill(u32),
    /// Flam: a grace note of a step's n-th part right before the one-step note, softer; the two are a group.
    Flam(u32),
    /// Roll: one step cut into n equal notes; "dynamic" swells to the last note, "relative" keeps them level.
    Roll(u32, bool),
}

/// "Percussions" in menu order (§1).
pub const PERCUSSIONS: [(&str, Perc); 14] = [
    ("Fill each 1 steps", Perc::Fill(1)),
    ("Fill each 2 steps", Perc::Fill(2)),
    ("Fill each 3 steps", Perc::Fill(3)),
    ("Fill each 4 steps", Perc::Fill(4)),
    ("Fill each 8 steps", Perc::Fill(8)),
    ("Flam fast", Perc::Flam(6)),
    ("Flam med", Perc::Flam(4)),
    ("Flam slow", Perc::Flam(2)),
    ("Roll fast dynamic", Perc::Roll(8, true)),
    ("Roll fast relative", Perc::Roll(8, false)),
    ("Roll med dynamic", Perc::Roll(4, true)),
    ("Roll med relative", Perc::Roll(4, false)),
    ("Roll slow dynamic", Perc::Roll(2, true)),
    ("Roll slow relative", Perc::Roll(2, false)),
];

/// The steps a Fill covers from the click.
const FILL_STEPS: u32 = 16;

/// A flam's grace note, in percent of the drawn velocity (FL: 64 beside 100).
const FLAM_GRACE: u32 = 64;

/// A dynamic roll's velocities in percent of the drawn velocity, as FL drew them at velocity 100 (§3a).
fn roll_swell(n: u32) -> &'static [u32] {
    match n {
        8 => &[35, 44, 53, 63, 72, 82, 91, 100],
        4 => &[32, 56, 81, 100],
        _ => &[51, 100],
    }
}

/// One note of a rhythm stamp: ticks from the click (a flam's grace note is before it), key offset, length, velocity
/// in percent of the drawn one, and whether it slides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub at: i64,
    pub key: i32,
    pub len: u32,
    pub vel: u32,
    pub slide: bool,
}

/// The notes a Percussions entry or Slide up draws for steps of `step` ticks, the note at the click first, and
/// whether they are one group (§3a). `None` for the chords and scales.
pub fn hits(p: Pick, step: u32) -> Option<(Vec<Hit>, bool)> {
    let hit = |at: i64, len: u32, vel: u32| Hit { at, key: 0, len: len.max(1), vel, slide: false };
    Some(match p {
        Pick::Perc(i) => match PERCUSSIONS.get(i)?.1 {
            Perc::Fill(n) => ((0..FILL_STEPS).step_by(n.max(1) as usize).map(|k| hit(i64::from(k * step), step, 100)).collect(), false),
            Perc::Flam(d) => {
                let g = (step / d).max(1);
                (vec![hit(0, step, 100), hit(-i64::from(g), g, FLAM_GRACE)], true)
            }
            Perc::Roll(n, dynamic) => {
                let len = (step / n).max(1);
                let swell = roll_swell(n);
                ((0..n).map(|k| hit(i64::from(k * len), len, if dynamic { swell[k as usize] } else { 100 })).collect(), false)
            }
        },
        // The slide note on the clicked key over a plain note an octave below, both half a step long.
        Pick::SlideUp => {
            let len = (step / 2).max(1);
            (vec![Hit { slide: true, ..hit(0, len, 100) }, Hit { key: -12, ..hit(0, len, 100) }], true)
        }
        _ => return None,
    })
}

/// "Melodic - chords" (§1), with the keys each stamps above its root. FL measured: Major = root, +4, +7 (§3); the
/// others are the chords their names say, root position.
pub const NAMED: [(&str, &[i32]); 13] = [
    ("Augmented", &[0, 4, 8]),
    ("Diminished", &[0, 3, 6]),
    ("Fifth", &[0, 7]),
    ("Fifth 9th", &[0, 7, 14]),
    ("Fifth Octave", &[0, 7, 12]),
    ("Major", &[0, 4, 7]),
    ("Major 7th", &[0, 4, 7, 11]),
    ("Minor", &[0, 3, 7]),
    ("Minor 7th", &[0, 3, 7, 10]),
    ("Minor 9th", &[0, 3, 7, 10, 14]),
    ("Octave", &[0, 12]),
    ("Suspended 2", &[0, 2, 7]),
    ("Suspended 4", &[0, 5, 7]),
];

/// The stamp: what is picked, and "Only one" (back to (none) after one stamp).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stamp {
    pub pick: Pick,
    pub only_one: bool,
}

impl Stamp {
    pub fn on(&self) -> bool {
        self.pick != Pick::None
    }
}

/// The undo step of a stamp.
pub const STEP: &str = "Piano roll add note";

/// An Advanced ▸ entry's label: the chords file's short name, as FL's menu shows it (§2: "MajB5").
pub fn advanced_label(k: usize) -> &'static str {
    match chords::label(k) {
        "Majb5" => "MajB5",
        l => l,
    }
}

/// The Advanced ▸ entries in menu order (§2): by label, ignoring case and hyphens, digit runs taken as numbers.
pub fn advanced_order() -> Vec<usize> {
    let mut ks: Vec<usize> = (1..chords::FIRST_SCALE).collect();
    ks.sort_by(|&a, &b| natural_key(advanced_label(a)).cmp(&natural_key(advanced_label(b))));
    ks
}

/// A sort key for natural order: runs of digits as numbers, other characters lower-cased, hyphens dropped.
fn natural_key(s: &str) -> Vec<(u32, char)> {
    let mut out = Vec::new();
    let mut num: Option<u32> = None;
    for c in s.chars() {
        if let Some(d) = c.to_digit(10) {
            num = Some(num.unwrap_or(0) * 10 + d);
            continue;
        }
        if let Some(n) = num.take() {
            out.push((0, char::from_u32(n).unwrap_or('\0')));
        }
        if c != '-' {
            out.push((1, c.to_ascii_lowercase()));
        }
    }
    if let Some(n) = num {
        out.push((0, char::from_u32(n).unwrap_or('\0')));
    }
    out
}

/// The keys a pick stamps from `root` (§3): a chord's keys; a scale's keys over one octave up from the root.
pub fn keys(p: Pick, root: i32) -> Vec<i32> {
    match p {
        Pick::None | Pick::Perc(_) | Pick::SlideUp => vec![root],
        Pick::Named(i) => NAMED.get(i).map_or(vec![root], |(_, iv)| iv.iter().map(|d| root + d).collect()),
        Pick::Advanced(k) => {
            let mut out = vec![root];
            let mut key = root;
            for &iv in chords::entry(k).map_or(&[][..], |e| e.intervals) {
                key += i32::from(iv);
                out.push(key);
            }
            out
        }
        Pick::Scale(i) => {
            let set = os_model::scale_keys(i, root.rem_euclid(12) as u8);
            (0..12).map(|d| root + d).filter(|k| set & (1 << k.rem_euclid(12)) != 0).collect()
        }
    }
}

/// A click at `tick` on row `key` with a stamp picked (§3): its notes from the row's key, each on the scale while Snap
/// to scale is on, all as long as a new note, made one new group. Returns their indices, the clicked key's first.
pub fn stamp(s: &mut crate::app::State, ch: u16, tick: u32, key: i32, st: Stamp) -> Vec<usize> {
    // Percussions and Slide up (§3a): a rhythm on the clicked key, in steps of a 16th. Notes that would start before
    // the pattern or past the keys are left out.
    let step = u32::from(s.session.project.ppq.max(4)) / 4;
    if let Some((hits, grouped)) = hits(st.pick, step) {
        let key = crate::scale_snap::drawn_free(s, tick, key, 0.5);
        let group = if grouped { crate::note_groups::free_group(crate::piano::notes(&s.session)) } else { 0 };
        let mut out = Vec::new();
        for h in hits {
            let (at, k) = (i64::from(tick) + h.at, key + h.key);
            if at < 0 || !(0..=crate::piano::TOP_KEY).contains(&k) {
                continue;
            }
            let i = crate::piano::add_note(s, ch, at as u32, k);
            if let Some(n) = crate::piano::pattern_mut(&mut s.session).notes.get_mut(i) {
                n.length = h.len;
                n.velocity = (u32::from(n.velocity) * h.vel / 100).clamp(1, 255) as u8;
                n.unk14 = group;
                if h.slide {
                    n.flags |= Note::SLIDE;
                }
            }
            out.push(i);
        }
        return out;
    }
    let mut done: Vec<i32> = Vec::new();
    for k in keys(st.pick, key) {
        let k = crate::scale_snap::drawn_free(s, tick, k, 0.5);
        if (0..=crate::piano::TOP_KEY).contains(&k) && !done.contains(&k) {
            done.push(k);
        }
    }
    let group = if done.len() > 1 { crate::note_groups::free_group(crate::piano::notes(&s.session)) } else { 0 };
    let mut out = Vec::new();
    for k in done {
        let i = crate::piano::add_note(s, ch, tick, k);
        if let Some(n) = crate::piano::pattern_mut(&mut s.session).notes.get_mut(i) {
            n.unk14 = group;
        }
        out.push(i);
    }
    out
}

/// The chord the keys make (§4): the chords file's first chord (1..FIRST_SCALE) whose pitch classes are exactly the
/// keys', with the root it has. The lowest key's pitch class is tried as the root first.
pub fn detect(keys: &[i32]) -> Option<(u8, usize)> {
    let mut pcs = [false; 12];
    for k in keys {
        pcs[k.rem_euclid(12) as usize] = true;
    }
    if pcs.iter().filter(|&&b| b).count() < 2 {
        return None;
    }
    let low = keys.iter().min()?.rem_euclid(12) as u8;
    let roots = std::iter::once(low).chain((0..12u8).filter(move |&r| r != low));
    for root in roots {
        if !pcs[usize::from(root)] {
            continue;
        }
        if let Some(k) = (1..chords::FIRST_SCALE).find(|&k| chords::classes(k, root) == pcs) {
            return Some((root, k));
        }
    }
    None
}

/// The chord name of notes (§4): the root's name, then the chord's short name.
pub fn name_of(notes: &[Note]) -> Option<String> {
    let keys: Vec<i32> = notes.iter().map(|n| i32::from(n.key)).collect();
    name_of_keys(&keys)
}

/// The chord name of keys, as `name_of` gives it for notes.
pub fn name_of_keys(keys: &[i32]) -> Option<String> {
    let (root, k) = detect(keys)?;
    Some(format!("{} {}", os_model::NOTE_NAMES[usize::from(root)], advanced_label(k)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_stamp_their_keys() {
        assert_eq!(keys(Pick::Named(5), 48), [48, 52, 55], "Major on C4, as FL stamped it");
        assert_eq!(keys(Pick::Advanced(1), 60), [60, 64, 67], "the chords file's Major");
        assert_eq!(keys(Pick::Scale(0), 60), [60, 62, 64, 65, 67, 69, 71], "Major (Ionian) over one octave");
        assert_eq!(keys(Pick::Scale(0), 62), [62, 64, 66, 67, 69, 71, 73], "D major from D");
    }

    /// A stamp near the top of the key range drops the keys past it, snapped or not, instead of piling them on the top
    /// key.
    #[test]
    fn a_stamp_drops_keys_past_the_range() {
        let mut app = crate::app::App::new(None);
        app.state.selected_channel = 4;
        let ch = crate::piano::channel(&app.state).unwrap();
        crate::edit::notes::put_scale_highlight(&mut app.state.session, os_model::ScaleHighlight { mode: 0, root: 0 });
        let octave = Stamp { pick: Pick::Named(10), only_one: false };
        for snap in [false, true] {
            app.state.piano.scale_snap.notes = snap;
            crate::piano::pattern_mut(&mut app.state.session).notes.clear();
            stamp(&mut app.state, ch, 0, 124, octave);
            let keys: Vec<u16> = crate::piano::notes(&app.state.session).iter().map(|n| n.key).collect();
            assert_eq!(keys, [124], "snap {snap}: the octave above 124 is past the top");
        }
    }

    /// Percussions and Slide up draw what FL drew at 96 ticks to the beat, a click at tick 1152 on a key, velocity 100.
    #[test]
    fn percussions_and_slide_up_draw_fls_notes() {
        let mut app = crate::app::App::new(None);
        app.state.selected_channel = 4;
        let ch = crate::piano::channel(&app.state).unwrap();
        assert_eq!(app.state.session.project.ppq, 96);
        app.state.piano.last_len = 96;
        let mut drawn = |pick: Pick, tick: u32| {
            crate::piano::pattern_mut(&mut app.state.session).notes.clear();
            let idx = stamp(&mut app.state, ch, tick, 60, Stamp { pick, only_one: false });
            assert_eq!(crate::piano::notes(&app.state.session)[idx[0]].position, tick, "the clicked note is first");
            let mut v: Vec<(u32, u16, u32, u8, bool, bool)> =
                crate::piano::notes(&app.state.session).iter().map(|n| (n.position, n.key, n.length, n.velocity, n.flags & Note::SLIDE != 0, n.unk14 != 0)).collect();
            v.sort();
            v
        };
        let perc = |name: &str| Pick::Perc(PERCUSSIONS.iter().position(|p| p.0 == name).unwrap());
        let fill3 = drawn(perc("Fill each 3 steps"), 1152);
        assert_eq!(fill3.iter().map(|n| n.0).collect::<Vec<_>>(), [1152, 1224, 1296, 1368, 1440, 1512]);
        assert!(fill3.iter().all(|n| (n.1, n.2, n.3, n.5) == (60, 24, 100, false)));
        assert_eq!(drawn(perc("Fill each 1 steps"), 0).len(), 16);
        assert_eq!(drawn(perc("Flam fast"), 1152), [(1148, 60, 4, 64, false, true), (1152, 60, 24, 100, false, true)]);
        assert_eq!(drawn(perc("Flam slow"), 1152), [(1140, 60, 12, 64, false, true), (1152, 60, 24, 100, false, true)]);
        assert_eq!(drawn(perc("Flam med"), 0), [(0, 60, 24, 100, false, true)], "no room for the grace note before the pattern");
        let roll = drawn(perc("Roll med dynamic"), 1152);
        assert_eq!(roll.iter().map(|n| (n.0, n.2, n.3)).collect::<Vec<_>>(), [(1152, 6, 32), (1158, 6, 56), (1164, 6, 81), (1170, 6, 100)]);
        let roll = drawn(perc("Roll fast relative"), 1152);
        assert_eq!((roll.len(), roll[7].0), (8, 1173));
        assert!(roll.iter().all(|n| (n.2, n.3, n.5) == (3, 100, false)));
        assert_eq!(drawn(Pick::SlideUp, 1152), [(1152, 48, 12, 100, false, true), (1152, 60, 12, 100, true, true)]);
    }

    #[test]
    fn the_advanced_list_is_in_fl_order() {
        let labels: Vec<&str> = advanced_order().into_iter().map(advanced_label).collect();
        assert_eq!(labels.len(), 66);
        assert_eq!(&labels[..8], ["6", "6add9", "6sus4", "7", "7#5", "7#5#9", "7#5b9", "7#9"]);
        assert_eq!(labels[52], "Maj11", "the first column ends with Maj11");
        assert_eq!(
            &labels[53..],
            [
                "Maj13",
                "MajB5",
                "Major",
                "mb5",
                "minor",
                "m-Maj7",
                "m-Maj7add11",
                "m-Maj7add13",
                "m-Maj11",
                "m-Maj13",
                "sus2",
                "sus4",
                "tri"
            ]
        );
    }

    #[test]
    fn chords_are_named_from_their_pitch_classes() {
        assert_eq!(detect(&[48, 52, 55]), Some((0, 1)), "C Major");
        assert_eq!(detect(&[52, 55, 60]), Some((0, 1)), "an inversion still names C");
        assert_eq!(detect(&[57, 60, 64]), Some((9, 5)), "A minor");
        assert_eq!(detect(&[60]), None);
    }
}
