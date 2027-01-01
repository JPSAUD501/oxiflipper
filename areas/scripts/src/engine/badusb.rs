// SPDX-License-Identifier: GPL-3.0-only

//! A keyboard and a mouse for a computer: the module `badusb`.
//!
//! What a function types goes out one report at a time, and the script goes on after the last one. A computer that is not
//! there gets nothing, and that is no error, as in Momentum.

use core::future::poll_fn;
use core::task::{Context, Poll, Waker};

use oxiflipper_badusb::Layout;
use oxiflipper_hid::{Buttons, Key, Keyboard, Media, Modifiers, Mouse, Name, Pairing, Report, Slots, UsbIdentity};
use oxiflipper_ports::{Me, Missed, NotReady, Stopped, Taken};
use oxiflipper_script::{Choice, Fault, Object, OneOf, Text, Value, Values};

use super::Ports;
use super::devices::{Called, Device, Halt, Job, Needs, State, Which, given, taken};
use super::life::{Reply, refuse};
use super::paths::{On, Paths, Where};
use super::things::things;
use crate::work::Refusal;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Does {
    SetUp,
    Quit,
    IsThere,
    Press,
    Hold,
    Release,
    Print { ends_line: bool, by_number: bool },
    Move,
    Click,
    Scroll,
    Media,
}

things! {
    Does, Which::BadUsb.first();
    BadUsb {
        "setup": Does::SetUp,
        "quit": Does::Quit,
        "isConnected": Does::IsThere,
        "press": Does::Press,
        "hold": Does::Hold,
        "release": Does::Release,
        "print": Does::Print { ends_line: false, by_number: false },
        "println": Does::Print { ends_line: true, by_number: false },
        "altPrint": Does::Print { ends_line: false, by_number: true },
        "altPrintln": Does::Print { ends_line: true, by_number: true },
        "move": Does::Move,
        "click": Does::Click,
        "scroll": Does::Scroll,
        "media": Does::Media,
    }
}

#[derive(Clone, Copy)]
struct Button(Buttons);

impl Choice for Button {
    const CHOICES: &'static [(&'static str, Self)] =
        &[("left", Self(Buttons::LEFT)), ("middle", Self(Buttons::MIDDLE)), ("right", Self(Buttons::RIGHT))];
}

/// The other way than the cable.
#[derive(Clone, Copy)]
struct ByBluetooth;

impl Choice for ByBluetooth {
    const CHOICES: &'static [(&'static str, Self)] = &[("bluetooth", Self)];
}

/// The names that only a script has.
const MODIFIERS: [(&str, Modifiers); 4] = [
    ("RCTRL", Modifiers::RIGHT_CTRL),
    ("RSHIFT", Modifiers::RIGHT_SHIFT),
    ("RALT", Modifiers::RIGHT_ALT),
    ("RGUI", Modifiers::RIGHT_GUI),
];

/// The longest pause after a letter, in milliseconds.
const LONGEST: u32 = 60_000;
/// How long a computer may take to know the keyboard again after a pause in the middle of a text, in milliseconds.
const PATIENCE: u64 = 3000;

/// What a function does with the computer, in steps of one report each.
pub struct Typing {
    does: Types,
    /// Of one letter or one key.
    step: u8,
    /// When the next one is due.
    next: u64,
}

#[allow(clippy::large_enum_variant, reason = "there is one, and no heap to put the path in")]
enum Types {
    /// Reads the layout, and is this keyboard from then on.
    SetUp(Me, Option<Where>),
    /// With what is held already.
    Tap(Modifiers, Option<Key>),
    /// What is held has changed.
    Hold,
    Text {
        ends_line: bool,
        by_number: bool,
        pause: u32,
        /// The lamp of Num Lock is off, and without it the numbers move the cursor.
        lacks_numbers: bool,
        /// Which letter it is at.
        at: usize,
    },
    /// How far it has to go still.
    Roll {
        x: i32,
        y: i32,
        wheel: i32,
    },
    Click(Buttons),
    Media(Media),
}

#[derive(Default)]
pub struct BadUsb {
    /// The keyboard that the script is.
    me: Option<Me>,
    /// The one of the United States, if the script names none.
    layout: Option<Layout>,
    held: Keyboard,
    /// This job has the keyboard.
    is_open: bool,
    now: u64,
}

impl State for BadUsb {}

