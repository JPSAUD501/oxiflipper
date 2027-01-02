// SPDX-License-Identifier: GPL-3.0-only

//! The speaker as an app has it. What an app gives it goes on by itself, in [`Voice::run`].

use core::{
    cell::{Ref, RefCell},
    convert::Infallible,
    pin::pin,
    sync::atomic::AtomicU16,
    task::{Context, Poll},
};

use embassy_futures::select::select;
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::{Instant, Timer};
use oxiflipper_kit::{Note, SAMPLES, Sound};
use oxiflipper_speaker::{Notes, Pace, Ring};

use crate::{
    arena::Arena,
    kept::Kept,
    light,
    shared::Speaker,
    speaker::{Parts, Stream, Tones},
    turns::Turns,
};

/// How many samples wait to be heard, at most: four pieces, and what the ring keeps free.
const PLACES: usize = 4 * SAMPLES + 2 * Ring::MARGIN as usize;

pub struct Voice {
    arena: &'static Arena,
    inside: RefCell<Inside>,
    /// While something streams, and until [`Voice::run`] sees that it is over.
    samples: RefCell<Option<Kept<Samples>>>,
    /// Something else is to be heard.
    changed: Signal<NoopRawMutex, ()>,
    /// The piece that was asked for is there.
    fed: Signal<NoopRawMutex, ()>,
    hungry: Signal<NoopRawMutex, u32>,
}

struct Samples {
    ring: [AtomicU16; PLACES],
    /// What the app gave last.
    piece: RefCell<[i16; SAMPLES]>,
}

struct Inside {
    is_on: bool,
    plays: Plays,
    notes: Notes,
    /// How many streams there were, to tell one from the next.
    streams: u32,
    /// How much of the piece is there.
    length: Option<usize>,
}

#[derive(Clone, Copy)]
enum Plays {
    Nothing,
    Notes,
    /// By its number.
    Stream(u32, Pace),
}

impl Voice {
    pub const fn new(arena: &'static Arena) -> Self {
        Self {
            arena,
            inside: RefCell::new(Inside {
                is_on: false,
                plays: Plays::Nothing,
                notes: Notes::NONE,
                streams: 0,
                length: None,
            }),
            samples: RefCell::new(None),
            changed: Signal::new(),
            fed: Signal::new(),
            hungry: Signal::new(),
        }
    }

    /// Whether the screen of the app is on. Without that all of it stops, and nothing begins.
    pub fn set_on(&self, is_on: bool) {
        self.inside.borrow_mut().is_on = is_on;
        if !is_on {
            self.set(Plays::Nothing);
        }
    }

    /// Ready when a stream needs a piece, with the number of that stream. Each piece is asked for once.
    pub fn poll_hungry(&self, cx: &mut Context<'_>) -> Poll<u32> {
        pin!(self.hungry.wait()).poll(cx)
    }

    /// What the app gave for that stream: less than [`SAMPLES`] is the end. The app may have begun another one meanwhile.
    pub fn feed(&self, number: u32, samples: &[i16]) {
        let mut inside = self.inside.borrow_mut();
        if matches!(inside.plays, Plays::Stream(now, _) if now == number) {
            let Some(room) = &*self.samples.borrow() else { return };
            let length = samples.len().min(SAMPLES);
            room.piece.borrow_mut()[..length].copy_from_slice(&samples[..length]);
            inside.length = Some(length);
            self.fed.signal(());
        }
    }

    /// Plays what the app gives. It takes the speaker only while there is something, so what the firmware says is heard
    /// in between, and waits for whoever has it. Dropping it is silence.
    pub async fn run(&self, speaker: &Turns<Speaker>) -> Infallible {
        loop {
            self.changed.reset();
            let plays = self.inside.borrow().plays;
            match plays {
                Plays::Nothing => {
                    self.samples.take();
                    self.changed.wait().await;
                }
                Plays::Notes => self.play_notes(speaker).await,
                Plays::Stream(number, pace) => {
                    select(self.changed.wait(), self.play_stream(speaker, number, pace)).await;
                }
            }
        }
    }

