// SPDX-License-Identifier: GPL-3.0-only

//! A script, read to its end before anyone runs it.

use oxiflipper_badusb::{Check, Layout, Trouble};
use oxiflipper_design::{Action, Content, Icon, Key, Line, Message, Picture, Touch, View};
use oxiflipper_ui::Change;

use crate::door::{Area, Desk, Step};
use crate::ports::Ports;

const FILE: &str = "badusb/demo.txt";

pub struct BadUsb {
    screen: Screen,
}

#[derive(Clone, Copy)]
enum Screen {
    Reading,
    /// How many lines it has, and the first one that does not work.
    Read {
        lines: u32,
        wrong: Option<u32>,
    },
    Unread,
}

impl Area for BadUsb {
    const NEW: Self = Self { screen: Screen::Reading };
    type Work = ();
    /// None when the file could not be read.
    type Event = Option<(u32, Option<u32>)>;
    type Held = ();

    fn show(&self, to: &mut dyn FnMut(&View<'_>)) {
        let words;
        let (heading, body) = match self.screen {
            Screen::Reading => ("Reading", ""),
            Screen::Read { lines, wrong } => {
                words = match wrong {
                    Some(line) => Line::from_format(format_args!("Line {line} of {lines} does not work.")),
                    None => Line::from_format(format_args!("{lines} lines")),
                };
                (if wrong.is_some() { "It stops halfway" } else { "Ready" }, words.as_str())
            }
            Screen::Unread => ("This did not work", "The file could not be read."),
        };
        let message = Message { picture: Picture::Icon(Icon::Keyboard), heading, body, progress: None };
        let view = View::new("demo.txt", Content::Message(message));
        let can_run = matches!(self.screen, Screen::Read { wrong: None, .. });
        to(&View { action: can_run.then(|| Action::press("Run").sends()), ..view });
    }

    fn touch(&mut self, touch: Touch, _is_ok: bool) -> Step {
        if touch == Touch::Press(Key::Back) { Step::Leave } else { Step::Here(Change::Stay) }
    }

    fn work(&self) -> Option<()> {
        matches!(self.screen, Screen::Reading).then_some(())
    }

    fn heard(&mut self, event: Self::Event) -> Change {
        self.screen = event.map_or(Screen::Unread, |(lines, wrong)| Screen::Read { lines, wrong });
        Change::Opened
    }

    async fn run((): (), (): &mut (), ports: &mut Ports<'_>, _: &Desk<Self>) -> Self::Event {
        let mut check = Check::new(&Layout::US);
        let mut wrong = None;
        let mut piece = [0; 128];
        let mut from = 0;
        loop {
            let count = ports.files.read(FILE, from, &mut piece).await.ok()?;
            let found = |problem: oxiflipper_badusb::Problem| {
                if let (None, Trouble::Fault(_)) = (wrong, problem.what) {
                    wrong = Some(problem.place.line);
                }
            };
            if count == 0 {
                let lines = check.finish(found).lines;
                return Some((lines, wrong));
            }
            check.read(&piece[..count], found);
            from += count as u32;
        }
    }
}
