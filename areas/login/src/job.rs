// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want done, over the ports. Whoever has the drivers runs it, and it knows none of them.

mod old_key;

use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text};
use oxiflipper_ports::{Asking, CableLost, Clock, Files, Folder, KeyCable, Path, Permit, Plugged, Stop};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, Stamp};
use oxiflipper_u2f::{
    self as u2f, Chip, ChipFault, File, Hid, News, Opened, PATIENCE, Packet, Question, Received, Reply, Site, Start,
    Token, Trouble,
};
use oxiflipper_ui::card_code;

use crate::work::{Broken, Certificate, Found};

/// After a no, for how long a site has to be quiet before it may ask again, in milliseconds.
const QUIET: u64 = 5000;
/// How often it looks whether the card is still there. A starting point.
const STILL_THERE: u64 = 2000;

/// How long a computer that is there may take to find the key, in milliseconds. Before that, nobody is told to plug in a
/// cable that is in. A starting point: on the device it is most of a second.
const FINDS_IT: u64 = 2500;

/// The chip, for the one thing that is done once in the life of a device.
pub trait KeyChip: Chip {
    /// Sees to it that [`Slot::Own`](oxiflipper_u2f::Slot::Own) has a key: puts one there, made at random and for good,
    /// when it is empty. It never changes one that is there.
    fn fill_own(&mut self, permit: &impl Permit) -> impl Future<Output = Result<(), ChipFault>>;
}

/// What [`serve`] needs of the device.
pub struct Parts<'p, C> {
    pub cable: &'p mut dyn KeyCable,
    pub files: Files<'p>,
    pub chip: &'p mut C,
    pub clock: &'p dyn Clock,
    /// It has room for the longest message, so it is not a part of any stack.
    pub hid: &'p mut Hid,
    pub asking: &'p Asking,
}

/// Does [`Work::Serve`](crate::Work::Serve).
pub async fn serve<C: Chip>(parts: Parts<'_, C>, insists: bool, stop: &Stop, tell: &Tell<'_, Found>) {
    let asking = parts.asking;
    // A signature that is stopped halfway leaves a counter that is too high by one, and that harms nobody.
    let _ = stop.race(|| go_on(parts, insists, tell)).await;
    asking.close();
}

/// Does [`Work::Make`](crate::Work::Make). It does not stop halfway: what it writes takes a moment, and then the key is
/// there or it is not. `room` is for a certificate: see [`Hid::room`].
pub async fn make(
    files: Files<'_>,
    chip: &mut impl KeyChip,
    clock: &dyn Clock,
    room: &mut [u8],
    instead: bool,
    permit: &impl Permit,
    tell: &Tell<'_, Found>,
) {
    if chip.fill_own(permit).await.is_err() {
        return tell.fact(Found::Broken(Broken::Chip)).await;
    }
    let start = if instead { Start::NewKey } else { Start::AsItIs };
    let mut card = OnCard(files);
    if let Err(error) = card.bring_old_key().await {
        return tell.fact(of(Trouble::Card(error))).await;
    }
    if let Err(trouble) = Token::open(&mut card, chip, start, seconds(clock.date()), room).await {
        tell.fact(of(trouble)).await;
    }
}

async fn go_on<C: Chip>(parts: Parts<'_, C>, insists: bool, tell: &Tell<'_, Found>) {
    let Parts { cable, files, chip, clock, hid, asking } = parts;
    let mut card = OnCard(files);
    if !insists && let Some(user) = cable.user() {
        return tell.fact(Found::Taken(user)).await;
    }
    loop {
        let trouble = match open(&mut card, chip, clock, hid.room()).await {
            Err(trouble) => trouble,
            Ok((token, certificate)) => {
                let mut channel = [0; 4];
                if let Err(fault) = chip.random(&mut channel).await {
                    return tell.fact(of(Trouble::Chip(fault))).await;
                }
                hid.restart(u32::from_le_bytes(channel));
                let cable = match Plugged::new(cable, insists) {
                    Err(user) => return tell.fact(Found::Taken(user)).await,
                    Ok(cable) => cable,
                };
                let talk =
                    Talk { cable, card: &mut card, chip: &mut *chip, clock, hid: &mut *hid, asking, tell, token };
                match talk.go_on(certificate).await {
                    // The one that is in now has its own key.
                    Over::Trouble(Trouble::OtherCard) => continue,
                    Over::Trouble(trouble) => of(trouble),
                    Over::Lost(CableLost::Taken(user)) => Found::Taken(user),
                    Over::Lost(CableLost::NoRoom) => Found::Broken(Broken::Chip),
                }
            }
        };
        return tell.fact(trouble).await;
    }
}

