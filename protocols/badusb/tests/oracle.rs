// SPDX-License-Identifier: GPL-3.0-only

//! Scripts that nobody wrote, here and in Momentum: each report, the time between them, and how it ends. `cargo oracle
//! badusb`.

#[expect(dead_code, reason = "the tests of the golden files ask it for more")]
#[path = "scripts/player.rs"]
mod player;

use std::process::ExitCode;

use oxiflipper_badusb::{End, Place};
use oxiflipper_golden::quote;
use oxiflipper_hid::Link;
use oxiflipper_oracle::{Difference, Oracle, Subject, Trouble, run, typed};
use player::{Event, Setup, play};
use proptest::prelude::*;
use serde::Deserialize;

fn main() -> ExitCode {
    run("badusb", |run| run.compare::<Scripts>())
}

#[derive(Deserialize)]
struct Seen {
    reports: Vec<(u32, String)>,
    state: String,
    error_line: Option<u32>,
}

#[derive(Clone, Debug)]
struct Script {
    link: Link,
    lines: Vec<String>,
    event: Option<(u32, Event)>,
}

impl Script {
    /// With an event, it lasts longer than that takes to come. After the end of a script a key is not about it any more.
    fn text(&self) -> String {
        let end = self.event.map(|_| "DELAY 2000".to_owned());
        self.lines.iter().cloned().chain(end).collect::<Vec<_>>().join("\n")
    }

    fn has(&self, is_it: impl Fn(&str) -> bool) -> bool {
        self.lines.iter().any(|line| is_it(line.trim()))
    }

    /// Whether a line like the second comes right after one like the first. Empty lines do not count.
    fn has_after(&self, first: &str, second: &str) -> bool {
        let lines: Vec<&str> = self.lines.iter().map(|line| line.trim()).filter(|line| !line.is_empty()).collect();
        lines.windows(2).any(|pair| pair[0].starts_with(first) && pair[1].starts_with(second))
    }
}

const SPECIAL: &str = "DOWN LEFT RIGHT UP ENTER PAUSE CAPSLOCK DELETE BACKSPACE END ESC HOME INSERT PAGEUP PAGEDOWN \
                       PRINTSCREEN SCROLLLOCK SPACE TAB MENU F1 F12 F13 F24";
const MEDIA: &str = "POWER SLEEP HOME BACK PLAY NEXT_TRACK MUTE VOLUME_UP VOLUME_DOWN BRIGHT_UP FN";

fn any_line() -> impl Strategy<Value = String> {
    let one_of = |words: &'static str| prop::sample::select(words.split_whitespace().collect::<Vec<_>>());
    let letter = "[a-z0-9]";
    let key = prop_oneof![one_of(SPECIAL).prop_map(str::to_owned), letter];
    let modifiers = prop::collection::vec(("(CTRL|SHIFT|ALT|GUI)", "[ -]"), 1..4)
        .prop_map(|all| all.into_iter().map(|(modifier, after)| modifier + &after).collect::<String>());
    let way = || prop_oneof![9 => -127..=127, 1 => -1000..=1000];
    let time = || prop_oneof![19 => 1..400_u32, 1 => Just(0)];
    let held = prop_oneof![letter.prop_map(|key| key), "(CTRL|SHIFT|ALT|GUI|ENTER|LEFTCLICK|RIGHTCLICK)"];
    prop_oneof![
        4 => "STRING(LN)? [ -~]{1,12}",
        4 => one_of(SPECIAL).prop_map(str::to_owned),
        4 => (modifiers, key).prop_map(|(modifiers, key)| modifiers + &key),
        2 => time().prop_map(|time| format!("DELAY {time}")),
        1 => ("DEFAULT_?DELAY", time()).prop_map(|(command, time)| format!("{command} {time}")),
        1 => ("(DEFAULT_STRING_DELAY|DEFAULTSTRINGDELAY|STRING_DELAY|STRINGDELAY)", time())
            .prop_map(|(command, time)| format!("{command} {time}")),
        2 => (1..4_u32).prop_map(|times| format!("REPEAT {times}")),
        2 => ("(HOLD|RELEASE)", held).prop_map(|(command, key)| format!("{command} {key}")),
        1 => "SYSRQ [a-z]",
        1 => "ALTCHAR [0-9]{1,4}",
        1 => "ALT(STRING|CODE) [ -~]{1,6}",
        1 => one_of(MEDIA).prop_map(|key| format!("MEDIA {key}")),
        1 => "GLOBE [a-z]",
        1 => ("MOUSE_?MOVE", way(), way()).prop_map(|(command, x, y)| format!("{command} {x} {y}")),
        1 => ("MOUSE_?SCROLL", way()).prop_map(|(command, wheel)| format!("{command} {wheel}")),
        1 => "(LEFT|RIGHT|MIDDLE)_?CLICK",
        1 => "REM [ -~]{0,12}",
        1 => Just(String::new()),
        2 => Just("WAIT_FOR_BUTTON_PRESS".to_owned()),
        // What people write by mistake.
        1 => "[ \t]{1,2}(ENTER|STRING a)[ \t\r]{0,2}",
        1 => "(ENTER|TAB|MEDIA MUTE|DELAY 10|ALTCHAR 65) {1,2}[ -~]{0,8}",
        1 => "[A-Z]{2,8}",
    ]
}

