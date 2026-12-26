// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want done, over the ports. Whoever has the drivers runs it, and it knows none of them.

use core::cell::Cell;
use core::future::poll_fn;
use core::pin::pin;
use core::task::Poll;

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text, free_name};
use oxiflipper_ports::{
    AtDoor, BridgeNews, Bridging, Bus, Clock, DoorReader, Drives, Files, Folder, HeardByte, HeldPins, Modules,
    NoAnswer, Path, Permit, Pins, Power, Saving, SerialBridge, SerialEar, SerialListening, Stop, Wires,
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
        ChipPart, Does, Drive, Few, Found, Keep, Look, NoModule, Outgoing, Pin, Reading, Register, SerialLine, Supply,
        Taken, Until, Wave, Work,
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
    // A pin that is held has no code to send to its end, so it goes back with the key. The shortest tap still counts.
    let least = clock.now() + SETTLES;
    let is_let_go = || work.effect() == Effect::Sends && !stop.is_wanted();
    let done = stop.race(async || {
        let mut goes_on = pin!(async {
            let go_on = || go_on(work, parts, held, permit, tell);
            match work.until {
                Until::After(milliseconds) => clock.within(milliseconds.into(), go_on).await.unwrap_or(Ok(())),
                Until::Stopped | Until::Once => go_on().await,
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

async fn go_on(
    work: &Work,
    parts: Parts<'_>,
    held: &mut Held,
    permit: Option<&dyn Permit>,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let Parts { pins, power, wires, bridge, ear, reader, modules, files, clock, change } = parts;
    // The shell gives one with all that needs it.
    let permit = permit.ok_or(ProblemCode::Refused);
    let (takes_over, is_once) = (work.takes_over, work.until == Until::Once);
    let bus = |wires| Bus::take(wires, takes_over);
    match &work.does {
        Does::Look => {
            let look = || Found::Header(Look { supply: power.supply(), uses: pins.uses() });
            watch(look, is_once, clock, tell).await;
            Ok(())
        }
        Does::LookForModules => {
            watch(|| Found::Modules { is_connected: modules.is_connected() }, is_once, clock, tell).await;
            Ok(())
        }
        Does::Power { is_on } => turn(power, *is_on, permit?, tell).await,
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
                Ok(bus) => write_chip(bus, *address, *at, bytes, permit).await,
                Err(taken) => in_use(taken, tell).await,
            }
        }
        Does::FindSfp => match bus(wires) {
            Ok(bus) => find_sfp(bus, held, is_once, clock, tell).await,
            Err(taken) => in_use(taken, tell).await,
        },
        Does::HearDoor { gives_power } => {
            let permit = if *gives_power { Some(permit?) } else { None };
            match AtDoor::begin(reader, takes_over) {
                Ok(reader) => hear_door(reader, power, permit, is_once, clock, tell).await,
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
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let (supply, done) = if is_on {
        match power.turn_on(permit).await {
            Ok(()) => (Supply::On, Ok(())),
            Err(fault) => (Supply::Failed(fault), Err(ProblemCode::Failed)),
        }
    } else {
        power.turn_off();
        (Supply::Off, Ok(()))
    };
    tell.fact(Found::Supply(supply)).await;
    done
}

impl Drive {
    /// All that it needs, as a set of [`Pin::bit`].
    fn pins(&self) -> u8 {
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
    if let Some(permit) = permit {
        for pin in Pin::ALL {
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
        let is_shorted = |pin: &Pin| drive.level(*pin).is_some_and(|is_high| pins.is_high(*pin) != is_high);
        if let Some(pin) = Pin::ALL.into_iter().find(is_shorted) {
            tell.fact(Found::Shorted(pin)).await;
            return Err(ProblemCode::Failed);
        }
        if let Some(input) = drive.reads {
            let volts = if input.pin.measures() { pins.volts(input.pin).await } else { None };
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
    let mut room = [0; <Few>::MOST];
    loop {
        match listening.hear(&mut room).await {
            HeardByte::Bytes(count) => {
                let (said, count) = Few::new(room.get(..count).unwrap_or(&room));
                if let Some(permit) = echoes {
                    listening.send(room.get(..count).unwrap_or_default(), permit).await;
                }
                tell.fact(Found::Said(said)).await;
            }
            HeardByte::Broken(broken) => tell.fact(Found::Broken(broken)).await,
        }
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
    bytes: &Few,
    permit: &dyn Permit,
) -> Result<(), ProblemCode> {
    let mut all = [0; 2 + <Few>::MOST];
    let start = at.write(&mut all);
    let bytes = bytes.bytes();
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

/// 5 V for a reader that has no power of its own, until this is dropped.
struct Given<'p>(&'p mut dyn Power);

impl Drop for Given<'_> {
    fn drop(&mut self) {
        self.0.turn_off();
    }
}

async fn hear_door(
    mut reader: AtDoor<'_>,
    power: &mut dyn Power,
    permit: Option<&dyn Permit>,
    is_once: bool,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    // It stays on when it was on before.
    let given = match permit {
        Some(permit) if power.supply() != Supply::On => {
            if let Err(fault) = power.turn_on(permit).await {
                tell.fact(Found::Supply(Supply::Failed(fault))).await;
                return Err(ProblemCode::Failed);
            }
            Ok(Given(power))
        }
        _ => Err(power),
    };
    let mut told = None;
    loop {
        let supply = match &given {
            Ok(Given(power)) => power.supply(),
            Err(power) => power.supply(),
        };
        if told != Some(supply) {
            tell.fact(Found::Supply(supply)).await;
            told = Some(supply);
        }
        if given.is_ok() && supply != Supply::On {
            return Err(ProblemCode::Failed);
        }
        if let Some(code) = clock.within(NEXT_LOOK, || reader.code()).await {
            tell.fact(Found::Code(code.into())).await;
            if is_once {
                return Ok(());
            }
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
