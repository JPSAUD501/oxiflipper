// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Debug;

use crate::{Checksum, Cycles, Frame, Heard, Listen, Reader, Receive, Send, Step, Technology, Trouble};

/// How long the field is off before a session, because whoever talked to the card before can have left it where it only
/// hears blocks. Momentum has this between two readers, and the standard asks for 5 ms.
const OFF_BEFORE: Cycles = Cycles::millis(10);
/// How long it is off for a card that went wrong, or that a family wants to start over. Momentum takes this.
const OFF: Cycles = Cycles::millis(100);

/// How often a card is looked for each time that it is chosen, after it lost the field. One frame that gets lost is no
/// reason to give up. Before that it is looked for once, and some cards of type B cannot hear it then.
const TRIES: u8 = 3;

/// How a technology finds out which card is there and talks to that one only.
pub trait Choosing: Default + Debug {
    const TECHNOLOGY: Technology;
    const CHECKSUM: Checksum;
    /// How long a card needs the field before the first question.
    const WARM_UP: Cycles;
    /// The least from the end of an answer to the next question.
    const AFTER_ANSWER: Cycles;
    /// The least from the end of a question that nobody answered to the next one.
    const AFTER_SILENCE: Cycles;

    /// Who a card says it is.
    type Identity: Clone + Debug;

    /// Starts to look for the card from before, and not for any card as the default does. Others can be there too, and are
    /// only chosen when that one says nothing. `was_off` is when all of them lost the field, so that all listen to the first
    /// question. If they did not, the card from before can still be listening to its family.
    fn again(before: &Self::Identity, was_off: bool) -> Self;

    /// The same, from one that was told something, such as the passwords of a card, and hands that on. There is no card from
    /// before when none was chosen yet.
    fn start_over(&self, before: Option<&Self::Identity>, was_off: bool) -> Self {
        before.map_or_else(Self::default, |before| Self::again(before, was_off))
    }

    /// Writes the next question.
    fn ask(&mut self, question: &mut Frame) -> Listen;
    fn told(&mut self, heard: Heard<'_>) -> Choice<Self::Identity>;

    /// Whether it can be the card from before. `was_off` is when it lost the field, after which some have a new number.
    fn is_same(before: &Self::Identity, now: &Self::Identity, was_off: bool) -> bool;
}

#[derive(Debug)]
pub enum Choice<I> {
    /// There is one more question.
    GoOn,
    /// There is one more, and the card has to lose the field before it hears that. This is no failure.
    TurnOff,
    Chosen(I),
    Failed(Trouble),
}

/// What a family of cards has to say to one that was chosen. It knows neither the radio nor what goes wrong before that.
///
/// The one for a card that is only to say who it is, is `()`.
pub trait Dialog<I> {
    /// The card is ready, for the first time or once more after a [`Ask::Wake`].
    fn chosen(&mut self, card: &I);

    /// Writes the next question into an empty frame, without the checksum.
    fn ask(&mut self, question: &mut Frame) -> Ask;

    fn told(&mut self, told: Told<'_>);
}

/// For who keeps what was said after the conversation.
impl<I, D: Dialog<I>> Dialog<I> for &mut D {
    fn chosen(&mut self, card: &I) {
        D::chosen(self, card);
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        D::ask(self, question)
    }

