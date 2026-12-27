// SPDX-License-Identifier: GPL-3.0-only

//! What goes over the air, and when. The times are those of ISO14443, ISO15693 and JIS X 6319-4. How late the chip
//! notices something is made up, because nobody says it.

use std::collections::{HashMap, VecDeque};

use oxiflipper_nfc::{Card, Frame, Reply, Technology};
use oxiflipper_st25r3916::Moment;

use super::chip::{self, Act, Chip, as_bits, as_bytes};

const CRYSTAL_STARTS: u64 = 9_500;
const MEASURES: u64 = 67_800;
/// How late the chip says that something started, or is over.
const NOTICES: u64 = 200;
/// From the end of a question to its last pause, and from there to the first moment for an answer of type A.
const FIRST_ANSWER_A: u64 = 30 + 1172;
const NEXT_ANSWER_A: u64 = 128;
/// How ISO15693 is sampled: each half of a bit.
const HALF_V: u64 = 256;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Event {
    CrystalRuns,
    Measured,
    /// The next byte leaves the FIFO.
    Byte(usize),
    /// A card says what is in the FIFO. The first bytes are enough to be told to, and the SPI is far ahead of the air.
    Answer,
    Sent,
    NoAnswer,
    Question(usize),
    /// An answer starts, and comes to its end.
    Starts(usize),
    Ends(usize),
    /// Another byte of an answer of ISO15693, counted from its start.
    Stream(u64, u64),
}

struct Planned {
    at: u64,
    who: usize,
    /// It is off when the chip was stopped since then.
    run: u32,
    event: Event,
}

/// Something that a reader said.
struct Question {
    from: usize,
    technology: Technology,
    start: u64,
    end: u64,
    bytes: Vec<u8>,
    bits: usize,
    is_parity_odd: bool,
}

/// Something that a card did to the field: whether it loaded it, for each part of this length.
struct Answer {
    technology: Technology,
    start: u64,
    part: u64,
    loads: Vec<bool>,
}

impl Answer {
    fn end(&self) -> u64 {
        self.start + self.part * self.loads.len() as u64
    }

    fn loads_at(&self, at: u64) -> bool {
        at.checked_sub(self.start).is_some_and(|since| self.loads.get((since / self.part) as usize) == Some(&true))
    }
}

/// An answer that is played whatever was asked, as the parts of it that load the field.
pub struct Echo {
    pub technology: Technology,
    pub after: u64,
    pub loads: Vec<bool>,
}

/// What a driver played on the data line itself.
pub struct Play {
    pub at: Moment,
    /// Counted from there.
    pub edges: Vec<u32>,
}

pub struct World {
    pub now: u64,
    pub chips: Vec<Chip>,
    /// Real cards, which need no chip.
    pub cards: Vec<(Technology, Box<dyn Card>)>,
    pub echoes: VecDeque<Echo>,
    pub played: Vec<Play>,
    pub open_wires: Option<(usize, u64)>,
    events: Vec<Planned>,
    questions: Vec<Question>,
    answers: Vec<Answer>,
    pauses: VecDeque<u64>,
    sent: HashMap<usize, Vec<u8>>,
    has_field: bool,
    wake: Option<u64>,
}

impl World {
    pub fn new() -> Self {
        Self {
            // The clock of the drivers starts again soon after this.
            now: u64::from(u32::MAX) - 300_000,
            chips: Vec::new(),
            cards: Vec::new(),
            echoes: VecDeque::new(),
            played: Vec::new(),
            open_wires: None,
            events: Vec::new(),
            questions: Vec::new(),
            answers: Vec::new(),
            pauses: VecDeque::new(),
            sent: HashMap::new(),
            has_field: false,
            wake: None,
        }
    }

    pub fn add_chip(&mut self) -> usize {
        self.chips.push(Chip::new());
        self.chips.len() - 1
    }

    pub fn moment(&self) -> Moment {
        Moment(self.now as u32)
    }

    pub fn wake_at(&mut self, until: Moment) {
        let at = self.now + u64::from(until.since(self.moment()).0);
        self.wake = Some(self.wake.map_or(at, |wake| wake.min(at)));
    }

    fn plan(&mut self, who: usize, at: u64, event: Event) {
        let run = self.chips.get(who).map_or(0, |chip| chip.run);
        self.events.push(Planned { at, who, run, event });
    }

