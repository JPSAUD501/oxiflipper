// SPDX-License-Identifier: GPL-3.0-only

use std::{cell::RefCell, collections::VecDeque};

use embassy_futures::{
    join::join,
    select::{Either, select},
};
use oxiflipper_design::{Align, Canvas, Frame, Icon, Moment, Text, Turn, Weight, theme::Theme};
use oxiflipper_ports::{Desk, Files, serve};
use oxiflipper_pretend::{Device, Pause, run};
use oxiflipper_storage::Storage;
use oxiflipper_theme::{ThemeName, Unused, Wardrobe, move_old};

use support::{Bench, Boxed, Flash, font, prepared};

mod support;

/// Does something with the files of the card, while somebody answers.
fn on_card<T>(device: &Device, work: impl AsyncFnOnce(&Desk) -> T) -> T {
    let (desk, storage) = (Desk::new(), RefCell::new(Storage::new(device.card.clone())));
    run(storage.borrow_mut().mount()).expect("a card");
    match run(select(
        serve(async || storage.borrow_mut(), &[&desk], Box::leak(Box::default()), &device.clock),
        work(&desk),
    )) {
        Either::First(never) => never,
        Either::Second(result) => result,
    }
}

fn fetch(device: &Device, flash: &Flash, wardrobe: &Wardrobe<Flash>) -> Result<(), Unused> {
    on_card(device, async |desk| {
        let bench = Bench { desk, flash: flash.clone(), jobs: RefCell::default() };
        wardrobe.fetch(&bench).await
    })
}

fn name(name: &str) -> ThemeName {
    Text::whole(name).expect("it fits")
}

/// Capitals, digits and small letters, of which all are this wide. The small ones reach below the line.
fn boxes(width: u8) -> Vec<u8> {
    let boxed = |code, height, below| Boxed { code, width, height, below };
    let digits = (b'0'..=b'9').map(|code| boxed(code, 7, 0));
    let capitals = (b'A'..=b'Z').map(|code| boxed(code, 7, 0));
    let letters = [boxed(b' ', 0, 0)].into_iter().chain(digits).chain(capitals);
    font(&letters.chain((b'a'..=b'z').map(|code| boxed(code, 7, 2))).collect::<Vec<_>>())
}

fn put(device: &Device, theme: &str, file: &[u8]) {
    device.card.put(&format!("asset_packs/{theme}/.oxi.theme"), file);
}

/// What the screens have, as whoever draws them keeps it.
fn worn(wardrobe: &Wardrobe<Flash>) -> Option<Theme<'static>> {
    let mut worn = None;
    wardrobe.dress(|theme| worn = theme);
    worn
}

/// The dots of a text, from its left end on.
fn write(theme: Option<Theme<'_>>, text: &str) -> Vec<(usize, usize)> {
    let mut frame = Frame::new();
    Canvas::new(&mut frame, Turn::Landscape, Moment::default()).in_theme(theme.as_ref()).write(
        text,
        0,
        10,
        Align::Left,
        Weight::Regular,
    );
    (0..128).flat_map(|x| (0..64).map(move |y| (x, y))).filter(|(x, y)| frame.is_dark(*x, *y)).collect()
}

fn box_of(columns: std::ops::Range<usize>, rows: std::ops::Range<usize>) -> Vec<(usize, usize)> {
    columns.flat_map(|x| rows.clone().map(move |y| (x, y))).collect()
}

