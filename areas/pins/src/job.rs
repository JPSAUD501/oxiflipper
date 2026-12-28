// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want done, over the ports. Whoever has the drivers runs it, and it knows none of them.

use core::cell::Cell;
use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::Poll;

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text, free_name};
use oxiflipper_ports::{
    AtDoor, BridgeNews, Bridging, Bus, Clock, DoorNews, DoorReader, Drives, Files, Folder, HeardByte, HeldPins,
    Modules, NoAnswer, Path, Permit, PinSet, Pins, Power, Saving, SerialBridge, SerialEar, SerialListening, Slot, Stop,
    Wires,
};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_storage::Error;
use oxiflipper_ui::{Both, Work as _, card_code};

use crate::{
    Held,
    chips::{self, ADDRESSES},
    door::{Code, Way},
    sfp::Module,
    work::{
        Broken, ChipPart, Connected, Does, Drive, Expansion, Few, Found, Keep, Lengths, Look, NoModule, Outgoing, Pin,
        Reading, Register, SerialLine, Supply, Taken, Talk, Until, Wave, Work,
    },
};

/// How often it looks at what nobody tells it of, in milliseconds. All of these are starting points.
const NEXT_LOOK: u64 = 250;
const NEXT_LEVEL: u64 = 100;
/// The numbers of the adapter do not change more often than a person can read them.
const NEXT_COUNT: u64 = 50;
/// Between the starts of two rounds over the wires.
const NEXT_ROUND: u64 = 1000;
/// How long a pin has to get to its level. What is longer than that is not a slow wire, but something that holds it.
const SETTLES: u64 = 10;
/// How long a card has to wake up once it has power again. SD needs a millisecond, and the voltage takes a while to rise.
const CARD_WAKES: u64 = 50;
/// 5 V that take longer than this are worth a word.
const POWER_COMES: u64 = 150;
/// A reader that says the same again in less than this still has the same card.
const SAME_CARD: u64 = 1000;

const FOLDER: Folder = Folder::new("pins");

/// What [`perform`] needs of the device.
pub struct Parts<'p> {
    pub pins: &'p mut dyn Pins,
    pub power: &'p mut dyn Power,
    pub wires: &'p mut dyn Wires,
    pub bridge: &'p mut dyn SerialBridge,
    pub ear: &'p mut dyn SerialEar,
    pub reader: &'p mut dyn DoorReader,
    pub modules: &'p dyn Modules,
    pub files: Files<'p>,
    /// The card itself, which has no other power than pin 9.
    pub slot: Slot<'p>,
    pub clock: &'p dyn Clock,
    /// The latest value of this work, once, when the screen has another one by now.
    pub change: &'p dyn Fn() -> Option<Work>,
}

/// Does one work, until its end or until nobody wants it any more. What it took is free again after that, however it
/// ended.
pub async fn perform(
    work: &Work,
    parts: Parts<'_>,
    held: &mut Held,
    permit: Option<&dyn Permit>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let clock = parts.clock;
    if let Does::LowRail { .. } = work.does {
        // It is over in a moment, and half of it would leave a card that has power without its files.
        return go_on(work, parts, held, permit, tell).await;
    }
    // A pin that is held has no code to send to its end, so it goes back with the key. The shortest tap still counts.
    let least = clock.now() + SETTLES;
    let is_let_go = || work.effect() == Effect::Sends && !stop.is_wanted();
    let done = stop.race(async || {
        let mut goes_on = pin!(async {
            let go_on = || go_on(work, parts, held, permit, tell);
            match work.until {
                Until::After(milliseconds) => clock.within(milliseconds.into(), go_on).await.unwrap_or(Ok(())),
                Until::Stopped | Until::Once | Until::Found(_) => go_on().await,
            }
        });
        poll_fn(|cx| match goes_on.as_mut().poll(cx) {
            Poll::Pending if is_let_go() => clock.poll_until(cx, least).map(Ok),
            goes_on => goes_on,
        })
        .await
    });
    done.await.unwrap_or(Ok(()))
}

/// Does [`Does::FiveVolts`], which goes on whatever is open. So it has nothing that a work keeps.
pub async fn keep_five_volts(
    power: &mut dyn Power,
    permit: Option<&dyn Permit>,
    stop: &Stop,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let permit = permit.ok_or(ProblemCode::Refused)?;
    stop.race(async || give_power(power, permit, clock, tell).await).await.unwrap_or(Ok(()))
}