    /// Somebody who is no chip of ours says these.
    pub fn pause_at(&mut self, pauses: impl IntoIterator<Item = u64>) {
        self.pauses.extend(pauses);
    }

    /// Until nothing happens by itself any more.
    pub fn settle(&mut self) {
        while !self.events.is_empty() {
            self.go_on();
        }
    }

    /// Goes to the next moment, and lets all happen that happens then.
    pub fn go_on(&mut self) {
        let next = self.events.iter().map(|planned| planned.at).chain(self.wake.take()).min();
        self.now = next.expect("nobody waits for anything that can happen").max(self.now);
        while let Some(at) = self.events.iter().position(|planned| planned.at <= self.now) {
            let Planned { who, run, event, .. } = self.events.remove(at);
            let is_on_air = matches!(event, Event::Question(_) | Event::Starts(_) | Event::CrystalRuns);
            if is_on_air || self.chips[who].run == run {
                self.happen(who, event);
            }
        }
    }

    pub fn transfer(&mut self, who: usize, sent: &[u8], got: &mut [u8]) {
        assert!(self.open_wires.is_none_or(|(open, _)| open != who), "the SPI is used while the wires are open");
        let act = self.chips[who].transfer(self.now, sent, got);
        self.look_at_fields();
        match act {
            None => {}
            Some(Act::StartCrystal) => self.plan(who, self.now + CRYSTAL_STARTS, Event::CrystalRuns),
            Some(Act::Measure) => self.plan(who, self.now + MEASURES, Event::Measured),
            Some(Act::Send) if self.chips[who].is_card() => {
                assert!(self.chips[who].left() > 0, "the first byte is there");
                self.plan(who, self.now, Event::Answer);
            }
            Some(Act::Send) => {
                assert!(self.chips[who].has_field(), "a reader needs its field");
                self.sent.insert(who, Vec::new());
                self.plan(who, self.now, Event::Byte(0));
            }
        }
    }

    /// Tells each chip that looks for a field when one comes or goes, and the real cards when none is left.
    fn look_at_fields(&mut self) {
        let has_field = self.chips.iter().any(Chip::has_field);
        if std::mem::replace(&mut self.has_field, has_field) && !has_field {
            self.cards.iter_mut().for_each(|(_, card)| card.field_lost());
        }
        for who in 0..self.chips.len() {
            let is_there = (0..self.chips.len()).any(|other| other != who && self.chips[other].has_field());
            let now = self.now;
            let chip = &mut self.chips[who];
            let sees = is_there && chip.looks_for_field();
            if sees == std::mem::replace(&mut chip.sees_field, sees) || !chip.looks_for_field() {
                continue;
            }
            chip.happen(now, if sees { chip::FIELD_ON } else { chip::FIELD_OFF });
            if !sees && chip.is_card() {
                chip.lose_field();
            }
        }
    }

    fn happen(&mut self, who: usize, event: Event) {
        let now = self.now;
        match event {
            Event::CrystalRuns => {
                let chip = &mut self.chips[who];
                if chip.registers[chip::OPERATION] & 0x80 != 0 && !chip.is_running {
                    chip.is_running = true;
                    chip.happen(now, chip::OSCILLATOR);
                }
                self.look_at_fields();
            }
            Event::Measured => self.chips[who].happen(now, chip::DONE),
            Event::Byte(at) => self.send_byte(who, at),
            Event::Answer => self.send_answer(who),
            Event::Sent => {
                let chip = &mut self.chips[who];
                chip.is_sending = false;
                chip.is_listening = true;
                chip.clear_fifo();
                if !(chip.is_card() && chip.never_ends) {
                    chip.happen(now, chip::SENT);
                }
                if let Some(wait) = chip.wait_time().filter(|_| !chip.is_card()) {
                    self.plan(who, now + wait, Event::NoAnswer);
                }
            }
            Event::NoAnswer => {
                if self.chips[who].is_listening {
                    self.chips[who].happen(now, chip::NO_RESPONSE);
                }
            }
            Event::Question(at) => self.hear_question(who, at),
            Event::Starts(at) => {
                let answer = &self.answers[at];
                let chip = &mut self.chips[who];
                let hears = chip.has_field() && chip.can_hear() && chip.is_listening && !chip.is_sending;
                let since = self.questions.iter().rev().find(|question| question.from == who).map(|asked| asked.end);
                let is_open = since.is_some_and(|since| since + chip.mask_time() <= answer.start);
                if !hears || !is_open || chip.technology() != answer.technology {
                    return;
                }
                chip.is_listening = false;
                chip.happen(now, chip::RECEIVING);
                if answer.technology == Technology::V {
                    self.plan(who, answer.start + 8 * HALF_V + NOTICES, Event::Stream(answer.start, 0));
                } else {
                    self.plan(who, answer.end() + NOTICES, Event::Ends(at));
                }
            }
            Event::Ends(at) => self.hear_answer(who, at),
            Event::Stream(start, at) => self.hear_stream(who, start, at),
        }
    }