impl Device for BadUsb {
    fn module(&mut self, _: &mut dyn Values) -> Result<Value, Fault> {
        Ok(Thing::BadUsb.id().into())
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        called: Called,
        job: &mut Option<Job>,
        ports: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        let does = find(called.class, called.item).ok_or(Refusal::Later.fault())?;
        let types = match (does, self.me) {
            (Does::SetUp, Some(_)) => return Err(Refusal::SetUp.fault()),
            (Does::SetUp, None) => return sets_up(values, job, ports.paths),
            (_, None) => return Err(Refusal::NotSetUp.fault()),
            (Does::Quit, Some(_)) => {
                self.rests(ports);
                (self.me, self.held) = (None, Keyboard::default());
                return Ok(Value::UNDEFINED.into());
            }
            (Does::IsThere, Some(me)) => {
                self.begin(values, ports, &me)?;
                let keyboard = given!(ports.drivers, keyboard).map_err(Refusal::fault)?;
                let since = keyboard.poll_computer(&mut Context::from_waker(Waker::noop()), None);
                return Ok(Value::bool(matches!(since, Poll::Ready(Some(_)))).into());
            }
            (Does::Press, _) => {
                let (modifiers, keys) = self.keys(values, 1)?;
                Types::Tap(modifiers, keys.places()[0])
            }
            (Does::Hold, _) => {
                let (modifiers, keys) = self.keys(values, 6)?;
                let mut all = self.held;
                all.modifiers |= modifiers;
                if !keys.places().iter().flatten().all(|key| all.keys.press(*key)) {
                    return Err(Refusal::TooMany.fault());
                }
                self.held = all;
                Types::Hold
            }
            (Does::Release, _) if values.given(0).is_none() => {
                self.held = Keyboard::default();
                Types::Hold
            }
            (Does::Release, _) => {
                let (modifiers, keys) = self.keys(values, 6)?;
                self.held.modifiers = self.held.modifiers.without(modifiers);
                keys.places().iter().flatten().for_each(|key| _ = self.held.keys.release(*key));
                Types::Hold
            }
            (Does::Print { ends_line, by_number }, _) => {
                let _: Text = values.argument(0)?;
                let pause = values.argument::<Option<u32>>(1)?.unwrap_or(0);
                if pause > LONGEST {
                    return Err(Fault::BadArgument(1));
                }
                let lamps = given!(ports.drivers, keyboard).ok().and_then(|keyboard| keyboard.lamps());
                let lacks_numbers = by_number && !lamps.is_some_and(|lamps| lamps.num_lock);
                Types::Text { ends_line, by_number, pause, lacks_numbers, at: 0 }
            }
            (Does::Move, _) => Types::Roll { x: values.argument(0)?, y: values.argument(1)?, wheel: 0 },
            (Does::Scroll, _) => Types::Roll { x: 0, y: 0, wheel: values.argument(0)? },
            (Does::Click, _) => {
                let button: Option<OneOf<Button>> = values.argument(0)?;
                Types::Click(button.map_or(Buttons::LEFT, |button| button.0.0))
            }
            (Does::Media, _) => {
                let name: Text = values.argument(0)?;
                let media = str::from_utf8(values.text(name)).ok().and_then(oxiflipper_badusb::media);
                Types::Media(media.ok_or(Fault::BadArgument(0))?)
            }
        };
        *job = Some(Job::BadUsb(Typing { does: types, step: 0, next: 0 }));
        Ok(Reply::Later)
    }

    fn passes(&mut self, now: u64, job: Option<&mut Job>, _: &mut Ports<'_>) -> Option<u64> {
        self.now = now;
        let Some(Job::BadUsb(job)) = job else { return None };
        Some(job.next).filter(|next| *next > now)
    }

    fn needs(&self, job: &Job, _: Option<&dyn Values>) -> Option<Needs> {
        let Job::BadUsb(job) = job else { return None };
        (job.next <= self.now).then_some(Needs { room: (64, 1), is_long: false })
    }

    /// Does one step.
    fn does(&mut self, values: &mut dyn Values, job: &mut Job, ports: &mut Ports<'_>) -> Result<Option<Value>, Halt> {
        let Job::BadUsb(job) = job else { return Err(Refusal::Later.into()) };
        if let Types::SetUp(me, layout) = &job.does {
            self.layout = match layout {
                Some(place) => Some(read(place, ports)?.ok_or_else(|| {
                    values.blame(place.as_str());
                    Refusal::Unopened
                })?),
                None => None,
            };
            self.begin(values, ports, me)?;
            (self.me, self.held) = (Some(*me), Keyboard::default());
            return Ok(Some(Value::UNDEFINED));
        }
        let Some(me) = self.me else { return Ok(Some(Value::UNDEFINED)) };
        let was_open = self.is_open;
        self.begin(values, ports, &me)?;
        let keyboard = given!(ports.drivers, keyboard)?;
        if !was_open {
            // It was paused, and a text that goes on before the computer listens would lose its next letters.
            let computer = ports.clock.within(PATIENCE, || poll_fn(|cx| keyboard.poll_computer(cx, None)));
            _ = ports.here.wait(computer)?;
        }
        let Some((report, pause)) = self.report(values, job) else { return Ok(Some(Value::UNDEFINED)) };
        if let Some(report) = report {
            // Nobody is there to read it.
            _ = ports.here.wait(poll_fn(|cx| keyboard.poll_send(cx, &report)))?;
        }
        if pause > 0 {
            job.next = self.now + u64::from(pause);
        }
        Ok(None)
    }

