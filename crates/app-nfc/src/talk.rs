// SPDX-License-Identifier: GPL-3.0-only

//! The app does the talking: whole commands to a card that is chosen here, or each frame by itself.

use core::{convert::Infallible, future::poll_fn, mem};

use embassy_futures::select::{Either, select};
use oxiflipper_kit::{
    Came, CardId, Family, Layer, Missing, News, NfcCard, Part, Refusal,
    nfc::{
        Ask, Choosing, Cycles, Dialog, Frame, Heard, Question, Reader, Receive, Send, Session, Step, Technology, Told,
        Trouble, a, b,
        blocks::{Asking, Introduced, Message, Next, Talk},
    },
};
use oxiflipper_ports::{Clock, Field, NearFault, Reach};

use crate::{
    Desk,
    desk::{Mail, Say},
};

/// Between two looks, in milliseconds.
const PAUSE: u64 = 50;
/// How often a card that nobody said anything to is looked at.
const STAYS: u64 = 300;
/// A card that is only held badly for a moment did not leave.
const MISSES: u8 = 2;
/// An app stands still while a card thinks, so it does not do so for longer.
const LONGEST: u64 = 1_000;
/// How long to wait for the start of an answer to a frame of the app. Cards that write take 10 to 20 ms.
const ANSWER: Cycles = Cycles::millis(100);

/// One command of the app for a card that takes messages.
#[derive(Default)]
struct Once {
    command: Option<Message>,
    answer: Option<Result<Message, Trouble>>,
}

impl Talk for Once {
    fn chosen(&mut self, _: Introduced<'_>) {}

    fn ask(&mut self, command: &mut Message) -> Next {
        let Some(say) = self.command.take() else { return Next::Over };
        command.extend(&say);
        Next::Send
    }

    fn told(&mut self, answer: Result<&[u8], Trouble>) {
        self.answer = Some(answer.map(|bytes| {
            let mut answer = Message::new();
            answer.extend(bytes);
            answer
        }));
    }
}

/// The part of a conversation that goes in blocks, for the technologies that have it.
trait Blocks<I>: Dialog<I> + Sized {
    fn start() -> Self;
    fn then(self, command: Message) -> Self;
    fn answer(&mut self) -> Option<Result<Message, Trouble>>;
}

impl<I> Blocks<I> for Asking<Once>
where
    Self: Dialog<I>,
{
    fn start() -> Self {
        Self::new(Once::default())
    }

    fn then(self, command: Message) -> Self {
        Self::then(self, |_, _| Once { command: Some(command), answer: None })
    }

    fn answer(&mut self) -> Option<Result<Message, Trouble>> {
        self.talk().answer.clone()
    }
}

/// FeliCa and ISO 15693 have none.
impl<I> Blocks<I> for () {
    fn start() -> Self {}

    fn then(self, _: Message) -> Self {}

    fn answer(&mut self) -> Option<Result<Message, Trouble>> {
        None
    }
}

/// Says one thing to a card. Whatever comes of it, the card listens again afterwards if it can.
struct Chat<B> {
    blocks: B,
    say: Option<(Layer, Message)>,
    /// A frame of the app is out.
    waits: Option<Layer>,
    answer: Option<Result<Message, Trouble>>,
    /// The card may hear nothing but blocks now.
    is_open: bool,
    wakes: bool,
}

impl<B> Chat<B> {
    fn new<I>() -> Self
    where
        B: Blocks<I>,
    {
        Self { blocks: B::start(), say: None, waits: None, answer: None, is_open: false, wakes: false }
    }

    fn then<I>(self, layer: Layer, say: Message) -> Self
    where
        B: Blocks<I>,
    {
        let (blocks, say) = match layer {
            Layer::Command => (self.blocks.then(say), Message::new()),
            _ => (self.blocks, say),
        };
        Self { blocks, say: Some((layer, say)), waits: None, answer: None, wakes: false, is_open: self.is_open }
    }

