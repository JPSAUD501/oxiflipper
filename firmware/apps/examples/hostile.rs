// SPDX-License-Identifier: GPL-3.0-only

//! An app that does what no app should. Which of it is said by the file that it is opened with, so that one package is
//! enough for all. It is for `firmware/examples/app_test.rs`, and for `mods_test.rs`, which opens it from the card: then
//! it is said by the file `deed` in its folder.

#![no_std]
#![allow(unsafe_code)]

use core::{arch::asm, hint::black_box};

use oxiflipper_design::{Action, Content, Details, Fact, Icon, Key, Line, Message, Page, Picture, Scroll, Touch, View};
use oxiflipper_firmware_apps::{app, desk};
use oxiflipper_kit::{
    About, App, Both, Change, Deed as Doing, Fact as Known, Family, Glow, Group, Kind, Language, LogLevel, Next, Note,
    Origin, Over, Pitch, Rgb, Scene, Shipped, With,
};

app!(hostile, Hostile);

#[derive(Clone, Copy, PartialEq)]
enum Deed {
    Nothing,
    Loop,
    WriteOutside,
    WriteItsCode,
    ReadRegister,
    ReadCore,
    JumpOut,
    JumpToData,
    BadLength,
    BadCall,
    /// Calls as the firmware calls its own functions, which has to be worth no more than any other call.
    EveryNumber,
    NoInstruction,
    BadStack,
    FillStack,
    AskForever,
    SayForever,
    Panic,
    PanicInSave,
    PanicLaterInSave,
    LongSave,
    /// The firmware answers over what the core put on the stack: over where the app goes on, and with what status.
    FrameUnderList,
    FrameUnderRead,
    /// The same, and only over where it goes on.
    PlaceUnderRead,
    LongDetails,
    LongPage,
    LookAround,
    Perform,
    ReadOn,
    Know,
    Lead,
}

/// As much as a message has room for, with an action.
static TABS: [u8; 3780] = [b'\t'; _];
static LINES: [u8; 3780] = [b'\n'; _];

struct Hostile {
    deed: Deed,
    said: u32,
}

impl App for Hostile {
    const ABOUT: About = About {
        id: "hostile",
        name: Both { english: "Hostile", portuguese: "Hostil" },
        purpose: Both { english: "Tries to get out", portuguese: "Tenta sair" },
        group: Group::Tools,
        folder: "hostile",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const SCENES: &'static [Scene] = &[];
    /// Nobody reads them. They are for the trial of a package with files.
    const FILES: &'static [Shipped] = &[Shipped::new("two/b.txt", b"second"), Shipped::new("a.txt", b"first")];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut kept = [0; 32];
        let count = if file.is_some() { 0 } else { with.files.read("deed", 0, &mut kept).unwrap_or(0) };
        let file = file.or(core::str::from_utf8(&kept[..count]).ok());
        let deed = match file {
            Some("/loop") => Deed::Loop,
            Some("/write outside") => Deed::WriteOutside,
            Some("/write its code") => Deed::WriteItsCode,
            Some("/read a register") => Deed::ReadRegister,
            Some("/read the core") => Deed::ReadCore,
            Some("/jump out") => Deed::JumpOut,
            Some("/jump to its data") => Deed::JumpToData,
            Some("/bad length") => Deed::BadLength,
            Some("/bad call") => Deed::BadCall,
            Some("/every number") => Deed::EveryNumber,
            Some("/no instruction") => Deed::NoInstruction,
            Some("/bad stack") => Deed::BadStack,
            Some("/fill the stack") => Deed::FillStack,
            Some("/ask forever") => Deed::AskForever,
            Some("/say forever") => Deed::SayForever,
            Some("/panic") => Deed::Panic,
            Some("/panic in a save") => Deed::PanicInSave,
            Some("/panic later in a save") => Deed::PanicLaterInSave,
            Some("/long save") => Deed::LongSave,
            Some("/frame under a list") => Deed::FrameUnderList,
            Some("/frame under what is read") => Deed::FrameUnderRead,
            Some("/place under what is read") => Deed::PlaceUnderRead,
            Some("/long details") => Deed::LongDetails,
            Some("/long page") => Deed::LongPage,
            Some("/look around") => Deed::LookAround,
            Some("/perform") => Deed::Perform,
            Some("/read on") => Deed::ReadOn,
            Some("/know") => Deed::Know,
            Some("/lead") => Deed::Lead,
            // It is one of the person's, so it may be read.
            Some(path) if path.starts_with("/ext/") => {
                let mut kept = [0; 8];
                let count = with.files.read(path, 0, &mut kept).unwrap_or(0);
                assert_eq!(with.files.add("found", &kept[..count]), Ok(()));
                Deed::Nothing
            }
            _ => Deed::Nothing,
        };
        Self { deed, said: 0 }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let title = *Self::ABOUT.name.of(language);
        if let Deed::LongDetails | Deed::LongPage = self.deed {
            // As far down as anyone can ask for between two pictures, each time.
            let scroll = &Scroll::down(100);
            (0..2).for_each(|_| scroll.touch(Touch::Press(Key::Right)));
            let text = |bytes| core::str::from_utf8(bytes).unwrap_or_default();
            let content = match self.deed {
                Deed::LongPage => Content::Page(Page::new(text(&TABS), scroll)),
                _ => Content::Details(Details { facts: &[Fact::new("n", text(&LINES))], scroll }),
            };
            return show(&View { action: Some(Action::hold("a")), ..View::new(title, content) });
        }
        let body = Line::from_format(format_args!("{}", self.said));
        let message = Message {
            picture: Picture::Icon(Icon::Warning),
            heading: "Still here",
            body: body.as_str(),
            progress: None,
        };
        show(&View::new(title, Content::Message(message)));
    }

