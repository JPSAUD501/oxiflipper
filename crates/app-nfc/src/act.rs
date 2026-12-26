// SPDX-License-Identifier: GPL-3.0-only

//! The device is a card. What it answers is worked out in an interrupt, and this only waits and keeps the file.

use core::sync::atomic::{AtomicU32, Ordering};

use embassy_futures::select::{Either, select};
use oxiflipper_calls::{NfcNews, Wave};
use oxiflipper_desfire::NumberOnly;
use oxiflipper_kit::{
    CardId, Role,
    nfc::{
        Card, Cycles, Frame, Front, Reply, a,
        blocks::{Answering, Application, Ats, CardA, Message, Work},
    },
};
use oxiflipper_ports::{Clock, Near, NearFault, Permit};
use oxiflipper_slix::{Model as SlixModel, Nxp};
use oxiflipper_type4::{Rest, Tag};
use oxiflipper_ultralight::{Emulated, Model};

use crate::{dump::Dump, shared::Shared};

/// Of the field that every reader has.
const HERTZ: u32 = 13_560_000;

/// How often somebody looks whether a reader is done, in milliseconds.
const TICK: u64 = 250;
/// After a reader was quiet for so long, what it wrote is kept.
const QUIET: u64 = 1_000;

/// A reader is asked to wait again and again until the app has its answer, and this is when it is asked. Each time takes
/// so long that nothing else notices it, and stays well under the 77 ms that the card says it needs.
const AGAIN: Cycles = Cycles::millis(20);
/// About 5 seconds of that. An app that is slower than its readers has no answer.
const MOST_WAITS: u16 = 250;

/// What says that a key began it. The desk lets nothing get here without one, and this is made nowhere else.
struct ByKey;

impl Permit for ByKey {}

/// Tells the app when a reader comes, chooses the card and leaves.
struct Seen<'a> {
    shared: &'a Shared,
    is_there: bool,
    is_chosen: bool,
}

impl<'a> Seen<'a> {
    const fn new(shared: &'a Shared) -> Self {
        Self { shared, is_there: false, is_chosen: false }
    }

    fn come(&mut self) {
        if !self.is_there {
            self.is_there = true;
            self.shared.tell(NfcNews::Field(Some(HERTZ)));
        }
    }

    fn chosen(&mut self) {
        self.come();
        if !self.is_chosen {
            self.is_chosen = true;
            self.shared.tell(NfcNews::Chosen);
        }
    }

    fn leave(&mut self) {
        self.is_chosen = false;
        if self.is_there {
            self.is_there = false;
            self.shared.tell(NfcNews::Field(None));
        }
    }
}

/// A card that knows all of its answers.
struct Watched<'a> {
    card: &'a mut (dyn Card + Send),
    seen: Seen<'a>,
    front: Front,
    /// How often a reader said something.
    heard: &'a AtomicU32,
}

/// Whether this is still the search for a card, and not something for the one that was found.
fn is_search(front: &Front, frame: &Frame) -> bool {
    match (front, frame.bytes()) {
        (Front::A(_), [0x93 | 0x95 | 0x97, ..] | [0x50, 0x00, ..]) => true,
        (Front::A(_), _) => frame.bits() == 7,
        (Front::F { .. }, bytes) => matches!(bytes, [_, 0x00, ..]),
        // The flag of an inventory.
        (Front::V, bytes) => bytes.first().is_none_or(|flags| flags & 0x04 != 0),
    }
}

/// Whether a card asks its reader for more time with this.
fn asks_for_time(frame: &Frame) -> bool {
    matches!(frame.bytes(), [first, ..] if first & !0x08 == 0xF2)
}

impl Card for Watched<'_> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        self.heard.fetch_add(1, Ordering::Relaxed);
        self.seen.come();
        if !is_search(&self.front, frame) {
            self.seen.chosen();
        }
        match self.card.heard(frame) {
            Reply::Send { frame, after, is_last } if matches!(self.front, Front::A(_)) && asks_for_time(frame) => {
                Reply::Send { frame, after: after.max(AGAIN), is_last }
            }
            reply => reply,
        }
    }

    fn chosen(&mut self) {
        self.seen.chosen();
        self.card.chosen();
    }

    fn stir(&mut self, random: u64) {
        self.card.stir(random);
    }

    fn field_lost(&mut self) {
        self.seen.leave();
        self.card.field_lost();
    }
}

