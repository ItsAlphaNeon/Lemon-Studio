// Copyright (C) 2026 ItsAlphaNeon
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Lemon SoundFont Player in Lemon Studio: compiled in like Lemon Drum Sampler, it plays every SoundFont player
//! channel of a project (started from the state the file holds, its font opened from the stored path) and every one
//! added from the picker; saving writes the state it plays back into the channel byte for byte, so the file keeps its
//! own plugin with its font, preset and controls.
//!
// spec: plugins/lemon-soundfont.md §5 (app integration)

#![allow(deprecated)] // writes the project directly at save, as `drums::store` does
use os_model::{Channel, ChannelKind, Project};

use crate::plugins::{Plugins, FX_KEY};

/// The built-in plugin's name (picker, window title).
pub const LEMON_SOUNDFONT: &str = "Lemon SoundFont Player";
/// The plugin id new channels store for it (event 201): the 32-bit player's, which the 64-bit player opens too.
pub const FILE_NAME: &str = "Fruity soundfont player";
/// The 64-bit player's own id.
pub const FILE_NAME_64: &str = "SoundFont Player";

/// Whether file id `id` names the original's SoundFont player (either spelling, any case).
pub fn is_file_name(id: &str) -> bool {
    id.eq_ignore_ascii_case(FILE_NAME) || id.eq_ignore_ascii_case(FILE_NAME_64)
}

/// Whether a channel holds the file's SoundFont player.
pub fn is_soundfont(ch: &Channel) -> bool {
    ch.kind == ChannelKind::Plugin && ch.plugin.as_deref().is_some_and(is_file_name)
}

impl Plugins {
    /// The state the Lemon SoundFont Player on rack row `row` plays, `None` when the row hosts something else.
    pub fn soundfont_file_state(&self, row: usize) -> Option<Vec<u8>> {
        #[cfg(feature = "stock-soundfont")]
        {
            let h = self.hosted.get(&row)?;
            let p = h.lock_for_state()?;
            if p.desc().name != LEMON_SOUNDFONT || !crate::project_plugins::is_builtin(p.desc()) {
                return None;
            }
            lemon_soundfont::params::fl_from_plugin_state(&p.save_state()?)
        }
        #[cfg(not(feature = "stock-soundfont"))]
        {
            let _ = (self, row);
            None
        }
    }
}

/// Before a save: every hosted Lemon SoundFont Player writes the state it plays into its channel (a channel keeps its
/// own spelling of the id).
pub fn store(proj: &mut Project, plugins: &Plugins) {
    for row in plugins.hosted.range(..FX_KEY).map(|(&k, _)| k).collect::<Vec<_>>() {
        let Some(st) = plugins.soundfont_file_state(row) else { continue };
        if let Some(ch) = proj.channels.get_mut(row).filter(|c| c.kind == ChannelKind::Plugin) {
            if !ch.plugin.as_deref().is_some_and(is_file_name) {
                ch.plugin = Some(FILE_NAME.into());
            }
            ch.plugin_state = Some(st);
        }
    }
}

/// The plugin state for a channel's state: the stored font path resolved for the plugin to open (placeholders made
/// real), the stored path kept in the state.
pub fn plugin_state(st: &crate::settings_file::SettingsStore, fl: &[u8]) -> Vec<u8> {
    #[cfg(feature = "stock-soundfont")]
    {
        let stored = lemon_soundfont::params::stored_path(fl);
        let path = if stored.is_empty() { String::new() } else { crate::plugins::resolve_sample(st, &lemon_soundfont::resolve(&stored)) };
        lemon_soundfont::params::plugin_state_from_fl(fl, &path)
    }
    #[cfg(not(feature = "stock-soundfont"))]
    {
        let _ = st;
        fl.to_vec()
    }
}

/// The saved states of new players for a MIDI file's channels (FILE ▸ Import ▸ MIDI file with this channel type):
/// each plays font `font` at the preset nearest its (bank, program) of `wants`, as
/// `lemon_soundfont::sf2::general_midi_preset` chooses it from the font's presets. An error when the font can't be
/// read, has no presets, or has a path a state can't keep (more than 255 characters, or ones past Latin-1).
pub fn general_midi_states(font: &std::path::Path, wants: &[(u16, u8)]) -> Result<Vec<Vec<u8>>, String> {
    #[cfg(feature = "stock-soundfont")]
    {
        let path = font.to_string_lossy();
        if path.chars().count() > 255 || path.chars().any(|c| c as u32 > 255) {
            return Err(format!("{LEMON_SOUNDFONT} can't keep this file's path; move it to a folder with a shorter or plainer name"));
        }
        let ids = lemon_soundfont::sf2::preset_ids(font)?;
        wants
            .iter()
            .map(|&(bank, program)| {
                let (bank, program) = lemon_soundfont::sf2::general_midi_preset(&ids, bank, u16::from(program)).ok_or("the SoundFont has no presets")?;
                let mut st = lemon_soundfont::state::State::default();
                st.set_path(&path);
                st.set_program(bank, program);
                Ok(st.to_bytes())
            })
            .collect()
    }
    #[cfg(not(feature = "stock-soundfont"))]
    {
        let _ = (font, wants);
        Err(format!("this build has no {LEMON_SOUNDFONT}"))
    }
}