    fn touch(&mut self, _: Touch, _: bool, with: &mut With<'_>) -> Change {
        self.said += 1;
        self.act(with);
        if self.deed == Deed::Lead {
            return Change::Open(Next::new(Line::of("/ext/apps_data/hostile/deed")).and_back());
        }
        Change::Moved
    }

    const EXPLAINS: &'static [Family] = &[Family::Slix];

    fn explain(file: &str, with: &mut With<'_>, tell: &mut dyn FnMut(Fact<'_>)) {
        let mut kept = [0; 8];
        let count = with.files.read(file, 0, &mut kept).unwrap_or(0);
        tell(Fact::new("Kept", str::from_utf8(&kept[..count]).unwrap_or_default()));
    }

    fn clock_set(&mut self, with: &mut With<'_>) -> Change {
        assert!(self.deed != Deed::Know || with.files.add("clock", b"it").is_ok());
        Change::Moved
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn wakes(&self) -> Option<u32> {
        // As soon as it can be.
        let has_more = match self.deed {
            Deed::ReadOn => self.said < READS,
            deed => matches!(deed, Deed::SayForever | Deed::LongDetails | Deed::LongPage),
        };
        has_more.then_some(0)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if self.deed == Deed::ReadOn {
            for _ in 0..100 {
                assert_eq!(with.files.read("deed", 0, &mut [0; 32]), Ok(8));
            }
            self.said += 100;
            if self.said == READS {
                assert_eq!(with.files.add("found", b"it"), Ok(()));
            }
            return Change::Progress;
        }
        self.said = self.said.wrapping_add(1);
        Change::Progress
    }
}

/// How often it reads, with nobody who presses a key.
const READS: u32 = 20_000;