    fn told(&mut self, told: Told<'_>) {
        D::told(self, told);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    Send(Question),
    /// Choose the same card again. After a refusal, many cards say nothing until then.
    Wake {
        /// Without the field in between, for a card that hears nothing else any more.
        turns_off: bool,
    },
    /// Nothing for now. The card keeps its field, and the family is asked again after about this long.
    Wait(Cycles),
    /// There is nothing more to ask.
    Over,
    Fail(Trouble),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Question {
    /// How long to wait for the answer to start.
    pub within: Cycles,
    /// The least before it is sent, when that is more than the technology asks for. A card can want it. So can a family that
    /// needs the same time before each question, as the nested logins of MIFARE Classic do: the question goes out right
    /// when the pause is over, if the pause is longer than what the driver needs to get ready.
    pub pause: Cycles,
    /// Whether the checksum goes after it.
    pub has_checksum: bool,
    pub receive: Receive,
}

/// What a card answered, or a reader sent.
#[derive(Clone, Copy, Debug)]
pub enum Told<'a> {
    /// It had the right checksum, which is not here.
    Checked(&'a [u8]),
    /// It had none: a few bits such as a NAK, or damage that the parity did not show. Whoever asks for the parity or
    /// is raw gets everything like this, because something encrypted can look as if it had one by chance.
    Raw(&'a Frame),
    Broken,
    Silence,
}

impl Question {
    /// With a checksum.
    pub const fn new(within: Cycles) -> Self {
        Self { within, pause: Cycles(0), has_checksum: true, receive: Receive::Checked }
    }

    /// Just as it is, for whoever has bits, parity or a checksum of their own.
    pub const fn raw(within: Cycles, receive: Receive) -> Self {
        Self { within, pause: Cycles(0), has_checksum: false, receive }
    }
}

impl<'a> Told<'a> {
    pub(crate) fn new(frame: &'a Frame, checksum: Checksum) -> Self {
        frame.checked(checksum).map_or(Self::Raw(frame), Self::Checked)
    }
}

impl<I> Dialog<I> for () {
    fn chosen(&mut self, _: &I) {}

    fn ask(&mut self, _: &mut Frame) -> Ask {
        Ask::Over
    }

    fn told(&mut self, _: Told<'_>) {}
}

/// A [`Reader`] that chooses a card, and then lets a family talk to it.
///
/// It starts without the field, so it finds the card whatever was said to it before.
#[derive(Debug)]
pub struct Session<C: Choosing, D> {
    course: Course<C>,
    dialog: D,
}

/// All of a session but the family, so that the chip has this code once and not once for each of them.
#[derive(Debug)]
struct Course<C: Choosing> {
    choosing: C,
    stage: Stage,
    /// The question that waits for its answer, to be sent again when somebody asks for the same step.
    question: Frame,
    gap: Cycles,
    tries: u8,
    was_off: bool,
    /// Whether a card has to be chosen when the field comes on.
    chooses: bool,
    identity: Option<C::Identity>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    /// For at least this long, and then the card is looked for from the start.
    TurnOff(Cycles),
    /// The same, in the middle of looking for it.
    Interrupt,
    Choose,
    Talk,
    Asked(Question),
    Over(Result<(), Trouble>),
}

impl<C: Choosing, D: Dialog<C::Identity>> Session<C, D> {
    pub fn new(dialog: D) -> Self {
        Self::looking_for(C::default(), dialog)
    }

    /// Chooses a card in a way that was told something before.
    pub fn looking_for(choosing: C, dialog: D) -> Self {
        let course = Course {
            choosing,
            stage: Stage::TurnOff(OFF_BEFORE),
            question: Frame::new(),
            gap: C::WARM_UP,
            tries: 0,
            was_off: false,
            chooses: true,
            identity: None,
        };
        Self { course, dialog }
    }

    /// Turns the field off and on, and then talks without choosing a card, for who does that alone. [`Dialog::chosen`] only
    /// comes when it asks for that with [`Ask::Wake`].
    pub fn without_choosing(dialog: D) -> Self {
        let mut session = Self::new(dialog);
        session.course.chooses = false;
        session
    }

    /// Goes on with the same card and other questions, without choosing it again. Nothing changes when it left.
    ///
    /// ```
    /// # use oxiflipper_nfc::{Cycles, a};
    /// # let session: a::Reader<()> = a::Reader::new(());
    /// # struct Family;
    /// # impl oxiflipper_nfc::Dialog<a::Identity> for Family {
    /// #     fn chosen(&mut self, _: &a::Identity) {}
    /// #     fn ask(&mut self, _: &mut oxiflipper_nfc::Frame) -> oxiflipper_nfc::Ask { oxiflipper_nfc::Ask::Over }
    /// #     fn told(&mut self, _: oxiflipper_nfc::Told<'_>) {}
    /// # }
    /// let session = session.then(|(), card| {
    ///     let mut family = Family;
    ///     card.inspect(|card| oxiflipper_nfc::Dialog::chosen(&mut family, card));
    ///     family
    /// });
    /// ```
    pub fn then<E: Dialog<C::Identity>>(self, next: impl FnOnce(D, Option<&C::Identity>) -> E) -> Session<C, E> {
        let Self { mut course, dialog } = self;
        if course.stage == Stage::Over(Ok(())) {
            course.stage = Stage::Talk;
        }
        let dialog = next(dialog, course.identity.as_ref());
        Session { course, dialog }
    }

    /// Who the card is, from the moment it was chosen.
    pub fn identity(&self) -> Option<&C::Identity> {
        self.course.identity.as_ref()
    }

    /// How it ended, when it did.
    pub fn result(&self) -> Option<Result<(), Trouble>> {
        match self.course.stage {
            Stage::Over(result) => Some(result),
            _ => None,
        }
    }

    pub(crate) fn choosing(&self) -> &C {
        &self.course.choosing
    }

    /// With all that was read until now.
    pub fn dialog(&self) -> &D {
        &self.dialog
    }

    pub fn into_dialog(self) -> D {
        self.dialog
    }
}

impl<C: Choosing, D: Dialog<C::Identity>> Reader for Session<C, D> {
    fn next(&mut self) -> Step<'_> {
        self.course.next(&mut self.dialog)
    }

    fn heard(&mut self, heard: Heard<'_>) {
        self.course.heard(heard, &mut self.dialog);
    }
}

impl<C: Choosing> Course<C> {
    /// Says how long to wait before it is asked again, when the family has nothing to say yet.
    fn talk(&mut self, dialog: &mut dyn Dialog<C::Identity>) -> Option<Cycles> {
        self.question.clear();
        self.stage = match dialog.ask(&mut self.question) {
            Ask::Send(question) => {
                if question.has_checksum {
                    self.question.push_checksum(C::CHECKSUM);
                }
                match self.question.is_cut() {
                    true => Stage::Over(Err(Trouble::TooLong)),
                    false => Stage::Asked(question),
                }
            }
            Ask::Wake { turns_off } => {
                (self.tries, self.chooses) = (0, true);
                if turns_off {
                    Stage::TurnOff(OFF)
                } else {
                    self.look();
                    Stage::Choose
                }
            }
            Ask::Wait(time) => return Some(time),
            Ask::Over => Stage::Over(Ok(())),
            Ask::Fail(trouble) => Stage::Over(Err(trouble)),
        };
        None
    }

    /// Starts to look for the card, or for any when none was chosen yet.
    fn look(&mut self) {
        self.choosing = self.choosing.start_over(self.identity.as_ref(), self.was_off);
    }

    fn choose(&mut self, heard: Heard<'_>, dialog: &mut dyn Dialog<C::Identity>) -> Stage {
        let trouble = match self.choosing.told(heard) {
            Choice::GoOn => return Stage::Choose,
            Choice::TurnOff => return Stage::Interrupt,
            Choice::Chosen(now) => {
                if self.identity.as_ref().is_none_or(|before| C::is_same(before, &now, self.was_off)) {
                    self.was_off = false;
                    dialog.chosen(self.identity.insert(now));
                    return Stage::Talk;
                }
                // The right one can be there too, and did not come through this time.
                Trouble::OtherCard
            }
            Choice::Failed(trouble) => trouble,
        };
        self.tries += u8::from(self.was_off);
        match trouble {
            _ if self.tries == TRIES => Stage::Over(Err(trouble)),
            Trouble::Gone if self.identity.is_none() => {
                self.look();
                Stage::Choose
            }
            // Somebody is there, and can have taken a question for another one. Only without the field it surely hears the
            // first one again.
            _ => Stage::TurnOff(OFF),
        }
    }

    fn next(&mut self, dialog: &mut dyn Dialog<C::Identity>) -> Step<'_> {
        if self.stage == Stage::Talk
            && let Some(time) = self.talk(dialog)
        {
            return Step::Wait(time);
        }
        let (gap, listen) = match self.stage {
            stage @ (Stage::TurnOff(_) | Stage::Interrupt) => {
                self.stage = if self.chooses { Stage::Choose } else { Stage::Talk };
                self.was_off = true;
                self.gap = C::WARM_UP;
                let Stage::TurnOff(time) = stage else { return Step::Reset(OFF) };
                self.look();
                return Step::Reset(time);
            }
            Stage::Choose => {
                self.question.clear();
                (self.gap, self.choosing.ask(&mut self.question))
            }
            Stage::Asked(Question { within, pause, receive, .. }) => (self.gap.max(pause), Listen { within, receive }),
            Stage::Talk | Stage::Over(_) => return Step::Over,
        };
        Step::Send(Send { technology: C::TECHNOLOGY, frame: &self.question, gap, listen })
    }

    fn heard(&mut self, heard: Heard<'_>, dialog: &mut dyn Dialog<C::Identity>) {
        self.gap = if let Heard::Silence = heard { C::AFTER_SILENCE } else { C::AFTER_ANSWER };
        match self.stage {
            Stage::Choose => self.stage = self.choose(heard, dialog),
            Stage::Asked(Question { receive, .. }) => {
                dialog.told(match heard {
                    Heard::Frame(frame) if receive == Receive::Kept => Told::Raw(frame),
                    Heard::Frame(frame) => Told::new(frame, C::CHECKSUM),
                    Heard::Collision { .. } | Heard::Broken => Told::Broken,
                    Heard::Silence => Told::Silence,
                });
                self.stage = Stage::Talk;
            }
            Stage::TurnOff(_) | Stage::Interrupt | Stage::Talk | Stage::Over(_) => {}
        }
    }
}
