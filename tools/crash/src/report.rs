// SPDX-License-Identifier: GPL-3.0-only

//! What there is of a crash: the file that `oxiflipper_shortcuts::Seldom::Crash` writes, or some words of it.

use std::error::Error;

#[derive(Default, PartialEq, Debug)]
pub struct Report {
    /// What it says in words, for whoever reads the answer.
    pub said: String,
    /// The first eight digits of its number.
    pub build: Option<String>,
    /// The part from the card that has the addresses below the flash.
    pub part: Option<String>,
    /// Where it was, which is the first one, and then who called whom.
    pub places: Vec<u32>,
}

impl Report {
    pub fn read(text: &str) -> Self {
        let mut report = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once(": ")) {
            match key {
                "Reason" => report.said = value.to_owned(),
                "Version of the firmware" => {
                    report.build = value.split_once(", build ").map(|(_, build)| build.trim().to_owned());
                }
                // Older versions have the file and the line there, and those are the answer.
                "Where" => match Self::of_words(value.split(' ')) {
                    Ok(place) => (report.places, report.part) = (place.places, place.part),
                    Err(_) => report.said = format!("{}, at {value}", report.said),
                },
                "Callers" => report.places.extend(value.split(' ').filter_map(address)),
                _ => {}
            }
        }
        report
    }

    /// Addresses, and the name of a part.
    pub fn of_words(words: impl IntoIterator<Item = impl AsRef<str>>) -> Result<Self, Box<dyn Error>> {
        let mut report = Self::default();
        for word in words {
            let word = word.as_ref();
            match address(word) {
                Some(address) => report.places.push(address),
                None if report.part.is_none()
                    && word.chars().all(|c| c.is_ascii_alphanumeric() || "-.".contains(c)) =>
                {
                    report.part = Some(word.to_owned());
                }
                None => return Err(format!("{word} is no report, no address and no part of the firmware.").into()),
            }
        }
        Ok(report)
    }

    /// Each once, and in their order. One that is odd is where the core would have gone on after a call, and the call is
    /// right before that.
    pub fn places(&self) -> impl Iterator<Item = u32> {
        let called = |at: u32| if at & 1 == 1 { (at & !1).saturating_sub(2) } else { at };
        let all: Vec<_> = self.places.iter().map(|at| called(*at)).collect();
        // Before the one where it was are the functions that only say that something is wrong.
        let from = all.iter().skip(1).position(|at| all.first() == Some(at)).map_or(0, |at| at + 1);
        let mut seen = Vec::new();
        for at in all.into_iter().skip(from) {
            if at != 0 && !seen.contains(&at) {
                seen.push(at);
            }
        }
        seen.into_iter()
    }
}

/// With eight digits, as the device writes it, or with the mark of a number.
fn address(word: &str) -> Option<u32> {
    let digits = word.strip_prefix("0x").or((word.len() == 8).then_some(word))?;
    u32::from_str_radix(digits, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::Report;

    #[test]
    fn a_report_leads_from_where_it_was_to_who_called() {
        let report = Report::read(
            "Doing: infrared.send\n\
             Reason: panic\n\
             Where: 0001a2c4 infrared-saving\n\
             Version of the firmware: 0.1.0, build 1a2b3c4d\n\
             Registers: 00000000 00000001\n\
             Callers: 08057A05 080584E3 0001A2C7 08001235\n\
             Callers: 08001235 08004321\n",
        );
        assert_eq!((report.said.as_str(), report.build.as_deref()), ("panic", Some("1a2b3c4d")));
        assert_eq!(report.part.as_deref(), Some("infrared-saving"));
        assert!(report.places().eq([0x0001_a2c4, 0x0800_1232, 0x0800_431e]));

        let older = Report::read(
            "Reason: index out of bounds: the len is 3 but the index is 7\nWhere: areas/home/src/lib.rs:88\n\
             Version of the firmware: 0.1.0\nCallers: 08001235\n",
        );
        assert_eq!(older.said, "index out of bounds: the len is 3 but the index is 7, at areas/home/src/lib.rs:88");
        assert_eq!((older.build.as_ref(), older.places().next()), (None, Some(0x0800_1232)));
    }
}