    /// A card of type A or B that did not answer hears nothing more until somebody chooses it again, and most others do
    /// not mind it.
    fn fail(&mut self, trouble: Trouble) {
        self.answer = Some(Err(trouble));
        self.wakes = trouble != Trouble::OtherKind;
    }
}

impl<I, B: Blocks<I>> Dialog<I> for Chat<B> {
    fn chosen(&mut self, card: &I) {
        self.is_open = false;
        self.blocks.chosen(card);
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        if let Some((Layer::Command, _)) = self.say {
            self.is_open = true;
            match self.blocks.ask(question) {
                Ask::Over => match self.blocks.answer().unwrap_or(Err(Trouble::Unexpected)) {
                    Ok(answer) => self.answer = Some(Ok(answer)),
                    Err(trouble) => self.fail(trouble),
                },
                Ask::Fail(trouble) => self.fail(trouble),
                ask => return ask,
            }
            self.say = None;
        }
        if mem::take(&mut self.wakes) {
            return Ask::Wake { turns_off: self.is_open };
        }
        let Some((layer, say)) = self.say.take() else { return Ask::Over };
        question.extend(&say);
        self.waits = Some(layer);
        Ask::Send(match layer {
            // The parity comes along, because only then the frame is here just as it came.
            Layer::Bare => Question::raw(ANSWER, Receive::Kept),
            _ => Question::new(ANSWER),
        })
    }