#[test]
fn the_letters_and_icons_of_the_card_are_there_without_it() {
    let (device, flash) = (Device::new(), Flash::new());
    // The better name of the two for one place comes last, and one icon is for nothing here.
    let icons = [("Archive/js_script_10px", 10, 10), ("Archive/Apps_10px", 5, 3), ("Settings/Else", 16, 16)];
    put(&device, "Boxes", &prepared(1, &[("Secondary", boxes(4))], &icons));

    let wardrobe = Wardrobe::new(flash.clone(), name(""));
    assert!(worn(&wardrobe).is_none());
    wardrobe.choose(name("Boxes"));
    assert_eq!(fetch(&device, &flash, &wardrobe), Ok(()));

    let restarted = Wardrobe::new(flash.clone(), name("Boxes"));
    let theme = worn(&restarted);
    assert_eq!(write(theme, "I1"), [box_of(0..4, 10..17), box_of(5..9, 10..17)].concat());
    assert_eq!(write(theme, "g"), box_of(0..4, 12..19));
    // A text with a letter that is not there is ours, all of it.
    assert_eq!(write(theme, "Iê"), write(None, "Iê"));

    let mut frame = Frame::new();
    let theme = theme.expect("it is there");
    let canvas = Canvas::new(&mut frame, Turn::Landscape, Moment::default()).in_theme(Some(&theme));
    assert_eq!(canvas.icon(Icon::Mod).dots().collect::<Vec<_>>().len(), 5 * 3);
    assert_eq!(canvas.icon(Icon::Program).dots().count(), 81);
    assert_eq!(canvas.icon(Icon::Star).bits(), Icon::Star.drawing().bits());

    assert!(worn(&Wardrobe::new(flash.clone(), name("Other"))).is_none());
    flash.damage(900);
    assert!(worn(&Wardrobe::new(flash, name("Boxes"))).is_none(), "one bit is wrong");
}

#[test]
fn a_loss_of_power_leaves_ours_and_the_next_start_has_the_theme() {
    let device = Device::new();
    put(&device, "Old", &prepared(1, &[("Primary", boxes(6))], &[]));
    put(&device, "New", &prepared(2, &[("Primary", boxes(5)), ("Secondary", boxes(4))], &[("Archive/ir_10px", 9, 9)]));
    for cut in 0.. {
        let flash = Flash::new();
        assert_eq!(fetch(&device, &flash, &Wardrobe::new(flash.clone(), name("Old"))), Ok(()));
        flash.cut_after(cut);
        let wardrobe = Wardrobe::new(flash.clone(), name("Old"));
        wardrobe.choose(name("New"));
        let result = fetch(&device, &flash, &wardrobe);
        if !flash.is_gone() {
            assert_eq!(result, Ok(()));
            assert!(cut > 100, "it wrote only {cut} times");
            break;
        }
        assert_eq!(result, Err(Unused::NotWritten));
        assert!(worn(&wardrobe).is_none(), "cut {cut}");
        flash.restart();
        assert!(worn(&Wardrobe::new(flash.clone(), name("Old"))).is_none(), "cut {cut}");
        let restarted = Wardrobe::new(flash.clone(), name("New"));
        assert!(worn(&restarted).is_none(), "cut {cut}");
        assert_eq!(fetch(&device, &flash, &restarted), Ok(()), "cut {cut}");
        assert_eq!(write(worn(&restarted), "I"), box_of(0..4, 10..17), "cut {cut}");
    }
}

#[test]
fn a_file_that_makes_no_sense_is_never_written() {
    let device = Device::new();
    let whole = prepared(7, &[("Primary", boxes(5)), ("Secondary", boxes(4))], &[("Archive/ir_10px", 9, 9)]);
    let flash = Flash::new();
    let try_with = |file: &[u8]| {
        put(&device, "Cut", file);
        let wardrobe = Wardrobe::new(flash.clone(), name("Cut"));
        let result = fetch(&device, &flash, &wardrobe);
        (result, worn(&wardrobe).is_some())
    };
    let blocks = [16, 16 + 4 + 7 + boxes(5).len(), whole.len() - 4 - 15 - 20];
    for length in (17..whole.len()).step_by(37).filter(|length| !blocks.contains(length)) {
        assert_eq!(try_with(&whole[..length]), (Err(Unused::Damaged), false), "{length} bytes");
    }
    // The dots of a letter end before they should.
    let mut short = whole.clone();
    short[16 + 4 + 7 + 23 + 1] = 5;
    assert_eq!(try_with(&short), (Err(Unused::Damaged), false));
    assert_eq!(try_with(b"OXTH\x02 of another version"), (Err(Unused::NotPrepared), false));
    assert_eq!(flash.changes(), 0);
    assert_eq!(try_with(&whole), (Ok(()), true));
}