/// Momentum repeats a REPEAT for ever, and there is nothing to learn from that.
fn without_endless(mut lines: Vec<String>) -> Vec<String> {
    let mut last_repeats = false;
    lines.retain(|line| {
        let repeats = line.starts_with("REPEAT");
        let is_kept = !(repeats && last_repeats);
        last_repeats |= repeats;
        last_repeats &= repeats || line.is_empty();
        is_kept
    });
    lines
}

/// What a script types, and how it ends.
struct Scripts;

impl Subject for Scripts {
    type Input = Script;
    /// What is typed, and how it ends.
    type Answer = (String, String);
    const NAME: &'static str = "scripts";
    const ON_PURPOSE: &'static [Difference<Self::Input, Self::Answer>] = &[
        Difference {
            why: "a file with nothing in it is done, and an error for Momentum",
            is: |script, ours, _| script.text().is_empty() && ours.1 == "done",
        },
        Difference {
            why: "a command without its text types nothing, and Momentum types the name of the command",
            is: |script, _, _| script.has(|line| ["STRING", "STRINGLN", "ALTSTRING", "ALTCODE"].contains(&line)),
        },
        Difference {
            why: "a word that nobody knows stops the script, and Momentum types its first letter",
            is: |script, ours, theirs| {
                ours.1.starts_with("script error")
                    && theirs.0.starts_with(&ours.0)
                    && script.has(|line| line.len() > 1 && line.bytes().all(|letter| letter.is_ascii_uppercase()))
            },
        },
        Difference {
            why: "zero is a number",
            is: |script, _, _| script.has(|line| line.contains("DELAY") && line.ends_with(" 0")),
        },
        Difference {
            why: "a comment is not what REPEAT repeats",
            is: |script, _, _| script.has_after("REM", "REPEAT"),
        },
        Difference {
            why: "what is held stays held until it is let go of, whatever is typed in between",
            is: |script, _, _| script.has(|line| line.starts_with("HOLD") || line.starts_with("RELEASE")),
        },
        Difference {
            why: "a long way of the mouse is cut into parts, and Momentum goes only what is left of it",
            is: |script, _, _| {
                let is_far = |word: &str| word.parse::<i32>().is_ok_and(|way| !(-127..=127).contains(&way));
                script.has(|line| line.starts_with("MOUSE") && line.split(' ').any(is_far))
            },
        },
        Difference {
            why: "a wait for the person can be paused, and Momentum does not hear that key there",
            is: |script, ours, theirs| {
                script.has(|line| line.starts_with("WAIT_FOR"))
                    && ours.0 == theirs.0
                    && (ours.1.as_str(), theirs.1.as_str()) == ("paused", "wait for button")
            },
        },
        Difference {
            why: "the default delay goes before every command, also after a button",
            is: |script, _, _| {
                script.has(|line| line.starts_with("WAIT_FOR"))
                    && script.has(|line| line.starts_with("DEFAULT_DELAY") || line.starts_with("DEFAULTDELAY"))
            },
        },
    ];

    fn inputs() -> BoxedStrategy<Self::Input> {
        let link = prop::sample::select(&[Link::Usb, Link::Bluetooth][..]);
        // At a tenth of a second, because Momentum only looks up then.
        let event = (1..15_u32, prop::sample::select(&[Event::Ok, Event::Pause, Event::Disconnect][..]));
        let event = prop::option::weighted(0.4, event.prop_map(|(at, event)| (at * 100, event)));
        (link, prop::collection::vec(any_line(), 1..7), event)
            .prop_map(|(link, lines, event)| Script { link, lines: without_endless(lines), event })
            .boxed()
    }

    fn ours(script: &Self::Input) -> Self::Answer {
        let events: Vec<(u64, Event)> = script.event.iter().map(|(at, event)| (u64::from(*at), *event)).collect();
        let setup = Setup { link: script.link, events: &events, ..Setup::default() };
        let seen = play(script.text().as_bytes(), &setup);
        let end = match seen.end {
            Some(End::Done) => "done".to_owned(),
            Some(End::Stopped) => "idle".to_owned(),
            Some(End::Disconnected) => "not connected".to_owned(),
            Some(End::Unreadable) => "file error".to_owned(),
            Some(End::Fault(Place { line, .. }, _)) => {
                // Momentum does not count the lines that are empty.
                let empty = script.lines.iter().take(line as usize).filter(|line| line.is_empty()).count();
                format!("script error in line {}", line as usize - empty)
            }
            None if script.event.is_some_and(|(_, event)| matches!(event, Event::Pause)) => "paused".to_owned(),
            None => "wait for button".to_owned(),
        };
        (seen.typed, end)
    }

    fn theirs(oracle: &mut Oracle, script: &Self::Input) -> Result<Self::Answer, Trouble> {
        const STARTED: u32 = 1000;
        let link = if script.link == Link::Bluetooth { "bluetooth" } else { "usb" };
        let text = quote(script.text().as_bytes());
        let mut question = format!("badusb run {link} \"\" {text} 500:connect {STARTED}:ok");
        if let Some((at, event)) = script.event {
            let event = match event {
                Event::Ok => "ok",
                Event::Pause => "pause",
                Event::Disconnect => "disconnect",
                Event::Unreadable => unreachable!("a file in memory can always be read"),
            };
            question += &format!(" {}:{event}", STARTED + at);
        }
        let seen: Seen = oracle.ask(&question)?;
        // Its Num Lock is a key that no computer knows, and it presses it each time.
        let typed = typed(&seen.reports, STARTED).replace("01000083 01 ", "");
        let end = seen.error_line.map_or(seen.state.clone(), |line| format!("{} in line {line}", seen.state));
        Ok((typed, end))
    }
}