/// Hosts Lemon SoundFont Player on every SoundFont player channel without an instance, started from the channel's
/// saved state. A row waiting for the picker's own instance is left to it; a row whose instance failed is not tried
/// again.
pub fn sync_soundfont(s: &mut crate::session::Session) {
    if crate::project_plugins::native_first() {
        return;
    }
    let Some(index) = s.plugins.index_of(LEMON_SOUNDFONT) else { return };
    let pending = s.pending_plugin.map(|(r, _)| r);
    let rows: Vec<usize> = (0..s.project.channels.len())
        .filter(|&r| is_soundfont(&s.project.channels[r]))
        .filter(|&r| !s.hosted_rows.contains(&r) && !s.plugins.wrap_failed.contains(&r) && Some(r) != pending)
        .collect();
    if rows.is_empty() {
        return;
    }
    let mut added = false;
    for row in rows {
        if s.plugins.past_deadline() {
            break;
        }
        let fl = s.project.channels[row].plugin_state.clone().unwrap_or_default();
        match s.plugins.create_with(row, index, Some(&plugin_state(&s.settings, &fl))) {
            Ok(_) => {
                s.hosted_rows.push(row);
                added = true;
            }
            Err(e) => {
                s.plugins.wrap_failed.push(row);
                s.touched.views.push(crate::session::View::Message(format!("{LEMON_SOUNDFONT}: {e}")));
            }
        }
    }
    if added {
        s.transport.set_instruments(s.plugins.instruments());
        s.dirty = true;
    }
    s.touched.repaint = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ids_name_the_player() {
        assert!(is_file_name("Fruity soundfont player"));
        assert!(is_file_name("SoundFont Player"));
        assert!(is_file_name("fruity SoundFont Player"));
        assert!(!is_file_name("Fruity Slicer"));
    }

    /// A channel's state reaches the plugin whole, and its font path is resolved for opening.
    #[cfg(feature = "stock-soundfont")]
    #[test]
    fn the_channel_state_reaches_the_plugin() {
        let mut st = lemon_soundfont::state::State::default();
        st.set_path("C:\\fonts\\piano.sf2");
        let fl = st.to_bytes();
        let blob = plugin_state(&crate::settings_file::SettingsStore::memory(), &fl);
        assert_eq!(lemon_soundfont::params::fl_from_plugin_state(&blob), Some(fl));
        assert!(String::from_utf8_lossy(&blob).contains("piano.sf2"));
    }

    /// An import's states name the font and the preset nearest each channel's program; the drum channel its kit.
    #[cfg(feature = "stock-soundfont")]
    #[test]
    fn general_midi_states_name_the_nearest_preset() {
        let p = std::env::temp_dir().join(format!("lemon-gm-{}.sf2", std::process::id()));
        std::fs::write(&p, gm_font(&[(0, 0), (0, 25), (128, 0)])).unwrap();
        let states = general_midi_states(&p, &[(0, 25), (0, 40), (128, 16)]).unwrap();
        let read = |b: &[u8]| {
            let st = lemon_soundfont::state::State::parse(b).unwrap();
            let raw = st.to_bytes();
            let at = |o: usize| u32::from_le_bytes([raw[o], raw[o + 1], raw[o + 2], raw[o + 3]]);
            (st.path(), at(8), at(4) - 1)
        };
        let path = p.to_string_lossy().into_owned();
        assert_eq!(read(&states[0]), (path.clone(), 0, 25));
        assert_eq!(read(&states[1]), (path.clone(), 0, 0));
        assert_eq!(read(&states[2]), (path, 128, 0));
        assert!(general_midi_states(std::path::Path::new("C:\\no\\such.sf2"), &[(0, 0)]).is_err());
        let _ = std::fs::remove_file(&p);
    }

    /// A font file whose presets are `ids` (bank, program), with no zones or samples: all an import reads.
    #[cfg(feature = "stock-soundfont")]
    fn gm_font(ids: &[(u16, u16)]) -> Vec<u8> {
        fn ck(id: &[u8], body: &[u8]) -> Vec<u8> {
            let mut v = id.to_vec();
            v.extend((body.len() as u32).to_le_bytes());
            v.extend(body);
            v
        }
        let mut phdr = Vec::new();
        for &(bank, program) in ids.iter().chain([&(0, 0)]) {
            phdr.extend([b'p'; 20]);
            phdr.extend(program.to_le_bytes());
            phdr.extend(bank.to_le_bytes());
            phdr.extend([0u8; 14]);
        }
        let mut pdta = b"pdta".to_vec();
        pdta.extend(ck(b"phdr", &phdr));
        let mut sdta = b"sdta".to_vec();
        sdta.extend(ck(b"smpl", &[0u8; 64]));
        let mut body = b"sfbk".to_vec();
        body.extend(ck(b"LIST", &sdta));
        body.extend(ck(b"LIST", &pdta));
        ck(b"RIFF", &body)
    }
}
