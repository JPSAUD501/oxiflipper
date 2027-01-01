// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Ban, Came, News, Nfc, Part, Refusal, Right,
    nfc::{self, Blocks, Card, Frame, Front, Heard, Prepared, Reader, Reply, Step, Weight, air},
};

use super::{Act, Bench, Does, Hears, Tools, Used};

/// A card, and how it talks.
pub type Near = (nfc::Technology, Box<dyn Card>);

/// What a reader heard of the card that the device is.
pub(crate) struct Answered {
    pub answer: Option<Frame>,
    /// What the app hears of it.
    pub news: Option<News<'static>>,
    /// Whether what the reader said is a [`News::Frame`].
    pub is_told: bool,
}

/// One step of the reader that the app has, for the air.
struct Once<'a> {
    step: Option<Step<'a>>,
    into: &'a mut Frame,
    came: Came,
}

impl Reader for Once<'_> {
    fn next(&mut self) -> Step<'_> {
        self.step.take().unwrap_or(Step::Over)
    }

    fn heard(&mut self, heard: Heard<'_>) {
        self.came = Came::of(heard, self.into);
    }
}

impl Bench {
    /// A reader says this to the card that the app is. None is that it is none.
    pub(crate) fn hears_reader(&mut self, frame: &Frame) -> Option<Answered> {
        let card = self.card.as_mut().filter(|_| {
            let begun = self.uses.get(&Part::Nfc).and_then(|with| with.begun);
            begun.is_some_and(|begun| begun.does == Does::Frames)
        })?;
        let was_chosen = card.is_chosen();
        let answer = match card.heard(frame) {
            Reply::Send { frame, .. } => Some(frame.clone()),
            Reply::Silence | Reply::Sleep => None,
        };
        let news = (card.is_chosen() && !was_chosen).then_some(News::Chosen);
        Some(Answered { answer, news, is_told: was_chosen && !card.was_for_memory() })
    }

    /// The radio answered the search of a reader by itself, as it does for FeliCa.
    pub fn choose(&mut self) {
        if let Some(card) = self.card.as_mut().filter(|card| !card.is_chosen()) {
            card.chosen();
            self.news.push_back(News::Chosen);
        }
    }

    /// The reader is gone.
    pub(super) fn reader_left(&mut self) {
        if let Some(card) = &mut self.card {
            card.field_lost();
        }
    }
}

impl Tools<'_> {
    /// As the firmware does it: what changes a card takes a reader that a key began, and what is for ever a key of its own.
    fn weigh(&self, step: &Step<'_>) -> Result<Weight, Refusal> {
        let weight = match step {
            Step::Send(send) => self.bench.tag.weigh(send.technology, send.frame),
            _ => Weight::Looks,
        };
        let is_reader = self.bench.does(Part::Nfc, Does::Reads);
        let looks = self.bench.uses.get(&Part::Nfc).is_some_and(|with| with.listens == Some(Hears::Cards));
        let has_key = match weight {
            Weight::Looks => is_reader || looks && !self.bench.is_locked,
            Weight::Changes => is_reader,
            Weight::Final => is_reader && self.has_final_key(Part::Nfc),
        };
        if has_key { Ok(weight) } else { Err(Refusal::NotAllowed(Ban::Key)) }
    }

    fn card(&mut self) -> Result<&mut Prepared, Refusal> {
        let is_card = self.bench.does(Part::Nfc, Does::Frames);
        self.bench.card.as_mut().filter(|_| is_card).ok_or(Refusal::NotAllowed(Ban::Key))
    }
}

impl Nfc for Tools<'_> {
    fn look(&mut self) -> Result<(), Refusal> {
        self.listen(Part::Nfc, Right::Card, Hears::Cards)
    }

    fn be(&mut self, front: Front) -> Result<(), Refusal> {
        self.work(Part::Nfc, Right::Card, Does::Frames, Act::IsFront(front))?;
        self.bench.card = Some(Prepared::new(front));
        Ok(())
    }

    fn watch_field(&mut self) -> Result<(), Refusal> {
        self.listen(Part::Nfc, Right::Card, Hears::Field)
    }

    fn hold_field(&mut self) -> Result<(), Refusal> {
        self.work(Part::Nfc, Right::Card, Does::Works, Act::HoldsField(Part::Nfc))
    }

    fn be_reader(&mut self) -> Result<(), Refusal> {
        self.work(Part::Nfc, Right::Card, Does::Reads, Act::IsReader)
    }

    fn step(&mut self, step: Step<'_>, into: &mut Frame) -> Result<Came, Refusal> {
        let weight = self.weigh(&step)?;
        if !Came::is_done(&step) {
            return Err(Refusal::NotPossible);
        }
        if weight == Weight::Final {
            self.bench.used = Some(Used { part: Part::Nfc, is_final: true });
        }
        let sent = if let Step::Send(send) = &step { Some((send.technology, send.frame.clone())) } else { None };
        if let Some((_, frame)) = &sent {
            self.bench.log(self.now, Act::Says(Part::Nfc, frame.bytes().to_vec()));
        }
        let mut once = Once { step: Some(step), into, came: Came::Silence };
        let cards = self.bench.near.iter_mut();
        let mut cards: Vec<(nfc::Technology, &mut dyn Card)> =
            cards.map(|(technology, card)| (*technology, &mut **card as &mut dyn Card)).collect();
        air::meet(&mut once, &mut cards, |_| air::Harm::None, 1);
        let came = once.came;
        if let Some((technology, frame)) = sent {
            self.bench.tag.heard(technology, &frame, into);
        }
        Ok(came)
    }

    fn prepare(&mut self, start: &[u8], answer: Option<&Frame>) -> Result<(), Refusal> {
        self.card()?.prepare(start, answer).map_err(|_| Refusal::NotPossible)
    }

    fn prepare_once(&mut self, start: &[u8], answer: &Frame) -> Result<(), Refusal> {
        self.card()?.prepare_once(start, answer).map_err(|_| Refusal::NotPossible)
    }

    fn prepare_pages(&mut self, pages: &[u8]) -> Result<(), Refusal> {
        self.card()?.prepare_pages(pages).map_err(|_| Refusal::NotPossible)
    }

    fn prepare_blocks(&mut self, blocks: Blocks<'_>) -> Result<(), Refusal> {
        self.card()?.prepare_blocks(blocks).map_err(|_| Refusal::NotPossible)
    }
}