/// The card of [`Role::Frames`]. The app may prepare an answer at any moment, so the answers are with what both share.
struct Frames<'a> {
    seen: Seen<'a>,
    answer: Frame,
}

impl Card for Frames<'_> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        self.seen.come();
        let shared = self.seen.shared;
        let heard = shared.hear(frame, &mut self.answer);
        if heard.was_chosen {
            self.seen.chosen();
            // A frame that is cut never gets here, and one that nobody has room for is lost.
            if let Some(wave) = Wave::new(frame) {
                shared.tell(NfcNews::Frame(wave));
            }
        } else if heard.is_chosen {
            self.seen.chosen();
        }
        heard.reply.with(&self.answer)
    }

    fn chosen(&mut self) {
        self.seen.shared.with_frames(Card::chosen);
        self.seen.chosen();
    }

    fn field_lost(&mut self) {
        self.seen.shared.with_frames(Card::field_lost);
        self.seen.leave();
    }
}

/// The app has the answers, and thinks while the reader waits.
struct Program<'a> {
    shared: &'a Shared,
    waits: u16,
}

impl Application for Program<'_> {
    fn chosen(&mut self) {
        self.waits = 0;
    }

    fn command(&mut self, command: &[u8], _: &mut Message) -> Work {
        self.waits = 0;
        if self.shared.ask(command) { Work::Later(1) } else { Work::Silence }
    }

    fn resume(&mut self, answer: &mut Message) -> Work {
        if self.shared.take_answer(answer) {
            return Work::Done;
        }
        self.waits += 1;
        if self.waits < MOST_WAITS { Work::Later(1) } else { Work::Silence }
    }
}

/// Puts what a reader changed of a tag back beside its memory, however the time as a card ends.
struct Back<'a> {
    tag: Tag<'a>,
    rest: &'a mut Rest,
}

impl Drop for Back<'_> {
    fn drop(&mut self) {
        *self.rest = self.tag.rest();
    }
}

/// How a time as a card ended by itself.
pub(crate) enum End {
    /// A reader said something, and then nothing more.
    Quiet,
    Fault(NearFault),
}

pub(crate) struct Acts<'a, N> {
    pub near: &'a mut N,
    pub shared: &'a Shared,
    pub clock: &'a dyn Clock,
}

impl<N: Near> Acts<'_, N> {
    async fn act(&mut self, front: Front, card: &mut (dyn Card + Send)) -> End {
        let heard = AtomicU32::new(0);
        let mut card = Watched { card, seen: Seen::new(self.shared), front, heard: &heard };
        let clock = self.clock;
        let quiet = async {
            let (mut before, mut since) = (0, clock.now());
            loop {
                clock.sleep(TICK).await;
                let now = heard.load(Ordering::Relaxed);
                if now != before {
                    (before, since) = (now, clock.now());
                } else if now != 0 && clock.now() - since >= QUIET {
                    return;
                }
            }
        };
        match select(self.near.act(&ByKey, &front, &mut card), quiet).await {
            Either::First(fault) => End::Fault(fault),
            Either::Second(()) => End::Quiet,
        }
    }

    /// The device is the card in the memory, until a reader was quiet for a while. What it changed is there then.
    pub async fn be(&mut self, dump: &mut Dump, seed: u64) -> End {
        match dump {
            Dump::A(card) => {
                let mut chip = a::Chip::new(*card, ());
                self.act(Front::A(*card), &mut chip).await
            }
            Dump::Blocks(CardA { identity, ats }) | Dump::Desfire { card: CardA { identity, ats }, .. } => {
                self.be_number(*identity, ats.clone()).await
            }
            Dump::Type4 { rest, .. } if rest.container.is_none() => {
                self.be_number(rest.identity, rest.ats.clone()).await
            }
            Dump::Type4 { rest, memory } => {
                let (identity, ats) = (rest.identity, rest.ats.clone());
                let mut back = Back { tag: Tag::with(memory, rest.clone()), rest };
                let application = oxiflipper_type4::Emulated::new(&mut back.tag);
                let mut chip = a::Chip::new(identity, Answering::new(ats, application));
                self.act(Front::A(identity), &mut chip).await
            }
            Dump::Ultralight(card) => {
                let front = Front::A(card.identity);
                let mut chip = a::Chip::new(card.identity, Emulated::new(card, seed));
                self.act(front, &mut chip).await
            }
            Dump::Felica(card) => {
                let identity = card.identity;
                let mut chip = oxiflipper_felica::Chip::new(card, seed as u32);
                let system = chip.system().unwrap_or(0xFFFF).to_be_bytes();
                let front = Front::F { system, number: identity.idm, abilities: identity.pmm };
                self.act(front, &mut chip).await
            }
            Dump::V { card, slix } => match (SlixModel::of(card.uid), slix) {
                (Some(model), Some(slix)) => {
                    let mut chip = oxiflipper_slix::Chip::with(card, Nxp::new(model, slix, seed as u32));
                    self.act(Front::V, &mut chip).await
                }
                _ => self.act(Front::V, &mut oxiflipper_iso15693::Chip::new(card)).await,
            },
            // Nothing here lets it get so far with one of these.
            Dump::Nothing | Dump::B(_) | Dump::BlocksB(_) | Dump::St25tb(_) | Dump::Bank { .. } => End::Quiet,
        }
    }

    async fn be_number(&mut self, identity: a::Identity, ats: Ats) -> End {
        let mut chip = a::Chip::new(identity, Answering::new(ats, NumberOnly::default()));
        self.act(Front::A(identity), &mut chip).await
    }

    /// The app is the program on this card.
    pub async fn be_program(&mut self, identity: a::Identity, history: &[u8]) -> NearFault {
        loop {
            let program = Program { shared: self.shared, waits: 0 };
            let mut chip = a::Chip::new(identity, Answering::new(introduction(history), program));
            if let End::Fault(fault) = self.act(Front::A(identity), &mut chip).await {
                return fault;
            }
        }
    }

    /// Its answers are with what the app and this share.
    pub async fn be_frames(&mut self, front: &Front) -> NearFault {
        let mut card = Frames { seen: Seen::new(self.shared), answer: Frame::new() };
        self.near.act(&ByKey, front, &mut card).await
    }
}

