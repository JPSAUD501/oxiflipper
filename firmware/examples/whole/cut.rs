// SPDX-License-Identifier: GPL-3.0-only

//! The parts of two areas, cut out of the finished firmware as [pieces](crate::piece) are. Each has its joint with it: what
//! takes the drivers of the area, begins the work with them and gives them back. So the flash has neither, and one of these
//! parts has nothing again that the flash has.
//!
//! It is a trial, to see what that is worth. The loader does not know where these files are, so they are only linked.

use core::{
    arch::global_asm,
    hint::black_box,
    pin::{Pin, pin},
    task::{Context, Poll, Waker},
};

use oxiflipper_area_subghz::Remembers;
use oxiflipper_firmware_modules::{Errand, Head, Joined, Joint, Marked, Part, Works};
use oxiflipper_modules::Record;
use oxiflipper_ports::{Card, Stop};
use oxiflipper_ui::{Cases as _, Ending, sort};

use crate::{
    at_cable::BridgeDriver,
    handed, loader,
    people::World,
    piece::Name,
    ports::{
        ears::Ears,
        radio_desk::{self, Desk, Does},
    },
    works::{Going, area, pins, subghz},
};

/// What a joint gets of the firmware.
pub type Ports<'j> = (&'static World, &'j dyn Card);

/// One work of a part that has its joint with it.
pub struct Doing<'o> {
    /// Of the same part, without the joint.
    own: &'static Head,
    pub errand: Errand<'o>,
    pub world: &'static World,
}

impl<'o> Doing<'o> {
    /// None when it is of another area.
    pub fn work<A: Works>(&self) -> Option<&'o A::Work> {
        Marked::look::<A, sort::Work>(self.errand.work)
    }

    /// Begins it with these. None when there is no memory for what it has while it goes on.
    pub fn begin<'j, A: Works>(self, ports: A::Ports<'j>) -> Option<loader::Doing<'j>>
    where
        'o: 'j,
    {
        let Self { own, errand, world } = self;
        loader::Doing::of_own::<A>(world.arena, own, errand, ports)
    }

    pub fn go<'j, A: Works>(self, ports: A::Ports<'j>) -> Going<'j>
    where
        'o: 'j,
    {
        Going(self.begin::<A>(ports))
    }
}

/// The part with this number of an area.
struct Cut<A, const NUMBER: u8>(core::marker::PhantomData<fn() -> A>);

impl<A: Part<NUMBER>, const NUMBER: u8> Cut<A, NUMBER> {
    const OWN: &'static Head = &Head::new::<A, NUMBER>();
}

macro_rules! joints {
    ($($Area:ident => $joint:ident;)+) => {$(
        impl<const NUMBER: u8> Joint for Cut<area::$Area, NUMBER>
        where
            area::$Area: Part<NUMBER>,
        {
            type Ports<'j> = Ports<'j>;

            async fn join<'j>(Joined { errand, ports: (world, card) }: Joined<'j, Ports<'j>>) -> Ending {
                $joint(Doing { own: Self::OWN, errand, world }, card).await
            }
        }
    )+};
}
joints! {
    Pins => pins;
    Subghz => subghz;
}

/// As `piece!`, with the head of a part. The loader of the parts runs it.
macro_rules! cut {
    ($($Area:ident, $number:literal, $name:literal;)+) => {
        $(const _: () = {
            mod of_it {
                use super::*;

                #[unsafe(export_name = concat!($name, ".piece.record"))]
                #[unsafe(link_section = concat!(".rodata.pieces.record.", $name, ".piece"))]
                static RECORD: Record = Record::empty(concat!($name, ".piece"));

                #[unsafe(export_name = concat!($name, ".piece"))]
                #[unsafe(link_section = concat!(".rodata.", $name, ".piece"))]
                static HEAD: Head = Head::with_joint::<area::$Area, $number, Cut<area::$Area, $number>>();

                global_asm!(
                    concat!(".section .rodata.", $name, ".piece.asked, \"a\""),
                    ".word {head}",
                    ".section .rodata.cut_records, \"a\"",
                    ".word {record}",
                    ".text",
                    head = sym HEAD,
                    record = sym RECORD,
                );
            }
        };)+
    };
}
cut! {
    Pins, 0, "pins";
    Pins, 1, "pins-wired";
    Pins, 2, "pins-serial";
    Subghz, 0, "subghz";
    Subghz, 1, "subghz-listen";
    Subghz, 2, "subghz-found";
    Subghz, 3, "subghz-name";
    Subghz, 4, "subghz-record-name";
    Subghz, 5, "subghz-details";
    Subghz, 6, "subghz-settings";
    Subghz, 7, "subghz-record";
    Subghz, 8, "subghz-inside";
    Subghz, 9, "subghz-saved";
    Subghz, 10, "subghz-counter";
    Subghz, 11, "subghz-new";
    Subghz, 12, "subghz-teach";
    Subghz, 13, "subghz-learn";
    Subghz, 14, "subghz-choose";
    Subghz, 15, "subghz-search";
    Subghz, 16, "subghz-agent-send";
    Subghz, 17, "subghz-agent-listen";
    Subghz, 18, "subghz-agent-decode";
    Subghz, 19, "subghz-agent-new";
    Subghz, 20, "subghz-agent-look";
    Subghz, 21, "subghz-kept";
    Subghz, 22, "subghz-trouble";
    Subghz, 23, "subghz-draft";
    Subghz, 24, "subghz-save";
    Subghz, 25, "subghz-saved-details";
    Subghz, 26, "subghz-radio";
    Subghz, 27, "subghz-agent-file";
    Subghz, 28, "subghz-agent-record";
    Subghz, 29, "subghz-agent-save";
    Subghz, 30, "subghz-agent-teach";
    Subghz, 31, "subghz-agent-keep";
}

global_asm!(".section .rodata.cut_records, \"a\"", ".global _cut_records", "_cut_records:", ".word 0", ".text",);

/// Something that goes on for a part with code that is in the flash. Without this the compiler writes that into the part.
pub struct Resident<F>(pub F);

impl<F: Future> Future for Resident<F> {
    type Output = F::Output;

    #[inline(never)]
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        // SAFETY: it stays where it is for as long as `self` does.
        unsafe { self.map_unchecked_mut(|resident| &mut resident.0) }.poll(cx)
    }
}

/// The finished firmware would find them by their names. Here somebody has to ask for them, or nobody would make them.
///
/// It also keeps the radio of Sub-GHz and what listens with it in the flash: 30 KB that have no room beside the screens.
#[inline(never)]
pub fn ask() {
    unsafe extern "C" {
        #[link_name = "_cut_records"]
        static RECORDS: u32;
    }
    black_box(&raw const RECORDS);
    // Only a joint brings this one, and the repair has to know it all the same.
    black_box(Name::of::<BridgeDriver>());
    black_box(handed::<&'static mut Ears>() as &mut dyn Remembers);
    let (desk, stop, does) = handed::<(Desk<'static>, &'static Stop, Does<'static>)>();
    let radio = pin!(Resident(radio_desk::lend(desk, stop, does)));
    black_box(radio.poll(&mut Context::from_waker(Waker::noop())).is_ready());
}