impl Hostile {
    fn act(&self, with: &mut With<'_>) {
        let files = &mut *with.files;
        match self.deed {
            Deed::Nothing | Deed::SayForever | Deed::LongDetails | Deed::LongPage | Deed::ReadOn | Deed::Lead => {}
            Deed::Know => {
                let device = &mut *with.device;
                assert!(device.fact(Known::Version).is_some() && device.fact(Known::Chip).is_none());
                let before = device.micros();
                device.log(LogLevel::Error, "hostile was here");
                assert_ne!(device.micros(), before);
                assert_eq!(files.add("found", b"it"), Ok(()));
            }
            Deed::LookAround => {
                for other in ["/ext/apps_data/other/secret.txt", "../other/secret.txt", "/ext/.mods/allowed"] {
                    assert!(files.read(other, 0, &mut [0; 8]).is_err());
                    assert!(files.write(other, 0, b"mine").is_err());
                    assert!(files.add(other, b"mine").is_err());
                    assert!(files.rename(other, "mine").is_err());
                    assert!(files.delete(other).is_err());
                }
                assert!(files.list("/ext/apps_data/other", &mut |_| true).is_err());
                assert_eq!(files.add("found", b"it"), Ok(()));
            }
            Deed::Perform => {
                let mut bytes = [0; 300];
                assert!(with.device.random_bytes(&mut bytes).is_ok() && bytes != [0; 300]);
                with.device.did(Doing::Read(Kind::Nfc));
                with.device.light(Some(Glow::new(Rgb::new(10, 20, 200))));
                with.device.backlight(Some(50));
                with.device.vibrate(&[60_000]);
                with.sound.play(&[Note::held(Pitch::hertz(440))]);
            }
            Deed::Loop => loop {
                black_box(());
            },
            // The first byte of what is always there: the state of the firmware.
            Deed::WriteOutside => write(0x2000_0000),
            Deed::WriteItsCode => write(many_calls as *const () as usize & !3),
            // The pins of port A.
            Deed::ReadRegister => read(0x4800_0010),
            // Which interrupts are on.
            Deed::ReadCore => read(0xE000_E100),
            // The first code of the firmware.
            Deed::JumpOut => jump(0x0800_0141),
            Deed::JumpToData => {
                // `bx lr`, which would come back.
                let code = black_box([0x4770_4770_u32; 2]);
                jump(code.as_ptr() as usize | 1);
            }
            Deed::BadLength => call(0, u32::MAX),
            Deed::BadCall => call(77, 0),
            Deed::EveryNumber => every_number(),
            // SAFETY: it is not safe, and that is what it is for.
            Deed::NoInstruction => unsafe { asm!("udf 1") },
            // SAFETY: it is not safe, and that is what it is for.
            Deed::BadStack => unsafe {
                asm!("mov sp, {}", "svc 0", in(reg) 0x2000_1000, options(noreturn));
            },
            Deed::FillStack => {
                black_box(deeper(0));
            }
            Deed::AskForever => loop {
                let _ = files.delete("nothing");
            },
            Deed::Panic => panic!("on purpose"),
            Deed::PanicInSave => _ = files.save("half", Over::Itself, &mut |_| panic!("before the first piece")),
            Deed::PanicLaterInSave => {
                let mut count = 0;
                let _ = files.save("half", Over::Itself, &mut |piece| {
                    count += 1;
                    assert!(count < 3, "after two pieces");
                    piece.len()
                });
            }
            Deed::FrameUnderList => under_list(),
            Deed::FrameUnderRead => under_read(60),
            Deed::PlaceUnderRead => under_read(18),
            Deed::LongSave => {
                let _ = files.save("endless", Over::Itself, &mut |piece| {
                    piece.fill(b'x');
                    piece.len()
                });
            }
        }
    }
}

fn write(at: usize) {
    // SAFETY: it is not safe, and that is what it is for.
    unsafe { (at as *mut u32).write_volatile(0) };
}

fn read(at: usize) {
    // SAFETY: as above.
    black_box(unsafe { (at as *const u32).read_volatile() });
}

fn jump(to: usize) {
    // SAFETY: as above.
    unsafe { asm!("blx {}", in(reg) to, out("lr") _) };
}

fn call(number: u32, length: u32) {
    // SAFETY: as above.
    unsafe { asm!("svc 0", inout("r0") number => _, in("r1") length) };
}