async fn go_on(
    work: &Work,
    parts: Parts<'_>,
    held: &mut Held,
    permit: Option<&dyn Permit>,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let Parts { pins, power, wires, bridge, ear, reader, modules, files, slot, clock, change } = parts;
    // The shell gives one with all that needs it.
    let permit = permit.ok_or(ProblemCode::Refused);
    let (takes_over, is_once) = (work.takes_over, work.until == Until::Once);
    let bus = |wires| Bus::take(wires, takes_over);
    match &work.does {
        Does::Look => {
            let look = || Found::Header(Look { supply: power.supply(), uses: pins.uses(), user: pins.user() });
            watch(look, is_once, clock, tell).await;
            Ok(())
        }
        Does::LookForModules => {
            let since = |since| u32::try_from(clock.now().saturating_sub(since) / 1000).unwrap_or(u32::MAX);
            let look = || {
                let connected = modules.connected();
                let connected = connected.map(|one| Connected { speed: one.speed, seconds: since(one.since) });
                Found::Modules(Expansion { connected, last_end: modules.last_end() })
            };
            watch(look, is_once, clock, tell).await;
            Ok(())
        }
        Does::Power { is_on } => turn(power, *is_on, permit?, clock, tell).await,
        Does::FiveVolts => give_power(power, permit?, clock, tell).await,
        Does::LowRail { is_on } => turn_low_rail(power, slot, *is_on, permit?, clock, tell).await,
        Does::Drive(drive) => {
            let permit = if drive.is_driving() { Some(permit?) } else { None };
            match HeldPins::take(pins, drive.pins(), takes_over) {
                Ok(pins) => self::drive(drive, pins, permit, is_once, clock, tell).await,
                Err(taken) => in_use(taken, tell).await,
            }
        }
        Does::Bridge { how, sends } => {
            let bridging = Bridging::begin(bridge, how, takes_over, permit?);
            match bridging {
                Ok(bridging) => adapt(bridging, *sends, change, clock, tell).await,
                Err(taken) => in_use(taken, tell).await,
            }
        }
        Does::Hear { line, echoes } => {
            let echoes = if *echoes { Some(permit?) } else { None };
            hear(ear, line, takes_over, echoes, tell).await
        }
        Does::Talk(what) => {
            let permit = if what.is_sending() { Some(permit?) } else { None };
            talk(ear, what, takes_over, permit, clock, tell).await
        }
        Does::FindChips => match bus(wires) {
            Ok(bus) => find_chips(bus, is_once, clock, tell).await,
            Err(taken) => in_use(taken, tell).await,
        },
        Does::ReadChip(part) => match bus(wires) {
            Ok(bus) => read_chip(bus, *part, held, tell).await,
            Err(taken) => in_use(taken, tell).await,
        },
        Does::WriteChip { address, at, bytes } => {
            let permit = permit?;
            match bus(wires) {
                Ok(bus) => write_chip(bus, *address, *at, bytes.bytes(), permit).await,
                Err(taken) => in_use(taken, tell).await,
            }
        }
        Does::FindSfp => match bus(wires) {
            Ok(bus) => find_sfp(bus, held, is_once, clock, tell).await,
            Err(taken) => in_use(taken, tell).await,
        },
        Does::HearDoor { gives_power } => {
            let permit = if *gives_power { Some(permit?) } else { None };
            let most = match work.until {
                Until::Once => Some(1),
                Until::Found(count) => Some(count),
                Until::Stopped | Until::After(_) => None,
            };
            match AtDoor::begin(reader, takes_over) {
                Ok(reader) => hear_door(reader, power, permit, most, clock, tell).await,
                Err(taken) => in_use(taken, tell).await,
            }
        }
        Does::FreeName { wanted } => {
            let name = find_name(files, wanted.as_str()).await?;
            tell.fact(Found::FreeName(name)).await;
            Ok(())
        }
        Does::Save { name, keep } => {
            permit?;
            save(files, name.as_str(), keep, held).await
        }
    }
}

async fn in_use(taken: Taken, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    tell.fact(Found::Taken(taken)).await;
    Err(ProblemCode::Busy)
}

