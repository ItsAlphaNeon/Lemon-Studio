// Copyright (C) 2026 ItsAlphaNeon
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The system clipboard's text, for the text boxes (`dialog::Field`): Ctrl+V pastes, Ctrl+C copies and Ctrl+X cuts
//! (Cmd on macOS), so a path copied in a file manager can go into the file dialog's location box (issue #493).
//! macOS reads and writes the general pasteboard's string, Windows the clipboard's Unicode text. Linux reads the X11
//! CLIPBOARD selection (what XWayland shares with Wayland programs too); copying there stays inside Lemon Studio (an X11
//! selection must be served by its owner for as long as it is held), for pasting while the system's holds no text.
// spec: ui/dialogs.md §4

#[cfg(any(test, not(any(target_os = "macos", windows))))]
thread_local! {
    /// Text copied where the system's clipboard can't take it (Linux: paste uses it while the system's holds no text),
    /// and the tests' clipboard.
    static OWN: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The clipboard's text, if it holds any.
pub fn get() -> Option<String> {
    #[cfg(test)]
    let t = OWN.with(|c| c.borrow().clone());
    #[cfg(all(not(test), target_os = "macos"))]
    let t = mac::get();
    #[cfg(all(not(test), windows))]
    let t = win::get();
    #[cfg(all(not(test), target_os = "linux"))]
    let t = x11::get().filter(|t| !t.is_empty()).or_else(|| OWN.with(|c| c.borrow().clone()));
    #[cfg(all(not(test), not(any(target_os = "macos", windows, target_os = "linux"))))]
    let t = OWN.with(|c| c.borrow().clone());
    t.filter(|t| !t.is_empty())
}

/// Puts `text` on the clipboard.
pub fn set(text: &str) {
    #[cfg(all(not(test), target_os = "macos"))]
    mac::set(text);
    #[cfg(all(not(test), windows))]
    win::set(text);
    #[cfg(any(test, not(any(target_os = "macos", windows))))]
    OWN.with(|c| *c.borrow_mut() = Some(text.to_string()));
}

/// The text a one-line box takes from a paste: its first line that isn't blank, without the line break a copied path
/// often ends with.
pub fn one_line(text: &str) -> &str {
    text.lines().find(|l| !l.trim().is_empty()).unwrap_or("")
}

#[cfg(target_os = "macos")]
// The tests use the thread's own clipboard, never the system's.
#[cfg_attr(test, allow(dead_code))]
mod mac {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
    use objc2_foundation::NSString;

    pub fn get() -> Option<String> {
        // SAFETY: a static pasteboard type.
        NSPasteboard::generalPasteboard().stringForType(unsafe { NSPasteboardTypeString }).map(|s| s.to_string())
    }

    pub fn set(text: &str) {
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        // SAFETY: a static pasteboard type.
        pb.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
    }
}

#[cfg(windows)]
// The tests use the thread's own clipboard, never the system's.
#[cfg_attr(test, allow(dead_code))]
mod win {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};

    /// The clipboard's Unicode text format (`CF_UNICODETEXT`).
    const CF_UNICODETEXT: u32 = 13;

    pub fn get() -> Option<String> {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return None;
            }
            let h = GetClipboardData(CF_UNICODETEXT);
            let out = if h.is_null() {
                None
            } else {
                let units = GlobalSize(h) / 2;
                let p = GlobalLock(h) as *const u16;
                let t = (!p.is_null()).then(|| {
                    let s = std::slice::from_raw_parts(p, units);
                    let end = s.iter().position(|&u| u == 0).unwrap_or(s.len());
                    String::from_utf16_lossy(&s[..end])
                });
                GlobalUnlock(h);
                t
            };
            CloseClipboard();
            out
        }
    }

    pub fn set(text: &str) {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return;
            }
            EmptyClipboard();
            let h = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
            if !h.is_null() {
                let p = GlobalLock(h) as *mut u16;
                if p.is_null() {
                    GlobalFree(h);
                } else {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                    GlobalUnlock(h);
                    // The clipboard owns the memory once it took it.
                    if SetClipboardData(CF_UNICODETEXT, h).is_null() {
                        GlobalFree(h);
                    }
                }
            }
            CloseClipboard();
        }
    }
}

#[cfg(target_os = "linux")]
// The tests use the thread's own clipboard, never the system's.
#[cfg_attr(test, allow(dead_code))]
mod x11 {
    use std::time::{Duration, Instant};

    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, CreateWindowAux, WindowClass};
    use x11rb::protocol::Event;
    use x11rb::rust_connection::RustConnection;

    /// How long the owner of the selection has to answer.
    const WAIT: Duration = Duration::from_millis(300);

    /// The CLIPBOARD selection as UTF-8 text (else as Latin-1 `STRING`), asked of its owner through a window of our
    /// own that is never shown. `None` without an X server, when nobody holds the clipboard or it holds no text.
    pub fn get() -> Option<String> {
        std::env::var_os("DISPLAY")?;
        let (c, screen) = RustConnection::connect(None).ok()?;
        let root = c.setup().roots.get(screen)?.root;
        let atom = |name: &[u8]| c.intern_atom(false, name).ok()?.reply().ok().map(|r| r.atom);
        let (clipboard, utf8, prop) = (atom(b"CLIPBOARD")?, atom(b"UTF8_STRING")?, atom(b"LEMON_STUDIO_PASTE")?);
        let win = c.generate_id().ok()?;
        c.create_window(x11rb::COPY_DEPTH_FROM_PARENT, win, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, x11rb::COPY_FROM_PARENT, &CreateWindowAux::new()).ok()?;
        let text = [utf8, AtomEnum::STRING.into()].into_iter().find_map(|target| ask(&c, win, clipboard, target, prop));
        let _ = c.destroy_window(win);
        let _ = c.flush();
        text
    }

    /// The selection converted to `target`, read from `prop` on `win` once its owner says it is there.
    fn ask(c: &RustConnection, win: u32, selection: u32, target: u32, prop: u32) -> Option<String> {
        c.convert_selection(win, selection, target, prop, x11rb::CURRENT_TIME).ok()?;
        c.flush().ok()?;
        let until = Instant::now() + WAIT;
        loop {
            match c.poll_for_event().ok()? {
                Some(Event::SelectionNotify(e)) if e.requestor == win => {
                    if e.property == u32::from(AtomEnum::NONE) {
                        return None;
                    }
                    break;
                }
                Some(_) => {}
                None if Instant::now() >= until => return None,
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        // A path is short: one reply holds it (a selection sent in parts, `INCR`, is not text here and is skipped).
        let r = c.get_property(true, win, prop, AtomEnum::ANY, 0, 1 << 20).ok()?.reply().ok()?;
        (r.type_ == target).then(|| if target == u32::from(AtomEnum::STRING) { r.value.iter().map(|&b| char::from(b)).collect() } else { String::from_utf8_lossy(&r.value).into_owned() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paste_takes_the_first_line() {
        assert_eq!(one_line("/home/me/Music\n"), "/home/me/Music");
        assert_eq!(one_line("\r\nC:\\Samples\r\nmore"), "C:\\Samples");
        assert_eq!(one_line(""), "");
        set("copied");
        assert_eq!(get().as_deref(), Some("copied"));
    }
}
