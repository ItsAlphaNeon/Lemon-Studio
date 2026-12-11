// Copyright (C) 2026 ItsAlphaNeon
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Mixer window (wide layout: strips plus the selected track's slot panel).
// spec: ui/main-window.md §7 (layout), ui/mixer.md (controls, hints, routing look); fader law: audio/gain-laws.md

use std::f32::consts::PI;

use os_ui::kit::lemon as lk;
use os_ui::{Color, Font, Glyph, Rect};

use super::{led, resize_zones, window_body, window_buttons, FrameInfo};
use crate::knobs::KnobId;
use crate::app::{Action, Live, State, Ui, Win, TITLE_H};
use crate::meters;
use crate::mixer::{self as mx, MHit};
use crate::icons::{self, Icon};

/// The Wide layout's strip pitch (and the master strip's in every layout).
pub const STRIP_W: f32 = 44.0;

/// An insert strip's pitch in mixer layout `layout` (an index into `mixer::LAYOUTS`; spec: ui/mixer.md §6.4), or
/// `None` for a layout not drawn yet. Only Wide's 44 px was measured; the other widths are Lemon Studio's own choice
/// (Wide 2 and Wide 3 progressively wider). A wider strip keeps Wide's controls, centred in the extra room.
pub fn layout_strip_w(layout: u8) -> Option<f32> {
    match layout {
        mx::WIDE => Some(STRIP_W),
        mx::WIDE_2 => Some(52.0),
        mx::WIDE_3 => Some(60.0),
        mx::WIDE_ALT => Some(STRIP_W),
        _ => None,
    }
}

/// Height (unscaled) of the name row under the meter in an "alt" layout (Lemon Studio's choice, not measured).
pub const NAME_ROW: f32 = 18.0;

/// Whether mixer layout `layout` puts the track names under the peak meters (the "alt" layouts, spec §6.4).
pub fn names_under(layout: u8) -> bool {
    layout == mx::WIDE_ALT
}

/// The name row under an "alt" layout's meter: from the shortened meter's bottom `y0` to Wide's meter bottom `y1`,
/// across the strip less 2 px each side.
pub fn name_row(left: f32, w: f32, y0: f32, y1: f32) -> Rect {
    Rect::new(left + 2.0, y0 + 2.0, w - 4.0, y1 - y0 - 2.0)
}

/// The insert strips' pitch in the current mixer layout.
pub fn strip_w(s: &State) -> f32 {
    layout_strip_w(s.mixer.layout).unwrap_or(STRIP_W)
}
/// The gap a track's Separator puts before its strip (measured: 6 px).
pub const SEP_W: f32 = 6.0;
/// From the strips' left edge: the master strip's right edge, and the gap after it (and after the left-docked strips).
const MASTER_END: f32 = 88.0;
const MASTER_GAP: f32 = 9.0;

/// Where the inserts' strips are (spec: ui/mixer.md §6.1 "Group, Layout and CPU entries"). Per part (docked left,
/// middle, right) the tracks in track order, each with its x from the part's start and whether a separator's gap is
/// before it; and each part's width. A separator on a part's first strip adds no gap (Lemon Studio's choice).
pub struct Docks {
    pub parts: [Vec<(u16, f32, bool)>; 3],
    pub widths: [f32; 3],
    /// The insert strips' pitch (`strip_w`).
    pub w: f32,
}

pub fn docks(s: &State) -> Docks {
    let mut d = Docks { parts: Default::default(), widths: [0.0; 3], w: strip_w(s) };
    for n in 1..=mx::inserts(&s.session) {
        let (dock, sep) = mx::track(&s.session, n).map_or((os_model::DOCK_MIDDLE, false), |m| (m.dock.min(os_model::DOCK_RIGHT), m.separator));
        let p = usize::from(dock);
        let gap = sep && !d.parts[p].is_empty();
        if gap {
            d.widths[p] += SEP_W;
        }
        d.parts[p].push((n, d.widths[p], gap));
        d.widths[p] += d.w;
    }
    d
}

/// How far a strip of width `w` moves Wide's controls right (centring them; 0 at Wide).
pub fn inset(w: f32) -> f32 {
    (w - STRIP_W) / 2.0
}

impl Docks {
    /// The scrolling middle part: after the master, the left-docked strips and the gap, up to the right-docked strips.
    pub fn area(&self, strips: Rect) -> Rect {
        let x = strips.x + MASTER_END + MASTER_GAP + self.widths[0];
        Rect::new(x, strips.y, (strips.right() - self.widths[2] - x).max(0.0), strips.h)
    }

    /// Track `n`'s part (0 left, 1 middle, 2 right) and its x from the part's start.
    pub fn place(&self, n: u16) -> Option<(usize, f32)> {
        (0..3).find_map(|p| self.parts[p].iter().find(|e| e.0 == n).map(|e| (p, e.1)))
    }

    /// Track `n`'s strip's left edge (the master's too), the middle part scrolled by `scroll`.
    pub fn x(&self, n: u16, strips: Rect, scroll: f32) -> Option<f32> {
        if n == 0 {
            return Some(strips.x + 44.0);
        }
        let (p, off) = self.place(n)?;
        Some(match p {
            0 => strips.x + MASTER_END + off,
            1 => self.area(strips).x + off - scroll,
            _ => self.area(strips).right() + off,
        })
    }

    /// Whether track `n`'s strip scrolls (the middle part).
    pub fn scrolls(&self, n: u16) -> bool {
        self.place(n).is_some_and(|(p, _)| p == 1)
    }
}

/// A separator's gap before a strip at `left`: a lighter band with darker edges (measured: #282b2d, 1 px #1e2123).
fn separator(ui: &mut Ui, left: f32, top: f32, bottom: f32) {
    let r = Rect::new(left - SEP_W, top, SEP_W, bottom - top);
    ui.c.fill_rect(r, ui.t.s(0x1e2123));
    ui.c.fill_rect(r.inset(1.0), ui.t.s(0x282b2d));
}

/// Fader travel: value units per pixel (handle centre 618 at 0 dB = value 0.8, 970 at value 0).
pub const FADER_PER_PX: f64 = 1.0 / 440.0;
/// Fader change per wheel notch: 4 px of drag. Fitted to the one measurement (spec: ui/mixer.md §4): three notches up
/// from unity read `103%  0.8dB  1.09`, which puts a notch between 0.0088 and 0.0092.
pub const FADER_NOTCH: f64 = 4.0 * FADER_PER_PX;

// Vertical layout at the default 1080p window (spec §7): absolute y for a window top of 83;
// bottom-anchored values are offsets from the window bottom.
const HEAD_Y0: f32 = 107.0; // header numbers row
const HEAD_Y1: f32 = 127.0;
const METER_Y0: f32 = 130.0;
const METER_Y1: f32 = 453.0;
const PANEL_Y0: f32 = 128.0; // dark head panel behind meter, name, LED, pan
const PANEL_Y1: f32 = 508.0;
const LED_Y: f32 = 467.0;
const PAN_Y: f32 = 496.5;
const SEP_Y: f32 = 527.0;
const SWAP_Y: f32 = 545.0;
const RING_Y: f32 = 563.0;
const TRACK_Y0: f32 = 525.0;
const HANDLE_0DB: f32 = 618.0; // handle centre at 0 dB (value 0.8)

/// dB marks of the level scale and their measured y positions (number centres).
const SCALE: [(&str, f32); 17] = [
    ("3", 181.0), ("0", 241.0), ("3", 301.0), ("6", 360.0), ("9", 419.0), ("12", 479.0), ("15", 535.0), ("18", 588.0),
    ("21", 639.0), ("24", 686.0), ("27", 728.0), ("30", 766.0), ("33", 799.0), ("36", 826.0), ("39", 848.0), ("42", 866.0),
    ("45", 880.0),
];

/// The "C" column's marks as (label, reference y), top down: the default scale's `SCALE`, its first mark the "+3"; with
/// `alt` ("Alternate meter scale") 0, 3 … 30 at the heights the default law puts the levels `meters::ALTERNATE` maps
/// them to, with no +3 (spec: ui/settings-choices.md "Miscellaneous: seven more checks, Default template and Startup
/// project").
pub fn scale_marks(alt: bool, floor: f32) -> Vec<(&'static str, f32)> {
    if !alt {
        return SCALE.to_vec();
    }
    SCALE[1..].iter().zip(meters::ALTERNATE).map(|(&(m, _), (_, d))| (m, meters::law_y(d, floor, false))).collect()
}

/// Height of the mixer window the absolute y values above were measured at (1080p workspace).
const REF_H: f32 = 997.0;
/// Reference y of the window top.
const REF_TOP: f32 = 83.0;
/// Height of the parts that do not scale: header, head-panel controls and the bottom controls.
const FIXED_H: f32 = 218.0;

/// How much the mixer's stretchy parts (meter, level scale, fader) are scaled at window `r`:
/// 1 at the measured height; the rest of the strip keeps its size.
pub fn scale(r: Rect) -> f32 {
    ((r.h - FIXED_H) / (REF_H - FIXED_H)).max(0.2)
}

/// Maps the measured (absolute, window top 83) y values to the window `r`: the meter (130-453) and
/// the fader (525-981) scale, the controls between them and below them keep their size.
struct Ly {
    top: f32,
    k: f32,
}

impl Ly {
    fn new(r: Rect) -> Ly {
        Ly { top: r.y, k: scale(r) }
    }

    fn y(&self, abs: f32) -> f32 {
        let (m0, m1, f0, f1) = (130.0 - REF_TOP, 453.0 - REF_TOP, 525.0 - REF_TOP, 981.0 - REF_TOP);
        let ry = abs - REF_TOP;
        let k = self.k;
        let y = if ry < m0 {
            ry
        } else if ry < m1 {
            m0 + (ry - m0) * k
        } else if ry < f0 {
            m0 + (m1 - m0) * k + (ry - m1)
        } else if ry < f1 {
            m0 + (m1 - m0) * k + (f0 - m1) + (ry - f0) * k
        } else {
            m0 + (m1 - m0) * k + (f0 - m1) + (f1 - f0) * k + (ry - f1)
        };
        self.top + y
    }
}

pub fn fader_db_text(v: f64) -> String {
    let gain = os_engine::laws::fader_gain(v);
    if gain <= 0.0 { "-inf dB".into() } else { format!("{:+.1} dB", 20.0 * gain.log10()) }
}


pub fn paint(ui: &mut Ui, s: &State, r: Rect, f: &FrameInfo) {
    let panel_w = 221.0;
    window_body(ui, r);
    let outer = r;
    let inner = super::float_frame(ui, s, Win::Mixer, r);
    let r = inner.unwrap_or(r);
    let client = super::window_frame_ex(ui, Win::Mixer, Rect::new(r.x, r.y, r.w - panel_w, r.h), "", 0.0, false, inner.is_some());
    title_tools(ui, s, r);
    if r.h < 2.0 * TITLE_H {
        // Collapsed to the title bar: only the slot panel's title with the window buttons.
        s.cables.borrow_mut().clear();
        slot_panel(ui, s, Rect::new(r.right() - panel_w, r.y, panel_w, r.h));
        return;
    }
    let ly = Ly::new(r);

    let strips = Rect::new(r.x, client.y, r.w - panel_w - 7.0, client.h);
    ui.c.fill_rect(Rect::new(r.x, client.y, r.w - panel_w, client.h), ui.t.s(0x232527));
    ui.hit(strips, Action::MixerArea, "Mixer");
    let bottom = r.bottom();

    // Header row: "C" (scale) and "M" (master) on a lighter band.
    ui.c.fill_rect(Rect::new(r.x + 1.0, ly.y(HEAD_Y0), 92.0, HEAD_Y1 - HEAD_Y0 + 1.0), ui.t.s(0x2b2e30));
    // One letter each, in the interface's language (the mixer's own: "C" is a key's name elsewhere).
    ui.c.text_center(Font::new(17), Rect::new(r.x + 12.0, ly.y(HEAD_Y0), 20.0, 21.0), ui.t.s(0x6d7275), os_lang::t_in("mixer", "C"));
    ui.c.text_center(Font::new(17), Rect::new(r.x + 50.0, ly.y(HEAD_Y0), 22.0, 21.0), ui.t.s(0x6d7275), os_lang::t_in("mixer", "M"));

    // "C" column: the level scale with the current track's meter (spec: ui/mixer.md §9).
    let col = Rect::new(r.x + 9.0, ly.y(METER_Y0), 28.0, bottom - 156.0 - ly.y(METER_Y0));
    let cfg = &s.mixer.meter_cfg;
    let floor = cfg.v[meters::k::FLOOR_DB];
    // The column is the law's whole range (130-924 at the measured size) squeezed evenly into its height, so marks and
    // bars keep their proportions at any mixer height (the strips' fixed-size controls do not apply here).
    let law_h = meters::LAW_BOTTOM - meters::LAW_TOP;
    let cy = |abs: f32| col.y + (abs - meters::LAW_TOP) / law_h * col.h;
    let alt = crate::prefs::check(&crate::prefs::ALTERNATE_METER_SCALE);
    let hint = if col.contains(ui.mouse.0, ui.mouse.1) {
        // The level at the mouse (the scale is not linear in y: invert it through the law).
        let db = meters::db_at((col.bottom() - ui.mouse.1) / col.h.max(1.0), floor, alt);
        os_lang::tr!("Current  {}dB  {}", format!("{db:.2}"), format!("{:.2}", 10f32.powf(db / 20.0)))
    } else {
        "Level scale".to_string()
    };
    ui.hit(col, Action::Mix(MHit::Scale), hint);
    let lemon = super::lemon(ui);
    if lemon {
        lk::outlined(ui.c, col, lk::r_btn(ui.t), ui.t.s(0x191d1e), ui.t.s(0x222527));
    } else {
        ui.c.fill_rrect(col, 3.0, ui.t.s(0x191d1e));
        ui.c.fill_rrect(col.inset(1.0), 2.5, ui.t.s(0x222527));
    }
    // Marks closer than a label height are skipped when the window is squished: "0" always shows, "+3" only with room
    // above it, the rest downward from "0". The alternate scale has no "+3".
    let scale = scale_marks(alt, floor);
    let (plus, below) = if alt { (None, &scale[..]) } else { (Some(scale[0]), &scale[1..]) };
    let zero = cy(below[0].1);
    let mut marks: Vec<(&str, f32)> = Vec::new();
    if let Some((m, y)) = plus.map(|(m, y)| (m, cy(y))).filter(|&(_, y)| zero - y >= 14.0) {
        marks.push((m, y));
    }
    marks.push((below[0].0, zero));
    let mut last = zero;
    for &(m, y) in &below[1..] {
        let y = cy(y);
        if y - last >= 14.0 {
            marks.push((m, y));
            last = y;
        }
    }
    for (m, y) in marks {
        ui.c.text_center(Font::new(12), Rect::new(col.x, y - 8.0, col.w, 15.0), ui.t.s(0x7f8a90), m);
        ui.c.fill_rect(Rect::new(col.x + 4.0, y + 7.0, col.w - 8.0, 1.0), ui.t.s(0x111315));
    }
    // Four unlabelled ticks below 45 (the alternate scale has none below its 30).
    for k in (0..4).filter(|_| !alt) {
        let y = cy(893.0 + 7.5 * k as f32);
        if y - last >= 10.0 {
            ui.c.fill_rect(Rect::new(col.x + 4.0, y, col.w - 8.0, 1.0), ui.t.s(0x111315));
        }
    }
    // The bars cover the labels (measured: two 13 px bars filling the column inside its 1 px border).
    ui.live(Live::Meter, col);
    if let Some(m) = s.mixer.meters.get(usize::from(s.selected_mixer)) {
        let ys = |db: f32| cy(meters::law_y(db, floor, alt)).min(col.bottom() - 1.0);
        for i in 0..2 {
            meter_bar(ui, col.x + 1.0 + 13.0 * i as f32, 13.0, col.bottom() - 1.0, m.db[i], m.hold[i], cfg, &ys);
        }
    }

    // The middle inserts scroll; the master strip, the scale and the left- and right-docked strips stay put (spec:
    // ui/mixer.md §6.1 "Group, Layout and CPU entries").
    let docks = docks(s);
    let area = docks.area(strips);
    let gap = area.x - MASTER_GAP;
    ui.c.fill_rect(Rect::new(gap, client.y, MASTER_GAP, client.h), ui.t.s(0x1a1e20));
    for k in 0..3 {
        ui.c.fill_rect(Rect::new(gap + 4.0, ly.y(497.0 + 3.0 * k as f32), 1.0, 1.0), ui.t.s(0x3a3e41));
    }
    let (sep_top, sep_bottom) = (ly.y(HEAD_Y0), bottom - 18.0);
    ui.c.push_clip(area);
    for &(n, off, gap) in &docks.parts[1] {
        let left = area.x + off - s.mixer_scroll;
        if left + docks.w < area.x || left - SEP_W > area.right() {
            continue;
        }
        if gap {
            separator(ui, left, sep_top, sep_bottom);
        }
        strip(ui, s, n, left, docks.w, bottom, f, &ly);
    }
    // "+" after the last strip, at the fader handle's height (spec: ui/mixer.md §1).
    let px = area.x + docks.widths[1] - s.mixer_scroll + 14.0;
    let pb = Rect::new(px - 9.0, ly.y(HANDLE_0DB) - 9.0, 18.0, 18.0);
    if px < area.right() + 10.0 {
        let hov = ui.hit(pb, Action::Mix(MHit::Add), "Add more tracks");
        if hov && lemon {
            ui.c.fill_rrect(pb, lk::r_btn(ui.t), ui.t.button_hi);
        } else if hov {
            ui.c.stroke_rrect(pb, 3.0, 1.0, ui.t.h(0xf09a28));
        }
        let ink = ui.hover_ink(hov, pb, ui.t.tx(0x9aa1a5), ui.t.tx(0xffffff));
        icons::draw(ui.c, Icon::Plus, pb.inset(3.0), ink);
    }
    ui.c.pop_clip();
    strip(ui, s, 0, r.x + 44.0, STRIP_W, bottom, f, &ly);
    for (p, x0) in [(0, strips.x + MASTER_END), (2, area.right())] {
        for &(n, off, gap) in &docks.parts[p] {
            if gap {
                separator(ui, x0 + off, sep_top, sep_bottom);
            }
            strip(ui, s, n, x0 + off, docks.w, bottom, f, &ly);
        }
    }

    // Horizontal scroll bar under the strips.
    let sb = Rect::new(area.x + 13.0, bottom - 14.0, area.w - 20.0, 9.0);
    super::scrollbar(ui, sb, false, s.mixer_scroll, area.w, docks.widths[1] + docks.w, crate::app::Scroll::MixerX);
    chevron(ui, area.x + 5.0, bottom - 9.5, false, ui.t.s(0x5d6366));
    // View ▸ Routing cables off draws none (spec: ui/mixer.md §6.2.1).
    if mx::view_opts::cables() {
        cables(ui, s, strips, &docks, bottom);
    } else {
        s.cables.borrow_mut().clear();
    }

    slot_panel(ui, s, Rect::new(r.right() - panel_w, r.y, panel_w, r.h));
    resize_zones(ui, s, Win::Mixer, outer);
}

/// The routing cables (spec: ui/mixer.md §5): one from the current track's ⬇ into each of its send knobs, sagging
/// and swinging (crate::cable). Sockets on strips scrolled out of view still hold their cable's end.
fn cables(ui: &mut Ui, s: &State, strips: Rect, docks: &Docks, bottom: f32) {
    let area = docks.area(strips);
    let socket_x = |n: u16| docks.x(n, strips, s.mixer_scroll).unwrap_or(area.x) + 22.0 + if n == 0 { 0.0 } else { inset(docks.w) };
    // Only the middle strips scroll: what is on the others is not clipped to the scrolling part.
    let fixed = |n: u16| !docks.scrolls(n);
    // Each cable is plugged in under the middle of its ⬇ and its knob, which are drawn again over the cables' ends.
    let (ay, ky) = (bottom - 38.0, bottom - 40.0);
    let cur = s.selected_mixer;
    let from = (socket_x(cur), ay);
    let sends: Vec<(u16, f64)> = (0..=mx::inserts(&s.session)).filter(|&n| n != cur).filter_map(|n| Some((n, mx::send(&s.session, cur, n)?))).collect();
    let mut cables = s.cables.borrow_mut();
    cables.begin(cur);
    for &(n, level) in &sends {
        // A send at zero is dimmed, as its knob.
        let col = if level <= 0.0 { ui.t.accent.mix(ui.t.s(0x26292b), 0.65) } else { ui.t.accent };
        cables.connect(n, from, (socket_x(n), ky), fixed(cur) || fixed(n), col);
    }
    cables.end();
    // Cables between middle strips are clipped where they scroll; those into the master or a docked strip are not.
    for (master, pts, col) in cables.each() {
        ui.c.push_clip(if master { strips } else { area });
        ui.c.polyline(pts, 2.0, col);
        ui.c.pop_clip();
    }
    drop(cables);
    if sends.is_empty() {
        return;
    }
    let clip = |n: u16| if fixed(n) { strips } else { area };
    ui.c.push_clip(clip(cur));
    down_arrow(ui, from.0, ay);
    ui.c.pop_clip();
    for (n, level) in sends {
        ui.c.push_clip(clip(n));
        send_knob(ui, s, n, socket_x(n), ky, level);
        ui.c.pop_clip();
    }
}

fn title_tools(ui: &mut Ui, s: &State, r: Rect) {
    let y = r.y + 11.5;
    let ob = Rect::new(r.x + 3.0, y - 9.0, 16.0, 18.0);
    let hov = ui.hit(ob, Action::Mix(MHit::Options), "Mixer options");
    let ink = ui.hover_ink(hov, ob, ui.t.tx(0xc4ccd0), ui.t.tx(0xffffff));
    chevron(ui, r.x + 11.0, y, true, ink);
    // View buttons (multi-touch, waveforms, extra properties, track inspector). Multi-touch and the inspector are not
    // available yet, greyed out (drawn in their colours faded into the title bar, like `Ui::veil`; a veil would show
    // over the bar's gradient). View waveforms and Extra volume / stereo properties are Options ▸ View ▸'s switches
    // (§6.5), white while on. Lemon centres them and the "+" 24 px apart: its inspector sits 10 px further right, the
    // "+" and the combo 16 px.
    let bg = ui.t.window_title;
    let dim = |c: Color| c.mix(bg, f32::from(crate::app::OFF_VEIL) / 255.0);
    let b = Rect::new(r.x + 37.0 - 9.0, y - 9.0, 18.0, 18.0);
    ui.off(b, "Multi-touch control");
    icons::draw(ui.c, Icon::Touch, b.inset(1.0), dim(ui.t.tx(0xc4ccd0)));
    let b = Rect::new(r.x + 61.0 - 9.0, y - 9.0, 18.0, 18.0);
    let hov = ui.hit(b, Action::Mix(MHit::Waveforms), "View waveforms (Alt+W)");
    let on = s.mixer.waveforms;
    let ink = if on { ui.t.tx(0xffffff) } else { ui.hover_ink(hov, b, dim(ui.t.tx(0xc4ccd0)).mix(ui.t.tx(0xc4ccd0), 0.5), ui.t.tx(0xffffff)) };
    icons::draw(ui.c, Icon::Plug, b.inset(1.0), ink);
    let (ix, px) = if super::lemon(ui) { (10.0, 16.0) } else { (0.0, 0.0) };
    let extra = Rect::new(r.x + 76.0, y - 9.0, 16.0, 18.0);
    let hov = ui.hit(extra, Action::Mix(MHit::Extra), "View extra volume / stereo properties");
    ui.off(Rect::new(r.x + 92.0 + ix, y - 9.0, 15.0, 18.0), "Track inspector");
    // Bow-tie (stereo) in blue, layout square in orange, then "+" and the view combo.
    let mut g = Glyph::new();
    let cx = r.x + 85.0;
    g.polygon(&[(cx - 8.0, y - 6.0), (cx - 1.0, y), (cx - 8.0, y + 6.0)]).polygon(&[(cx + 8.0, y - 6.0), (cx + 1.0, y), (cx + 8.0, y + 6.0)]);
    g.rect(cx - 8.5, y - 6.0, 1.5, 12.0);
    let blue = Color::rgb(0x5fb6f0);
    let ink = ui.hover_ink(hov, extra, if s.mixer.extra { blue } else { dim(blue) }, ui.t.tx(0xffffff));
    ui.c.glyph(ink, &g);
    let mut g = Glyph::new();
    g.frame(Rect::new(r.x + 93.0 + ix, y - 6.0, 12.0, 12.0), 1.6);
    ui.c.glyph(dim(ui.t.h(0xf3b234)), &g);
    ui.c.fill_rect(Rect::new(r.x + 101.5 + ix, y - 4.5, 2.0, 9.0), dim(Color::rgb(0xd03a2a)));
    let pb = Rect::new(r.x + 109.0 + px, y - 8.0, 16.0, 16.0);
    let hov = ui.hit(pb, Action::Mix(MHit::AddAfter), "Add a new track after the selected track");
    let ink = ui.hover_ink(hov, pb, ui.t.tx(0xc4ccd0), ui.t.tx(0xffffff));
    icons::draw(ui.c, Icon::Plus, Rect::new(r.x + 110.0 + px, y - 7.0, 14.0, 14.0), ink);
    // The combo shows the current layout's name; its hit rect is at least 50 px and grows with a longer name.
    let label = os_lang::t(mx::LAYOUTS.get(usize::from(s.mixer.layout)).copied().unwrap_or("Wide"));
    let lw = (ui.c.text_width(Font::new(17), label) + 8.0).max(50.0);
    let lb = Rect::new(r.x + 130.0 + px, r.y + 2.0, lw, 20.0);
    let hov = ui.hit(lb, Action::Mix(MHit::Layout), "Mixer layout");
    let ink = ui.hover_ink(hov, lb, ui.t.tx(0xb8c4cb), ui.t.tx(0xffffff));
    ui.c.text(Font::new(17), r.x + 134.0 + px, r.y + 2.0, ink, label);
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round().clamp(0.0, 255.0) as u32;
    Color::rgb(ch(a.r, b.r) << 16 | ch(a.g, b.g) << 8 | ch(a.b, b.b))
}

fn shade(c: Color, k: f32) -> Color {
    mix(Color::rgb(0), c, k)
}

/// One meter bar (spec: ui/mixer.md §9, measured from FL): the colour depends on the height, not on the level: green up
/// to "Yellow from", yellow-orange up to "Red from", red above; each zone is a slight vertical gradient. The outer
/// columns are darker, the next ones a touch lighter; a 1 px dark cap sits on the top and the peak-hold line is a
/// 1 px orange line. `ys` maps a level to y; `bottom` is the bar's foot.
#[allow(clippy::too_many_arguments)]
/// View ▸ Waveforms (Lemon Studio's design): the track's recent peaks, one pixel row each, newest at the bottom,
/// scrolling up; the left side's level grows leftwards from the middle, the right side's rightwards, in the meter's
/// green (yellow above -6 dBFS, the clip colour above 0 dBFS).
fn wave(ui: &mut Ui, s: &State, n: u16, r: Rect) {
    let Some(w) = s.mixer.waves.get(usize::from(n)) else { return };
    let mid = r.x + r.w / 2.0;
    let half = r.w / 2.0;
    for (i, p) in w.iter().rev().enumerate() {
        let y = r.bottom() - 1.0 - i as f32;
        if y < r.y {
            break;
        }
        let peak = p[0].max(p[1]);
        let c = if peak >= 1.0 { ui.t.meter_clip } else if peak >= 0.5 { ui.t.h(0xeec757) } else { ui.t.a(0xa0db40) };
        let (l, rr) = (p[0].min(1.0) * half, p[1].min(1.0) * half);
        if l >= 0.25 {
            ui.c.fill_rect(Rect::new(mid - l, y, l, 1.0), c);
        }
        if rr >= 0.25 {
            ui.c.fill_rect(Rect::new(mid, y, rr, 1.0), c);
        }
    }
}

fn meter_bar(ui: &mut Ui, x: f32, w: f32, bottom: f32, db: f32, hold: f32, cfg: &meters::Settings, ys: &dyn Fn(f32) -> f32) {
    use meters::k;
    let t = ui.t;
    let full_top = ys(12.0);
    let grad = cfg.v[k::GRADIENT];
    let edge = cfg.v[k::EDGE];
    // Zone colours at the zone's top and bottom (measured 0xa0db40 / 0xb6db4d, 0xeec757 / 0xfac050).
    let green = (ui.t.a(0xa0db40), ui.t.a(0xb6db4d));
    let yellow = (ui.t.h(0xeec757), ui.t.h(0xfac050));
    let red = (t.meter_clip, t.meter_clip);
    let y_yel = ys(cfg.v[k::YELLOW_DB]);
    let y_red = ys(cfg.v[k::RED_DB].max(cfg.v[k::YELLOW_DB]));
    if db > meters::SILENT {
        let top = ys(db).min(bottom);
        for (z0, z1, (ct, cb)) in [(y_yel, bottom, green), (y_red, y_yel, yellow), (full_top, y_red, red)] {
            let (a, b) = (top.max(z0), z1.min(bottom));
            if b - a < 0.5 {
                continue;
            }
            // Colours at a and b along the zone's gradient (scaled by the gradient setting).
            let at = |y: f32| mix(ct, mix(ct, cb, grad), (y - z0) / (z1 - z0).max(1.0));
            let (ca, cb2) = (at(a), at(b));
            let r = Rect::new(x, a, w, b - a);
            ui.c.fill_rect_gradient(r, ca, cb2, 0.0);
            if w >= 4.0 {
                let hl = |c: Color| mix(c, Color::rgb(0xffffff), 0.04);
                ui.c.fill_rect_gradient(Rect::new(x + 1.0, a, 1.0, b - a), hl(ca), hl(cb2), 0.0);
                ui.c.fill_rect_gradient(Rect::new(x + w - 2.0, a, 1.0, b - a), hl(ca), hl(cb2), 0.0);
                ui.c.fill_rect_gradient(Rect::new(x, a, 1.0, b - a), shade(ca, edge), shade(cb2, edge), 0.0);
                ui.c.fill_rect_gradient(Rect::new(x + w - 1.0, a, 1.0, b - a), shade(ca, edge), shade(cb2, edge), 0.0);
            }
        }
        if cfg.v[k::CAP] >= 0.5 && top - 1.0 > full_top {
            ui.c.fill_rect(Rect::new(x, top - 1.0, w, 1.0), ui.t.s(0x181c1e));
        }
    }
    if cfg.v[k::HOLD_ON] >= 0.5 && hold > meters::SILENT {
        let y = ys(hold).min(bottom - 1.0);
        let c = ui.t.h(0xe16e2f);
        ui.c.fill_rect(Rect::new(x, y, w, 1.0), c);
        if w >= 4.0 {
            ui.c.fill_rect(Rect::new(x, y, 1.0, 1.0), shade(c, edge));
            ui.c.fill_rect(Rect::new(x + w - 1.0, y, 1.0, 1.0), shade(c, edge));
        }
    }
}

/// One strip; `left` is its left edge, `w` its width (44 px at Wide). Columns, from `left` plus `inset(w)`: knobs at
/// +22, meter / fader at +32, name and small controls at +12 (spec §7).
#[allow(clippy::too_many_arguments)]
fn strip(ui: &mut Ui, s: &State, n: u16, left: f32, w: f32, bottom: f32, f: &FrameInfo, ly: &Ly) {
    let t = ui.t;
    let track = s.session.project.mixer.iter().find(|m| m.index == n);
    let selected = s.selected_mixer == n;
    let also = !selected && mx::is_selected(s, n);
    let c0 = left + inset(w);
    let (kx, mx, sx) = (c0 + 22.0, c0 + 32.0, c0 + 12.0);
    let _ = f;

    // Body and the strip divider.
    // The current strip's body is a shade lighter (measured: 0x26292b vs 0x232527); an armed one is tinted (0x312236 vs
    // 0x2d1f31; spec: audio/track-io.md §1.5).
    let armed = track.is_some_and(|m| m.armed);
    let body = match (armed, selected) {
        (true, true) => ui.t.s(0x312236),
        (true, false) => ui.t.s(0x2d1f31),
        (false, true) => ui.t.s(0x26292b),
        (false, false) => ui.t.s(0x232527),
    };
    // View ▸ Colorful mixer (spec: ui/mixer.md §6.2.1): a coloured track's body takes some of its colour; at Off only
    // its header band does.
    let tint = track.and_then(|m| m.color).map(super::rgb);
    let body = tint.map_or(body, |c| body.mix(c, mx::view_opts::body_tint()));
    let lemon = super::lemon(ui);
    if lemon {
        // Lemon (spec: ui/lemon-design.md §8): each strip is a rounded card on the dark gap colour.
        let card = Rect::new(left, ly.y(HEAD_Y1) + 1.0, w, bottom - ly.y(HEAD_Y1) - 1.0);
        ui.c.fill_rect(card, ui.t.s(0x131517));
        ui.c.fill_rrect(Rect::new(card.x + 1.5, card.y + 1.0, card.w - 3.0, card.h - 4.0), lk::r_panel(t), body);
    } else {
        ui.c.fill_rect(Rect::new(left, ly.y(HEAD_Y1) + 1.0, w, bottom - ly.y(HEAD_Y1) - 1.0), body);
        ui.c.fill_rect(Rect::new(left + w - 1.0, ly.y(HEAD_Y1) + 1.0, 1.0, bottom - ly.y(HEAD_Y1) - 1.0), ui.t.s(0x1c1f21));
    }
    // View ▸ Lines between tracks: a light dividing line.
    if mx::view_opts::lines() {
        ui.c.fill_rect(Rect::new(left + w - 1.0, ly.y(HEAD_Y1) + 1.0, 1.0, bottom - ly.y(HEAD_Y1) - 1.0), ui.t.s(0x41474a));
    }
    // The whole strip selects (Ctrl adds, Shift renames); controls register on top of it (spec: ui/mixer.md §2).
    // Only its part inside the strips area (a middle strip scrolled part way out) takes the pointer.
    let view = ui.c.clip_rect();
    ui.hit_in(view, Rect::new(left, ly.y(HEAD_Y0), w, bottom - ly.y(HEAD_Y0)), Action::Mix(MHit::Strip(n)), mx::shown_name(&s.session, n));
    let hov = ui.hovering(Rect::new(left, ly.y(HEAD_Y0), w, ly.y(PANEL_Y1) - ly.y(HEAD_Y0)));

    // Header number (insert strips only; the master's "M" sits in the fixed header band).
    if n != 0 {
        let hr = Rect::new(left, ly.y(HEAD_Y0), w, ly.y(HEAD_Y1) - ly.y(HEAD_Y0) + 1.0);
        ui.c.fill_rect(hr, tint.map_or(ui.t.s(0x2b2e30), |c| ui.t.s(0x2b2e30).mix(c, mx::view_opts::HEADER_TINT)));
        if selected && lemon {
            lk::lit_in(ui.c, ui.t, Rect::new(hr.x + 3.0, hr.y + 2.0, hr.w - 6.0, hr.h - 4.0), lk::r_btn(t), false);
        } else if selected {
            // Hatched header for the selected strip.
            ui.c.push_clip(hr);
            for k in 0..14 {
                let x = hr.x - 20.0 + 5.0 * k as f32;
                ui.c.line(x, hr.bottom(), x + 21.0, hr.y, 1.0, ui.t.s(0x34383a));
            }
            ui.c.pop_clip();
        }
        let number = Rect::new(left, ly.y(HEAD_Y0), w, 21.0);
        let c = if selected && lemon {
            lk::ink_on_lit(ui.t)
        } else if selected {
            ui.t.tx(0x9aa1a5)
        } else {
            let lit = ui.hover_fade(crate::motion::key(("strip", n)), hov, number, crate::motion::SLOT_HOVER);
            ui.t.s(0x6d7275).mix(ui.t.tx(0x9aa1a5), lit)
        };
        ui.c.text_center(Font::new(17), number, c, &n.to_string());
    }

    // Dark head panel (name, LED, pan) with a rounded bottom.
    ui.c.fill_rrect(Rect::new(left + 1.0, ly.y(PANEL_Y0), w - 2.0, ly.y(PANEL_Y1) - ly.y(PANEL_Y0)), 9.0, ui.t.s(0x1d1f21));
    ui.c.fill_rect(Rect::new(left + 1.0, ly.y(PANEL_Y0), w - 2.0, 12.0), ui.t.s(0x1d1f21));

    // Meter slot with its tick marks; the selected strip gets a green frame. An "alt" layout shortens it by the
    // name's row under it.
    let names_under = names_under(s.mixer.layout);
    let meter_y1 = if names_under { METER_Y1 - NAME_ROW } else { METER_Y1 };
    let meter = Rect::new(mx - 7.5, ly.y(METER_Y0), 16.0, ly.y(meter_y1) - ly.y(METER_Y0));
    if lemon {
        ui.c.fill_rrect(meter, lk::r_small(t), ui.t.s(0x191d1e));
        ui.c.fill_rrect(Rect::new(meter.x + 2.0, meter.y + 2.0, 12.0, meter.h - 4.0), 2.5, ui.t.s(0x232729));
    } else {
        ui.c.fill_rrect(meter, 2.0, ui.t.s(0x191d1e));
        ui.c.fill_rect(Rect::new(meter.x + 2.0, meter.y + 2.0, 11.0, meter.h - 4.0), ui.t.s(0x232729));
    }
    for y in [181.0, 230.0, 278.0, 327.0, 375.0, 423.0] {
        ui.c.fill_rect(Rect::new(meter.x + 3.0, ly.y(y), 9.0, 1.0), ui.t.s(0x111315));
    }
    // Per-track peak meter (spec: ui/mixer.md §9): two 6 px bars on the same scale as the "C" column.
    ui.live(Live::Meter, meter);
    if s.mixer.waveforms {
        wave(ui, s, n, Rect::new(meter.x + 2.0, meter.y + 2.0, 12.0, meter.h - 4.0));
    } else if let Some(m) = s.mixer.meters.get(usize::from(n)) {
        let cfg = &s.mixer.meter_cfg;
        let (top, bot) = (meter.y + 2.0, meter.bottom() - 2.0);
        let floor = cfg.v[meters::k::FLOOR_DB];
        let alt = crate::prefs::check(&crate::prefs::ALTERNATE_METER_SCALE);
        let ys = |db: f32| bot - meters::frac(db, floor, alt) * (bot - top);
        for i in 0..2 {
            meter_bar(ui, meter.x + 2.0 + 6.0 * i as f32, 6.0, bot, m.db[i], m.hold[i], cfg, &ys);
        }
    }
    if selected {
        ui.c.stroke_rrect(Rect::new(meter.x - 1.0, meter.y - 2.0, meter.w + 2.0, meter.h + 4.0), if lemon { lk::r_btn(t) } else { 1.0 }, 2.0, t.accent);
    } else if also {
        // The other selected strips (Ctrl+click, Shift+click, Select ▸ ...) get a thinner, dimmer frame, so every
        // strip a command will act on shows, not only the current one (issue #490).
        ui.c.stroke_rrect(Rect::new(meter.x - 0.5, meter.y - 1.5, meter.w + 1.0, meter.h + 3.0), if lemon { lk::r_btn(t) } else { 1.0 }, 1.0, t.accent.with_alpha(150));
    }

    // Name, rotated, reading upward from the bottom of the meter.
    let name = mx::shown_name(&s.session, n);
    let name_c = track
        .and_then(|m| m.color)
        .map(super::rgb)
        .map_or(if selected { ui.t.tx(0xaab2b7) } else if also { ui.t.tx(0xe4e8ea) } else { ui.t.s(0x7f868a) }, |c| {
            if also { c.mix(ui.t.tx(0xffffff), 0.5) } else { c.mix(ui.t.s(0x7f868a), 0.4) }
        });
    // Change icon... (Lemon Studio's design): the icon at the bottom of the name's column, the name above it.
    let icon = crate::playlist::window_icon(&s.session.project, crate::playlist::TRACK_ICON_KEY + usize::from(n));
    if names_under {
        // "alt" layouts (spec: ui/mixer.md §6.4): the name in a row under the peak meter, across the strip, clipped;
        // the icon (if any) leads it. Lemon Studio's drawing: FL's alt views were not measured.
        let row = name_row(left, w, ly.y(meter_y1), ly.y(METER_Y1));
        ui.c.push_clip(row);
        let mut x = row.x + 1.0;
        if let Some(ic) = icon {
            icons::draw(ui.c, ic, Rect::new(x, row.y + (row.h - 12.0) / 2.0, 12.0, 12.0), name_c);
            x += 14.0;
        }
        ui.c.text_mid(Font::new(13), x, row.y + row.h / 2.0, name_c, &name);
        ui.c.pop_clip();
    } else {
        if let Some(ic) = icon {
            icons::draw(ui.c, ic, Rect::new(sx - 9.0, meter.bottom() - 12.0, 12.0, 12.0), name_c);
        }
        let lead = if icon.is_some() { 15.0 } else { 0.0 };
        ui.c.push_clip(Rect::new(c0 + 2.0, ly.y(PANEL_Y0), 20.0, ly.y(METER_Y1) - ly.y(PANEL_Y0)));
        // View ▸ Names at top: the name ends at the column's top instead of starting above the LED.
        let mut y0 = meter.bottom() - 1.0 - lead;
        if mx::view_opts::names_top() {
            y0 = y0.min(ly.y(PANEL_Y0) + 4.0 + ui.c.text_width(Font::new(15), &name));
        }
        ui.c.text_vertical(Font::new(15), sx - 7.0, y0, name_c, &name);
        ui.c.pop_clip();
    }

    let enabled = track.is_none_or(|m| m.enabled);
    ui.hit(Rect::new(kx - 7.0, ly.y(LED_Y) - 7.0, 14.0, 14.0), Action::Mix(MHit::Led(n)), "Mute / solo");
    if track.is_some_and(|m| m.mute_lock) {
        // The mute lock (spec: ui/mixer-selection.md §4): a padlock in the LED's place, green on, grey muted.
        let col = if enabled { ui.t.led(0xa0dd48) } else { ui.t.s(0x7f868a) };
        icons::draw(ui.c, Icon::Lock, Rect::new(kx - 6.0, ly.y(LED_Y) - 6.0, 12.0, 12.0), col);
    } else {
        led(ui, kx, ly.y(LED_Y), enabled);
    }
    let pan = KnobId::MixPan(n);
    ui.hit(Rect::new(kx - 14.0, ly.y(PAN_Y) - 14.0, 28.0, 28.0), Action::Knob(pan), s.knob_text(pan));
    mixer_knob(ui, kx, ly.y(PAN_Y), 10.5, 15.0, s.knob_at(pan, kx, ly.y(PAN_Y), 16.0), Some(true));

    // Reverse polarity (⇕) and swap left / right (⇔) buttons, lit when on, then the separation knob (§4).
    // They keep their size and spacing below the fader's top at any mixer height (FL's short mixer stacks them the
    // same way), so they are placed from the fader's top, not scaled with it.
    // View ▸ Extra properties off hides them (Lemon Studio's design).
    if s.mixer.extra {
        let (pol, swp) = (track.is_some_and(|m| m.polarity), track.is_some_and(|m| m.swap));
        let top = ly.y(TRACK_Y0);
        let (sep_y, swap_y, ring_y) = (top + SEP_Y - TRACK_Y0, top + SWAP_Y - TRACK_Y0, top + RING_Y - TRACK_Y0);
        let pr = Rect::new(sx - 8.0, sep_y - 8.0, 16.0, 16.0);
        let hp = ui.hit(pr, Action::Mix(MHit::Polarity(n)), "Reverse polarity");
        let mut g = Glyph::new();
        g.polygon(&[(sx - 5.0, sep_y - 1.5), (sx, sep_y - 6.0), (sx + 5.0, sep_y - 1.5)]);
        g.polygon(&[(sx - 5.0, sep_y + 1.5), (sx, sep_y + 6.0), (sx + 5.0, sep_y + 1.5)]);
        ui.c.glyph(if pol { ui.t.h(0xf3b234) } else if hp { ui.t.tx(0xffffff) } else { ui.t.tx(0xb7c3ca) }, &g);
        let wr = Rect::new(sx - 8.0, swap_y - 8.0, 16.0, 16.0);
        let hw = ui.hit(wr, Action::Mix(MHit::Swap(n)), "Swap left & right channels");
        let mut g = Glyph::new();
        g.polygon(&[(sx - 1.0, swap_y - 6.0), (sx - 7.0, swap_y), (sx - 1.0, swap_y + 6.0)]);
        g.polygon(&[(sx + 1.5, swap_y - 6.0), (sx + 7.5, swap_y), (sx + 1.5, swap_y + 6.0)]);
        ui.c.glyph(if swp { Color::rgb(0x5fb6f0) } else if hw { ui.t.tx(0xffffff) } else { ui.t.tx(0xb7c3ca) }, &g);
        ui.c.fill_rect(Rect::new(sx - 0.5, swap_y - 6.0, 1.0, 12.0), ui.t.s(0x5a6266));
        let sep = KnobId::MixSep(n);
        ui.hit(Rect::new(sx - 9.0, ring_y - 9.0, 18.0, 18.0), Action::Knob(sep), s.knob_text(sep));
        mixer_knob(ui, sx, ring_y, 6.0, 9.5, s.knob_at(sep, sx, ring_y, 10.0), Some(true));
    }

    // Fader: track, gain marks, handle (green on the selected strip, with the track lit below it).
    let track_y1 = bottom - 99.0;
    if lemon {
        ui.c.fill_rrect(Rect::new(mx - 2.0, ly.y(TRACK_Y0), 4.0, track_y1 - ly.y(TRACK_Y0)), 2.0, ui.t.s(0x141618));
    } else {
        ui.c.fill_rect(Rect::new(mx - 1.5, ly.y(TRACK_Y0), 3.0, track_y1 - ly.y(TRACK_Y0)), ui.t.s(0x141618));
    }
    fader_marks(ui, mx, track_y1, ly);
    let v = track.and_then(|m| m.volume).unwrap_or(0.8) as f32;
    // max/min, not clamp: a very short window gives track_y1 < ly.y(TRACK_Y0) (clamp would panic).
    // The handle glides to a new value (spec: ui/animations.md §4.5); it reaches 12 px around its place.
    let travel = Rect::new(mx - 11.0, ly.y(TRACK_Y0) - 8.0, 22.0, track_y1 - ly.y(TRACK_Y0) + 16.0);
    let drawn = s.motion.borrow_mut().value(crate::motion::key(("fader", n)), v, travel);
    let hy = (ly.y(HANDLE_0DB + (0.8 - drawn) * 440.0)).min(track_y1 - 5.0).max(ly.y(TRACK_Y0) + 5.0);
    if selected {
        if lemon {
            ui.c.fill_rrect(Rect::new(mx - 1.5, hy, 3.0, track_y1 - hy), 1.5, t.accent);
        } else {
            ui.c.fill_rect(Rect::new(mx - 1.0, hy, 2.0, track_y1 - hy), ui.t.a(0x8ec63a));
        }
    }
    let hov = ui.hit(Rect::new(mx - 9.0, ly.y(TRACK_Y0) - 5.0, 18.0, track_y1 - ly.y(TRACK_Y0) + 10.0), Action::Fader(n), mx::level_text("Volume", f64::from(v)));
    fader_handle(ui, mx, hy, selected, hov);

    // Input pin: not available yet, greyed out. The latency clock under it sets the track latency (right click); the
    // disk-record button below them arms the track.
    let master = n == 0;
    let by = bottom;
    let pin_c = if master { ui.t.h(0xf09a28) } else { ui.t.s(0x4d5357) };
    let mut g = Glyph::new();
    g.rrect(Rect::new(sx - 4.0, by - 146.0, 8.0, 9.0), 3.0);
    g.polygon(&[(sx - 2.5, by - 138.0), (sx + 2.5, by - 138.0), (sx, by - 133.0)]);
    ui.c.glyph(pin_c, &g);
    ui.c.fill_rect(Rect::new(sx - 1.0, by - 145.0, 2.0, 9.0), if master { ui.t.h(0x7a3c08) } else { ui.t.s(0x23272a) });
    ui.off(Rect::new(sx - 8.0, by - 148.0, 16.0, 18.0), "Track audio input");
    ui.veil(Rect::new(sx - 9.0, by - 149.0, 18.0, 20.0), body);
    // Orange on the master and on a track with a latency setting (spec: ui/mixer.md §4).
    let lat = track.map_or(0.0, |m| m.latency_out);
    let clock = Rect::new(sx - 8.0, by - 125.0, 16.0, 16.0);
    let hov = ui.hit(clock, Action::Mix(MHit::Latency(n)), os_lang::tr!("Track latency  {}", mx::latency_text(lat)));
    let clk = ui.hover_ink(hov, clock, if master || lat != 0.0 { ui.t.h(0xf09a28) } else { ui.t.tx(0xc4d4e0) }, ui.t.tx(0xffffff));
    let mut g = Glyph::new();
    g.ring(sx, by - 117.0, 6.0, 1.6).rect(sx - 0.7, by - 121.0, 1.4, 4.5).rect(sx - 0.7, by - 117.7, 3.5, 1.4);
    ui.c.glyph(clk, &g);
    let hint = if armed { os_lang::tr!("Record to: {}", crate::track_rec_ui::armed_file(s, n)) } else { "Arm disk recording".into() };
    let arm = Rect::new(sx - 7.0, by - 107.0, 14.0, 14.0);
    let hov = ui.hit(arm, Action::Mix(MHit::Arm(n)), hint);
    if armed {
        // An orange-red ring about 8 px across with a 3 px hole.
        ui.c.stroke_circle(sx, by - 100.0, 2.75, 2.5, ui.t.h(0xff633f));
    } else {
        let ink = ui.hover_ink(hov, arm, ui.t.tx(0xd8e0e6), ui.t.tx(0xffffff));
        ui.c.fill_circle(sx, by - 100.0, 2.6, ink);
    }

    // Routing (spec: ui/mixer.md §5): the current track's green ⬇ (its cables are drawn over all strips: `cables`),
    // a send knob where the current track sends, else the ▲ "route to this track" button; an orange "^" marks tracks that receive a route.
    let ay = by - 38.0;
    let cur = s.selected_mixer;
    let cur_name = mx::shown_name(&s.session, cur);
    if selected {
        down_arrow(ui, kx, ay);
    } else if let Some(level) = mx::send(&s.session, cur, n) {
        // Send knob (fader law) with its arc, the green "^" that removes the route; its cable is drawn with the others.
        let ky = by - 40.0;
        let id = KnobId::Send(cur, n);
        ui.hit(Rect::new(kx - 13.0, ky - 13.0, 26.0, 26.0), Action::Knob(id), s.knob_text(id));
        send_knob(ui, s, n, kx, ky, level);
        let ur = Rect::new(kx - 6.0, by - 61.0, 12.0, 8.0);
        let hov = ui.hit(ur, Action::Mix(MHit::Unroute(n)), os_lang::tr!("Remove the send from {} to {}", cur_name, mx::shown_name(&s.session, n)));
        let ink = ui.hover_ink(hov, ur, t.accent, ui.t.tx(0xffffff));
        ui.c.fill_polygon(&[(kx - 4.0, by - 55.0), (kx, by - 59.0), (kx + 4.0, by - 55.0)], ink);
    } else if !(master && cur == 0) {
        let hint = os_lang::tr!("Enable send from {} to {}  Ctrl/Shift", cur_name, mx::shown_name(&s.session, n));
        let route = Rect::new(kx - 8.0, ay - 8.0, 16.0, 14.0);
        let hov = ui.hit(route, Action::Mix(MHit::Route(n)), hint);
        let mut g = Glyph::new();
        g.polygon(&[(kx - 6.5, ay + 3.0), (kx, ay - 3.5), (kx + 6.5, ay + 3.0)]);
        let ink = ui.hover_ink(hov, route, ui.t.tx(0xd8e0e6), t.accent);
        ui.c.glyph(ink, &g);
        if !master && mx::receives(&s.session, n) {
            ui.c.fill_polygon(&[(kx - 3.5, ay - 9.0), (kx, ay - 12.5), (kx + 3.5, ay - 9.0)], ui.t.h(0xf09a28));
        }
    }
}

/// The current track's green ⬇ (centred on `ay`): where its cables leave.
fn down_arrow(ui: &mut Ui, kx: f32, ay: f32) {
    let a = [(kx - 3.0, ay - 6.0), (kx + 3.0, ay - 6.0), (kx + 3.0, ay - 1.0), (kx + 7.0, ay - 1.0), (kx, ay + 6.0), (kx - 7.0, ay - 1.0), (kx - 3.0, ay - 1.0)];
    ui.c.fill_polygon(&a, ui.t.accent);
}

/// The send knob from the current track into track `n`, with its level arc (none at zero).
fn send_knob(ui: &mut Ui, s: &State, n: u16, kx: f32, ky: f32, level: f64) {
    let id = KnobId::Send(s.selected_mixer, n);
    mixer_knob(ui, kx, ky, 10.0, 13.0, s.knob_at(id, kx, ky, 13.0), None);
    if level > 0.0 {
        // From the knob's zero to its pointer (the arc takes a sweep, not an end angle).
        let sweep = (level as f32).min(1.0) * 1.5 * PI;
        ui.c.arc(kx, ky, 12.5, 0.75 * PI, sweep, 2.0, ui.t.accent);
    }
}

/// The dark round mixer knob: a shaded ball inside a darker halo.
/// `arc`: Some(true) draws the red value arc from the top (pan style), Some(false) from the start.
fn mixer_knob(ui: &mut Ui, cx: f32, cy: f32, r: f32, halo: f32, value: f32, arc: Option<bool>) {
    let area = Rect::new(cx - halo, cy - halo, 2.0 * halo, 2.0 * halo);
    let look = os_ui::kit::KnobLook::Mixer { halo, arc: arc.is_some() };
    super::hover_look(ui, area, |c, t, st| os_ui::kit::knob(c, t, cx, cy, r, value, arc.unwrap_or(false), look, st));
}

/// Gain marks beside a fader track (spec: ui/mixer.md §5, measured from FL): 6 px ticks on both sides at 0, −6, −12 and
/// −18 dB (2 px clear of the track), and faint 4 px rails between consecutive ticks (1 px clear of each tick). They
/// belong to the track: the handle covers them as it moves.
fn fader_marks(ui: &mut Ui, mx: f32, track_y1: f32, ly: &Ly) {
    let ys: Vec<f32> = [0.0, -6.0, -12.0, -18.0]
        .iter()
        .map(|&db| ly.y(HANDLE_0DB + (0.8 - fader_value(db)) * 440.0).floor())
        .filter(|&y| y < track_y1 - 1.0)
        .collect();
    let (tick, rail) = (ui.t.s(0x181a1c), ui.t.s(0x202324));
    for w in ys.windows(2) {
        let (a, b) = (w[0] + 2.0, w[1] - 1.0);
        if b > a {
            ui.c.fill_rect(Rect::new(mx - 7.5, a, 4.0, b - a), rail);
            ui.c.fill_rect(Rect::new(mx + 3.5, a, 4.0, b - a), rail);
        }
    }
    for y in ys {
        ui.c.fill_rect(Rect::new(mx - 9.5, y, 6.0, 1.0), tick);
        ui.c.fill_rect(Rect::new(mx + 3.5, y, 6.0, 1.0), tick);
    }
}

/// Fader value (0..1, 0.8 = 0 dB) of a gain in dB: the inverse of `laws::fader_gain`.
fn fader_value(db: f32) -> f32 {
    0.8 * (10.0 * 10f32.powf(db / 20.0) + 1.0).ln() / 11f32.ln()
}

/// Fader handle centred on (cx, cy): 14 × 23.
fn fader_handle(ui: &mut Ui, cx: f32, cy: f32, selected: bool, hov: bool) {
    let area = Rect::new(cx - 9.0, cy - 14.0, 18.0, 28.0);
    let key = crate::motion::key(("fader handle", cx.to_bits()));
    let lit = ui.hover_fade(key, hov, area, crate::motion::SLOT_HOVER);
    if lit >= 1.0 {
        return os_ui::kit::fader_handle(ui.c, ui.t, cx, cy, selected, os_ui::kit::State::hover(true));
    }
    os_ui::kit::fader_handle(ui.c, ui.t, cx, cy, selected, os_ui::kit::State::hover(false));
    if lit > 0.0 {
        let l = ui.c.begin_layer(area.outset(2.0), false);
        os_ui::kit::fader_handle(ui.c, ui.t, cx, cy, selected, os_ui::kit::State::hover(true));
        ui.c.end_layer(l, lit);
    }
}

fn slot_panel(ui: &mut Ui, s: &State, r: Rect) {
    let t = ui.t;
    ui.c.fill_rect(r, ui.t.s(0x2e3133));
    ui.c.fill_rect(Rect::new(r.x - 1.0, r.y, 1.0, r.h), ui.t.s(0x1b1e20));
    ui.hit(r, Action::Swallow, "");
    let n = s.selected_mixer;
    let track = s.session.project.mixer.iter().find(|m| m.index == n);
    let title = os_lang::tr!("Mixer - {}", mx::shown_name(&s.session, n));
    ui.c.fill_rect(Rect::new(r.x, r.y, r.w, 23.0), t.window_title);
    ui.c.text_clip(Font::new(17), r.x + 1.0, r.y + 2.0, r.w - 70.0, ui.t.tx(0xd4dade), &title);
    ui.hit(Rect::new(r.x, r.y, r.w, 23.0), Action::WinDrag(Win::Mixer), "Drag to move");
    window_buttons(ui, Win::Mixer, r.right() - 58.0, r.y, ui.t.tx(0xd4dade), ui.t.tx(0xffffff));
    if r.h < 2.0 * TITLE_H {
        return;
    }
    // Squish: the slot rows and the equalizer graph shrink with the height (the knob rows under
    // the graph are dropped when they no longer fit); the top and bottom rows keep their size.
    let room = r.h - 125.0;
    let kp = ((room - 15.0) / 503.0).clamp(0.3, 1.0);
    let knobs = room >= 579.0;
    let q = kp.max(0.55);
    // Input row: the record-source icon with its label, the input combo, the input latency clock (not available yet:
    // greyed out). Spec: audio/track-io.md §1.1, §2.3.
    let input_bg = ui.t.s(0x2b2e30);
    ui.c.fill_rect(Rect::new(r.x, r.y + 23.0, r.w, 36.0), input_bg);
    let io = track.map_or((-1, os_model::REC_POST_EQ), |m| (m.audio_in, m.rec_source));
    let icon = Rect::new(r.x + 3.0, r.y + 28.0, 21.0, 23.0);
    let hov = ui.hit(icon, Action::Mix(MHit::RecSource), "Select what is included when recording audio");
    // Grey while no input is chosen, orange once one is.
    let ink = ui.hover_ink(hov, icon, if io.0 >= 0 { ui.t.h(0xf09a28) } else { ui.t.s(0x5a6266) }, ui.t.tx(0xffffff));
    let mut g = Glyph::new();
    g.polygon(&[(r.x + 7.0, r.y + 32.0), (r.x + 13.0, r.y + 32.0), (r.x + 18.0, r.y + 37.5), (r.x + 13.0, r.y + 43.0), (r.x + 7.0, r.y + 43.0)]);
    ui.c.glyph(ink, &g);
    let label = mx::REC_SOURCES.get(usize::from(io.1)).map_or("", |s| s.1);
    let (lf, label) = super::fit_label(ui, Font::new(9).bold(), label, 22.0);
    let lw = ui.c.text_width(lf, label);
    ui.c.text(lf, r.x + 12.5 - lw / 2.0, r.y + 43.0, ink, label);
    let (text, any) = mx::input_label(&s.session, n);
    let text = choice_text(text);
    let combo = Rect::new(r.x + 27.0, r.y + 28.0, 159.0, 23.0);
    if any {
        let hov = ui.hit(combo, Action::Mix(MHit::Input), "Audio input source");
        os_ui::kit::combo(ui.c, ui.t, combo, &text, Font::new(17), os_ui::kit::State::hover(hov));
    } else {
        off_combo(ui, combo, "Audio input source", &text, input_bg);
    }
    let clock = Rect::new(r.x + 192.0, r.y + 29.0, 21.0, 21.0);
    let lat = mx::track(&s.session, n).map_or(0.0, |m| m.latency_in);
    let hov = ui.hit(clock, Action::Mix(MHit::InLatency), os_lang::tr!("Input latency  {}", mx::latency_text(lat)));
    let mut g = Glyph::new();
    g.ring(r.x + 202.0, r.y + 39.5, 8.5, 1.8).rect(r.x + 201.2, r.y + 34.0, 1.6, 6.5).rect(r.x + 201.2, r.y + 38.9, 5.0, 1.6);
    let ink = ui.hover_ink(hov, clock, if lat != 0.0 { ui.t.h(0xf09a28) } else { ui.t.tx(0xd4dade) }, ui.t.tx(0xffffff));
    ui.c.glyph(ink, &g);

    // Ten effect slots.
    for i in 0..10 {
        let row = Rect::new(r.x + 1.0, r.y + 61.0 + 33.0 * kp * i as f32, r.w - 2.0, 28.0 * kp);
        let k = i as u8;
        let plugin = mx::slot_name(&s.session, n, k);
        let fs = (18.0 * kp.max(0.62)).round() as u16;
        let hint = os_lang::tr!("FX slot {} options", i + 1);
        let ha = ui.hit(Rect::new(row.x, row.y, 19.0, row.h), Action::Mix(MHit::SlotArrow(k)), hint.clone());
        let hn = ui.hit(Rect::new(row.x + 19.0, row.y, row.w - 64.0, row.h), Action::Mix(MHit::SlotName(k)), hint);
        let hov = ha || hn;
        // The row lights by fading and its arrow brightens; an empty slot's arrow turns to point down, a filled slot's
        // name shifts a little from Polished up (spec: ui/animations.md §4.6).
        let lit = ui.hover_fade(crate::motion::key(("slot", n, k)), hov, row, crate::motion::SLOT_HOVER);
        let arrow = ui.hover_fade(crate::motion::key(("slot arrow", n, k)), ha, Rect::new(row.x, row.y, 19.0, row.h), crate::motion::SLOT_HOVER);
        let turn = ui.hover_linear(crate::motion::key(("slot turn", n, k)), hov && plugin.is_none(), Rect::new(row.x, row.y, 19.0, row.h), crate::motion::BUTTON_HOVER);
        let shift = if crate::anim::level() >= crate::anim::Level::Polished {
            2.0 * ui.hover_fade(crate::motion::key(("slot name", n, k)), hov && plugin.is_some(), row, crate::motion::NAME_SHIFT)
        } else {
            0.0
        };
        let face = ui.t.s(0x2a2d2f).mix(ui.t.s(0x2f3335), lit);
        if super::lemon(ui) {
            lk::outlined(ui.c, Rect::new(row.x + 2.0, row.y, row.w - 4.0, row.h), lk::r_btn(t).min(row.h / 2.0), ui.t.s(0x1f2224), face);
        } else {
            ui.c.fill_rect(row, ui.t.s(0x1f2224));
            ui.c.fill_rect(row.inset(1.0), face);
        }
        // A coloured slot (Lemon Studio's design): a 3 px bar of its colour at the row's left edge.
        if let Some(c) = mx::slot_color(&s.session, n, k) {
            ui.c.fill_rect(Rect::new(row.x + 3.0, row.y + 4.0 * kp, 3.0, row.h - 8.0 * kp), super::rgb(c));
        }
        turned_chevron(ui, row.x + 10.0, row.cy(), turn * PI / 2.0, ui.t.tx(0xc4ccd0).mix(ui.t.tx(0xffffff), arrow));
        let (f, name, ink) = match &plugin {
            Some(p) => (Font::new(fs), p.to_string(), ui.t.tx(0xc9d0d4)),
            None => (Font::new(fs).italic(), os_lang::tr!("Slot {}", i + 1), ui.t.s(0x50575b)),
        };
        // Lemon centres the name's capitals on the row, level with the chevron, knob and LED: the baseline sits half a
        // cap height (the face's is about 0.72 of its size) under the middle, measured on the face drawn (the italic
        // one has its own ascent). Classic keeps FL's place.
        let ty = if super::lemon(ui) { (row.cy() + 0.36 * f32::from(fs) - ui.c.ascent(f)).round() } else { row.y + 4.0 * kp };
        // Change icon... (Lemon Studio's design): the icon before the name.
        let icon = crate::playlist::window_icon(&s.session.project, crate::plugins::fx_key(n, k));
        if let Some(ic) = icon {
            let sz = (12.0 * kp.max(0.62)).round();
            icons::draw(ui.c, ic, Rect::new(row.x + 19.0 + shift, row.cy() - sz / 2.0, sz, sz), ink);
        }
        let lead = if icon.is_some() { (16.0 * kp.max(0.62)).round() } else { 0.0 };
        ui.c.text_clip(f, row.x + 19.0 + lead + shift, ty, 140.0 - lead, ink, &name);
        let mix = KnobId::SlotMix(n, k);
        ui.hit(Rect::new(row.right() - 46.0, row.y, 26.0, row.h), Action::Knob(mix), s.knob_text(mix));
        mixer_knob(ui, row.right() - 33.0, row.cy(), 10.5 * q, 12.0 * q, s.knob_at(mix, row.right() - 33.0, row.cy(), 13.0 * q), Some(false));
        ui.c.stroke_circle(row.right() - 33.0, row.cy(), 11.8 * q, 1.5, ui.t.s(0x55595c));
        ui.hit(Rect::new(row.right() - 18.0, row.y, 18.0, row.h), Action::Mix(MHit::SlotLed(k)), "Mute / solo  (ctrl)0..9");
        led(ui, row.right() - 10.0, row.cy(), track.is_none_or(|m| m.slot_on[i]));
    }
    let sep = r.y + 61.0 + 330.0 * kp;
    ui.c.fill_rect(Rect::new(r.x, sep, r.w, 1.0), ui.t.s(0x1f2224));

    // Equalizer: response graph, three band gain faders (±18 dB), band frequency and width knobs (spec: ui/mixer.md §8).
    let eq = Rect::new(r.x + 4.0, sep + 11.0, 146.0, 173.0 * kp);
    let settings = track.map_or(os_model::EQ_DEFAULT, |m| m.eq);
    // Its hint follows the cursor (App::mouse_move).
    let hint = if eq.contains(ui.mouse.0, ui.mouse.1) { mx::eq_graph_hint(s, eq, ui.mouse.0) } else { String::new() };
    ui.hit(eq, Action::Mix(MHit::EqGraph), hint);
    if super::lemon(ui) {
        lk::outlined(ui.c, eq, lk::r_btn(t), ui.t.s(0x1f2224), ui.t.s(0x272a2c));
    } else {
        ui.c.fill_rect(eq, ui.t.s(0x1f2224));
        ui.c.fill_rect(eq.inset(1.0), ui.t.s(0x272a2c));
    }
    for k in 1..5 {
        ui.c.fill_rect(Rect::new(eq.x + 14.0 + 31.0 * k as f32, eq.y + 1.0, 1.0, eq.h - 2.0), ui.t.s(0x2b2e30));
    }
    // The response curve: the three bands' summed gain over the graph's width, which spans the frequency knob's
    // 10 Hz .. 16 kHz law; ±18 dB fills the graph's half-height.
    let half = eq.h / 2.0 - 4.0;
    let steps = (eq.w - 2.0) as usize;
    let pts: Vec<(f32, f32)> = (0..=steps)
        .map(|i| {
            let p = i as f32 / steps as f32;
            let hz = os_dsp::mixer::eq_frequency((p * 65536.0).round() as i32);
            let db = os_dsp::mixer::eq_response_db(settings, 44100, f64::from(hz)) as f32;
            (eq.x + 1.0 + p * (eq.w - 2.0), eq.cy() - (db / 18.0).clamp(-1.0, 1.0) * half) // as mx::eq_graph_db
        })
        .collect();
    ui.c.push_clip(eq.inset(1.0));
    ui.c.polyline(&pts, 2.0, ui.t.tx(0xc9cfd3));
    ui.c.pop_clip();
    for k in 0..3 {
        let fx = r.x + 162.0 + 22.0 * k as f32;
        ui.c.fill_rect(Rect::new(fx - 2.0, eq.y + 1.0, 4.0, eq.h - 2.0), ui.t.s(0x17191b));
        ui.c.fill_rect(Rect::new(fx - 9.0, eq.y + 36.0 * kp, 18.0, 1.0), ui.t.s(0x3a3e41));
        ui.c.fill_rect(Rect::new(fx - 9.0, eq.y + 136.0 * kp, 18.0, 1.0), ui.t.s(0x3a3e41));
        ui.c.fill_rect(Rect::new(fx - 9.0, eq.cy(), 18.0, 1.0), ui.t.s(0x111315));
        let id = KnobId::Eq(n, k as u8, 0);
        let hov = ui.hit(Rect::new(fx - 9.0, eq.y, 18.0, eq.h), Action::Knob(id), s.knob_text(id));
        // The handle travels ±(half-height − 8) for ±18 dB.
        let hy = eq.cy() - (s.knob_in(id, Rect::new(fx - 9.0, eq.y, 18.0, eq.h)) * 2.0 - 1.0) * (eq.h / 2.0 - 8.0);
        let h = Rect::new(fx - 6.0, hy - 6.0, 12.0, 13.0);
        let face = if hov { 0x585c5f } else { 0x4a4e51 };
        if super::lemon(ui) {
            ui.c.fill_rrect(h.outset(1.0), lk::r_small(t), ui.t.s(0x121416));
            ui.c.fill_rrect(h, lk::r_small(t) - 1.0, ui.t.s(face));
        } else {
            ui.c.fill_rrect(h.outset(1.0), 2.0, ui.t.s(0x121416));
            ui.c.fill_rect_gradient(h, ui.t.s(if hov { 0x6c7073 } else { 0x5e6265 }), ui.t.s(0x2a2d30), 2.0);
        }
        ui.c.fill_rect(Rect::new(fx - 5.0, hy, 10.0, 1.0), ui.t.s(0x111315));
    }
    let ly = eq.bottom() + 8.0;
    if knobs {
        ui.c.text(Font::new(17), r.x + 4.0, ly, ui.t.tx(0xa9b2b7), os_lang::t("Equalizer"));
    }
    for row in 0..2 {
        if !knobs {
            break;
        }
        for k in 0..3 {
            let (kx, ky) = (r.x + 162.0 + 22.0 * k as f32, ly + 20.0 + 20.0 * row as f32);
            let id = KnobId::Eq(n, k as u8, 1 + row as u8);
            ui.hit(Rect::new(kx - 9.0, ky - 9.0, 18.0, 18.0), Action::Knob(id), s.knob_text(id));
            mixer_knob(ui, kx, ky, 7.0, 8.0, s.knob_at(id, kx, ky, 9.0), Some(false));
        }
    }
    let mut g = Glyph::new();
    for k in 0..3 {
        g.rect(r.x + 141.0 + 3.0 * k as f32, ly + 16.0, 1.4, 6.0);
    }
    g.rect(r.x + 141.0, ly + 21.0, 8.0, 1.4);
    let ay = ly + 40.0;
    g.line(r.x + 137.0, ay, r.x + 149.0, ay, 1.2);
    g.polygon(&[(r.x + 135.0, ay), (r.x + 139.0, ay - 3.0), (r.x + 139.0, ay + 3.0)]).polygon(&[(r.x + 151.0, ay), (r.x + 147.0, ay - 3.0), (r.x + 147.0, ay + 3.0)]);
    if knobs {
        ui.c.glyph(ui.t.tx(0x8c969c), &g);
    }
    let b = r.bottom();

    // Output rows at the bottom: the track latency combo, then the output combo.
    ui.c.fill_rect(Rect::new(r.x, b - 66.0, r.w, 1.0), ui.t.s(0x1f2224));
    ui.c.fill_rect(Rect::new(r.x, b - 33.0, r.w, 1.0), ui.t.s(0x1f2224));
    let lat = mx::track(&s.session, n).map_or(0.0, |m| m.latency_out);
    let hov = ui.hit(Rect::new(r.x + 3.0, b - 60.0, r.w - 6.0, 22.0), Action::Mix(MHit::OutLatency), os_lang::tr!("Track latency  {}", mx::latency_text(lat)));
    let mut g = Glyph::new();
    g.ring(r.x + 14.0, b - 48.5, 8.0, 1.5).rect(r.x + 13.3, b - 53.0, 1.4, 5.0).rect(r.x + 13.3, b - 49.2, 4.0, 1.4);
    ui.c.glyph(if lat != 0.0 { ui.t.h(0xf09a28) } else { ui.t.tx(0xc4ccd0) }, &g);
    ui.c.text(Font::new(17), r.x + 30.0, b - 59.0, if hov { ui.t.tx(0xffffff) } else { ui.t.tx(0xd4dade) }, &mx::latency_text(lat));
    chevron(ui, r.right() - 11.0, b - 48.5, true, if hov { ui.t.tx(0xffffff) } else { ui.t.tx(0x8c969c) });
    let mut g = Glyph::new();
    g.ring(r.x + 13.0, b - 16.0, 8.0, 1.6);
    g.erase(true).rect(r.x + 13.0, b - 26.0, 10.0, 20.0);
    g.erase(false).polygon(&[(r.x + 11.0, b - 20.5), (r.x + 16.0, b - 20.5), (r.x + 21.0, b - 16.0), (r.x + 16.0, b - 11.5), (r.x + 11.0, b - 11.5)]);
    ui.c.glyph(ui.t.tx(0xc4ccd0), &g);
    let out = Rect::new(r.x + 26.0, b - 28.0, 189.0, 24.0);
    let hov = ui.hit(out, Action::Mix(MHit::Output), "Audio output target");
    os_ui::kit::combo(ui.c, ui.t, out, &choice_text(mx::output_label(&s.session, n)), Font::new(17), os_ui::kit::State::hover(hov));
}

/// An input combo with nothing to choose (no device inputs): drawn greyed out with `text`, its hit only says so.
/// An input or output combo's text (`mx::choice_label`): "(none)" and "(not available)" in the interface's language, a
/// device's channel names as they are.
fn choice_text(text: String) -> String {
    if matches!(text.as_str(), "(none)" | "(not available)") { os_lang::owned(&text) } else { text }
}

fn off_combo(ui: &mut Ui, r: Rect, name: &'static str, text: &str, bg: Color) {
    ui.off(r, name);
    let st = os_ui::kit::State::NORMAL.with_disabled(true);
    os_ui::kit::combo(ui.c, ui.t, r, text, Font::new(17), st);
    ui.veil(r, bg);
}

/// A chevron pointing right, turned clockwise by `angle` about (`x`, `y`).
fn turned_chevron(ui: &mut Ui, x: f32, y: f32, angle: f32, c: Color) {
    let (sin, cos) = angle.sin_cos();
    let at = |dx: f32, dy: f32| (x + dx * cos - dy * sin, y + dx * sin + dy * cos);
    let mut g = Glyph::new();
    g.polygon(&[at(-2.5, -4.5), at(2.5, 0.0), at(-2.5, 4.5)]);
    ui.c.glyph(c, &g);
}

/// Small solid chevron centred on (x, y), pointing right or left.
pub fn chevron(ui: &mut Ui, x: f32, y: f32, right: bool, c: Color) {
    let d = if right { 1.0 } else { -1.0 };
    let mut g = Glyph::new();
    g.polygon(&[(x - 2.5 * d, y - 4.5), (x + 2.5 * d, y), (x - 2.5 * d, y + 4.5)]);
    ui.c.glyph(c, &g);
}
