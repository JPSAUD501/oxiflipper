// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::num::NonZeroU32;

use oxiflipper_files::Place;
use oxiflipper_ports::codes::{
    BinRaw, Cipher, Code, Codes, Extra, Key, Player, Press, Protocol, Radio as Tuned, Recording as Tape, Refused,
    Saying, Secret, Signal, Step,
};
use oxiflipper_ports::{Antenna, Copies, Files, Limits, Permit, Radio, Sender, Stop, Tuning, Unsent};
use oxiflipper_signal::{Carrier, Encoder, Pulse, Repeat, Source};
use oxiflipper_stays::Stays;
use oxiflipper_storage::File;

use crate::{Trouble, place, read, secret, update};

/// The most that one press sends the same.
const LONGEST_PRESS: u32 = 200;

/// Which button of the remote.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Which {
    /// The one that this key of the device stands for.
    Key(Key),
    /// The one with this code.
    Button(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum How {
    /// For as long as the key is down, and at least one whole signal. A recording begins again until then, and it ends
    /// where it is unless its work becomes one with [`How::Times`]: it can be long, and nobody would see it go on.
    Held,
    Times(u32),
}

/// How it goes out.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Sending {
    pub which: Which,
    pub how: How,
    /// What the old remote of the person said. The remote has it from now on, in its file too, or its receiver would not
    /// know it for one of its own.
    pub seed: Option<NonZeroU32>,
    /// How far a rolling counter goes with it.
    pub moves: Step,
    pub limits: Limits,
    pub antenna: Antenna,
    pub copies: Copies,
}

/// What goes out.
pub enum What<'w> {
    /// A file, by its whole path. The counter of a remote goes on in it.
    File(&'w str),
    /// A code that is in no file.
    Code(Tuned, Code),
    /// The carrier with nothing in it, until it is stopped.
    Wave(Tuned),
}

/// What the device lends for it.
pub struct Tools<'t, 'f> {
    pub files: &'t mut Files<'f>,
    pub radio: &'t mut dyn Radio,
    /// Reads the keys of the makers, which are on the card and only open with a key of the chip.
    pub cipher: &'t mut dyn Cipher,
    /// How each protocol says it.
    pub codes: &'t mut dyn Codes,
}

/// It was on the air, or is out of it again.
pub struct Ended {
    /// How often a whole one went out.
    pub times: u32,
    /// Whether it went out as somebody asked. To be stopped is that too.
    pub end: Result<(), Trouble>,
}

/// In how many ways the counter of this kind can move. The number of a way in a file is less than that, and those are of
/// upstream (Read, `lib/subghz/protocols`).
pub const fn ways_to_count(protocol: Protocol) -> usize {
    match protocol {
        Protocol::NiceFlorS | Protocol::AlutechAt4n => 3,
        Protocol::CameAtomo => 4,
        Protocol::KeeLoq => 7,
        _ => 1,
    }
}

/// Whether the counter of this kind can move in the way that has this number.
pub const fn has_mode(protocol: Protocol, mode: u32) -> bool {
    (mode as usize) < ways_to_count(protocol)
}

/// Whether a file that says this may be sent. A kind that has only the usual way never reads what its file says of it.
pub const fn can_count(protocol: Protocol, mode: u32) -> bool {
    ways_to_count(protocol) == 1 || has_mode(protocol, mode)
}

/// The same remote for a receiver whose remotes have this seed.
pub fn with_seed(codes: &dyn Codes, code: &Code, seed: NonZeroU32, secret: &Secret) -> Result<Code, Refused> {
    // Its counter goes on from where it is, and only its own seed says where that is.
    let remote = codes.remote(code, secret).filter(|remote| remote.counter.is_some()).ok_or(Refused::NoSeed)?;
    codes.with_remote(&code.with(Extra::Seed(Some(seed.get()))), &remote, secret)
}

/// A recording on the card, which says how far it was read.
pub struct OnCard<'f, 'p> {
    pub files: &'f mut Files<'p>,
    pub file: &'f mut File,
    pub at: u64,
    /// So much of it, of so much in all.
    pub progress: &'f dyn Fn(u32, u32),
}