    /// A reader says the next byte of the FIFO.
    fn send_byte(&mut self, who: usize, at: usize) {
        let now = self.now;
        let said = self.chips[who].said.last().expect("it was told to send");
        let (command, bits) = (said.command, said.bits);
        let technology = self.chips[who].technology();
        let bits = match command {
            0xC6 | 0xC7 => 7,
            _ => bits,
        };
        let step = match technology {
            Technology::A if self.chips[who].sends_parity() => 8 * 128,
            Technology::A => 9 * 128,
            Technology::B => 10 * 128,
            Technology::F => 8 * 64,
            Technology::V => 8 * 128,
        };
        let sent = self.sent.get_mut(&who).expect("it started");
        if at < bits.div_ceil(8) {
            let byte = match command {
                0xC6 => 0x26,
                0xC7 => 0x52,
                _ => self.chips[who].take(now).expect("the FIFO has the next byte in time"),
            };
            sent.push(byte);
            if technology == Technology::V {
                self.pauses.extend((0..8).filter(|slot| byte >> slot & 1 != 0).map(|slot| now + slot * 128));
            }
            self.plan(who, now + step, Event::Byte(at + 1));
            return;
        }
        assert_eq!(self.chips[who].left(), 0, "nothing is left over");

        let sent = std::mem::take(sent);
        let start = now - step * at as u64;
        let mut bits = as_bits(&sent)[..bits].to_vec();
        let mut is_parity_odd = true;
        let end = match technology {
            Technology::A => {
                let has_parity = self.chips[who].sends_parity();
                let on_air = if has_parity { bits.len() } else { bits.len() + bits.len() / 8 };
                if has_parity {
                    let whole = bits.chunks(9).filter_map(<[bool]>::split_last_chunk::<1>);
                    is_parity_odd = whole
                        .filter(|(byte, _)| byte.len() == 8)
                        .all(|(byte, [parity])| byte.iter().filter(|bit| **bit).count() % 2 != usize::from(*parity));
                    bits = bits.chunks(9).flat_map(|byte| &byte[..byte.len().min(8)]).copied().collect();
                }
                start + 128 * (1 + on_air as u64)
            }
            Technology::B => now + 23 * 128,
            Technology::F => now + 64 * 64,
            Technology::V => start + 128 * bits.len() as u64,
        }
        .max(now);
        let is_v = technology == Technology::V;
        let bytes = if is_v { Vec::new() } else { as_bytes(&bits) };
        let bits = if is_v { 0 } else { bits.len() };
        self.questions.push(Question { from: who, technology, start, end, bytes, bits, is_parity_odd });
        let asked = self.questions.len() - 1;
        self.plan(who, end, Event::Sent);
        for other in (0..self.chips.len()).filter(|other| *other != who) {
            self.plan(other, end + NOTICES, Event::Question(asked));
        }
        self.let_cards_answer(asked);
        if let Some(Echo { technology, after, loads }) = self.echoes.pop_front() {
            let part = if technology == Technology::A { 64 } else { HALF_V };
            self.add_answer(Answer { technology, start: end + after, part, loads });
        }
    }

    fn let_cards_answer(&mut self, asked: usize) {
        let asked = &self.questions[asked];
        let mut frame = Frame::new();
        as_bits(&asked.bytes)[..asked.bits].iter().for_each(|bit| frame.push_bit(*bit));
        let split = if asked.bits > 7 { asked.bits % 8 } else { 0 };
        let (technology, end) = (asked.technology, asked.end);
        let mut answers = Vec::new();
        for (_, card) in self.cards.iter_mut().filter(|(of, _)| *of == technology && technology != Technology::V) {
            let Reply::Send { frame, after, .. } = card.heard(&frame) else { continue };
            let bits: Vec<bool> = (0..frame.bits()).filter_map(|at| frame.bit(at)).collect();
            let start = match technology {
                Technology::A => end + FIRST_ANSWER_A,
                _ => end + u64::from(after.0),
            };
            answers.push(as_answer(technology, start, &bits, split));
        }
        answers.into_iter().for_each(|answer| self.add_answer(answer));
    }

