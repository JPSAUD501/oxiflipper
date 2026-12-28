// SPDX-License-Identifier: GPL-3.0-only

//! Puts what is in the memory on the card that comes: what is for whoever uses such a card, and nothing that changes one for
//! good.

use oxiflipper_kit::{
    Ending, Refusal,
    nfc::{Ask, Choosing, Dialog, Frame, Session, Told, Trouble, a, blocks::Asking},
};
use oxiflipper_ports::{Clock, Near, NearFault};
use oxiflipper_st25tb::{Place, Use};
use oxiflipper_type4::Tag;
use oxiflipper_ultralight::Secret;

use crate::{dump::Dump, read::Telling, shared::Shared};

/// Between two tries, in milliseconds.
const PAUSE: u64 = 50;
/// How long a card that was begun has to come back.
const PATIENCE: u64 = 10_000;
/// A trouble can be the air, but it is not that again and again.
const TRIES: u8 = 3;

/// Goes on with the first card that came, and with no other.
struct Only<'a, C: Choosing, D> {
    card: &'a mut Option<C::Identity>,
    is_other: bool,
    dialog: &'a mut D,
}

impl<C: Choosing, D: Dialog<C::Identity>> Dialog<C::Identity> for Only<'_, C, D> {
    fn chosen(&mut self, card: &C::Identity) {
        let before = self.card.get_or_insert_with(|| card.clone());
        self.is_other = !C::is_same(before, card, true);
        if !self.is_other {
            self.dialog.chosen(card);
        }
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        if self.is_other { Ask::Fail(Trouble::OtherCard) } else { self.dialog.ask(question) }
    }

    fn told(&mut self, told: Told<'_>) {
        self.dialog.told(told);
    }
}

pub(crate) struct Writes<'a, N> {
    pub near: &'a mut N,
    pub shared: &'a Shared,
    pub clock: &'a dyn Clock,
}

/// Whether there is something here that a card of its kind takes.
pub(crate) fn can_write(dump: &Dump) -> bool {
    match dump {
        Dump::Ultralight(_) | Dump::V { .. } | Dump::St25tb(_) => true,
        Dump::Type4 { rest, .. } => rest.container.is_some(),
        Dump::Felica(card) => card.kind() == oxiflipper_felica::Kind::Lite,
        _ => false,
    }
}

impl<N: Near> Writes<'_, N> {
    /// Goes on with the same writing until it is over, as often as the card is put back.
    async fn insist<C: Choosing, D: Dialog<C::Identity>>(
        &mut self,
        dialog: &mut D,
        progress: impl Fn(&D) -> (u32, u32),
    ) -> Result<Result<(), Trouble>, NearFault> {
        let mut card = None;
        let mut tries = 0;
        let mut until = None;
        loop {
            let mut reader = Session::<C, _>::new(Only::<C, D> { card: &mut card, is_other: false, dialog });
            let mut telling = Telling::new(self.shared, &mut reader, |reader: &Session<C, Only<'_, C, D>>| {
                let only = reader.dialog();
                reader.identity().filter(|_| !only.is_other).map(|_| progress(only.dialog))
            });
            self.near.talk(&mut telling).await?;
            if reader.identity().is_some() && !reader.dialog().is_other {
                until = None;
            }
            match reader.result() {
                Some(Ok(())) => return Ok(Ok(())),
                Some(Err(Trouble::OtherKind)) => return Ok(Err(Trouble::OtherKind)),
                None | Some(Err(Trouble::Gone | Trouble::OtherCard)) => {
                    let now = self.clock.now();
                    // One that never came has all the time in the world.
                    if card.is_some() && now >= *until.get_or_insert(now + PATIENCE) {
                        return Ok(Err(Trouble::Gone));
                    }
                }
                Some(Err(trouble)) => {
                    tries += 1;
                    if tries == TRIES {
                        return Ok(Err(trouble));
                    }
                }
            }
            self.clock.sleep(PAUSE).await;
        }
    }

    pub async fn write(&mut self, dump: &mut Dump) -> Result<Ending, NearFault> {
        let (result, is_whole) = match dump {
            Dump::Ultralight(card) => {
                let secret = card.password().map(|(password, _)| Secret::Password(password));
                let pages = card.total().into();
                let mut writing = oxiflipper_ultralight::Writing::new(card, secret);
                let result =
                    self.insist::<a::Choosing, _>(&mut writing, |writing| (writing.at().into(), pages)).await?;
                let is_whole = writing.stayed().next().is_none();
                (result, is_whole)
            }
            Dump::Type4 { rest, memory } => {
                let tag = Tag::with(memory, rest.clone());
                let total = u32::from(tag.length()).max(1);
                // It makes no room on a card that has none, because nobody could take that away again.
                let mut writing = Asking::new(oxiflipper_type4::Writing::new(tag.message(), false));
                let written =
                    |writing: &Asking<oxiflipper_type4::Writing<'_>>| (writing.talk().written().into(), total);
                let result = self.insist::<a::Choosing, _>(&mut writing, written).await?;
                match writing.talk().stop() {
                    Some(oxiflipper_type4::Stop::NoApplication) => (Err(Trouble::OtherKind), false),
                    stop => (result, stop.is_none()),
                }
            }
            Dump::V { card, .. } => {
                let blocks = card.kept().into();
                let mut writing = oxiflipper_iso15693::Writing::new(card);
                let result = self
                    .insist::<oxiflipper_iso15693::Choosing, _>(&mut writing, |writing| (writing.at().into(), blocks))
                    .await?;
                (result, writing.outcome().failed == 0)
            }
            Dump::Felica(card) => {
                let mut writing = oxiflipper_felica::Writing::new(card, None);
                let written = |writing: &oxiflipper_felica::Writing<'_>| {
                    let outcome = writing.outcome();
                    (u32::from(outcome.written) + u32::from(outcome.same) + u32::from(outcome.failed), 14)
                };
                let result = self.insist::<oxiflipper_felica::Choosing, _>(&mut writing, written).await?;
                (result, writing.outcome().failed == 0)
            }
            Dump::St25tb(memory) => {
                let model = memory.model;
                // The others only go down, or can be written once.
                let is_free = |place: &Place| matches!(place, Place::Block(block) if model.use_of(*block) == Use::Free);
                let mut writing = oxiflipper_st25tb::Writing::new(memory.clone(), model.places().filter(is_free));
                let all = writing.left().count() as u32;
                let written =
                    |writing: &oxiflipper_st25tb::Writing| (all - (writing.left().count() as u32).min(all), all);
                let result = self.insist::<oxiflipper_st25tb::Choosing, _>(&mut writing, written).await?;
                (result, writing.refused().next().is_none())
            }
            _ => (Err(Trouble::OtherKind), false),
        };
        self.shared.forget_progress();
        Ok(match result {
            Ok(()) if is_whole => Ending::Whole,
            // The card said no to a part of it.
            Ok(()) => Ending::Refused(Refusal::Card(Trouble::Silent)),
            Err(trouble) => Ending::Refused(Refusal::Card(trouble)),
        })
    }
}
