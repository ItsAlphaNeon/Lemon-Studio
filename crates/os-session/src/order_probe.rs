// Copyright (C) 2026 ItsAlphaNeon
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! A test plugin that writes down the host's calls in order (tests only): which of activation and the saved state an
//! instance got first. A plugin that works its state out at the sample rate it was given (issue #458: one divided by
//! it) needs the rate first; this one refuses a state that comes before any rate, as such a plugin would fail.

use std::sync::{Arc, Mutex};

use os_host::{Descriptor, Format, Kind};

/// The calls every instance of one probe library got, in order: `activate <rate>`, `state` (taken after a rate),
/// `state before rate` (refused).
pub type Log = Arc<Mutex<Vec<String>>>;

/// A library of one probe plugin named `name`, of `format` and `kind`, logging to `log`.
pub fn available(name: &str, format: Format, kind: Kind, log: &Log) -> crate::plugins::Available {
    let ext = match format {
        Format::Clap => "clap",
        Format::Vst3 => "vst3",
        Format::Vst2 | Format::Native => "dll",
    };
    let desc = Descriptor {
        format,
        // `os_native` lists a native plugin by its folder name.
        id: if format == Format::Native { name.into() } else { format!("probe.{}", name.to_lowercase().replace(' ', "-")) },
        name: name.into(),
        vendor: "Probe".into(),
        version: "1".into(),
        features: vec![],
        kind,
        path: match (format, kind) {
            (Format::Native, Kind::Effect) => format!("C:/FL/Plugins/Fruity/Effects/{name}/{name}_x64.dll"),
            (Format::Native, _) => format!("C:/FL/Plugins/Fruity/Generators/{name}/{name}_x64.dll"),
            _ => format!("C:/Plugins/{name}.{ext}"),
        }
        .into(),
    };
    crate::plugins::Available { lib: Arc::new(ProbeLib(desc.clone(), log.clone())), desc }
}

struct ProbeLib(Descriptor, Log);

impl os_host::Library for ProbeLib {
    fn path(&self) -> &std::path::Path {
        &self.0.path
    }
    fn plugins(&self) -> &[Descriptor] {
        std::slice::from_ref(&self.0)
    }
    fn create(self: Arc<Self>, _: &str) -> Result<os_host::SharedPlugin, String> {
        Ok(Arc::new(Mutex::new(Probe { desc: self.0.clone(), log: self.1.clone(), rate: 0, state: vec![1, 2, 3] })))
    }
}

struct Probe {
    desc: Descriptor,
    log: Log,
    rate: u32,
    state: Vec<u8>,
}

impl Probe {
    fn note(&self, what: String) {
        self.log.lock().unwrap().push(what);
    }
}

impl os_engine::Instrument for Probe {
    fn note_on(&mut self, _: u32, _: u8, _: f32) {}
    fn note_off(&mut self, _: u32, _: u8) {}
    fn process(&mut self, _: u32, _: &mut [f32], _: &mut [f32]) {}
}

impl os_engine::HostedEffect for Probe {
    fn process_fx(&mut self, _: u32, _: &mut [f32], _: &mut [f32]) {}
}

impl os_host::Plugin for Probe {
    fn desc(&self) -> &Descriptor {
        &self.desc
    }
    fn activate(&mut self, rate: u32) -> bool {
        if rate != self.rate {
            self.note(format!("activate {rate}"));
            self.rate = rate;
        }
        true
    }
    fn idle(&mut self) {}
    fn has_editor(&self) -> bool {
        false
    }
    fn editor_open(&self) -> bool {
        false
    }
    fn open_editor(&mut self, _: *mut std::ffi::c_void, _: f32) -> Result<(u32, u32), String> {
        Err("no editor".into())
    }
    fn editor_size(&self) -> Option<(u32, u32)> {
        None
    }
    fn close_editor(&mut self) {}
    fn save_state(&self) -> Option<Vec<u8>> {
        Some(self.state.clone())
    }
    fn load_state(&mut self, data: &[u8]) -> bool {
        if self.rate == 0 {
            self.note("state before rate".into());
            return false;
        }
        self.note("state".into());
        self.state = data.to_vec();
        true
    }
}