impl Tape for OnCard<'_, '_> {
    type Error = Trouble;

    async fn read(&mut self, out: &mut [u8]) -> Result<usize, Trouble> {
        (self.progress)(self.at as u32, self.file.size() as u32);
        let count = self.files.read(self.file, self.at, out).await?;
        self.at += count as u64;
        Ok(count)
    }
}

/// The carrier with nothing in it, until it is stopped.
struct Wave;

impl Source for Wave {
    type Error = Trouble;

    async fn fill(&mut self, out: &mut [Pulse]) -> Result<usize, Trouble> {
        out.fill(Pulse::high(1_000_000));
        Ok(out.len())
    }
}

/// A recording that goes out, and begins again right behind its end for as long as somebody wants more of it. When nobody
/// wants it any more, it ends where it is.
struct Rounds<'f, 'p, G> {
    player: Player<OnCard<'f, 'p>>,
    from: Place,
    stop: &'f Stop,
    /// Asked at the end of each one.
    goes_on: G,
    /// A file can have no pulse at all, and then once is enough.
    has_any: bool,
}

impl<G: FnMut() -> bool> Source for Rounds<'_, '_, G> {
    type Error = Trouble;

    async fn fill(&mut self, out: &mut [Pulse]) -> Result<usize, Trouble> {
        while self.stop.is_wanted() {
            let count = self.player.fill(out).await?;
            if count > 0 {
                self.has_any = true;
                return Ok(count);
            }
            if !(self.goes_on)() || !self.has_any {
                break;
            }
            self.player.go_to(self.from).at = self.from.offset.into();
        }
        Ok(0)
    }
}

/// What is ready to go out.
pub enum Out<'b> {
    /// The codes are ready to say it.
    Code,
    Bits(&'b BinRaw),
    Recording(File, Place),
}

/// How often it goes out, for as long as somebody holds the key or so many times.
pub struct Turns<'a> {
    sent: Cell<u32>,
    /// As many go out before anybody is asked.
    least: u32,
    how: Cell<How>,
    /// Another way to end it, when somebody chose one meanwhile.
    change: &'a dyn Fn() -> Option<How>,
    stop: &'a Stop,
}

impl<'a> Turns<'a> {
    pub const fn new(how: How, least: u32, change: &'a dyn Fn() -> Option<How>, stop: &'a Stop) -> Self {
        Self { sent: Cell::new(0), least, how: Cell::new(how), change, stop }
    }

    /// Asked when a whole one went out, and for the first time after the least that has to.
    pub fn goes_on(&self) -> bool {
        self.sent.set(self.sent.get().max(self.least - 1) + 1);
        if let Some(how) = (self.change)() {
            self.how.set(how);
        }
        match self.how.get() {
            How::Held => self.stop.is_wanted() && self.sent.get() < LONGEST_PRESS,
            How::Times(times) => self.sent.get() < times,
        }
    }

    fn ended(&self, end: Result<(), Unsent<Trouble>>, how: &Sending, tuned: &Tuned, radio: &mut dyn Radio) -> Ended {
        let end = match end {
            Ok(()) | Err(Unsent::Stopped) => Ok(()),
            Err(Unsent::Late) => Err(late(&tuning(how, tuned), how.limits, radio)),
            Err(Unsent::Source(trouble)) => Err(trouble),
        };
        Ended { times: self.sent.get(), end }
    }
}

fn tuning<'t>(how: &Sending, tuned: &'t Tuned) -> Tuning<'t> {
    let Sending { antenna: from, copies, .. } = *how;
    Tuning { hertz: tuned.frequency, registers: tuned.preset.registers().bytes(), from, is_isolated: false, copies }
}