    fn add_answer(&mut self, answer: Answer) {
        let start = answer.start;
        self.answers.push(answer);
        for who in 0..self.chips.len() {
            self.plan(who, start + NOTICES, Event::Starts(self.answers.len() - 1));
        }
    }

    /// A card says what is in the FIFO, at the moment that the chip kept for it.
    fn send_answer(&mut self, who: usize) {
        let now = self.now;
        let chip = &mut self.chips[who];
        assert!(chip.sees_field, "a card needs a field");
        let bits = chip.said.last().expect("it was told to send").bits;
        let bytes: Vec<u8> = std::iter::from_fn(|| chip.take(now)).collect();
        let technology = chip.technology();
        let start = match (technology, chip.asked.take()) {
            (Technology::A, Some(end)) => {
                let first = end + FIRST_ANSWER_A;
                first + now.saturating_sub(first).next_multiple_of(NEXT_ANSWER_A)
            }
            _ => now,
        };
        self.say_answer(who, as_answer(technology, start, &as_bits(&bytes)[..bits], 0));
    }

    fn say_answer(&mut self, who: usize, answer: Answer) {
        self.chips[who].is_sending = true;
        self.plan(who, answer.end(), Event::Sent);
        self.add_answer(answer);
    }

    fn hear_question(&mut self, who: usize, at: usize) {
        let now = self.now;
        let question = &self.questions[at];
        let chip = &mut self.chips[who];
        let hears = chip.is_card() && chip.can_hear() && chip.sees_field && !chip.is_transparent;
        if !hears || chip.is_sending || chip.technology() != question.technology {
            return;
        }
        if let Some(mine) = chip.answer(now, &question.bytes, question.bits) {
            if !mine.is_empty() {
                if question.technology == Technology::F {
                    // ST's library is ready for this one to come through the FIFO too, and the data sheet does not say.
                    chip.put(now, &as_bits(&question.bytes)[..question.bits]);
                    chip.happen(now, chip::RECEIVED);
                }
                let split = if question.bits > 7 { question.bits % 8 } else { 0 };
                let wait = if question.technology == Technology::A { FIRST_ANSWER_A } else { 32_768 };
                let answer = as_answer(question.technology, question.end + wait, &mine, split);
                // The chip does not say that it sent something by itself.
                self.add_answer(answer);
            }
            return;
        }
        if !std::mem::take(&mut chip.is_listening) {
            return;
        }
        chip.asked = Some(question.end);
        chip.put(now, &as_bits(&question.bytes)[..question.bits]);
        let parity = if question.is_parity_odd { 0 } else { chip::PARITY };
        chip.happen(now, chip::RECEIVING | chip::RECEIVED | parity);
    }

    /// All that cards said since this answer started, with the coding taken off.
    fn hear_answer(&mut self, who: usize, at: usize) {
        let now = self.now;
        let first = &self.answers[at];
        let (technology, start, part) = (first.technology, first.start, first.part);
        let together: Vec<&Answer> = self.answers.iter().filter(|other| other.end() > start).collect();
        let end = together.iter().map(|answer| answer.end()).max().unwrap_or(start);
        if end > first.end() {
            let last = self.answers.iter().position(|answer| answer.end() == end).expect("it is one of them");
            self.plan(who, end + NOTICES, Event::Ends(last));
            return;
        }
        let start = together.iter().map(|answer| answer.start).min().unwrap_or(start);
        let loads: Vec<bool> = (start..end)
            .step_by(part as usize)
            .map(|at| together.iter().any(|answer| answer.loads_at(at + part / 2)))
            .collect();
        let is_alone = together.len() == 1;
        let asked = self.questions.iter().rev().find(|question| question.from == who).expect("it asked");
        // An answer to the short questions goes on from nothing.
        let asked = if asked.bits > 7 { asked.bits } else { 0 };
        let chip = &mut self.chips[who];
        let mut interrupts = if chip.never_ends { 0 } else { chip::RECEIVED };
        if technology != Technology::A {
            if is_alone {
                chip.put(now, &loads)
            } else {
                interrupts |= chip::FRAMING
            }
            chip.happen(now, interrupts);
            return;
        }

        if loads.get(..2) != Some(&[true, false]) || loads.chunks(2).any(|bit| bit == [false, false]) {
            chip.happen(now, interrupts | chip::FRAMING);
            return;
        }
        let split = if chip.takes_split() { asked % 8 } else { 0 };
        let mut heard = vec![false; split];
        let mut byte = heard.clone();
        for bit in loads[2..].chunks(2) {
            let (is_one, collides) = (bit[0], bit == [true, true]);
            let is_parity = byte.len() == 8;
            if collides && interrupts & chip::COLLISION == 0 {
                chip.collide(now, asked - split + heard.len(), is_parity);
                interrupts |= chip::COLLISION;
            }
            if !is_parity {
                byte.push(is_one);
            } else {
                let is_right = byte.iter().filter(|bit| **bit).count() % 2 != usize::from(is_one);
                if !is_right && !chip.keeps_parity() {
                    interrupts |= chip::PARITY;
                }
                byte.clear();
            }
            if !is_parity || chip.keeps_parity() {
                heard.push(is_one);
            }
        }
        chip.put(now, &heard);
        chip.happen(now, interrupts);
    }

