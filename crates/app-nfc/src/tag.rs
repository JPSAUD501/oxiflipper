// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefCell, convert::Infallible, future::Future};

use embassy_futures::select::{Either, Either3, select, select3};
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use oxiflipper_calls::{NfcRequest, put_nfc_news};
use oxiflipper_kit::{
    Ban, Part, Refusal,
    nfc::{Card, Cycles, Frame, Front, NoRoom, Prepared, Reply},
};
use oxiflipper_ports::{Near, Permit};
use oxiflipper_sandbox::{Act, Can, Drivers, Window, serve};

use crate::{
    Desk, Said,
    desk::{Does, Job, Listens},
    signs::{FRAMES, Sign, Signs},
};

const NO_KEY: Refusal = Refusal::NotAllowed(Ban::Key);

/// The device as a card, whose answers the app has ready before anybody asks.
pub struct Tag<'d> {
    desk: &'d Desk,
    ready: Ready,
}

/// What the interrupt asks. The app may prepare an answer at any moment, so the answers are behind a lock, and the one that
/// goes out is a copy.
struct Ready(Mutex<CriticalSectionRawMutex, RefCell<Inside>>);

struct Inside {
    card: Option<Prepared>,
    /// Those of the signs, and the place of the first.
    frames: [Frame; FRAMES],
    first: usize,
}

impl Ready {
    const fn new() -> Self {
        let inside = Inside { card: None, frames: [const { Frame::new() }; _], first: 0 };
        Self(Mutex::new(RefCell::new(inside)))
    }

    fn with<T>(&self, then: impl FnOnce(&mut Inside) -> T) -> T {
        self.0.lock(|inside| then(&mut inside.borrow_mut()))
    }

    /// None is that the device is no card.
    fn with_card<T>(&self, signs: &Signs, then: impl FnOnce(&mut Prepared) -> T) -> Option<T> {
        self.with(|inside| inside.card.as_mut().filter(|_| signs.is_card()).map(then))
    }

    #[inline(never)] // The card goes over the stack.
    fn start(&self, front: Front) {
        self.with(|inside| inside.card = Some(Prepared::new(front)));
    }

    fn tell(&self, signs: &Signs, frame: &Frame) {
        self.with(|Inside { frames, first, .. }| {
            if let Some(waiting) = signs.tell(Sign::Frame) {
                frames[(*first + waiting) % FRAMES].clone_from(frame);
            }
        });
    }

    fn take(&self, signs: &Signs, only_ends: bool, into: &mut Frame) -> Option<Said> {
        self.with(|Inside { frames, first, .. }| {
            let said = signs.take(only_ends)?;
            if said.is_frame() {
                into.clone_from(&frames[*first]);
                *first = (*first + 1) % FRAMES;
            }
            Some(said)
        })
    }
}

/// What says that a key began it. The desk lets nothing get here without one, and this is made nowhere else.
struct ByKey;

impl Permit for ByKey {}

impl<'d> Tag<'d> {
    pub const fn new(desk: &'d Desk) -> Self {
        Self { desk, ready: Ready::new() }
    }

    /// Does what the app behind this window asks for, and tells it what comes of it, for as long as the app is open.
    pub async fn serve(&self, window: &Window, frame: &mut Frame) -> Infallible {
        let news = async {
            loop {
                if let Some(said) = window.idle(self.said(frame)).await
                    && let Some(news) = said.news(Some(frame))
                {
                    window.tell(&news, put_nfc_news);
                }
            }
        };
        let mut watch = |act: Act| self.desk.acts(act);
        let mut port = self;
        match select3(window.watch(&mut watch), serve(window, &mut port), news).await {
            Either3::First(never) | Either3::Second(never) | Either3::Third(never) => never,
        }
    }

    /// What the app hears next. When it is of a frame, that is in `frame`.
    pub fn said(&self, frame: &mut Frame) -> impl Future<Output = Said> {
        let Desk { signs, .. } = self.desk;
        signs.next(move || self.ready.take(signs, self.desk.is_locked(), frame))
    }

