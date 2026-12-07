// Copyright (C) 2026 ItsAlphaNeon
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The pseudo-language, for whoever works on the interface or translates it: every label that goes through
//! `crate::t` is drawn accented, a third longer and in brackets, `[Ŀàñğüàğé~~~]`. A label still plain English was never
//! looked up (no language can translate it yet); one cut short at either end has no room for a longer language.
//!
//! The Language list offers it when `OPENSTUDIO_PSEUDO_LANGUAGE` is set.

use std::collections::HashMap;
use std::sync::Mutex;

/// The pseudo-language's tag (the private-use tag Windows uses for its own) and its name in the list.
pub const TAG: &str = "qps-ploc";
pub const NAME: &str = "[Ƥşḗŭḓǿ]";

/// Whether the Language list offers the pseudo-language.
pub fn offered() -> bool {
    std::env::var_os("OPENSTUDIO_PSEUDO_LANGUAGE").is_some_and(|v| !v.is_empty() && v != "0")
}

/// Every text spelled so far: a label is spelled once and kept for the process's lifetime, as a catalog's are.
static SPELLED: Mutex<Option<HashMap<String, &'static str>>> = Mutex::new(None);

/// `text` in the pseudo-language. Placeholders (`{}`, `{1}`) and the text inside them stay as they are, so a template
/// still fills in.
pub fn spell(text: &str) -> &'static str {
    let mut spelled = SPELLED.lock().unwrap_or_else(|e| e.into_inner());
    let spelled = spelled.get_or_insert_with(HashMap::new);
    if let Some(s) = spelled.get(text) {
        return s;
    }
    let s: &'static str = Box::leak(accent(text).into_boxed_str());
    spelled.insert(text.to_string(), s);
    s
}

fn accent(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2 + 4);
    out.push('[');
    let mut in_placeholder = false;
    let mut letters = 0usize;
    for c in text.chars() {
        match c {
            '{' => in_placeholder = true,
            '}' => in_placeholder = false,
            _ => {}
        }
        if in_placeholder || c == '}' {
            out.push(c);
            continue;
        }
        if c.is_alphabetic() {
            letters += 1;
        }
        out.push(look_alike(c));
    }
    // A third longer: room for the longer words most languages have.
    out.extend(std::iter::repeat_n('~', letters.div_ceil(3)));
    out.push(']');
    out
}

/// An accented letter that reads as `c`.
fn look_alike(c: char) -> char {
    match c {
        'a' => 'à',
        'b' => 'ƀ',
        'c' => 'ç',
        'd' => 'ḓ',
        'e' => 'é',
        'f' => 'ƒ',
        'g' => 'ğ',
        'h' => 'ĥ',
        'i' => 'î',
        'j' => 'ĵ',
        'k' => 'ķ',
        'l' => 'ŀ',
        'n' => 'ñ',
        'o' => 'ö',
        'r' => 'ŕ',
        's' => 'š',
        't' => 'ŧ',
        'u' => 'ü',
        'w' => 'ŵ',
        'y' => 'ý',
        'z' => 'ž',
        'A' => 'Å',
        'C' => 'Ç',
        'D' => 'Ð',
        'E' => 'É',
        'G' => 'Ĝ',
        'H' => 'Ĥ',
        'I' => 'Î',
        'L' => 'Ŀ',
        'N' => 'Ñ',
        'O' => 'Ö',
        'R' => 'Ŕ',
        'S' => 'Š',
        'T' => 'Ŧ',
        'U' => 'Û',
        'Y' => 'Ý',
        'Z' => 'Ž',
        c => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spells_a_label_longer_and_bracketed() {
        assert_eq!(spell("Language"), "[Ŀàñğüàğé~~~]");
        assert!(std::ptr::eq(spell("Language"), spell("Language")), "spelled once");
    }

    #[test]
    fn placeholders_stay() {
        assert_eq!(spell("Opened {}"), "[Öpéñéḓ {}~~]");
        assert_eq!(spell("{1} of {0}"), "[{1} öƒ {0}~]");
    }
}