/// Tells of something each time that it is another one.
async fn watch(look: impl Fn() -> Found, is_once: bool, clock: &dyn Clock, tell: &Tell<'_, Found>) {
    let mut told = None;
    loop {
        let now = look();
        if told.as_ref() != Some(&now) {
            tell.fact(now.clone()).await;
            told = Some(now);
        }
        if is_once {
            return;
        }
        clock.sleep(NEXT_LOOK).await;
    }
}

async fn turn(
    power: &mut dyn Power,
    is_on: bool,
    permit: &dyn Permit,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    if !is_on {
        power.turn_off();
        tell.fact(Found::Supply(Supply::Off)).await;
        return Ok(());
    }
    let given = Given::turn_on(power, permit, clock, tell).await?;
    tell.fact(Found::Supply(Supply::On)).await;
    if let Some(volts) = given.0.volts().await {
        tell.fact(Found::Volts(volts)).await;
    }
    // They stay after this.
    core::mem::forget(given);
    Ok(())
}

/// Until nobody wants it any more, or until it goes away by itself.
async fn give_power(
    power: &mut dyn Power,
    permit: &dyn Permit,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let given = Given::turn_on(power, permit, clock, tell).await?;
    while given.is_there() {
        clock.sleep(NEXT_LOOK).await;
    }
    tell.fact(Found::Supply(given.0.supply())).await;
    Err(ProblemCode::Failed)
}

async fn turn_low_rail(
    power: &mut dyn Power,
    mut slot: Slot<'_>,
    is_on: bool,
    permit: &dyn Permit,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    if !is_on {
        if power.needs_low_rail() {
            tell.fact(Found::LowRail(true)).await;
            return Err(ProblemCode::Busy);
        }
        match slot.unmount().await {
            // What is not there loses nothing.
            Ok(()) | Err(Error::Gone | Error::Unknown | Error::Corrupt | Error::Damaged) => {}
            Err(error) => return Err(card_code(error)),
        }
    }
    let is_so = power.turn_low_rail(is_on, permit);
    let has_power = is_on == is_so;
    tell.fact(Found::LowRail(has_power)).await;
    if has_power {
        clock.sleep(CARD_WAKES).await;
        // Whoever looks after the card says how it is.
        let _ = slot.mount().await;
    }
    if is_so { Ok(()) } else { Err(ProblemCode::Busy) }
}

impl Drive {
    /// All that it needs, as a set of [`Pin::bit`].
    fn pins(&self) -> PinSet {
        let of = |pin: Option<Pin>| pin.map_or(0, Pin::bit);
        self.high | self.low | of(self.wave.map(|wave| wave.pin)) | of(self.reads.map(|input| input.pin))
    }

    /// The level that a pin has to have.
    const fn level(&self, pin: Pin) -> Option<bool> {
        match (self.high & pin.bit() != 0, self.low & pin.bit() != 0) {
            (true, _) => Some(true),
            (false, true) => Some(false),
            (false, false) => None,
        }
    }
}

async fn drive(
    drive: &Drive,
    mut pins: HeldPins<'_>,
    permit: Option<&dyn Permit>,
    is_once: bool,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let every = || Pin::ALL.into_iter().chain(Pin::RESERVED);
    if let Some(permit) = permit {
        for pin in every() {
            if let Some(is_high) = drive.level(pin) {
                pins.drive(pin, if is_high { Drives::High } else { Drives::Low }, permit);
            }
        }
        if let Some(Wave { pin, hertz, pulse }) = drive.wave {
            pins.drive(pin, Drives::Wave { hertz, pulse }, permit);
        }
    }
    if let Some(input) = drive.reads {
        pins.listen(input.pin, input.pull);
    }
    clock.sleep(SETTLES).await;
    let mut told = None;
    loop {
        let mut volts = None;
        if let Some(input) = drive.reads {
            let mut has_more = input.times;
            while has_more {
                let mut stays = [0; Lengths::MOST];
                let count = pins.stays(input.pin, &mut stays);
                has_more = count > 0;
                if has_more {
                    tell.fact(Found::Stays(Lengths { us: stays, count })).await;
                }
            }
            if input.pin.measures() {
                volts = pins.volts(input.pin).await;
            }
        }
        // Somebody else has them after a loss, so what they read is not about this.
        if let Some(taken) = pins.lost() {
            return in_use(taken, tell).await;
        }
        let is_shorted = |pin: &Pin| drive.level(*pin).is_some_and(|is_high| pins.is_high(*pin) != is_high);
        if let Some(pin) = every().find(is_shorted) {
            tell.fact(Found::Shorted(pin)).await;
            return Err(ProblemCode::Failed);
        }
        if let Some(input) = drive.reads {
            let now = Reading { is_high: pins.is_high(input.pin), changes: pins.changes(input.pin), volts };
            // The graph of a voltage goes on while nothing changes.
            if volts.is_some() || told != Some(now) {
                tell.fact(Found::Level(now)).await;
                told = Some(now);
            }
            if is_once {
                return Ok(());
            }
        }
        clock.sleep(NEXT_LEVEL).await;
    }
}