    /// Until there are none, also when others came meanwhile.
    async fn play_notes(&self, speaker: &Turns<Speaker>) {
        let mut turn = speaker.take().await;
        let parts = &mut *turn;
        let mut pin = parts.pin.lend();
        let mut playing = Tones::new(parts.timer.reborrow(), pin.pin());
        loop {
            self.changed.reset();
            if !matches!(self.inside.borrow().plays, Plays::Notes) {
                return;
            }
            let heard = self.inside.borrow_mut().notes.heard(Instant::now().as_millis());
            let Some(heard) = heard else { return self.set(Plays::Nothing) };
            playing.play(heard.pitch, |most| light::comfort().push_part(heard.strength, most));
            match heard.until {
                Some(until) => _ = select(self.changed.wait(), Timer::at(Instant::from_millis(until))).await,
                None => self.changed.wait().await,
            }
        }
    }

    #[expect(clippy::await_holding_refcell_ref, reason = "the samples only go and come while nothing streams")]
    async fn play_stream(&self, speaker: &Turns<Speaker>, number: u32, pace: Pace) {
        let Ok(samples) = Ref::filter_map(self.samples.borrow(), Option::as_deref) else {
            return self.set(Plays::Nothing);
        };
        let mut turn = speaker.take().await;
        let parts = &mut *turn;
        let mut pin = parts.pin.lend();
        let parts = Parts { timer: parts.timer.reborrow(), pin: pin.pin(), dma: parts.dma.reborrow() };
        let mut stream = Stream::new(parts, pace, &samples.ring, 0);
        loop {
            stream.room(SAMPLES as u32).await;
            self.fed.reset();
            self.hungry.signal(number);
            select(self.fed.wait(), stream.tend()).await;
            let length = self.inside.borrow_mut().length.take().unwrap_or(0);
            stream.write(samples.piece.borrow()[..length].iter().copied());
            if length < SAMPLES {
                break;
            }
        }
        stream.end().await;
        self.set(Plays::Nothing);
    }

    fn set(&self, plays: Plays) {
        let mut inside = self.inside.borrow_mut();
        (inside.plays, inside.length) = (plays, None);
        self.hungry.reset();
        self.changed.signal(());
    }
}

/// The app has it by a reference, because [`Voice::run`] has it at the same time.
impl Sound for &Voice {
    fn play(&mut self, notes: &[Note]) -> usize {
        self.stop();
        self.add(notes)
    }

    fn add(&mut self, notes: &[Note]) -> usize {
        let mut inside = self.inside.borrow_mut();
        if !inside.is_on {
            return 0;
        }
        if !matches!(inside.plays, Plays::Notes) || inside.notes.has_no_end() {
            inside.notes = Notes::NONE;
        }
        let count = inside.notes.add(notes, Instant::now().as_millis());
        drop(inside);
        self.set(Plays::Notes);
        count
    }

    fn stream(&mut self, rate: u32) -> bool {
        self.stop();
        let mut inside = self.inside.borrow_mut();
        let Some(pace) = Pace::of(rate).filter(|_| inside.is_on) else { return false };
        // The one before may not know yet that it is over, and then has it still.
        let is_there = self.samples.borrow().is_some();
        if !is_there {
            let new = || Samples { ring: [const { AtomicU16::new(0) }; PLACES], piece: RefCell::new([0; SAMPLES]) };
            let Some(samples) = Kept::new(self.arena, new) else { return false };
            self.samples.replace(Some(samples));
        }
        inside.streams = inside.streams.wrapping_add(1);
        inside.plays = Plays::Stream(inside.streams, pace);
        true
    }

    fn stop(&mut self) {
        self.set(Plays::Nothing);
    }
}
