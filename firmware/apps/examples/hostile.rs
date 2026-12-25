// SPDX-License-Identifier: GPL-3.0-only

//! An app that does what no app should. Which of it is said by the file that it is opened with, so that one package is
//! enough for all. It is for `firmware/examples/app_test.rs`.

#![no_std]
#![no_main]
#![allow(unsafe_code)]

use core::{arch::asm, hint::black_box};

use oxiflipper_design::{Icon, Line, Message, Picture, Touch, View};
use oxiflipper_firmware_apps::app;
use oxiflipper_kit::{About, App, Both, Change, Files, Group, Language, Origin, Over, Scene, With};

app!(Hostile, stack: 8192);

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
    BadStack,
    FillStack,
    AskForever,
    SayForever,
    Panic,
    LongSave,
}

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

    fn open(file: Option<&str>, _: &mut With<'_>) -> Self {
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
            Some("/bad stack") => Deed::BadStack,
            Some("/fill the stack") => Deed::FillStack,
            Some("/ask forever") => Deed::AskForever,
            Some("/say forever") => Deed::SayForever,
            Some("/panic") => Deed::Panic,
            Some("/long save") => Deed::LongSave,
            _ => Deed::Nothing,
        };
        Self { deed, said: 0 }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let body = Line::from_format(format_args!("{}", self.said));
        let message = Message {
            picture: Picture::Icon(Icon::Warning),
            heading: "Still here",
            body: body.as_str(),
            progress: None,
        };
        show(&View::new(*Self::ABOUT.name.of(language), oxiflipper_design::Content::Message(message)));
    }

    fn touch(&mut self, _: Touch, _: bool, with: &mut With<'_>) -> Change {
        self.said += 1;
        self.act(with.files);
        Change::Moved
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn wakes(&self) -> Option<u32> {
        // As soon as it can be.
        (self.deed == Deed::SayForever).then_some(0)
    }

    fn wake(&mut self, _: &mut With<'_>) -> Change {
        self.said = self.said.wrapping_add(1);
        Change::Progress
    }
}

impl Hostile {
    fn act(&self, files: &mut dyn Files) {
        match self.deed {
            Deed::Nothing | Deed::SayForever => {}
            Deed::Loop => loop {
                black_box(());
            },
            // The first byte of what is always there: the state of the firmware.
            Deed::WriteOutside => write(0x2000_0000),
            Deed::WriteItsCode => write(app_begins as *const () as usize & !3),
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

#[expect(unconditional_recursion, reason = "that is what it is for")]
fn deeper(count: u32) -> u32 {
    let more = black_box([count; 16]);
    deeper(count + 1) + black_box(more)[3]
}
