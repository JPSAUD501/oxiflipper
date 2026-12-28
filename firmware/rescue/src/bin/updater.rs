// SPDX-License-Identifier: GPL-3.0-only

//! Installs the package that waits on the card. It runs from RAM, so all of our part of the flash can change under it.
//! It shows what it does, and the light says the same for a device whose display does not work.

#![no_std]
#![no_main]

use core::mem::MaybeUninit;

use cortex_m_rt::{ExceptionFrame, entry, exception};
use oxiflipper_design::{Color, Frame};
use oxiflipper_firmware_rescue::{
    Chip, Display, Keys, Slot,
    clock::{self, wait},
    has_card, jump, kept,
    light::{self, Light},
    open_slot, options, radios,
};
use oxiflipper_rescue::{Flash, Mode, Notes, finish};
use oxiflipper_storage::{Storage, sd::Card};
use oxiflipper_update::{Device, End, Step, Workspace, has_firmware, run};
use oxiflipper_updating::{ASKED, Reader, Rest, Shows};

// Upstream keeps programs out of some addresses, and starts this one like that. This turns it off, before `cortex-m-rt`
// fills the memory.
core::arch::global_asm!(
    ".pushsection .text.__pre_init, \"ax\"",
    ".global __pre_init",
    ".type __pre_init, %function",
    ".thumb_func",
    "__pre_init:",
    "movw r0, #0xed94",
    "movt r0, #0xe000",
    "movs r1, #0",
    "str r1, [r0]",
    "dsb",
    "isb",
    "bx lr",
    ".popsection",
);

type Files = Storage<Card<Slot>>;

#[entry]
fn main() -> ! {
    static mut WORK: Workspace = Workspace::new();
    static mut FILES: MaybeUninit<Files> = MaybeUninit::uninit();
    static mut FRAME: MaybeUninit<Frame> = MaybeUninit::uninit();

    clock::run_at_64();
    // Another firmware can have started this without it.
    radios::stop();
    clock::count_beats();
    // What the firmware of before said does not count for the next one. And whatever comes now, it is not asked for again.
    kept::set_notes(Notes::default());
    // Ours asks its resident part, which takes the word before it starts this. So here it is from another firmware.
    let is_from_another = kept::take_mode() == Mode::Update;
    let folder = if is_from_another { kept::folder_number() } else { None };
    Keys::listen();
    open_slot();
    let files = new_files(FILES);
    let mut chip = Chip::take();
    let device = Device { target: 7, end: chip.end(), options: options(), radio: None };
    let mut face = Face::new(FRAME);
    loop {
        let (reader, begin) = read_asked(files);
        face.reader = reader;
        // Another firmware can leave the word of an older update there.
        if !is_from_another {
            face.begin = begin;
        }
        face.go_on(Step::Package, 0);
        let mut tell = |step, done| face.go_on(step, done);
        match run(files, &mut chip, &device, folder, jump::myself(), WORK, &mut tell) {
            Ok(End::Ours(None)) => {
                face.draw(Shows::Installed);
                jump::restart(Mode::Normal)
            }
            Ok(End::Ours(Some(problem))) => {
                face.say(Color::Red, Shows::WithoutFiles(&problem));
                wait_until_read();
                jump::restart(Mode::Normal);
            }
            Ok(End::Other) => {
                face.draw(Shows::Installed);
                jump::restart(Mode::AfterUpdate)
            }
            Err(problem) => {
                if has_firmware(&mut chip) {
                    face.say(Color::Red, Shows::Kept(&problem));
                    wait_until_read();
                    jump::restart(Mode::Normal);
                }
                face.say(Color::Red, if has_card() { Shows::Waits(&problem) } else { Shows::NoCard });
                wait_for_another_try();
            }
        }
    }
}