    /// Until the app is a card no more, and the radio is off then.
    pub async fn work(&self, near: &mut impl Near) {
        let desk = self.desk;
        while let Some((number, Job::Act(front))) = desk.job(Can::NFC_TAG) {
            let mut acting = Acting::new(&desk.signs, &self.ready);
            // What is not to be done any more does nothing more, so it is asked last.
            if let Either::Second(_) = select(desk.changed(number), near.act(&ByKey, &front, &mut acting)).await {
                // The chip does not do it any more.
                desk.lose(Refusal::Broken);
            }
        }
    }

    fn prepare(&self, then: impl FnOnce(&mut Prepared) -> Result<(), NoRoom>) -> Result<(), Refusal> {
        self.ready.with_card(&self.desk.signs, then).ok_or(NO_KEY)?.map_err(|NoRoom| Refusal::NotPossible)
    }
}

impl Drivers for &Tag<'_> {
    const CAN: Can = Can::NFC_TAG;

    async fn stop(&mut self, part: Part) {
        self.desk.stops(part);
    }

    async fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        self.desk.keeps(part)
    }

    async fn nfc(&mut self, request: NfcRequest<'_>) -> Result<(), Refusal> {
        match request {
            NfcRequest::Be(front) => {
                self.desk.begin(Does::IsCard(front))?;
                self.ready.start(front);
                Ok(())
            }
            NfcRequest::Prepare { start, answer, is_once } => {
                let mut frame = Frame::new();
                let answer = answer.map(|answer| {
                    answer.put_in(&mut frame);
                    &frame
                });
                self.prepare(|card| match answer {
                    Some(answer) if is_once => card.prepare_once(start, answer),
                    answer => card.prepare(start, answer),
                })
            }
            NfcRequest::Pages(pages) => self.prepare(|card| card.prepare_pages(pages)),
            NfcRequest::Blocks(blocks) => self.prepare(|card| card.prepare_blocks(blocks)),
            // What a tag at work gets, because it is in the way of who reads.
            NfcRequest::Look => self.desk.listen(Listens::Cards),
            NfcRequest::WatchField => self.desk.listen(Listens::Field),
            NfcRequest::Send { .. } | NfcRequest::Reset(_) => Err(NO_KEY),
            NfcRequest::BeReader | NfcRequest::HoldField => Err(Refusal::NotPossible),
        }
    }
}

/// The card that the device is, for the interrupt.
struct Acting<'a> {
    signs: &'a Signs,
    ready: &'a Ready,
    is_there: bool,
    is_chosen: bool,
    answer: Frame,
}

impl<'a> Acting<'a> {
    const fn new(signs: &'a Signs, ready: &'a Ready) -> Self {
        Self { signs, ready, is_there: false, is_chosen: false, answer: Frame::new() }
    }

    fn come(&mut self, is_chosen: bool) {
        if !self.is_there {
            self.is_there = true;
            self.signs.tell(Sign::Field(true));
        }
        if is_chosen && !self.is_chosen {
            self.is_chosen = true;
            self.signs.tell(Sign::Chosen);
        }
    }
}

enum Replied {
    Send { after: Cycles, is_last: bool },
    Silence,
    Sleep,
}

impl Card for Acting<'_> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        let answer = &mut self.answer;
        let heard = self.ready.with_card(self.signs, |card| {
            let was_chosen = card.is_chosen();
            let reply = match card.heard(frame) {
                Reply::Send { frame, after, is_last } => {
                    answer.clone_from(frame);
                    Replied::Send { after, is_last }
                }
                Reply::Silence => Replied::Silence,
                Reply::Sleep => Replied::Sleep,
            };
            (was_chosen, card.is_chosen(), card.was_for_memory(), reply)
        });
        let Some((was_chosen, is_chosen, is_known, reply)) = heard else { return Reply::Silence };
        self.come(was_chosen || is_chosen);
        if was_chosen && !is_known {
            self.ready.tell(self.signs, frame);
        }
        match reply {
            Replied::Send { after, is_last } => Reply::Send { frame: &self.answer, after, is_last },
            Replied::Silence => Reply::Silence,
            Replied::Sleep => Reply::Sleep,
        }
    }

    fn chosen(&mut self) {
        self.ready.with_card(self.signs, Card::chosen);
        self.come(true);
    }

    fn field_lost(&mut self) {
        self.ready.with_card(self.signs, Card::field_lost);
        self.is_chosen = false;
        if core::mem::take(&mut self.is_there) {
            self.signs.tell(Sign::Field(false));
        }
    }
}