/// Opens the key that is there, and makes none.
async fn open(
    card: &mut OnCard<'_>,
    chip: &mut impl Chip,
    clock: &dyn Clock,
    room: &mut [u8],
) -> Result<(Token, Certificate), Found> {
    card.bring_old_key().await.map_err(|error| of(Trouble::Card(error)))?;
    match u2f::Card::read(card, File::Key, &mut []).await {
        Err(error) => return Err(of(Trouble::Card(error))),
        Ok(None) => return Err(Found::NoKey),
        Ok(Some(_)) => {}
    }
    let opened = Token::open(card, chip, Start::AsItIs, seconds(clock.date()), room).await;
    let Opened { token, certificate, .. } = opened.map_err(of)?;
    let certificate = match certificate {
        u2f::Certificate::Own => Certificate::Own,
        u2f::Certificate::Broken(_) => Certificate::Broken,
        u2f::Certificate::Card => match u2f::about(room) {
            Some(about) => Certificate::Card { name: Text::of(about.name), until: Some(about.until) },
            None => Certificate::Card { name: Text::of("cert.der"), until: None },
        },
    };
    Ok((token, certificate))
}

/// All that a key does while it is plugged in.
struct Talk<'t, 'p, C> {
    cable: Plugged<'t>,
    card: &'t mut OnCard<'p>,
    chip: &'t mut C,
    clock: &'t dyn Clock,
    hid: &'t mut Hid,
    asking: &'t Asking,
    tell: &'t Tell<'t, Found>,
    token: Token,
}

/// Why it does not go on.
enum Over {
    Trouble(Trouble<Error>),
    Lost(CableLost),
}

/// What can happen while it waits.
enum Event {
    Lost(CableLost),
    /// A computer came or went away.
    Change,
    Packet(Packet),
    Answer(bool),
    Time,
}

/// How far the person is with what a site wants.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asked {
    Nothing,
    /// They see it.
    Waits(Question),
    /// They said yes. The program has to come and get the answer until then.
    Agreed {
        until: u64,
    },
}

