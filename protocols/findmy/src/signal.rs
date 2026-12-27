// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::{Address, LONGEST};
use oxiflipper_files::hex_byte;
use oxiflipper_stays::Stays;

use crate::{Network, Tag, TagFault};

/// What somebody heard or typed of a tag, before it is known whose it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Signal {
    pub address: Address,
    data: [u8; LONGEST],
    length: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SignalFault {
    /// The name of the file does not start with an address.
    Name,
    /// No line of the file has a signal.
    NoSignal,
    NotHex,
    /// It is longer than any signal.
    TooLong,
}

/// What is before the data in a line of nRF Connect.
const MARK: &[u8] = b" dBm, 0x";

impl Signal {
    /// None when it does not fit in a signal.
    pub fn new(address: Address, bytes: &[u8]) -> Option<Self> {
        let mut data = [0; LONGEST];
        data.get_mut(..bytes.len())?.copy_from_slice(bytes);
        Some(Self { address, data, length: bytes.len() })
    }

    /// From a log of nRF Connect: `C1-5E-09-77-AB-20_2026-12-25 10_20_30.txt`, whose lines are like
    /// `2026-12-25 10:20:30.456, -61 dBm, 0x1EFF4C00`. The first of them counts, so the beginning of the text is enough.
    pub fn in_file(name: &str, text: &[u8]) -> Result<Self, SignalFault> {
        let mut address = [0; 6];
        for (at, byte) in address.iter_mut().enumerate() {
            let digits = name.get(at * 3..at * 3 + 2).ok_or(SignalFault::Name)?;
            *byte = hex_byte(digits).map_err(|_| SignalFault::Name)?;
        }
        let start = text.windows(MARK.len()).position(|window| window == MARK).ok_or(SignalFault::NoSignal)?;
        let line = text.get(start + MARK.len()..).unwrap_or(&[]).split(|byte| *byte == b'\n').next().unwrap_or(&[]);
        let digits = str::from_utf8(line.trim_ascii()).map_err(|_| SignalFault::NotHex)?.as_bytes();
        let (pairs, []) = digits.as_chunks::<2>() else { return Err(SignalFault::NotHex) };
        let mut data = [0; LONGEST];
        for (at, pair) in pairs.iter().enumerate() {
            let byte = str::from_utf8(pair).ok().and_then(|pair| hex_byte(pair).ok()).ok_or(SignalFault::NotHex)?;
            *data.get_mut(at).ok_or(SignalFault::TooLong)? = byte;
        }
        Ok(Self { address: Address(address), data, length: pairs.len() })
    }

    /// Whether this is the beginning of such a log.
    pub fn is_in(text: &[u8]) -> bool {
        text.windows(MARK.len()).any(|window| window == MARK)
    }

    pub fn data(&self) -> &[u8] {
        self.data.get(..self.length).unwrap_or(&[])
    }

    /// Whose tag it is, when the data says it. When it does not, the person has to.
    pub fn network(&self) -> Option<Network> {
        Network::of(self.data())
    }

    pub fn tag(&self, network: Network) -> Result<Tag, TagFault> {
        Tag::new(network, self.address, self.data())
    }
}