/// Sends it, with all that this takes. None when somebody stopped it before its first pulse. `change` is asked for another
/// way to end it, and `progress` hears that nothing is in the way any more, and then how far a recording is.
#[allow(clippy::too_many_arguments, reason = "each comes from somebody else")]
pub async fn send(
    what: &What<'_>,
    how: &Sending,
    change: &dyn Fn() -> Option<How>,
    tools: Tools<'_, '_>,
    permit: Option<&impl Permit>,
    stop: &Stop,
    progress: &dyn Fn(u32, u32),
) -> Result<Option<Ended>, Trouble> {
    let path = match what {
        What::File(path) => *path,
        What::Code(tuned, code) => {
            return send_told(tuned, Some(*code), how, change, tools, permit, stop, progress).await;
        }
        What::Wave(tuned) => return send_told(tuned, None, how, change, tools, permit, stop, progress).await,
    };
    if permit.is_none() {
        return Err(Trouble::Unasked);
    }
    let Tools { files, radio, cipher, codes } = tools;
    let mut bits = BinRaw::EMPTY;
    let ready = stop.race(|| prepare(path, how, files, radio, cipher, codes, &mut bits)).await;
    let Ok(ready) = ready else { return Ok(None) };
    let (tuned, out, least) = ready?;
    let out = match out {
        Prepared::Code => Out::Code,
        Prepared::Bits => Out::Bits(&bits),
        Prepared::Recording(file, from) => Out::Recording(file, from),
    };
    let least = if how.how == How::Held && !matches!(out, Out::Recording(..)) { least } else { 1 };
    // Nothing is in the way any more, for whoever waits to know that it is being sent.
    progress(0, 1);
    let turns = Turns::new(how.how, least, change, stop);
    play(out, how, &tuned, &turns, Tools { files, radio, cipher, codes }, permit, progress).await.map(Some)
}

/// The same for a code that is in no file, or for nothing but the carrier. Whoever has only this does not bring what reads a
/// file.
#[allow(clippy::too_many_arguments, reason = "each comes from somebody else")]
pub async fn send_told(
    tuned: &Tuned,
    code: Option<Code>,
    how: &Sending,
    change: &dyn Fn() -> Option<How>,
    tools: Tools<'_, '_>,
    permit: Option<&impl Permit>,
    stop: &Stop,
    progress: &dyn Fn(u32, u32),
) -> Result<Option<Ended>, Trouble> {
    let permit = permit.ok_or(Trouble::Unasked)?;
    let Tools { files, radio, cipher, codes } = tools;
    let prepare = async || {
        ready(how, tuned, radio)?;
        if let Some(code) = code {
            press(how, code, 0, files, cipher, codes).await?;
        }
        Ok::<_, Trouble>(())
    };
    let Ok(prepared) = stop.race(prepare).await else { return Ok(None) };
    prepared?;
    progress(0, 1);
    let turns = Turns::new(how.how, 1, change, stop);
    let mut sender = Sender::new(radio.emitter(), permit, stop);
    let end = match code {
        Some(_) => say(&mut sender, tuned, codes, &turns).await,
        None => sender.play(carrier(tuned), &mut Wave).await,
    };
    Ok(Some(turns.ended(end, how, tuned, radio)))
}

async fn say(
    sender: &mut Sender<'_>,
    tuned: &Tuned,
    codes: &mut dyn Codes,
    turns: &Turns<'_>,
) -> Result<(), Unsent<Trouble>> {
    whole(sender, carrier(tuned), Saying(codes), turns.least, || turns.goes_on()).await
}

const fn carrier(tuned: &Tuned) -> Carrier {
    Carrier { frequency: tuned.frequency, duty: 1_000_000 }
}

/// What is [`ready`] goes out.
pub async fn play(
    out: Out<'_>,
    how: &Sending,
    tuned: &Tuned,
    turns: &Turns<'_>,
    tools: Tools<'_, '_>,
    permit: Option<&impl Permit>,
    progress: &dyn Fn(u32, u32),
) -> Result<Ended, Trouble> {
    let permit = permit.ok_or(Trouble::Unasked)?;
    let Tools { files, radio, codes, .. } = tools;
    let stop = turns.stop;
    let mut sender = Sender::new(radio.emitter(), permit, stop);
    let end = match out {
        Out::Code => say(&mut sender, tuned, codes, turns).await,
        Out::Bits(bits) => whole(&mut sender, carrier(tuned), bits.play(), turns.least, || turns.goes_on()).await,
        Out::Recording(mut file, from) => {
            let player = Player::new(OnCard { files, file: &mut file, at: from.offset.into(), progress }, from);
            let mut rounds = Rounds { player, from, stop, goes_on: || turns.goes_on(), has_any: false };
            sender.play(carrier(tuned), &mut rounds).await
        }
    };
    Ok(turns.ended(end, how, tuned, radio))
}