impl<C: Chip> Talk<'_, '_, C> {
    /// Goes on until something is wrong, and gives what.
    async fn go_on(mut self, certificate: Certificate) -> Over {
        let mut is_here = self.cable.has_cable()
            && self.clock.within(FINDS_IT, || poll_fn(|cx| self.cable.poll_change(cx, false))).await.is_some();
        self.tell.fact(Found::Open { logins: self.token.count(), certificate, is_here }).await;
        let mut asked = Asked::Nothing;
        let mut refused: Option<(Site, u64)> = None;
        let mut looks_at = self.clock.now() + STILL_THERE;
        loop {
            let until = match asked {
                Asked::Nothing => None,
                Asked::Waits(_) => self.token.question_ends(self.clock.now()),
                Asked::Agreed { until } => Some(until),
            };
            let wakes_at = [self.hid.wakes_at(), until, is_here.then_some(looks_at)].into_iter().flatten().min();
            let event = poll_fn(|cx| self.poll(cx, is_here, wakes_at)).await;

            // What is over is said before something new takes its place.
            let now = self.clock.now();
            let is_over = match asked {
                Asked::Nothing => false,
                Asked::Waits(_) => self.token.question(now).is_none(),
                Asked::Agreed { until } => now >= until,
            };
            if is_over {
                asked = Asked::Nothing;
                self.asking.close();
                self.tell.fact(Found::Expired).await;
            }

            match event {
                Event::Lost(why) => return Over::Lost(why),
                Event::Change => {
                    is_here = !is_here;
                    if !is_here {
                        asked = Asked::Nothing;
                        self.asking.close();
                        self.token.forget();
                    }
                    self.tell.fact(Found::Here(is_here)).await;
                }
                Event::Answer(is_yes) => {
                    let Asked::Waits(question) = asked else { continue };
                    self.token.reply(question, if is_yes { Reply::Agree } else { Reply::Refuse }, now);
                    if is_yes {
                        asked = Asked::Agreed { until: now + PATIENCE };
                    } else {
                        (asked, refused) = (Asked::Nothing, Some((question.site, now + QUIET)));
                    }
                }
                Event::Packet(packet) => match self.answer(&packet, now).await {
                    Err(trouble) => return Over::Trouble(trouble),
                    Ok(Heard::Nothing) => {}
                    Ok(Heard::Message { is_done }) => {
                        if is_done {
                            asked = Asked::Nothing;
                        }
                        let now = self.clock.now();
                        refused = refused.filter(|(_, until)| now < *until);
                        if let Some((_, until)) = &mut refused {
                            // Which site a program asks for is not known here, so all of them keep the quiet.
                            *until = now + QUIET;
                        }
                        let Some(question) = self.token.question(now) else { continue };
                        if refused.is_some_and(|(site, _)| site == question.site) {
                            self.token.reply(question, Reply::Refuse, now);
                        } else if asked != Asked::Waits(question) {
                            asked = Asked::Waits(question);
                            self.asking.ask();
                            self.tell.fact(Found::Asks(question)).await;
                        }
                    }
                },
                Event::Time => {
                    if let Some(late) = self.hid.tick(now) {
                        let _ = self.cable.send([late]).await;
                    }
                    if now >= looks_at {
                        looks_at = now + STILL_THERE;
                        if !self.card.is_there().await {
                            return Over::Trouble(Trouble::Card(Error::Gone));
                        }
                    }
                }
            }
        }
    }

    fn poll(&mut self, cx: &mut Context<'_>, is_here: bool, wakes_at: Option<u64>) -> Poll<Event> {
        if let Poll::Ready(why) = self.cable.poll_lost(cx) {
            return Poll::Ready(Event::Lost(why));
        }
        if self.cable.poll_change(cx, is_here).is_ready() {
            return Poll::Ready(Event::Change);
        }
        // Those that are there already were in time, whatever the clock says.
        if let Poll::Ready(packet) = self.cable.poll_read(cx) {
            return Poll::Ready(Event::Packet(packet));
        }
        if let Poll::Ready(is_yes) = self.asking.poll_answer(cx) {
            return Poll::Ready(Event::Answer(is_yes));
        }
        match wakes_at {
            Some(moment) => self.clock.poll_until(cx, moment).map(|()| Event::Time),
            None => Poll::Pending,
        }
    }

    /// Answers a packet, and tells the person what they should know of it. A computer that went away meanwhile is what
    /// happens next.
    async fn answer(&mut self, packet: &Packet, now: u64) -> Result<Heard, Trouble<Error>> {
        let message = match self.hid.receive(packet, now) {
            Received::Nothing => return Ok(Heard::Nothing),
            Received::Answer(packets) => {
                let _ = self.cable.send(packets).await;
                return Ok(Heard::Nothing);
            }
            Received::Wink(packets) => {
                let _ = self.cable.send(packets).await;
                self.tell.fact(Found::Called).await;
                return Ok(Heard::Nothing);
            }
            Received::Message(message) => message,
        };
        let answer = self.token.answer(self.card, self.chip, message.room, message.length, now).await;
        let is_sent = self.cable.send(message.answer(answer.length)).await.is_ok();
        let logins = self.token.count();
        match answer.news {
            Some(News::Trouble(trouble)) => return Err(trouble),
            Some(News::SignedAlone(site)) => self.tell.fact(Found::SignedAlone { site, logins }).await,
            Some(News::Done(question)) if is_sent => {
                self.tell.fact(Found::Done { question, logins }).await;
                return Ok(Heard::Message { is_done: true });
            }
            Some(News::Done(_)) | None => {}
        }
        Ok(Heard::Message { is_done: false })
    }
}