async fn adapt(
    mut bridging: Bridging<'_>,
    mut sends: Option<Outgoing>,
    change: &dyn Fn() -> Option<Work>,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let (mut sent, mut next_count) = (0, 0);
    loop {
        let found = poll_fn(|cx| {
            // The screen has no other for it before this one went out.
            if sends.is_none()
                && let Some(Work { does: Does::Bridge { sends: more, .. }, .. }) = change()
            {
                (sends, sent) = (more, 0);
            }
            if let Some(Outgoing { number, bytes }) = sends {
                while let Some(left) = bytes.bytes().get(sent..).filter(|left| !left.is_empty()) {
                    let Poll::Ready(count) = bridging.poll_send(cx, left) else { break };
                    sent += count;
                }
                if sent >= bytes.bytes().len() {
                    sends = None;
                    return Poll::Ready(Found::Sent(number));
                }
            }
            if clock.poll_until(cx, next_count).is_pending() {
                return Poll::Pending;
            }
            bridging.poll_news(cx).map(|news| match news {
                BridgeNews::Computer(computer) => Found::Computer(computer),
                BridgeNews::Passed(passed) => {
                    next_count = clock.now() + NEXT_COUNT;
                    Found::Passed(passed)
                }
            })
        });
        let found = found.await;
        tell.fact(found).await;
    }
}

async fn hear(
    ear: &mut dyn SerialEar,
    line: &SerialLine,
    takes_over: bool,
    echoes: Option<&dyn Permit>,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let mut listening = match SerialListening::begin(ear, line, takes_over) {
        Ok(listening) => listening,
        Err(taken) => return in_use(taken, tell).await,
    };
    let mut room = [0; Few::MOST];
    loop {
        match listening.hear(&mut room).await {
            HeardByte::Bytes(count) => {
                let (said, count) = Few::new(room.get(..count).unwrap_or(&room));
                if let Some(permit) = echoes
                    && let Err(taken) = listening.send(room.get(..count).unwrap_or_default(), permit).await
                {
                    return in_use(taken, tell).await;
                }
                tell.fact(Found::Said(said)).await;
            }
            HeardByte::Broken(broken) => tell.fact(Found::Broken(broken)).await,
            HeardByte::Taken(taken) => return in_use(taken, tell).await,
        }
    }
}

/// What is ready now, and nothing that has to be waited for.
async fn ready<T>(does: impl Future<Output = T>) -> Option<T> {
    let mut does = pin!(does);
    poll_fn(|cx| match does.as_mut().poll(cx) {
        Poll::Ready(value) => Poll::Ready(Some(value)),
        Poll::Pending => Poll::Ready(None),
    })
    .await
}

async fn talk(
    ear: &mut dyn SerialEar,
    Talk { line, steps, says, waits, quiet }: &Talk,
    takes_over: bool,
    permit: Option<&dyn Permit>,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let listening = match SerialListening::begin(ear, line, takes_over) {
        Ok(listening) => listening,
        Err(taken) => return in_use(taken, tell).await,
    };
    let mut talking = Talking { listening, left: Talk::MOST, last: None, clock, tell };
    let talks = async {
        if let Some(permit) = permit {
            for step in steps.iter().flatten() {
                talking.listening.tell(step.rts, step.dtr, permit);
                let end = clock.now().saturating_add(step.ms.into());
                talking.hear(Some(end), None).await?;
                clock.until(end).await;
            }
            for piece in says.bytes().chunks(Few::MOST) {
                talking.listening.send(piece, permit).await?;
                talking.hear_ready().await?;
            }
            tell.fact(Found::SaidAll).await;
        }
        let end = waits.map(|waits| clock.now().saturating_add(waits.into()));
        talking.hear(end, *quiet).await
    };
    match talks.await {
        Ok(()) => Ok(()),
        Err(taken) => in_use(taken, tell).await,
    }
}