/// Why a signal ended too early. The time of a region that is up ends it as a slow card does, and so does a radio that
/// does not answer any more, which only says so when it is tuned again.
pub fn late(there: &Tuning<'_>, limits: Limits, radio: &mut dyn Radio) -> Trouble {
    if let Err(barred) = radio.may_send(there.hertz, limits) {
        return barred.into();
    }
    radio.tune(there).map_or_else(Trouble::from, |_| Trouble::Late)
}

pub async fn whole<E: Encoder>(
    sender: &mut Sender<'_>,
    carrier: Carrier,
    code: E,
    least: u32,
    goes_on: impl FnMut() -> bool,
) -> Result<(), Unsent<Trouble>> {
    let played = sender.play(carrier, &mut Repeat::new(code, least, goes_on)).await;
    played.map_err(|error| match error {
        Unsent::Stopped => Unsent::Stopped,
        Unsent::Late => Unsent::Late,
        Unsent::Source(never) => match never {},
    })
}

/// What [`prepare`] found. The bits are beside it.
enum Prepared {
    Code,
    Bits,
    Recording(File, Place),
}

/// Everything up to the first pulse, and how often one press sends it at least. The counter of a remote is in its file
/// before that one goes out, so that no empty battery leaves the file behind the receiver.
async fn prepare(
    path: &str,
    how: &Sending,
    files: &mut Files<'_>,
    radio: &mut dyn Radio,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    bits: &mut BinRaw,
) -> Result<(Tuned, Prepared, u32), Trouble> {
    let (saved, file) = read(files, codes, place(path)?, Some(bits)).await?;
    ready(how, &saved.radio, radio)?;
    let out = match saved.signal {
        Signal::BinRaw => Prepared::Bits,
        Signal::Raw(from) => Prepared::Recording(file, from),
        Signal::Code(code) => {
            if let Some(kept) = press(how, code, saved.mode, files, cipher, codes).await? {
                update(files, path, kept.update()).await?.finish().await?;
            }
            Prepared::Code
        }
    };
    Ok((saved.radio, out, saved.repeats.unwrap_or(1).clamp(1, LONGEST_PRESS)))
}

/// Asks the region whether it may be sent there, and has the radio go there.
pub fn ready(how: &Sending, tuned: &Tuned, radio: &mut dyn Radio) -> Result<(), Trouble> {
    radio.may_send(tuned.frequency, how.limits)?;
    radio.tune(&tuning(how, tuned))?;
    Ok(())
}

/// Makes the codes ready to say it, and gives the remote as it is after that when the press changes something in it.
pub async fn press(
    how: &Sending,
    code: Code,
    mode: u32,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
) -> Result<Option<Code>, Trouble> {
    if !can_count(code.protocol(), mode) {
        return Err(Trouble::Invalid);
    }
    let (saved, secret) = secret(files, cipher, codes, code).await;
    let code = match how.seed {
        Some(seed) => with_seed(codes, &saved, seed, &secret)?,
        None => saved,
    };
    let key = match how.which {
        Which::Key(key) => key,
        Which::Button(button) => [Key::Ok, Key::Up, Key::Down, Key::Left, Key::Right]
            .into_iter()
            .find(|key| codes.button(&code, *key, &secret) == Some(button))
            .ok_or(Refused::NoSuchButton)?,
    };
    let press = codes.press(&code, &Press { key, step: how.moves, mode }, &secret)?;
    Ok((press.kept != saved).then_some(press.kept))
}