    fn hear_stream(&mut self, who: usize, start: u64, at: u64) {
        let now = self.now;
        let end = self.answers.iter().map(Answer::end).max().expect("one started");
        let first = start + at * 8 * HALF_V;
        let bits: Vec<bool> = (0..8)
            .map(|bit| first + bit * HALF_V)
            .take_while(|at| *at < end)
            .map(|at| self.answers.iter().any(|answer| answer.loads_at(at + HALF_V / 2)))
            .collect();
        let is_over = first + 8 * HALF_V >= end;
        self.chips[who].put(now, &bits);
        if !is_over {
            self.plan(who, now + 8 * HALF_V, Event::Stream(start, at + 1));
        } else if !self.chips[who].never_ends {
            self.chips[who].happen(now, chip::RECEIVED);
        }
    }

    /// The next pause that came since the wires are open.
    pub fn next_pause(&mut self) -> Option<u64> {
        let (_, since) = self.open_wires.expect("the wires are open");
        self.pauses.retain(|pause| *pause >= since);
        if self.pauses.front().is_some_and(|pause| *pause <= self.now) {
            return self.pauses.pop_front();
        }
        if let Some(next) = self.pauses.front() {
            self.wake_at(Moment(*next as u32));
        }
        None
    }

    /// Plays an answer, and says when it is over.
    pub fn play(&mut self, who: usize, at: Moment, edges: Vec<u32>) -> Moment {
        assert_eq!(self.open_wires.map(|(open, _)| open), Some(who));
        assert!(edges.len().is_multiple_of(2) && edges.is_sorted(), "the line is low in the end");
        assert!(at.has_reached(self.moment()), "it is too late for that");
        let start = self.now + u64::from(at.since(self.moment()).0);
        let technology = self.chips[who].technology();
        // The chip is a card of type A also when the driver is one of ISO15693.
        let is_v = self.chips[who].registers[0x0B] == 0x13;
        let (technology, part) = if is_v { (Technology::V, HALF_V) } else { (technology, 64) };
        let count = edges.last().map_or(0, |last| u64::from(*last) / part + 1);
        let loads =
            (0..count).map(|index| edges.iter().any(|edge| u64::from(*edge) / part == index)).collect::<Vec<_>>();
        self.played.push(Play { at, edges });
        let answer = Answer { technology, start, part, loads };
        let end = Moment(answer.end() as u32);
        self.add_answer(answer);
        end
    }
}

/// How a card puts bits on the field.
fn as_answer(technology: Technology, start: u64, bits: &[bool], split: usize) -> Answer {
    if technology != Technology::A {
        let part = if technology == Technology::F { 64 } else { 128 };
        return Answer { technology, start, part, loads: bits.to_vec() };
    }
    let mut loads = vec![true, false];
    let mut ones = 0;
    for (at, bit) in bits.iter().enumerate() {
        loads.extend([*bit, !*bit]);
        ones += usize::from(*bit);
        if (split + at) % 8 == 7 {
            // Nobody looks at the parity of the byte that the reader began.
            let parity = ones % 2 == 0;
            loads.extend([parity, !parity]);
            ones = 0;
        }
    }
    Answer { technology, start, part: 64, loads }
}