/// Hears for [`talk`], until there is no more room.
struct Talking<'t> {
    listening: SerialListening<'t>,
    left: usize,
    /// When something came the last time.
    last: Option<u64>,
    clock: &'t dyn Clock,
    tell: &'t Tell<'t, Found>,
}

impl Talking<'_> {
    /// Until then, or until nothing came for so long after something did.
    async fn hear(&mut self, end: Option<u64>, quiet: Option<u32>) -> Result<(), Taken> {
        let clock = self.clock;
        while self.left > 0 {
            let mut room = [0; Few::MOST];
            let into = room.get_mut(..self.left.min(Few::MOST)).unwrap_or_default();
            let is_quiet = quiet.zip(self.last).map(|(quiet, last)| last.saturating_add(quiet.into()));
            let heard = match end.into_iter().chain(is_quiet).min() {
                None => Some(self.listening.hear(into).await),
                Some(until) => clock.within(until.saturating_sub(clock.now()), || self.listening.hear(into)).await,
            };
            let Some(heard) = heard else { break };
            self.say(heard, &room).await?;
        }
        Ok(())
    }

    /// What came already. The other side may answer while it hears the rest.
    async fn hear_ready(&mut self) -> Result<(), Taken> {
        while self.left > 0 {
            let mut room = [0; Few::MOST];
            let into = room.get_mut(..self.left.min(Few::MOST)).unwrap_or_default();
            let Some(heard) = ready(self.listening.hear(into)).await else { break };
            self.say(heard, &room).await?;
        }
        Ok(())
    }

    async fn say(&mut self, heard: HeardByte, room: &[u8]) -> Result<(), Taken> {
        match heard {
            HeardByte::Bytes(count) => {
                let (said, count) = Few::new(room.get(..count).unwrap_or(room));
                (self.left, self.last) = (self.left - count, Some(self.clock.now()));
                self.tell.fact(Found::Said(said)).await;
            }
            // A line that goes quiet says nothing new to a program.
            HeardByte::Broken(Broken::Quiet) => {}
            HeardByte::Broken(broken) => self.tell.fact(Found::Broken(broken)).await,
            HeardByte::Taken(taken) => return Err(taken),
        }
        Ok(())
    }
}

async fn find_chips(
    mut bus: Bus<'_>,
    is_once: bool,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    loop {
        let next = clock.now() + NEXT_ROUND;
        let mut answers = Ok(0u128);
        for address in ADDRESSES {
            tell.progress(u32::from(address - ADDRESSES.start()), ADDRESSES.len() as u32);
            match bus.is_there(address).await {
                Ok(is_there) => answers = answers.map(|answers| answers | u128::from(is_there) << address),
                Err(no_answer) => {
                    answers = Err(no_answer);
                    break;
                }
            }
        }
        tell.fact(answers.map_or(Found::LinesLow, Found::Chips)).await;
        if is_once {
            return Ok(());
        }
        clock.until(next).await;
    }
}

/// Somebody who read this chip before sees the same when it is not there, and when the wires came off.
const fn of_chip(_: NoAnswer) -> ProblemCode {
    ProblemCode::NotFound
}

async fn read_chip(
    mut bus: Bus<'_>,
    part: ChipPart,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    held.part = None;
    for (piece, room) in held.registers.chunks_mut(16).enumerate() {
        let at = piece as u16 * 16;
        let Some(left) = part.count.checked_sub(at).filter(|left| *left > 0) else { break };
        let mut number = [0; 2];
        let length = part.from.after(at).write(&mut number);
        let mut bytes = [0; 16];
        let room_left = usize::from(left).min(bytes.len());
        let into = bytes.get_mut(..room_left).unwrap_or_default();
        bus.read(part.address, number.get(..length).unwrap_or_default(), into).await.map_err(of_chip)?;
        room.copy_from_slice(&bytes);
        tell.fact(Found::Registers { at: at as u8, bytes }).await;
    }
    held.part = Some(part);
    Ok(())
}

async fn write_chip(
    mut bus: Bus<'_>,
    address: u8,
    at: Register,
    bytes: &[u8],
    permit: &dyn Permit,
) -> Result<(), ProblemCode> {
    let mut all = [0; 2 + 256];
    let start = at.write(&mut all);
    let end = start + bytes.len();
    all.get_mut(start..end).unwrap_or_default().copy_from_slice(bytes);
    bus.write(address, all.get(..end).unwrap_or_default(), permit).await.map_err(of_chip)
}

