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

    /// Whether something is typed after a HOLD.
    fn types_while_it_holds(&self) -> bool {
        let does_not_type = ["HOLD", "RELEASE", "DELAY", "REM", "WAIT_FOR", "DEFAULT", "STRING_DELAY", "STRINGDELAY"];
        let mut lines = self.lines.iter().map(|line| line.trim()).skip_while(|line| !line.starts_with("HOLD"));
        lines.any(|line| !line.is_empty() && !does_not_type.iter().any(|word| line.starts_with(word)))
    }

    /// The first RELEASE with no HOLD left for it, from 1 on.
    fn lets_go_of_nothing(&self) -> Option<u32> {
        let mut held = 0;
        let lines = self.lines.iter().zip(1..);
        let mut held_after = lines.map(|(line, number)| {
            held += i32::from(line.starts_with("HOLD")) - i32::from(line.starts_with("RELEASE"));
            (held, number)
        });
        held_after.find(|(held, _)| *held < 0).map(|(_, number)| number)
    }

    fn holds_twice(&self) -> bool {
        let holds: Vec<&String> = self.lines.iter().filter(|line| line.starts_with("HOLD")).collect();
        holds.iter().enumerate().any(|(at, line)| holds[..at].contains(line))
    }

    /// How many of the first lines Momentum counts. It takes two empty lines for one, and one for none.
    fn counted_by_momentum(&self, lines: u32) -> u32 {
        let mut counted = 0;
        let mut is_after_an_empty_one = false;
        for line in self.lines.iter().take(lines as usize) {
            is_after_an_empty_one = line.is_empty() && !is_after_an_empty_one;
            counted += u32::from(!is_after_an_empty_one);
        }
        counted
    }
}

const SPECIAL: &str = "DOWN LEFT RIGHT UP ENTER PAUSE CAPSLOCK DELETE BACKSPACE END ESC HOME INSERT PAGEUP PAGEDOWN \
                       PRINTSCREEN SCROLLLOCK SPACE TAB MENU F1 F12 F13 F24";
const MEDIA: &str = "POWER SLEEP HOME BACK PLAY NEXT_TRACK MUTE VOLUME_UP VOLUME_DOWN BRIGHT_UP FN";

const HELD: &str = "[a-z0-9]|CTRL|SHIFT|ALT|GUI|ENTER|LEFTCLICK|RIGHTCLICK";

fn any_line() -> impl Strategy<Value = String> {
    let one_of = |words: &'static str| prop::sample::select(words.split_whitespace().collect::<Vec<_>>());
    let letter = "[a-z0-9]";
    let key = prop_oneof![one_of(SPECIAL).prop_map(str::to_owned), letter];
    let modifiers = prop::collection::vec(("(CTRL|SHIFT|ALT|GUI)", "[ -]"), 1..4)
        .prop_map(|all| all.into_iter().map(|(modifier, after)| modifier + &after).collect::<String>());
    let way = || prop_oneof![9 => -127..=127, 1 => -1000..=1000];
    let time = || prop_oneof![19 => 1..400_u32, 1 => Just(0)];
    prop_oneof![
        4 => "STRING(LN)? [ -~]{1,12}",
        4 => one_of(SPECIAL).prop_map(str::to_owned),
        4 => (modifiers, key).prop_map(|(modifiers, key)| modifiers + &key),
        2 => time().prop_map(|time| format!("DELAY {time}")),
        1 => ("DEFAULT_?DELAY", time()).prop_map(|(command, time)| format!("{command} {time}")),
        1 => ("(DEFAULT_STRING_DELAY|DEFAULTSTRINGDELAY|STRING_DELAY|STRINGDELAY)", time())
            .prop_map(|(command, time)| format!("{command} {time}")),
        2 => (1..4_u32).prop_map(|times| format!("REPEAT {times}")),
        2 => ("(HOLD|RELEASE)", HELD).prop_map(|(command, key)| format!("{command} {key}")),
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

/// A line, or a few of them that say more together.
fn any_lines() -> impl Strategy<Value = Vec<String>> {
    let held_for_a_while = (HELD, 1..400_u32)
        .prop_map(|(key, time)| vec![format!("HOLD {key}"), format!("DELAY {time}"), format!("RELEASE {key}")]);
    prop_oneof![19 => any_line().prop_map(|line| vec![line]), 1 => held_for_a_while]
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

/// A script that stops lets go of what is still held: reports with nothing but their number, and the time before them.
fn before_the_last_let_go(typed: &str) -> &str {
    let mut before = typed;
    while let Some((rest, last)) = before.rsplit_once(' ')
        && (last.len() == 2 || last.starts_with('+'))
    {
        before = rest;
    }
    before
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
            why: "empty lines are not what REPEAT repeats, and two of them are for Momentum",
            is: |script, _, _| {
                let mut lines = script.lines.windows(3);
                lines.any(|three| three[0].is_empty() && three[1].is_empty() && three[2].starts_with("REPEAT"))
            },
        },
        Difference {
            why: "what is held stays held until it is let go of, whatever is typed in between",
            is: |script, _, _| script.types_while_it_holds(),
        },
        Difference {
            why: "to let go of what is not held does no harm, and Momentum stops when nothing is held at all",
            is: |script, ours, theirs| {
                let line = script.lets_go_of_nothing().map(|line| script.counted_by_momentum(line));
                line.is_some_and(|line| theirs.1 == format!("script error in line {line}"))
                    && ours.0.starts_with(before_the_last_let_go(&theirs.0))
            },
        },
        Difference {
            why: "a key that is down is not pressed again, and Momentum gives it a second place",
            is: |script, _, _| script.holds_twice(),
        },
        Difference {
            why: "nothing stays down in a pause",
            is: |script, ours, theirs| {
                (ours.1.as_str(), theirs.1.as_str()) == ("paused", "paused")
                    && ours.0.starts_with(&theirs.0)
                    && script.has(|line| line.starts_with("HOLD"))
            },
        },
        Difference {
            why: "what is held is not let go of when nobody listens any more, and Momentum says so to nobody",
            is: |script, ours, theirs| {
                (ours.1.as_str(), theirs.1.as_str()) == ("not connected", "not connected")
                    && theirs.0.starts_with(&ours.0)
                    && script.has(|line| line.starts_with("HOLD"))
            },
        },
        Difference {
            why: "what is held is let go of when the script ends, and by Momentum after one more default delay",
            is: |script, ours, theirs| {
                let reports = |typed: &str| -> Vec<String> {
                    typed.split(' ').filter(|word| !word.starts_with('+')).map(str::to_owned).collect()
                };
                script.has(|line| line.starts_with("HOLD"))
                    && script.has(|line| line.starts_with("DEFAULT_DELAY") || line.starts_with("DEFAULTDELAY"))
                    && ours.1 == theirs.1
                    && reports(&ours.0) == reports(&theirs.0)
            },
        },
        Difference {
            why: "a button of the mouse does not outlive the script, and by cable Momentum forgets it",
            is: |script, _, _| {
                script.link == Link::Usb && script.has(|line| line.starts_with("HOLD") && line.ends_with("CLICK"))
            },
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
                    && ours.0.starts_with(&theirs.0)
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
        (link, prop::collection::vec(any_lines(), 1..7), event)
            .prop_map(|(link, lines, event)| Script { link, lines: without_endless(lines.concat()), event })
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
                format!("script error in line {}", script.counted_by_momentum(line))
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