    fn told(&mut self, told: Told<'_>) {
        let Some(layer) = self.waits.take() else { return self.blocks.told(told) };
        let bytes = match told {
            Told::Checked(bytes) => Ok(bytes),
            Told::Raw(frame) if layer == Layer::Bare && !frame.has_own_parity() => Ok(frame.bytes()),
            // A few bits instead of an answer are how a card says no.
            Told::Raw(frame) if frame.bits() < 8 => Err(Trouble::Silent),
            Told::Raw(_) | Told::Broken => Err(Trouble::Damaged),
            Told::Silence => Err(Trouble::Silent),
        };
        match bytes {
            Ok(bytes) => {
                let mut answer = Message::new();
                answer.extend(bytes);
                self.answer = Some(Ok(answer));
            }
            Err(trouble) => self.fail(trouble),
        }
    }
}

type Exchange = (Layer, Message);

/// The next thing that the app wants to say.
async fn exchange(desk: &Desk) -> Exchange {
    loop {
        if let Mail::Exchange { layer, say } = poll_fn(|cx| desk.poll_mail(cx)).await {
            return (layer, say);
        }
    }
}

/// Goes on until the chip fails.
pub(crate) async fn talk(
    desk: &Desk,
    near: &mut impl Reach,
    clock: &dyn Clock,
    technology: Technology,
) -> Result<Infallible, NearFault> {
    let mut field = near.field();
    match technology {
        Technology::A => {
            let card = |card: &a::Identity| {
                let kind = Some((card.atqa, card.sak));
                Some(NfcCard { family: Family::TypeA, id: CardId::new(card.uid.bytes())?, kind })
            };
            talk_to::<a::Choosing, Asking<Once>>(desk, &mut field, clock, card).await
        }
        Technology::B => {
            let card = |card: &b::Identity| of(Family::TypeB, &card.uid);
            talk_to::<b::Choosing, Asking<Once>>(desk, &mut field, clock, card).await
        }
        Technology::F => {
            let card = |card: &oxiflipper_felica::Identity| of(Family::Felica, &card.idm);
            talk_to::<oxiflipper_felica::Choosing, ()>(desk, &mut field, clock, card).await
        }
        Technology::V => {
            let card = |card: &oxiflipper_iso15693::Identity| of(Family::Iso15693, &card.uid);
            talk_to::<oxiflipper_iso15693::Choosing, ()>(desk, &mut field, clock, card).await
        }
    }
}

fn of(family: Family, id: &[u8]) -> Option<NfcCard> {
    Some(NfcCard { family, id: CardId::new(id)?, kind: None })
}

async fn talk_to<C: Choosing, B: Blocks<C::Identity>>(
    desk: &Desk,
    field: &mut impl Field,
    clock: &dyn Clock,
    card: fn(&C::Identity) -> Option<NfcCard>,
) -> Result<Infallible, NearFault> {
    let mut before: Option<C::Identity> = None;
    let mut next: Option<Exchange> = None;
    let mut misses = 0;
    loop {
        let mut session = Session::<C, _>::new(Chat::<B>::new());
        field.talk(&mut session).await?;
        let now = session.identity().filter(|_| session.result() == Some(Ok(())));
        let Some(now) = now else {
            misses += 1;
            if misses >= MISSES {
                if before.take().is_some() {
                    desk.shared.tell(News::Gone(Part::Nfc));
                }
                if next.take().is_some() {
                    desk.reply(Mail::Done(Err(Refusal::Missing(Missing::Card))));
                }
            }
            if next.is_none()
                && let Either::Second(wanted) = select(clock.sleep(PAUSE), exchange(desk)).await
            {
                (next, misses) = (Some(wanted), 0);
            }
            continue;
        };
        misses = 0;
        if !before.as_ref().is_some_and(|before| C::is_same(before, now, true)) {
            if before.is_some() {
                desk.shared.tell(News::Gone(Part::Nfc));
            }
            if let Some(card) = card(now) {
                desk.shared.tell(News::Card(card));
            }
        }
        before = Some(now.clone());

        let mut has_spoken = false;
        loop {
            let (layer, say) = match next.take() {
                Some(next) => next,
                // Choosing it again would take away what the app and the card are in the middle of.
                None if has_spoken => exchange(desk).await,
                None => match select(clock.sleep(STAYS), exchange(desk)).await {
                    Either::First(()) => break,
                    Either::Second(next) => next,
                },
            };
            has_spoken = true;
            session = session.then(|chat, _| chat.then(layer, say));
            clock.within(LONGEST, || field.talk(&mut session)).await.unwrap_or(Ok(()))?;
            let is_there = session.result() == Some(Ok(()));
            desk.reply(match &session.dialog().answer {
                Some(Ok(answer)) => Mail::Answer(answer.clone()),
                // It did not answer, and did not let itself be chosen again either.
                Some(Err(_)) if session.result().is_some() && !is_there => {
                    Mail::Done(Err(Refusal::Missing(Missing::Card)))
                }
                Some(Err(trouble)) => Mail::Done(Err(Refusal::Card(*trouble))),
                None => Mail::Done(Err(Refusal::Card(Trouble::Silent))),
            });
            if !is_there {
                break;
            }
        }
    }
}

/// One step of a reader that the app is itself.
struct Single {
    say: Mail,
    came: Came,
    frame: Frame,
    was_given: bool,
}

impl Reader for Single {
    fn next(&mut self) -> Step<'_> {
        if mem::replace(&mut self.was_given, true) {
            return Step::Over;
        }
        match &self.say {
            Mail::Say(Say { technology, frame, gap, listen }) => {
                Step::Send(Send { technology: *technology, frame, gap: *gap, listen: *listen })
            }
            Mail::TurnOff(time) => Step::Reset(*time),
            Mail::Wait(time) => Step::Wait(*time),
            _ => Step::Over,
        }
    }

    fn heard(&mut self, heard: Heard<'_>) {
        self.came = Came::of(heard, &mut self.frame);
    }
}

/// Does what the app says, and nothing by itself. It goes on until the chip fails.
pub(crate) async fn steps(desk: &Desk, near: &mut impl Reach) -> Result<Infallible, NearFault> {
    let mut field = near.field();
    loop {
        let say = poll_fn(|cx| desk.poll_mail(cx)).await;
        let mut single = Single { say, came: Came::Silence, frame: Frame::new(), was_given: false };
        field.talk(&mut single).await?;
        desk.reply(Mail::Came(single.came, single.frame));
    }
}