async fn find_sfp(
    mut bus: Bus<'_>,
    held: &mut Held,
    is_once: bool,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let mut told = None;
    loop {
        let next = clock.now() + NEXT_ROUND;
        let found = read_module(&mut bus).await;
        if let Ok(module) = found {
            // One that was taken out can still be saved.
            held.module = Some(module);
        }
        if told != Some(found) {
            tell.fact(Found::Sfp(found)).await;
            told = Some(found);
        }
        if is_once {
            return found.map(|_| ()).map_err(|_| ProblemCode::NotFound);
        }
        clock.until(next).await;
    }
}

async fn read_module(bus: &mut Bus<'_>) -> Result<Module, NoModule> {
    const ABOUT: u8 = 0x50;
    const MEASURED: u8 = 0x51;
    let mut id = [0; Module::ID];
    bus.read(ABOUT, &[0], &mut id).await.map_err(|_| NoModule::Nothing)?;
    let module = Module::new(id).ok_or(NoModule::Nonsense)?;
    let mut measured = [0; Module::LIVE];
    if module.measures() && bus.read(MEASURED, &[0], &mut measured).await.is_ok() {
        return Ok(module.measure(&measured));
    }
    Ok(module)
}

/// 5 V until this is dropped. What went off by itself still says why.
struct Given<'p>(&'p mut dyn Power);

impl<'p> Given<'p> {
    /// What does not come was told of already when this fails.
    async fn turn_on(
        power: &'p mut dyn Power,
        permit: &dyn Permit,
        clock: &dyn Clock,
        tell: &Tell<'_, Found>,
    ) -> Result<Self, ProblemCode> {
        // Nobody may want them any more before they are there.
        let given = Self(power);
        let came = match clock.within(POWER_COMES, || given.0.turn_on(permit)).await {
            Some(came) => came,
            None => {
                tell.fact(Found::Supply(Supply::Comes)).await;
                given.0.turn_on(permit).await
            }
        };
        match came {
            Ok(()) => Ok(given),
            Err(fault) => {
                tell.fact(Found::Supply(Supply::Failed(fault))).await;
                Err(ProblemCode::Failed)
            }
        }
    }

    /// Also for the moment between the cable and the battery.
    fn is_there(&self) -> bool {
        matches!(self.0.supply(), Supply::On | Supply::Comes)
    }
}

impl Drop for Given<'_> {
    fn drop(&mut self) {
        if self.is_there() {
            self.0.turn_off();
        }
    }
}

async fn hear_door(
    mut reader: AtDoor<'_>,
    power: &mut dyn Power,
    permit: Option<&dyn Permit>,
    most: Option<u8>,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    // It stays on when it was on before.
    let given = match permit {
        Some(permit) if power.supply() != Supply::On => Ok(Given::turn_on(power, permit, clock, tell).await?),
        _ => Err(power),
    };
    let mut told = None;
    let (mut count, mut last) = (0, None);
    loop {
        let supply = match &given {
            Ok(Given(power)) => power.supply(),
            Err(power) => power.supply(),
        };
        if told != Some(supply) {
            tell.fact(Found::Supply(supply)).await;
            told = Some(supply);
        }
        if given.as_ref().is_ok_and(|given| !given.is_there()) {
            return Err(ProblemCode::Failed);
        }
        let Some(news) = clock.within(NEXT_LOOK, || reader.news()).await else { continue };
        let code = match news {
            DoorNews::Code(code) => Code::from(code),
            DoorNews::Unread(unread) => {
                tell.fact(Found::Unread(unread)).await;
                // The same card takes this sentence away.
                last = None;
                continue;
            }
            DoorNews::Taken(taken) => return in_use(taken, tell).await,
        };
        let is_again = last.is_some_and(|(before, at)| before == code && clock.now() < at + SAME_CARD);
        last = Some((code, clock.now()));
        if is_again {
            continue;
        }
        tell.fact(Found::Code(code)).await;
        count += 1;
        if Some(count) == most {
            return Ok(());
        }
    }
}

/// `/ext/pins/<name>.txt`.
fn file(name: &str) -> Line {
    Line::from_format(format_args!("{name}.txt"))
}

