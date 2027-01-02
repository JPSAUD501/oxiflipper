// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, Hears, List, Next, Row, Wrong, commands};

use crate::Still;

pub trait Buzzer {
    /// Why it would not be heard, if it would not.
    fn still(&self) -> Option<Still>;
    /// Sounds at this frequency, in hundredths of a hertz, until it is called with none.
    fn sound(&mut self, frequency: Option<u32>);
}

pub const LIST: List = commands![
    Row::new(
        "buzzer",
        "<freq|note> <frequency|name> [<0-...>[<ms|s|m|h>]]",
        "Sounds at a frequency, or a note such as a4",
    )
    .words(&["freq", "note"])
    .alone()
];

const NOTES: [&str; 12] = ["c", "cs", "d", "ds", "e", "f", "fs", "g", "gs", "a", "as", "b"];
/// Of the eighth octave, in thousandths of a hertz. One octave down is half of it.
const HIGHEST: [u32; 12] = [
    4_186_009, 4_434_922, 4_698_636, 4_978_032, 5_274_041, 5_587_652, 5_919_911, 6_271_927, 6_644_875, 7_040_000,
    7_458_620, 7_902_133,
];
/// In milliseconds, when nothing is said.
const FOR: u32 = 100;

/// `buzzer`.
pub struct BuzzerCommands<B> {
    buzzer: B,
}

pub struct Run {
    frequency: u32,
    length: u32,
    until: Option<u64>,
}

impl<B: Buzzer> BuzzerCommands<B> {
    pub const fn new(buzzer: B) -> Self {
        Self { buzzer }
    }
}

/// `as4` or `AS4`.
fn note(name: &str) -> Option<u32> {
    let octave = name.find(|letter: char| !letter.is_ascii_alphabetic())?;
    let (name, octave) = name.split_at(octave);
    let note = NOTES.iter().position(|note| note.eq_ignore_ascii_case(name))?;
    let down = 8u32.checked_sub(Arguments::new(octave).number()?)?;
    Some((HIGHEST[note] + (5 << down)) / (10 << down))
}

/// `440.5`, in hundredths.
fn frequency(text: &str) -> Option<u32> {
    let end = text.find(|letter: char| !letter.is_ascii_digit() && letter != '.').unwrap_or(text.len());
    let (whole, part) = text[..end].split_once('.').unwrap_or((&text[..end], ""));
    let mut digits = part.bytes().take_while(u8::is_ascii_digit).map(|digit| u32::from(digit - b'0')).chain([0, 0]);
    let part = digits.next()? * 10 + digits.next()?;
    let whole: u32 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    whole.checked_mul(100)?.checked_add(part).filter(|frequency| *frequency > 0)
}

impl<B: Buzzer> Commands for BuzzerCommands<B> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    async fn start(&mut self, _: Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        let wrong = Wrong::Argument("buzzer", "<freq|note>");
        let word = arguments.word().ok_or(wrong)?;
        match self.buzzer.still() {
            Some(Still::Silent) => {
                return Err(Wrong::Say("Flipper is in stealth mode. Unmute the device to control buzzer."));
            }
            Some(Still::TurnedOff) => {
                return Err(Wrong::Say("Sound is disabled in settings. Increase volume to control buzzer."));
            }
            None => {}
        }
        let mut after = *arguments;
        let (wrong, frequency) = match word {
            "freq" => {
                (Wrong::Argument("buzzer freq", "<freq_hz> [<0-...>[<ms|s|m|h>]]"), after.word().and_then(frequency))
            }
            "note" => (Wrong::Argument("buzzer note", "<note> [<0-...>[<ms|s|m|h>]]"), after.word().and_then(note)),
            _ => return Err(wrong),
        };
        let frequency = frequency.ok_or(wrong)?;
        *arguments = after;
        let length = if arguments.is_empty() { FOR } else { arguments.duration(1).ok_or(wrong)? };
        Ok(Run { frequency, length, until: None })
    }

    fn effect(_: &Run) -> Effect {
        Effect::Changes
    }

    fn hears(_: &Run) -> Hears {
        Hears::OnlyStop
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        let until = *run.until.get_or_insert_with(|| {
            self.buzzer.sound(Some(run.frequency));
            around.now + u64::from(run.length)
        });
        if around.now < until {
            return Next::At(until);
        }
        self.buzzer.sound(None);
        Next::Done
    }

    async fn stop(&mut self, run: &mut Run) {
        if run.until.is_some() {
            self.buzzer.sound(None);
        }
    }
}