    fn rests(&mut self, ports: &mut Ports<'_>) {
        if core::mem::take(&mut self.is_open)
            && let Ok(keyboard) = given!(ports.drivers, keyboard)
        {
            keyboard.rest();
        }
    }
}

impl BadUsb {
    /// Is this keyboard from now on, or still.
    fn begin(&mut self, values: &mut dyn Values, ports: &mut Ports<'_>, me: &Me) -> Result<(), Fault> {
        if self.is_open {
            return Ok(());
        }
        match given!(ports.drivers, keyboard).map_err(Refusal::fault)?.begin(me, false) {
            Ok(()) => self.is_open = true,
            Err(NotReady::InUse(by)) => return Err(taken(values, &Taken { by, is_cable: true })),
            Err(NotReady::Failed) => return Err(Refusal::NoBluetooth.fault()),
        }
        Ok(())
    }

    fn layout(&self) -> &Layout {
        self.layout.as_ref().unwrap_or(&Layout::US)
    }

    /// The next report, and how long to wait after it. A letter that the layout does not have has none.
    fn report(&self, values: &dyn Values, job: &mut Typing) -> Option<(Option<Report>, u32)> {
        let Typing { does, step, .. } = job;
        let held = self.held;
        let with = |modifiers, key: Option<Key>| {
            let mut all = held;
            all.modifiers |= modifiers;
            // With six down already there is no place for it, as on a real keyboard.
            key.into_iter().for_each(|key| _ = all.keys.press(key));
            Report::Keyboard(all)
        };
        let now = *step;
        *step += 1;
        let report = match does {
            Types::SetUp(..) => return None,
            Types::Tap(modifiers, key) => match now {
                0 => with(*modifiers, *key),
                1 => with(Modifiers::NONE, None),
                _ => return None,
            },
            Types::Hold if now == 0 => with(Modifiers::NONE, None),
            Types::Click(buttons) if now < 2 => {
                Report::Mouse(Mouse { buttons: if now == 0 { *buttons } else { Buttons::NONE }, ..Mouse::default() })
            }
            Types::Media(media) if now < 2 => Report::Media(Slots::of([(now == 0).then_some(*media), None])),
            Types::Hold | Types::Click(_) | Types::Media(_) => return None,
            Types::Roll { x, y, wheel } => {
                *step = 0;
                if (*x, *y, *wheel) == (0, 0, 0) {
                    return None;
                }
                let part = |whole: &mut i32| {
                    let part = (*whole).clamp(-127, 127);
                    *whole -= part;
                    part as i8
                };
                Report::Mouse(Mouse { buttons: Buttons::NONE, x: part(x), y: part(y), wheel: part(wheel) })
            }
            Types::Text { by_number: true, lacks_numbers: lacks_numbers @ true, .. } => {
                if now == 1 {
                    (*lacks_numbers, *step) = (false, 0);
                }
                with(Modifiers::NONE, (now == 0).then_some(Key::NUM_LOCK))
            }
            Types::Text { ends_line, by_number, pause, at, .. } => {
                let text: Option<Text> = values.given(0).and_then(|text| values.read_as(text));
                let letter = text.and_then(|text| values.text(text).get(*at).copied());
                let Some(letter) = letter else {
                    if !core::mem::take(ends_line) {
                        return None;
                    }
                    *does = Types::Tap(Modifiers::NONE, Some(Key::ENTER));
                    *step = 0;
                    return Some((None, 0));
                };
                let (report, is_last) = if *by_number {
                    let digits = letter.checked_ilog10().map_or(1, |most| most as u8 + 1);
                    let digit = |place: u8| letter / 10_u8.pow(u32::from(digits - 1 - place)) % 10;
                    // Alt, each digit down and up, and Alt again.
                    let key = (now % 2 == 1 && now < 2 * digits).then(|| Key::keypad(digit(now / 2))).flatten();
                    let is_last = now > 2 * digits;
                    let alt = if is_last { Modifiers::NONE } else { Modifiers::LEFT_ALT };
                    (Some(with(alt, key)), is_last)
                } else {
                    match self.layout().stroke(letter.into()) {
                        Some((modifiers, key)) if now == 0 => (Some(with(modifiers, Some(key))), false),
                        stroke => (stroke.map(|_| with(Modifiers::NONE, None)), true),
                    }
                };
                if is_last {
                    *at += 1;
                    *step = 0;
                }
                return Some((report, if is_last { *pause } else { 0 }));
            }
        };
        Some((Some(report), 0))
    }

