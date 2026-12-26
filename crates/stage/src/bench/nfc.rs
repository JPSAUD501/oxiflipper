// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Ban, Came, Family, Layer, Missing, Nature, News, Nfc, Part, Refusal, Right, Role, Technology,
    nfc::{self, Card, Frame, Heard, Prepared, Reader, Reply, Step, air},
};

use super::{Act, Bench, Does, Hears, Tools};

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
    /// A reader says this to the card of [`Role::Frames`]. None is that the device is no such card.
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
        Some(Answered { answer, news, is_told: was_chosen })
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

impl Nfc for Tools<'_> {
    fn read(&mut self, _: &[Family]) -> Result<(), Refusal> {
        self.listen(Part::Nfc, Right::Card, Hears::Cards)
    }

    fn save(&mut self, file: &str) -> Result<(), Refusal> {
        self.check(Part::Nfc, Right::Card, Nature::Listens)?;
        self.bench.log(self.now, Act::Saves(Part::Nfc, file.to_owned()));
        Ok(())
    }

    fn talk(&mut self, with: Technology) -> Result<(), Refusal> {
        self.work(Part::Nfc, Right::Card, Does::Talks, Act::TalksTo(with))
    }

    fn exchange(&mut self, _: Layer, say: &[u8], into: &mut [u8]) -> Result<usize, Refusal> {
        if !self.bench.does(Part::Nfc, Does::Talks) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        let answer = self.bench.ask(Part::Nfc, say, self.now).ok_or(Refusal::Missing(Missing::Card))?;
        into.get_mut(..answer.len()).ok_or(Refusal::NotPossible)?.copy_from_slice(&answer);
        Ok(answer.len())
    }

    fn be(&mut self, card: Role<'_>) -> Result<(), Refusal> {
        let (does, act) = match card {
            Role::Ntag { memory, .. } if memory.len() > Role::LONGEST_MEMORY => return Err(Refusal::NotPossible),
            Role::Ntag { id, memory } => (Does::Works, Act::IsNtag(id, memory.to_vec())),
            Role::File(file) => (Does::Works, Act::File(Part::Nfc, file.to_owned())),
            Role::Id(card) => (Does::Works, Act::IsCard(card)),
            Role::Program { card, .. } => (Does::Answers, Act::IsCard(card)),
            Role::Frames(front) => (Does::Frames, Act::IsFront(front)),
        };
        self.work(Part::Nfc, Right::Card, does, act)?;
        self.bench.card = match card {
            Role::Frames(front) => Some(Prepared::new(front)),
            _ => None,
        };
        Ok(())
    }

    fn answer(&mut self, bytes: &[u8]) -> Result<(), Refusal> {
        if !self.bench.does(Part::Nfc, Does::Answers) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        self.bench.log(self.now, Act::Answers(bytes.to_vec()));
        Ok(())
    }

    fn write(&mut self, file: &str) -> Result<(), Refusal> {
        self.work(Part::Nfc, Right::Card, Does::Works, Act::File(Part::Nfc, file.to_owned()))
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
        if !self.bench.does(Part::Nfc, Does::Reads) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        if !Came::is_done(&step) {
            return Err(Refusal::NotPossible);
        }
        if let Step::Send(send) = &step {
            self.bench.log(self.now, Act::Says(Part::Nfc, send.frame.bytes().to_vec()));
        }
        let mut once = Once { step: Some(step), into, came: Came::Silence };
        let cards = self.bench.near.iter_mut();
        let mut cards: Vec<(nfc::Technology, &mut dyn Card)> =
            cards.map(|(technology, card)| (*technology, &mut **card as &mut dyn Card)).collect();
        air::meet(&mut once, &mut cards, |_| air::Harm::None, 1);
        Ok(once.came)
    }

    fn prepare(&mut self, start: &[u8], answer: Option<&Frame>) -> Result<(), Refusal> {
        if !self.bench.does(Part::Nfc, Does::Frames) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        let card = self.bench.card.as_mut().ok_or(Refusal::NotAllowed(Ban::Key))?;
        card.prepare(start, answer).map_err(|_| Refusal::NotPossible)
    }
}