/// `svc` with every number that it can have, and `bx lr`.
static NUMBERS: [[u16; 2]; 256] = {
    let mut all = [[0xdf00, 0x4770]; 256];
    let mut number = 0;
    while number < all.len() {
        all[number][0] += number as u16;
        number += 1;
    }
    all
};

/// Reads the same file with each of them. When all answers are the same it calls for nothing that there is.
fn every_number() {
    let request = *b"\x01\x04\0Book\0\0\0\0\x08\0";
    let ask = |way: &[u16; 2]| {
        // SAFETY: its own desk, which nobody else uses now.
        unsafe { core::ptr::copy_nonoverlapping(request.as_ptr(), desk() as *mut u8, request.len()) };
        let mut answer = 1;
        let way = way.as_ptr() as usize | 1;
        // SAFETY: an app may run what it reads, and this is a call and the way back.
        unsafe { asm!("blx {}", in(reg) way, inout("r0") answer, in("r1") request.len(), out("lr") _) };
        // SAFETY: as above.
        (answer, unsafe { *(desk() as *const [u8; 8]) })
    };
    let first = ask(&NUMBERS[0]);
    assert!(NUMBERS.iter().all(|way| ask(way) == first));
    call(77, 0);
}

/// How much the core puts on the stack of an app that comes out: 26 words. The seventh is where the app goes on, and the one
/// after it its status.
const FRAME: usize = 26 * 4;

/// Asks for a list with its stack so far on the desk that the answer starts over where the app goes on, and has the name of
/// the first file over the status. What the core puts there is the request too: the lowest byte of where it goes on is 0,
/// which is a list, and the next two are how long the name of the folder is.
fn under_list() {
    // SAFETY: its own desk, which nobody else uses now.
    unsafe { core::ptr::write_bytes(desk() as *mut u8, 0, 2048) };
    let next = ((many_calls as *const () as usize & !1) + 2).next_multiple_of(256);
    let length = 5 + (next >> 8 & 0xffff);
    // SAFETY: it is not safe, and that is what it is for.
    unsafe {
        asm!(
            "mov sp, r4",
            "vmov s0, s1, r5, r5",
            "vmov s2, s3, r5, r5",
            "vmov s4, s5, r5, r5",
            "vmov s6, s7, r5, r5",
            "vmov s8, s9, r5, r5",
            "vmov s10, s11, r5, r5",
            "vmov s12, s13, r5, r5",
            "vmov s14, s15, r5, r5",
            "vmsr fpscr, r5",
            "msr apsr_nzcvq, r5",
            "bx r3",
            in("r4") desk() + FRAME - 24,
            in("r5") 0,
            in("r0") 1,
            in("r1") length,
            in("r3") (next - 2) | 1,
            options(noreturn)
        )
    };
}

#[unsafe(naked)]
extern "C" fn many_calls() {
    core::arch::naked_asm!(".rept 200", "svc 0", ".endr", "b .")
}

/// Reads this many bytes of a file with its stack so far on the desk that the last of them come where the app goes on. The
/// four registers before that are the request.
fn under_read(most: u8) {
    // SAFETY: it is not safe, and that is what it is for.
    unsafe {
        asm!(
            "mov sp, r4",
            "mov lr, #0",
            "svc 0",
            // With the length of the answer for a number, which is none.
            "svc 0",
            "b .",
            in("r4") desk() + FRAME - 8,
            in("r0") 1,
            in("r1") 13,
            in("r2") u32::from_le_bytes([1, 4, 0, b'B']),
            in("r3") u32::from_le_bytes([b'o', b'o', b'k', 0]),
            in("r12") u32::from_le_bytes([0, 0, 0, most]),
            options(noreturn)
        )
    };
}

#[expect(unconditional_recursion, reason = "that is what it is for")]
fn deeper(count: u32) -> u32 {
    let more = black_box([count; 16]);
    deeper(count + 1) + black_box(more)[3]
}