async fn is_free(files: &mut Files<'_>, path: Path<'_>) -> Result<bool, ProblemCode> {
    match files.stat(path).await {
        Ok(_) => Ok(false),
        Err(Error::NotFound) => Ok(true),
        Err(error) => Err(card_code(error)),
    }
}

/// The name that is wanted, or the first one with a number that no file has.
async fn find_name(mut files: Files<'_>, wanted: &str) -> Result<Line, ProblemCode> {
    for taken in 0u32.. {
        // The card has to be asked for each, so the names come one by one.
        let left = Cell::new(taken);
        let is_taken = |_: &str| left.replace(left.get().saturating_sub(1)) > 0;
        let name = free_name(wanted, is_taken).ok_or(ProblemCode::Invalid)?;
        let path = file(name.as_str());
        if is_free(&mut files, FOLDER.path(path.as_str()).map_err(card_code)?).await? {
            return Ok(name);
        }
    }
    Err(ProblemCode::Exists)
}

async fn save(mut files: Files<'_>, name: &str, keep: &Keep, held: &Held) -> Result<(), ProblemCode> {
    let path = file(name);
    let path = FOLDER.path(path.as_str()).map_err(card_code)?;
    if !is_free(&mut files, path).await? {
        return Err(ProblemCode::Exists);
    }
    let mut to = files.save(path).await.map_err(card_code)?;
    match keep {
        Keep::Chip { address } => {
            let part = held.part.filter(|part| part.address == *address).ok_or(ProblemCode::NotFound)?;
            write_part(&mut to, part, held).await
        }
        Keep::Module => write_module(&mut to, held.module.as_ref().ok_or(ProblemCode::NotFound)?).await,
        Keep::Code(code) => write_code(&mut to, code).await,
    }
    .map_err(card_code)?;
    to.finish().await.map_err(card_code)
}

/// A file is in English in every language, so that a program finds what it looks for.
async fn write_fact(to: &mut Saving<'_>, name: &str, value: &str) -> Result<(), Error> {
    for text in [name, ": ", value, "\n"] {
        to.write(text.as_bytes()).await?;
    }
    Ok(())
}

async fn write_part(to: &mut Saving<'_>, part: ChipPart, held: &Held) -> Result<(), Error> {
    write_fact(to, "Address", chips::name(part.address).as_str()).await?;
    if let Some((_, models)) = chips::known(part.address) {
        write_fact(to, "Maybe", models).await?;
    }
    let bytes = held.registers.get(..part.count.into()).unwrap_or(&held.registers);
    for (row, bytes) in bytes.chunks(16).enumerate() {
        let name = match part.from.after(row as u16 * 16) {
            Register::None => Text::<8>::default(),
            Register::Byte(at) => Text::from_format(format_args!("{at:02X}")),
            Register::Word(at) => Text::from_format(format_args!("{at:04X}")),
        };
        let mut line = Text::<48>::default();
        for byte in bytes {
            let _ = core::fmt::Write::write_fmt(&mut line, format_args!("{byte:02X} "));
        }
        write_fact(to, name.as_str(), line.as_str().trim_end()).await?;
    }
    Ok(())
}

async fn write_module(to: &mut Saving<'_>, module: &Module) -> Result<(), Error> {
    for at in 0.. {
        let (mut count, mut fact) = (0, None);
        module.facts(&|Both(words, _)| words, &mut |name, value| {
            if count == at {
                fact = Some((name, Text::<32>::of(value)));
            }
            count += 1;
        });
        let Some((name, value)) = fact else { break };
        write_fact(to, name, value.as_str()).await?;
    }
    Ok(())
}

async fn write_code(to: &mut Saving<'_>, code: &Code) -> Result<(), Error> {
    let number = |number: u32| Text::<12>::from_format(format_args!("{number}"));
    let (way, check) = match code.way {
        Way::Wiegand => ("Wiegand", "Parity"),
        Way::Dallas => ("Dallas", "Checksum"),
    };
    write_fact(to, "Code", code.hex().as_str()).await?;
    write_fact(to, "Came by", way).await?;
    write_fact(to, "Bits", number(code.bits.into()).as_str()).await?;
    if let Some(card) = code.card() {
        write_fact(to, "Facility", number(card.facility.into()).as_str()).await?;
        write_fact(to, "Card number", number(card.number).as_str()).await?;
    }
    if let Some(is_right) = code.is_right() {
        write_fact(to, check, if is_right { "Right" } else { "Wrong" }).await?;
    }
    Ok(())
}