/// What a packet was.
enum Heard {
    Nothing,
    Message {
        /// The program got what the person allowed.
        is_done: bool,
    },
}

fn of(trouble: Trouble<Error>) -> Found {
    Found::Broken(match trouble {
        Trouble::Card(error) => return Found::Card(of_card(error)),
        // The card says that this key was closed here, and this chip never closed anything.
        Trouble::OtherDevice | Trouble::Chip(ChipFault::NoKey(_)) => Broken::OtherDevice,
        Trouble::Chip(ChipFault::Failed) => Broken::Chip,
        Trouble::File(..) | Trouble::OtherCard => Broken::Damaged,
        Trouble::CounterIsFull => Broken::UsedUp,
    })
}

/// What this saves is in one file with one name, so nothing but a card that takes no writes is in its way.
const fn of_card(error: Error) -> ProblemCode {
    match error {
        Error::Protected | Error::Locked => ProblemCode::CardLocked,
        _ => match card_code(error) {
            code @ (ProblemCode::NoCard | ProblemCode::Full | ProblemCode::FolderFull | ProblemCode::InTheWay) => code,
            _ => ProblemCode::CardUnreadable,
        },
    }
}

/// In seconds since 1970, for a date that the calendar has.
fn seconds(date: Stamp) -> u32 {
    // The year begins in March here, so that its last day is the one that is not always there.
    let (year, month) = (u32::from(date.year), u32::from(date.month));
    let (year, month) = if month > 2 { (year, month - 3) } else { (year.saturating_sub(1), month + 9) };
    let days = 365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + u32::from(date.day);
    /// The 1st of January of 1970, counted in the same way.
    const START: u32 = 719_469;
    let hours = 24 * days.saturating_sub(START) + u32::from(date.hour);
    60 * (60 * hours + u32::from(date.minute)) + u32::from(date.second)
}

/// The files of the key, as `protocols/u2f` asks for them.
struct OnCard<'p>(Files<'p>);

impl OnCard<'_> {
    const FOLDER: Folder = Folder::new("u2f");

    fn path(file: File) -> Result<Path<'static>, Error> {
        Self::FOLDER.path(file.path().strip_prefix("/ext/u2f/").unwrap_or_default())
    }

    async fn is_there(&mut self) -> bool {
        let Ok(path) = Self::path(File::Key) else { return false };
        !matches!(self.0.stat(path).await, Err(Error::Gone))
    }
}

impl u2f::Card for OnCard<'_> {
    type Fault = Error;

    async fn read(&mut self, file: File, into: &mut [u8]) -> Result<Option<usize>, Error> {
        let mut file = match self.0.open(Self::path(file)?).await {
            Ok(file) => file,
            Err(Error::NotFound) => return Ok(None),
            Err(error) => return Err(error),
        };
        self.0.read(&mut file, 0, into).await?;
        Ok(Some(file.size() as usize))
    }

    async fn save(&mut self, file: File, text: &[u8]) -> Result<(), Error> {
        let mut saving = self.0.save(Self::path(file)?).await?;
        saving.write(text).await?;
        saving.finish().await
    }

    async fn set_aside(&mut self, file: File) -> Result<(), Error> {
        let path = Self::path(file)?;
        for number in 1..100 {
            let name = match number {
                1 => Line::from_format(format_args!("{}.old", path.rest())),
                _ => Line::from_format(format_args!("{}.old{number}", path.rest())),
            };
            match self.0.rename(path, Self::FOLDER.path(name.as_str())?).await {
                Err(Error::Exists) => {}
                Err(Error::NotFound) => return Ok(()),
                result => return result,
            }
        }
        Err(Error::Exists)
    }
}
