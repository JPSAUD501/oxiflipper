// SPDX-License-Identifier: GPL-3.0-only

//! The address that takes an account to another app, as it is in most of the QR codes that a login shows.

use core::fmt::{self, Write};

use oxiflipper_qr::{Code, LAST, Level, Mode};
use zeroize::Zeroizing;

use crate::codes::{Algorithm, Digits, Plain};
use crate::config::{Account, Counts};

/// As Momentum exports it, with all that it says.
pub fn write(out: &mut dyn Write, account: &Account, secret: &Plain) -> fmt::Result {
    begin(out, if account.counts == Counts::Time { "totp" } else { "hotp" }, account, secret)?;
    write!(out, "&algorithm={}&digits={}", account.algorithm.word(), account.digits as u8)?;
    match account.counts {
        Counts::Time => write!(out, "&period={}", account.seconds),
        Counts::Uses => write!(out, "&counter={}", account.counter),
    }
}

/// Without what every app takes for granted, because each letter makes the dots of the code smaller. Steam has a kind of
/// its own, as Aegis has it: with "totp" an app that does not know Steam would give wrong codes.
fn write_short(out: &mut dyn Write, account: &Account, secret: &Plain) -> fmt::Result {
    if account.algorithm == Algorithm::Steam {
        return begin(out, "steam", account, secret);
    }
    begin(out, if account.counts == Counts::Time { "totp" } else { "hotp" }, account, secret)?;
    match account.algorithm {
        Algorithm::Sha256 => out.write_str("&algorithm=SHA256")?,
        Algorithm::Sha512 => out.write_str("&algorithm=SHA512")?,
        Algorithm::Sha1 | Algorithm::Steam => {}
    }
    if account.digits != Digits::Six {
        write!(out, "&digits={}", account.digits as u8)?;
    }
    match account.counts {
        Counts::Time if account.seconds == 30 => Ok(()),
        Counts::Time => write!(out, "&period={}", account.seconds),
        Counts::Uses => write!(out, "&counter={}", account.counter),
    }
}

fn begin(out: &mut dyn Write, kind: &str, account: &Account, secret: &Plain) -> fmt::Result {
    write!(out, "otpauth://{kind}/")?;
    for byte in account.name.as_str().bytes() {
        match byte {
            b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'-' | b'_' => out.write_char(char::from(byte))?,
            byte => write!(out, "%{byte:02x}")?,
        }
    }
    out.write_str("?secret=")?;
    secret.letters().try_for_each(|letter| out.write_char(letter))
}

/// As much as the largest code here holds.
struct Text {
    bytes: Zeroizing<[u8; 321]>,
    count: usize,
}

impl Write for Text {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let room = self.bytes.get_mut(self.count..self.count + text.len()).ok_or(fmt::Error)?;
        room.copy_from_slice(text.as_bytes());
        self.count += text.len();
        Ok(())
    }
}

/// The code with the largest dots. None is that the account does not fit in any.
pub fn code(account: &Account, secret: &Plain) -> Option<Code> {
    let mut text = Text { bytes: Zeroizing::new([0; 321]), count: 0 };
    write_short(&mut text, account, secret).ok()?;
    (1..=LAST).find_map(|version| Code::new(&text.bytes[..text.count], Mode::Bytes, version, Level::Low))
}