/// Apart, so that what is moved from the stack is not on it any more when the work begins.
#[inline(never)]
fn new_files(place: &'static mut MaybeUninit<Files>) -> &'static mut Files {
    place.write(Storage::new(Card::new(Slot)))
}

/// What the person sees of it.
struct Face {
    light: Light,
    display: Display,
    frame: &'static mut Frame,
    reader: Reader,
    /// Where the update was when this began, and how much of the rest is done, in percent. It stays there while the same
    /// is done again after a card was gone.
    begin: Rest,
    done: u8,
    /// What the last picture is about, and when it was drawn.
    shown: Option<(Step, u8)>,
    drawn: u32,
    age: u32,
}

impl Face {
    /// So often a picture is drawn while nothing changes, so that nobody takes a long step for one that stopped. In
    /// milliseconds.
    const PACE: u32 = 200;
    /// How far the sea moves with each one.
    const STEP: u32 = 80;

    #[inline(never)]
    fn new(frame: &'static mut MaybeUninit<Frame>) -> Self {
        let frame = frame.write(Frame::new());
        let (light, display) = (Light::start(), Display::start());
        let (reader, begin) = (Reader::default(), Rest::default());
        Self { light, display, frame, reader, begin, done: 0, shown: None, drawn: 0, age: 0 }
    }

    /// White while a loss of power would matter most, and purple for the rest.
    fn go_on(&mut self, step: Step, done: u8) {
        let color = |step| if step == Step::Write { Color::White } else { Color::Purple };
        if self.shown.is_none_or(|(before, _)| color(before) != color(step)) {
            self.light.show(Some(color(step)));
        }
        self.done = self.done.max(done);
        let is_due = clock::beats().wrapping_sub(self.drawn) > clock::beats_of(Self::PACE);
        if is_due || self.shown != Some((step, self.done)) {
            self.draw(Shows::Going(self.begin.further(self.done)));
            self.shown = Some((step, self.done));
        }
    }

    fn say(&mut self, color: Color, shows: Shows<'_>) {
        self.shown = None;
        self.light.show(Some(color));
        self.draw(shows);
    }

    fn draw(&mut self, shows: Shows<'_>) {
        *self.frame = Frame::new();
        shows.draw(self.frame, self.reader, self.age);
        self.display.show(self.frame);
        self.light.show_display(u8::MAX);
        self.drawn = clock::beats();
        self.age += Self::STEP;
    }
}

/// How the person reads, when the firmware of before left word of it.
#[inline(never)]
fn read_asked(files: &mut Files) -> (Reader, Rest) {
    let mut text = [0; 512];
    let mut read = || {
        finish(files.mount()).ok()?;
        let mut file = finish(files.open(ASKED)).ok()?;
        let count = finish(files.read(&mut file, 0, &mut text)).ok()?;
        Some((Reader::read(&text[..count]), Rest::read(&text[..count])))
    };
    read().unwrap_or_default()
}

/// In milliseconds.
const TICK: u32 = 20;

/// Long enough to read a problem, or until a key says that somebody did.
fn wait_until_read() {
    const LONGEST: u32 = 10_000;
    let mut were_down = Keys::read();
    for _ in 0..LONGEST / TICK {
        wait(TICK * 1000);
        let keys = Keys::read();
        if keys != Keys::default() && were_down == Keys::default() {
            return;
        }
        were_down = keys;
    }
}

/// There is no firmware now, so this stays, and goes on when the card comes back or when the person presses OK. Nobody
/// came for ten minutes: then it goes on when the device is on again.
fn wait_for_another_try() {
    const PATIENCE: u32 = 10 * 60 * 1000 / TICK;
    let mut had_card = has_card();
    for turn in 1.. {
        wait(TICK * 1000);
        let (keys, has_card) = (Keys::read(), has_card());
        if keys.ok || has_card && !had_card {
            return;
        }
        if keys.back || turn % PATIENCE == 0 {
            light::turn_off();
        }
        had_card = has_card;
    }
}

/// The journal knows how far it was, so to start again is always safe.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    jump::restart(Mode::Normal)
}

#[exception]
unsafe fn HardFault(_: &ExceptionFrame) -> ! {
    jump::restart(Mode::Normal)
}