/// Whether the device can be this card.
pub(crate) const fn can_be(dump: &Dump) -> bool {
    !matches!(dump, Dump::Nothing | Dump::B(_) | Dump::BlocksB(_) | Dump::St25tb(_) | Dump::Bank { .. })
}

/// Frames of 256 bytes, no other bit rate, 77 ms for an answer, and it takes numbers: as a new Type 4 Tag of NXP.
fn introduction(history: &[u8]) -> Ats {
    let mut bytes = oxiflipper_nfc::Bytes::<{ Ats::LONGEST }>::new();
    bytes.extend(&[5 + history.len() as u8, 0x78, 0x80, 0x81, 0x02]);
    bytes.extend(history);
    Ats::new(&bytes).unwrap_or_default()
}

/// The smallest tag that has room for this, with its user memory closed for good. None is that no tag has, or that none has
/// such a number.
pub(crate) fn ntag(id: CardId, bytes: &[u8]) -> Option<Dump> {
    let uid = a::Uid::Seven(id.as_slice().try_into().ok()?);
    let (model, late, settings) = [(Model::Ntag213, 40, 41), (Model::Ntag215, 130, 131), (Model::Ntag216, 226, 227)]
        .into_iter()
        .find(|(model, ..)| {
            let [pages, _] = model.user_pages();
            bytes.len() <= pages.len() * 4
        })?;
    debug_assert!(bytes.len() <= Role::LONGEST_MEMORY);
    let mut card = oxiflipper_ultralight::Card::new();
    card.renew(model, false, [0; 6]);
    card.set_uid(uid);
    // All that the app does not say is zeros, not the empty message of a new tag.
    let [pages, _] = model.user_pages();
    let mut chunks = bytes.chunks(4);
    for at in pages {
        let mut page = [0; 4];
        let chunk = chunks.next().unwrap_or_default();
        page[..chunk.len()].copy_from_slice(chunk);
        card.set(at, page);
    }
    // The locks of all pages, and those of the locks themselves. Then no reader can write to it, and it says so.
    let [check, inside, ..] = card.page(2)?;
    card.set(2, [check, inside, 0xFF, 0xFF]);
    let [magic, version, size, _] = card.page(3)?;
    card.set(3, [magic, version, size, 0x0F]);
    let [.., last] = card.page(late)?;
    card.set(late, [0xFF, 0xFF, 0xFF, last]);
    // The same for the settings, or a password would close it.
    let [access, more @ ..] = card.page(settings + 1)?;
    let [a, b, c] = more;
    card.set(settings + 1, [access | 0x40, a, b, c]);
    Some(Dump::Ultralight(card))
}