#[test]
fn a_theme_with_too_many_letters_goes_without_the_last_of_them() {
    let (device, flash) = (Device::new(), Flash::new());
    // They are 14 dots wide, so three of these fonts take nearly all there is.
    let all = (b' '..=u8::MAX).map(|code| Boxed { code, width: 13, height: 7, below: 0 }).collect::<Vec<_>>();
    let fonts = ["Keyboard", "Primary", "BigNumbers", "Secondary"].map(|file| (file, font(&all)));
    put(&device, "Large", &prepared(1, &fonts, &[]));
    let wardrobe = Wardrobe::new(flash.clone(), name("Large"));
    assert_eq!(fetch(&device, &flash, &wardrobe), Ok(()));
    assert!(worn(&wardrobe).is_some());
}

#[test]
fn it_starts_over_after_a_job_and_after_another_choice() {
    let (device, flash) = (Device::new(), Flash::new());
    for (theme, width) in [("A", 4), ("B", 3), ("C", 2)] {
        put(&device, theme, &prepared(width.into(), &[("Secondary", boxes(width))], &[]));
    }
    let wardrobe = Wardrobe::new(flash.clone(), name("A"));
    assert_eq!(fetch(&device, &flash, &wardrobe), Ok(()));
    assert!(worn(&wardrobe).is_some());
    let before = flash.changes();

    wardrobe.choose(name("B"));
    let person = async {
        for _ in 0..1000 {
            Pause::default().await;
        }
        assert_eq!(flash.changes(), before, "the screens still draw with it");
        assert!(worn(&wardrobe).is_none());
        // Here the job was, and it is written again. Then they choose another one.
        while flash.changes() < before + 60 {
            Pause::default().await;
        }
        assert!(worn(&wardrobe).is_none());
        wardrobe.choose(name("C"));
    };
    let result = on_card(&device, async |desk| {
        let jobs = RefCell::new(VecDeque::from([before + 40]));
        let bench = Bench { desk, flash: flash.clone(), jobs };
        let (result, ()) = join(wardrobe.fetch(&bench), person).await;
        assert!(bench.jobs.borrow().is_empty());
        result
    });
    assert_eq!(result, Ok(()));
    assert_eq!(write(worn(&wardrobe), "I"), box_of(0..2, 10..17));

    // The one that is there is not written again, but when its files are others it is.
    let changes = flash.changes();
    let choose = || {
        wardrobe.choose(name("C"));
        let draw = async {
            loop {
                wardrobe.news().await;
                worn(&wardrobe);
            }
        };
        on_card(&device, async |desk| {
            let bench = Bench { desk, flash: flash.clone(), jobs: RefCell::default() };
            match select(wardrobe.fetch(&bench), draw).await {
                Either::First(result) => result,
                Either::Second(never) => never,
            }
        })
    };
    assert_eq!(choose(), Ok(()));
    assert_eq!(flash.changes(), changes);
    assert_eq!(write(worn(&Wardrobe::new(flash.clone(), name("C"))), "I"), box_of(0..2, 10..17));
    put(&device, "C", &prepared(9, &[("Secondary", boxes(1))], &[]));
    assert_eq!(choose(), Ok(()));
    assert_eq!(write(worn(&Wardrobe::new(flash.clone(), name("C"))), "I"), box_of(0..1, 10..17));
}

#[test]
fn old_themes_come_to_the_others_unless_the_name_is_taken() {
    let device = Device::new();
    device.card.put("dolphin_custom/Old/Anims/manifest.txt", b"old");
    device.card.put("dolphin_custom/Both/Fonts/Primary.u8f", b"old");
    device.card.put("dolphin_custom/.hidden/note", b"old");
    device.card.put("asset_packs/Both/Fonts/Primary.u8f", b"new");
    assert_eq!(on_card(&device, async |desk| move_old(&mut Files::new(desk)).await), Ok(()));
    assert_eq!(device.card.file("asset_packs/Old/Anims/manifest.txt").as_deref(), Some(&b"old"[..]));
    assert_eq!(device.card.file("asset_packs/Both/Fonts/Primary.u8f").as_deref(), Some(&b"new"[..]));
    assert_eq!(device.card.file("dolphin_custom/Both/Fonts/Primary.u8f").as_deref(), Some(&b"old"[..]));
    let mut left = device.card.names("dolphin_custom");
    left.sort();
    assert_eq!(left, [".hidden", "Both"]);
}