    /// The keys that the script names, and no more than so many that are no modifier.
    fn keys(&self, values: &dyn Values, most: usize) -> Result<(Modifiers, Slots<Key, 6>), Fault> {
        let (mut modifiers, mut keys) = (Modifiers::NONE, Slots::default());
        let mut count = 0;
        let _: Value = values.argument(0)?;
        for (at, given) in (0..).map_while(|at| Some((at, values.given(usize::from(at))?))) {
            let wrong = Fault::BadArgument(at);
            let key = if let Some(name) = values.read_as::<Text>(given) {
                let name = str::from_utf8(values.text(name)).map_err(|_| wrong)?;
                let (with, key) = self.named(name).ok_or(wrong)?;
                modifiers |= with;
                key
            } else {
                let number: u32 = values.argument(at)?;
                let number = u8::try_from(number).map_err(|_| wrong)?;
                if number > 0 { Some(Key::new(number).ok_or(wrong)?) } else { None }
            };
            if let Some(key) = key {
                count += 1;
                if count > most || !keys.press(key) {
                    return Err(wrong);
                }
            }
        }
        Ok((modifiers, keys))
    }

    fn named(&self, name: &str) -> Option<(Modifiers, Option<Key>)> {
        if let [letter] = name.as_bytes() {
            let (modifiers, key) = self.layout().stroke((*letter).into())?;
            return Some((modifiers, Some(key)));
        }
        let own = MODIFIERS.into_iter().find(|one| one.0 == name).map(|one| one.1);
        if let Some(modifiers) = own.or_else(|| oxiflipper_badusb::modifier(name)) {
            return Some((modifiers, None));
        }
        let number = || Key::keypad(name.strip_prefix("NUM")?.parse().ok()?);
        Some((Modifiers::NONE, Some(oxiflipper_badusb::key(name).or_else(number)?)))
    }
}

/// What it says of itself is large, so it is not on the stack of everything else that the module does.
#[inline(never)]
fn sets_up(values: &mut dyn Values, job: &mut Option<Job>, paths: &dyn Paths) -> Result<Reply, Fault> {
    let (me, layout) = identity(values, paths)?;
    *job = Some(Job::BadUsb(Typing { does: Types::SetUp(me, layout), step: 0, next: 0 }));
    Ok(Reply::Later)
}

/// Who the script wants to be, and the file of its layout.
fn identity(values: &mut dyn Values, paths: &dyn Paths) -> Result<(Me, Option<Where>), Fault> {
    let mut usb = UsbIdentity::default();
    let Some(settings) = values.argument::<Option<Object>>(0)? else { return Ok((Me::Cable(usb), None)) };
    for (name, number) in [("vid", &mut usb.vendor), ("pid", &mut usb.product)] {
        if let Some(given) = values.field::<Option<u32>>(settings, name)? {
            *number = u16::try_from(given).map_err(|_| wrong(values, name))?;
        }
    }
    for (name, text) in [("mfrName", &mut usb.manufacturer), ("prodName", &mut usb.name)] {
        if let Some(given) = values.field::<Option<Text>>(settings, name)? {
            *text = Name::new(super::texts::utf8(values.text(given)));
        }
    }
    let layout = values.field::<Option<Text>>(settings, "layoutPath")?;
    let mut place = None;
    if let Some(path) = layout {
        let place = place.insert(Where::NOWHERE);
        if paths.set(place, values.text(path)).is_err() || paths.is_secret(place) {
            return Err(wrong(values, "layoutPath"));
        }
    }
    let by: Option<OneOf<ByBluetooth>> = values.field(settings, "by")?;
    let me = match by {
        None => Me::Cable(usb),
        Some(_) => Me::Bluetooth { address: None, name: Name::EMPTY, pairing: Pairing::Open, remembers: true },
    };
    Ok((me, place))
}

fn wrong(values: &mut dyn Values, name: &str) -> Fault {
    refuse(values, Refusal::BadProperty, name)
}

/// The layout in this file, if it is one.
fn read(place: &Where, ports: &mut Ports<'_>) -> Result<Option<Layout>, Stopped> {
    let Some(path) = place.path().ok().filter(|_| place.on == On::Card) else { return Ok(None) };
    let (files, mut bytes) = (ports.card(), [0; Layout::FILE_SIZE]);
    match files.open(path).and_then(|mut file| files.read(&mut file, 0, &mut bytes)) {
        Ok(count) => Ok(bytes.get(..count).and_then(|bytes| Layout::read(bytes).ok())),
        Err(Missed::Card(_)) => Ok(None),
        Err(Missed::Stopped) => Err(Stopped),
    }
}
