//! The words of a sign: reading them from a block entity and comparing them.

use soulshale_plugin::nbt::{Compound, Nbt};

use super::{BACK, FRONT};

/// The visible lines of one side of a sign block entity, without formatting.
pub fn side_lines(tree: &Compound, front: bool) -> [String; 4] {
    let mut lines: [String; 4] = Default::default();
    for (line, message) in lines.iter_mut().zip(messages(tree, front)) {
        plain(message, line);
        if line.contains('§') {
            *line = strip_codes(line);
        }
    }
    lines
}

/// A line's text without formatting codes.
pub fn strip_codes(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

/// Parses a UUID with hyphens.
pub fn parse_uuid(text: &str) -> Option<u128> {
    let bytes = text.as_bytes();
    let hyphens = [8, 13, 18, 23];
    if bytes.len() != 36 || hyphens.iter().any(|&i| bytes[i] != b'-') {
        return None;
    }
    let digits: String = text.chars().filter(|&c| c != '-').collect();
    if digits.len() != 32 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(&digits, 16).ok()
}

/// A UUID with hyphens.
pub fn format_uuid(uuid: u128) -> String {
    let digits = format!("{uuid:032x}");
    let parts = [0..8, 8..12, 12..16, 16..20, 20..32].map(|part| &digits[part]);
    parts.join("-")
}

/// Whether two words are the same without regard to case.
pub fn same_word(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
        || (!(a.is_ascii() && b.is_ascii()) && a.to_lowercase() == b.to_lowercase())
}

/// The inside of `[...]` or `+...+`, if there is one.
pub(super) fn wrapped(line: &str, open: char, close: char) -> Option<&str> {
    line.strip_prefix(open)?
        .strip_suffix(close)
        .filter(|inner| !inner.is_empty())
}

pub(super) fn messages(tree: &Compound, front: bool) -> &[Nbt] {
    tree.get(if front { FRONT } else { BACK })
        .and_then(Nbt::as_compound)
        .and_then(|side| side.get("messages"))
        .and_then(Nbt::as_list)
        .unwrap_or_default()
}

/// Appends the words of a text component.
fn plain(text: &Nbt, out: &mut String) {
    match text {
        Nbt::String(s) => out.push_str(s),
        Nbt::List(parts) => parts.iter().for_each(|p| plain(p, out)),
        Nbt::Compound(c) => {
            // An element of a mixed list is wrapped in a compound with an empty key.
            for key in ["", "text", "extra"] {
                if let Some(part) = c.get(key) {
                    plain(part, out);
                }
            }
        }
        _ => {}
    }
}
