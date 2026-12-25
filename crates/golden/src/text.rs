// SPDX-License-Identifier: GPL-3.0-only

//! The content of a file on one line, in quotes: `"Filetype: X\nVersion: 1\n"`. The oracle reads the same way, so a
//! recorded text can be pasted into a question. Bytes that are not plain ASCII are written as `\xNN`.

pub fn quote(bytes: &[u8]) -> String {
    let mut text = String::from("\"");
    for byte in bytes {
        match byte {
            b'\n' => text.push_str("\\n"),
            b'\r' => text.push_str("\\r"),
            b'\t' => text.push_str("\\t"),
            b'"' => text.push_str("\\\""),
            b'\\' => text.push_str("\\\\"),
            b' '..=b'~' => text.push(char::from(*byte)),
            _ => text.push_str(&format!("\\x{byte:02X}")),
        }
    }
    text.push('"');
    text
}

pub fn unquote(text: &str) -> Vec<u8> {
    let inside = text.strip_prefix('"').and_then(|rest| rest.strip_suffix('"'));
    let mut from = inside.unwrap_or_else(|| panic!("{text} is not in quotes")).bytes();
    let mut bytes = Vec::new();
    while let Some(byte) = from.next() {
        bytes.push(if byte == b'\\' {
            escaped(&mut from).unwrap_or_else(|| panic!("bad escape in {text}"))
        } else {
            byte
        });
    }
    bytes
}

fn escaped(from: &mut impl Iterator<Item = u8>) -> Option<u8> {
    Some(match from.next()? {
        b'n' => b'\n',
        b'r' => b'\r',
        b't' => b'\t',
        b'x' => {
            let mut digit = || char::from(from.next()?).to_digit(16);
            u8::try_from(digit()? * 16 + digit()?).ok()?
        }
        byte @ (b'"' | b'\\') => byte,
        _ => return None,
    })
}
