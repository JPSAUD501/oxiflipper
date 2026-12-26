// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{Result, Write};

use crate::{Card, Clock, Facts, FdxB, HidProx, NexwatchKind, Numbers, RadioKey, RadioKeyLength};

impl Card {
    /// What Momentum prints of a card, for programs and people that read it there: one line of numbers after the other,
    /// in English, with `\n` between them. The screens have sentences of their own.
    ///
    /// The bits of a HID card are right here. There, a card whose length is no multiple of four loses some of them.
    pub fn print(&self, is_metric: bool, country: Option<&str>, to: &mut dyn Write) -> Result {
        let data = self.data();
        match self.facts() {
            Facts::Em4100(clock, em) => {
                let cycles = match clock {
                    Clock::Rf64 => 64,
                    Clock::Rf32 => 32,
                    Clock::Rf16 => 16,
                };
                writeln!(to, "FC: {:03} Card: {:05} CL:{cycles}", em.facility, em.number)?;
                write!(to, "DEZ 8: {:08}\nDEZ 10: {:010}", em.short(), em.long())
            }
            Facts::Electra(_, [first, second, last]) => {
                write!(to, "Epilogue: {first:02X}{second:02X}")?;
                (0..6).try_for_each(|_| write!(to, "{last:02X}"))
            }
            Facts::H10301(card) => numbers(card.facility.into(), card.number.into(), to),
            Facts::Idteck(card) => write!(to, "FC: {:08X}\nCard: {:08X}", card.mark, card.number),
            Facts::Indala26(facts) => {
                let checks = self.checks();
                let checksum = checks.checksum.map(|check| check.found == check.right);
                numbers(facts.facility.into(), facts.number.into(), to)?;
                write!(to, "\nParity: {}\nChecksum: {}", sign(checks.parity), sign(checksum))
            }
            Facts::IoProx(card) => write!(to, "FC: {}\nV: {}\nCard: {}", card.facility, card.version, card.number),
            Facts::Awid(card) => match (card.length, card.numbers()) {
                (26, Some(Numbers { facility: Some(facility), number })) => {
                    write!(to, "Format: 26\nFC: {facility}\nCard: {number}")
                }
                (length, _) => {
                    write!(to, "Format: {length}\nData: ")?;
                    hex(data, to)
                }
            },
            Facts::FdxA(facts) => {
                to.write_str("ID: ")?;
                hex(&facts.id, to)?;
                write!(to, "\nParity: {}", sign(self.checks().parity))
            }
            Facts::FdxB(tag) => animal(&tag, is_metric, country, to),
            Facts::HidProx(HidProx::Known(wiegand)) => {
                let length = wiegand.length();
                let digits = usize::from(length).div_ceil(4);
                write!(to, "{length}-bit HID Proximity\nData: {:0digits$X}", wiegand.bits())
            }
            Facts::HidProx(HidProx::Unknown(bits)) => write!(to, "Generic HID Proximity\nData: {bits:011X}"),
            Facts::HidExtended(_) => to.write_str("Type: Generic HID Extended\nData: Unknown"),
            Facts::Pyramid(card) => match data.first() {
                Some(26) => write!(to, "Format: 26\nFC: {:03}; Card: {:05}", card.facility, card.number),
                // Every card that is sent has 26 bits, whatever the first byte of a file says.
                format => write!(to, "Format: {}\nData: Unknown", format.unwrap_or(&0)),
            },
            Facts::Viking(card) => write!(to, "ID: {:08X}", card.number),
            Facts::Jablotron(card) => write!(to, "Card: {:X}", card.number()),
            Facts::Paradox(facts) => {
                numbers(facts.facility.into(), facts.number.into(), to)?;
                let Some(sum) = self.checks().checksum else { return Ok(()) };
                write!(to, "\nCRC: {}\nCalc CRC: {}", sum.found, sum.right)?;
                to.write_str(if sum.found == sum.right { "" } else { "\nCRC Mismatch, Invalid Card!" })
            }
            Facts::PacStanley(card) => write!(to, "CIN: {:08X}", card.number),
            Facts::Keri(card) => {
                writeln!(to, "Internal ID: {}", card.id)?;
                numbers(card.numbers().facility.into(), card.numbers().number, to)
            }
            Facts::Gallagher(card) => {
                numbers(card.facility, card.number, to)?;
                write!(to, "\nRegion: {}\nIssue Level: {}", card.region, card.issue)
            }
            Facts::Nexwatch(card) => {
                let kind = match card.kind {
                    Some(NexwatchKind::Quadrakey) => "Quadrakey",
                    Some(NexwatchKind::Nexkey) => "Nexkey",
                    Some(NexwatchKind::Honeywell) => "Honeywell",
                    None => "Unknown",
                };
                write!(to, "ID: {}\nMode: {}\nType: {kind}", card.number, card.mode)
            }
            Facts::RadioKey(RadioKey::Plain { number }) => {
                write!(to, "RKKTH Plaintext format\nCard number: {number}")
            }
            Facts::RadioKey(RadioKey::Door { length, facility, number, .. }) => {
                let length = match length {
                    RadioKeyLength::Bits26 => 26,
                    RadioKeyLength::Bits32 => 32,
                };
                write!(to, "RKKT {length}-bit format\nFacility code: {facility}\nCard number: {number}")
            }
            Facts::GProx2(card) => match card.numbers() {
                Some(Numbers { facility: Some(facility), number }) => {
                    writeln!(to, "FC: {facility} Card: {number} LEN: {}", card.length)?;
                    write!(to, "XOR: {} CRC: {} P: {:04X}", card.key, card.check, card.profile)
                }
                _ => to.write_str("Read Error\n"),
            },
            Facts::Noralsy(card) => {
                let century = if card.is_before_2000() { 19 } else { 20 };
                write!(to, "Card ID: {:07x}\nYear: {century}{:02x}", card.digits, card.year)
            }
            Facts::InstaFob(card) => {
                write!(to, "InstaFob\nBlk[1]: {:08X}\nBlk[2]: {:08X}", card.mark, card.number)
            }
        }
    }
}

fn numbers(facility: u32, number: u32, to: &mut dyn Write) -> Result {
    write!(to, "FC: {facility}\nCard: {number}")
}

fn sign(is_right: Option<bool>) -> char {
    if is_right == Some(true) { '+' } else { '-' }
}

fn hex(bytes: &[u8], to: &mut dyn Write) -> Result {
    bytes.iter().try_for_each(|byte| write!(to, "{byte:02X}"))
}

fn animal(tag: &FdxB, is_metric: bool, country: Option<&str>, to: &mut dyn Write) -> Result {
    writeln!(to, "ID: {:03}-{:012}\nCountry Code: {}", tag.country, tag.national, tag.country)?;
    write!(to, "Country: {}\nTemperature: ", country.unwrap_or("Unknown"))?;
    let degrees = |number: i32, unit: char, to: &mut dyn Write| {
        write!(to, "{}.{:02}{unit}", number / 100, number.unsigned_abs() % 100)
    };
    match tag.temperature() {
        Some(temperature) if is_metric => degrees(temperature.celsius(), 'C', to)?,
        Some(temperature) => degrees(temperature.fahrenheit(), 'F', to)?,
        None => to.write_str("---")?,
    }
    write!(to, "\nAnimal: {}\nBits: ", if tag.is_animal { "Yes" } else { "No" })?;
    let (has_data, is_advanced) = (u8::from(tag.has_data), u8::from(tag.is_advanced));
    write!(to, "{has_data:X}-{is_advanced:X}-{:X}-{:X}-{:X}", tag.reserved, tag.user, tag.replacement)
}
