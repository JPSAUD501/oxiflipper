// SPDX-License-Identifier: GPL-3.0-only

//! A reader and a card that say what the test wants, for what no family does yet.

use std::collections::VecDeque;
use std::pin::pin;

use oxiflipper_nfc::{Card, Cycles, Frame, Heard, Listen, Reader, Receive, Reply, Send, Step, Technology};
use oxiflipper_st25r3916::{Guise, Line};

use super::{Door, run, started};

/// Says one frame after the other, whatever comes back.
pub struct Script {
    technology: Technology,
    questions: VecDeque<(Frame, Receive)>,
    /// As text: a frame as [`text`] gives it, `HEX/bits until AT`, `broken` or `silence`.
    pub heard: Vec<String>,
}

impl Script {
    pub fn new(technology: Technology, questions: impl IntoIterator<Item = Frame>) -> Self {
        let questions = questions.into_iter().map(|question| (question, Receive::Checked)).collect();
        Self { technology, questions, heard: Vec::new() }
    }

    pub fn then(mut self, receive: Receive, question: Frame) -> Self {
        self.questions.push_back((question, receive));
        self
    }
}

impl Reader for Script {
    fn next(&mut self) -> Step<'_> {
        let Some((frame, receive)) = self.questions.front() else { return Step::Over };
        let listen = Listen { within: Cycles::millis(5), receive: *receive };
        Step::Send(Send { technology: self.technology, frame, gap: Cycles::millis(1), listen })
    }

    fn heard(&mut self, heard: Heard<'_>) {
        self.questions.pop_front();
        self.heard.push(match heard {
            Heard::Frame(frame) => text(frame),
            Heard::Collision { frame, at } => format!("{} until {at}", text(frame)),
            Heard::Broken => "broken".to_owned(),
            Heard::Silence => "silence".to_owned(),
        });
    }
}

/// Gives one answer after the other, whatever was asked, and then none.
#[derive(Default)]
pub struct Answers {
    answers: VecDeque<Frame>,
    now: Frame,
    after: Cycles,
    pub heard: Vec<String>,
    pub chosen: usize,
    pub lost: usize,
}

impl Answers {
    pub fn new(after: Cycles, answers: impl IntoIterator<Item = Frame>) -> Self {
        Self { answers: answers.into_iter().collect(), after, ..Self::default() }
    }
}

impl Card for Answers {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        self.heard.push(text(frame));
        let Some(answer) = self.answers.pop_front() else { return Reply::Silence };
        self.now = answer;
        Reply::Send { frame: &self.now, after: self.after, is_last: false }
    }

    fn chosen(&mut self) {
        self.chosen += 1;
    }

    fn field_lost(&mut self) {
        self.lost += 1;
    }
}

pub fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len()).step_by(2).map(|at| u8::from_str_radix(&hex[at..at + 2], 16).expect("it is hex")).collect()
}

pub fn frame(hex: &str) -> Frame {
    let mut frame = Frame::new();
    frame.extend(&bytes(hex));
    frame
}

/// Its bytes and how many bits they are, and the parity of each byte when it is not the odd one.
pub fn text(frame: &Frame) -> String {
    let hex: String = frame.bytes().iter().map(|byte| format!("{byte:02X}")).collect();
    let parity: String = match frame.has_own_parity() {
        true => (0..).map_while(|at| frame.parity(at)).map(|bit| if bit { '1' } else { '0' }).collect(),
        false => String::new(),
    };
    format!("{hex}/{}{}{parity}", frame.bits(), if parity.is_empty() { "" } else { " with " })
}

/// One reader and one card, each with a chip of its own, until the reader is done and the card saw its field go.
pub fn meet(reader: (&Door, &mut dyn Reader), card: (&Door, &Guise, &mut dyn Card)) {
    let (door, reader) = reader;
    let mut radio = started(door);
    let reading = async {
        radio.reading().talk(reader).await.expect("the reader goes on to the end");
        pass(door, Cycles::millis(60)).await;
    };
    beside(card, reading);
}

/// A card with a chip of its own, for as long as something else goes on.
pub fn beside<T>(card: (&Door, &Guise, &mut dyn Card), other: impl Future<Output = T>) -> T {
    let (door, guise, card) = card;
    let mut radio = started(door);
    let mut wires = door.clone();
    let emulating = pin!(async {
        match radio.emulate(guise, card, &mut wires).await {
            Ok(never) => match never {},
            Err(fault) => panic!("the card stopped: {fault:?}"),
        }
    });
    run(&door.world, pin!(other), &mut [emulating])
}

pub async fn pass(door: &Door, time: Cycles) {
    door.clone().wait(door.now().plus(time)).await;
}
