// SPDX-License-Identifier: GPL-3.0-only

//! What is refused before the first write, and what is read of the packages of others.

mod common;

use std::collections::BTreeMap;

use common::{Flipper, made_up, ours, package, package_of_another, theirs};
use oxiflipper_bundle::{archive, dfu, gzip};
use oxiflipper_pretend::run as finish;
use oxiflipper_rescue::{Crc, PAGE, PackageReader, Page};
use oxiflipper_storage::{Blocks as _, Storage};
use oxiflipper_update::{
    Checked, Device, PICTURES, Part, Problem, Reason, Step, UNTOLD, Unpacker, Workspace, check, check_files,
};
use proptest::prelude::*;

type Files = BTreeMap<String, Vec<u8>>;

const DEVICE: Device = Device { target: 7, end: Page::COUNT, options: [0; 128], radio: None };

fn checked(files: &Files, device: &Device) -> Result<Checked, Problem> {
    let flipper = Flipper::new(&ours(2, PAGE));
    flipper.put("it", files);
    let mut storage = Storage::new(flipper.card.clone());
    let mut work = Box::new(Workspace::new());
    finish(async {
        storage.mount().await.expect("a card");
        let mut checked = check(&mut storage, "update/it/update.fuf", device, &mut work.desk()).await?;
        check_files(&mut storage, &mut checked, &mut work).await?;
        Ok(checked)
    })
}

/// Tries to install it, and sees that neither the flash nor the settings changed.
fn refused(files: &Files) -> Problem {
    let old = ours(2, PAGE);
    let mut flipper = Flipper::new(&old);
    flipper.put("it", files);
    flipper.ask("it");
    let before = flipper.chip.bytes.clone();
    let problem = flipper.update().expect_err("it should be refused");
    assert_eq!(flipper.chip.power.writes, 0);
    assert!(flipper.chip.bytes == before);
    problem
}

fn why(files: &Files) -> (Step, Reason, Option<Part>) {
    let Problem { step, reason, part, .. } = refused(files);
    (step, reason, part)
}

fn good() -> Files {
    package(Some(&ours(3, 2 * PAGE + 9)), &[("apps/snake.txt", "a snake")]).files()
}

fn with_line(line: &str) -> Files {
    let mut files = good();
    change_line(&mut files, line);
    files
}

/// The description with a line in the place of the one that has the same key.
fn change_line(files: &mut Files, line: &str) {
    let key = &line[..=line.find(':').expect("a key")];
    let text = String::from_utf8(files["update.fuf"].clone()).expect("a text");
    let lines = text.lines().map(|old| if old.starts_with(key) { line } else { old });
    let text = lines.collect::<Vec<_>>().join("\n");
    files.insert("update.fuf".to_owned(), text.into_bytes());
}

fn with(name: &str, bytes: Vec<u8>) -> Files {
    let mut files = good();
    files.insert(name.to_owned(), bytes);
    files
}

fn without(name: &str) -> Files {
    let mut files = good();
    files.remove(name);
    files
}

#[test]
fn a_package_that_is_for_something_else_is_refused() {
    let description = Some(Part::Description);
    let model = Reason::OtherModel(18);
    assert_eq!(why(&with_line("Target: 18")), (Step::Package, model, description));
    assert_eq!(why(&with_line("Version: 1")), (Step::Package, Reason::TooOld(1), description));
    assert_eq!(why(&with_line("Filetype: Flipper SubGhz Key File")), (Step::Package, Reason::NotWhole, description));
    assert_eq!(why(&with_line("Loader CRC: 00 11")), (Step::Package, Reason::NotWhole, description));
    // A device whose one-time memory is empty takes a package for any model.
    assert!(checked(&with_line("Target: 18"), &Device { target: 0, ..DEVICE }).is_ok());
}

#[test]
fn a_package_with_a_file_that_is_missing_or_was_changed_is_refused() {
    for (name, part) in
        [("updater.bin", Part::Loader), ("firmware.dfu", Part::Firmware), ("resources.tar.gz", Part::Resources)]
    {
        assert_eq!(why(&without(name)), (Step::Check, Reason::NotWhole, Some(part)));
        let whole = &good()[name];
        for at in [whole.len() / 2, whole.len() / 3] {
            let mut bytes = whole.clone();
            bytes[at] ^= 0x10;
            assert_eq!(why(&with(name, bytes)), (Step::Check, Reason::Damaged, Some(part)), "{name} at {at}");
        }
        for length in [0, 1, 9, whole.len() / 2, whole.len() - 1] {
            let (step, _, there) = why(&with(name, whole[..length].to_vec()));
            assert_eq!((step, there), (Step::Check, Some(part)), "{name} with {length} bytes");
        }
    }
    assert_eq!(why(&without("update.fuf")).0, Step::Package);
}

/// The sum of each is right, so it is not what refuses them.
#[test]
fn a_file_that_is_no_firmware_for_this_chip_is_refused() {
    let whole = &good()["firmware.dfu"];
    let end = whole.len() - 16;
    // Its mark, its version, its length, the mark of the firmware, and then the product, the vendor and the version of
    // the end.
    for (at, reason) in [
        (0, Reason::NotWhole),
        (5, Reason::NotWhole),
        (6, Reason::NotWhole),
        (11, Reason::NotWhole),
        (end + 2, Reason::OtherModel(0)),
        (end + 4, Reason::OtherModel(0)),
        (end + 6, Reason::NotWhole),
        (end + 8, Reason::NotWhole),
    ] {
        let mut file = whole.clone();
        file[at] ^= 1;
        let sum = !Crc::of(&file[..end + 12]);
        file[end + 12..].copy_from_slice(&sum.to_le_bytes());
        assert_eq!(why(&with("firmware.dfu", file)), (Step::Check, reason, Some(Part::Firmware)), "at {at}");
    }
}

/// Its sum, as a description has it.
fn sum_of(stack: &[u8]) -> String {
    Crc::of(stack).to_le_bytes().map(|byte| format!("{byte:02X}")).join(" ")
}

/// Without the sum of it.
fn with_radio(stack: &[u8]) -> Files {
    let mut files = with("radio.bin", stack.to_vec());
    for line in ["Radio: radio.bin", "Radio address: 00 70 0D 08", "Radio version: 01 14 00 00 02 03"] {
        change_line(&mut files, line);
    }
    files
}

#[test]
fn a_radio_stack_in_a_package_is_checked_and_left_alone() {
    let stack = vec![0x5a; 9000];
    let mut files = with_radio(&stack);
    assert_eq!(why(&files), (Step::Check, Reason::Damaged, Some(Part::Radio)));
    change_line(&mut files, &format!("Radio CRC: {}", sum_of(&stack)));
    let radio = checked(&files, &DEVICE).expect("a package").package.radio;
    assert_eq!((radio.address, radio.version), (0x080d_7000, [1, 20, 0, 0, 2, 3]));
    for (there, is_other) in [(None, false), (Some([1, 20, 0, 0, 2, 3]), false), (Some([1, 20, 0, 0, 2, 1]), true)] {
        let device = Device { radio: there, ..DEVICE };
        assert_eq!(checked(&files, &device).expect("a package").has_other_radio, is_other, "{there:?}");
    }

    let mut flipper = Flipper::new(&ours(2, PAGE));
    flipper.put("it", &files);
    flipper.ask("it");
    let stack = usize::from(Page::COUNT) * PAGE;
    let before = flipper.chip.bytes[stack..].to_vec();
    flipper.update().expect("an update");
    assert!(flipper.chip.bytes[stack..] == before);
}

#[test]
fn a_card_that_cannot_be_read_says_which_file_it_was_about() {
    let radio = made_up(8, Page::START, 9000);
    let mut files = with_radio(&radio);
    change_line(&mut files, &format!("Radio CRC: {}", sum_of(&radio)));
    for (name, part) in [
        ("updater.bin", Part::Loader),
        ("firmware.dfu", Part::Firmware),
        ("radio.bin", Part::Radio),
        ("resources.tar.gz", Part::Resources),
    ] {
        let mut flipper = Flipper::new(&ours(2, PAGE));
        flipper.put("it", &files);
        flipper.ask("it");
        // One block, as near to the middle as there is one.
        let file = &files[name];
        let piece = &file[file.len() / 2 / 512 * 512..];
        let is_it = |block: &[u8; 512]| block.iter().zip(piece).all(|(there, wanted)| there == wanted);
        let block = finish(async {
            let mut card = flipper.card.clone();
            let mut block = [[0; 512]];
            for at in 0..card.count() {
                card.read(at, &mut block).await.expect("a card");
                if is_it(&block[0]) {
                    return at;
                }
            }
            panic!("{name} is on the card")
        });
        flipper.card.damage(block);
        let problem = flipper.update().expect_err("it cannot be read");
        assert_eq!((problem.step, problem.reason, problem.part), (Step::Check, Reason::CardRead, Some(part)));
        assert_eq!(flipper.chip.power.writes, 0, "{name}");
    }
}

#[test]
fn a_name_that_leads_out_of_the_folder_is_refused() {
    for line in ["Firmware: ../it/firmware.dfu", "Loader: /update/it/updater.bin", "Resources: ..", "Radio: a/b.bin"] {
        assert_eq!(why(&with_line(line)), (Step::Package, Reason::NotWhole, Some(Part::Description)), "{line}");
    }
    for name in ["../evil.txt", "/evil.txt", "a/../../evil.txt", "a//b.txt", "a/./b.txt", "a\\b.txt", "c:b.txt"] {
        let list = ("Manifest".to_owned(), Some(b"V:0\n".to_vec()));
        let packed = gzip(&archive(&[list, (name.to_owned(), Some(b"evil".to_vec()))]));
        let expected = (Step::Check, Reason::Damaged, Some(Part::Resources));
        assert_eq!(why(&with("resources.tar.gz", packed)), expected, "{name}");
        let list = format!("V:0\nF:00112233445566778899aabbccddeeff:4:{name}\n").into_bytes();
        let packed = gzip(&archive(&[("Manifest".to_owned(), Some(list))]));
        if !name.contains(':') {
            assert_eq!(why(&with("resources.tar.gz", packed)), expected, "{name} in the list");
        }
    }
}

/// All of the flash that is not ours, one page at a time, and places that are no flash at all.
#[test]
fn a_piece_outside_of_our_part_of_the_flash_is_refused() {
    let whole = ours(3, PAGE);
    let two = |address: u32, length: usize| {
        let mut file = dfu(Page::START, &whole);
        file.truncate(file.len() - 16);
        // The number of pieces, and the sizes that are over them.
        file[11 + 270] = 2;
        file.extend(address.to_le_bytes());
        file.extend((length as u32).to_le_bytes());
        file.extend(vec![0x55; length]);
        close(file)
    };
    let refuse = |file: Vec<u8>, what: &str| {
        let expected = (Step::Check, Reason::Outside, Some(Part::Firmware));
        assert_eq!(why(&with("firmware.dfu", file)), expected, "{what}");
    };
    for page in Page::COUNT..=u8::MAX {
        let address = Page::START + u32::from(page) * PAGE as u32;
        refuse(two(address, 16), &format!("{address:#x}"));
    }
    // The last page that is ours, and one byte more.
    refuse(two(Page::END - PAGE as u32, PAGE + 1), "over the end");
    // The one-time memory, the option bytes, their registers, RAM, the end of all, and one that goes around.
    for address in [0x1fff_7000, 0x1fff_8000, 0x5800_4000, 0x2000_0000, 0xffff_f000, 0x07ff_f000, 0x0810_0000, 0] {
        refuse(two(address, 16), &format!("{address:#x}"));
    }
    // A length that no file has goes over the end too, and does not go around.
    let mut huge = dfu(Page::START, &whole);
    huge[11 + 274 + 4..][..4].copy_from_slice(&u32::MAX.to_le_bytes());
    huge.truncate(huge.len() - 16);
    assert_eq!(why(&with("firmware.dfu", close(huge))).1, Reason::Outside);
}

/// Nobody makes one like this, and the format has it.
#[test]
fn a_firmware_in_two_targets_is_written_whole() {
    let whole = theirs(4, 12 * PAGE + 100);
    let one = dfu(Page::START, &whole);
    let pieces: Vec<_> = whole.chunks(PAGE).collect();
    let target = |pages: std::ops::Range<usize>| {
        let mut target = one[11..11 + 274].to_vec();
        target[270..].copy_from_slice(&(pages.len() as u32).to_le_bytes());
        for page in pages {
            target.extend((Page::START + (page * PAGE) as u32).to_le_bytes());
            target.extend((pieces[page].len() as u32).to_le_bytes());
            target.extend(pieces[page]);
        }
        let size = target.len() as u32 - 274;
        target[266..270].copy_from_slice(&size.to_le_bytes());
        target
    };
    // The one that comes later goes to the start.
    let mut file = [one[..11].to_vec(), target(7..13), target(0..7)].concat();
    file[10] = 2;
    let mut files = package_of_another(&whole).files();
    files.insert("firmware.dfu".to_owned(), close(file));
    let mut flipper = Flipper::new(&ours(2, PAGE));
    flipper.put("it", &files);
    flipper.ask("it");
    flipper.update().expect("an update");
    assert!(flipper.chip.has(&whole));
}

#[test]
fn a_firmware_of_ours_never_takes_the_place_of_what_the_person_keeps() {
    let most = usize::from(Page::THEME.start - Page::FIRMWARE) * PAGE;
    let checked = |image: &[u8]| checked(&package(Some(image), &[]).files(), &DEVICE);
    assert!(checked(&ours(3, most)).is_ok());
    let problem = checked(&ours(3, most + 1)).expect_err("it ends in the theme");
    assert_eq!((problem.reason, problem.part), (Reason::Outside, Some(Part::Firmware)));
    let whole = checked(&theirs(4, usize::from(Page::COUNT) * PAGE)).expect("all of the flash is for another firmware");
    assert!(!whole.is_ours);
}

#[test]
fn a_radio_stack_that_begins_earlier_than_usual_is_never_reached() {
    let files = package(Some(&ours(3, 4 * PAGE)), &[]).files();
    assert!(checked(&files, &Device { end: 12, ..DEVICE }).is_ok());
    let problem = checked(&files, &Device { end: 11, ..DEVICE }).expect_err("it ends in page 11");
    assert_eq!((problem.reason, problem.part), (Reason::Outside, Some(Part::Firmware)));
}

#[test]
fn an_update_of_ours_leaves_what_is_behind_the_firmware_alone() {
    let room = usize::from(Page::THEME.start - Page::FIRMWARE) * PAGE;
    let package = |length| package(Some(&ours(3, length)), &[]).files();
    let outside = (Step::Check, Reason::Outside, Some(Part::Firmware));
    assert_eq!(why(&package(room + 1)), outside);

    let mut flipper = Flipper::new(&ours(2, PAGE));
    let kept = usize::from(Page::THEME.start) * PAGE;
    flipper.chip.bytes[kept..].fill(0x5a);
    flipper.put("it", &package(room));
    flipper.ask("it");
    flipper.update().expect("the largest one that there can be");
    assert!(flipper.chip.bytes[kept..].iter().all(|byte| *byte == 0x5a));
    // Another firmware may have it all.
    let whole = theirs(4, usize::from(Page::COUNT) * PAGE);
    assert!(checked(&package_of_another(&whole).files(), &DEVICE).is_ok());
}

/// The end of a DFU file, with the right sizes and the right sum.
fn close(mut file: Vec<u8>) -> Vec<u8> {
    let length = file.len() as u32;
    file[6..10].copy_from_slice(&length.to_le_bytes());
    file.extend([0xff, 0xff, 0x11, 0xdf, 0x83, 0x04, 0x1a, 0x01, b'U', b'F', b'D', 16]);
    let sum = !Crc::of(&file);
    file.extend(sum.to_le_bytes());
    file
}

#[test]
fn a_firmware_that_could_not_start_is_refused() {
    let firmware = |image: &[u8]| why(&with("firmware.dfu", dfu(Page::START, image)));
    let mut wild = theirs(4, 10 * PAGE);
    wild[7] = 0x20;
    assert_eq!(firmware(&wild).1, Reason::Damaged);
    // Ours, with nothing behind the part that always stays, and with something that is no program.
    assert_eq!(firmware(&ours(3, 8)[..8 * PAGE]).1, Reason::NotWhole);
    let mut empty = ours(3, PAGE);
    empty[8 * PAGE..].fill(0xff);
    assert_eq!(firmware(&empty).1, Reason::Damaged);
    // One that leaves out its first page would keep that of the firmware before.
    let late = dfu(Page::START + PAGE as u32, &made_up(4, Page::START, 9 * PAGE));
    assert_eq!(why(&with("firmware.dfu", late)).1, Reason::NotWhole);
    let crooked = dfu(Page::START + 8, &made_up(4, Page::START, 9 * PAGE));
    assert_eq!(why(&with("firmware.dfu", crooked)).1, Reason::Damaged);
}

#[test]
fn a_package_that_does_not_fit_on_the_card_is_refused() {
    let mut flipper = Flipper::new(&ours(2, PAGE));
    let name = |at: usize| (format!("{at}.bin"), vec![1]);
    // Each counts as a whole cluster of a usual card, and this card has 16 MB.
    let resources = Some((0..600).map(name).collect());
    flipper.put("it", &common::package(None, &[]).files());
    let parts = oxiflipper_bundle::Parts { resources, ..package(Some(&ours(3, PAGE)), &[]) };
    flipper.put("it", &parts.files());
    flipper.ask("it");
    let problem = flipper.update().expect_err("it does not fit");
    assert!(matches!(problem.reason, Reason::NoRoom(1..)), "{problem:?}");
    assert_eq!((problem.step, flipper.chip.power.writes), (Step::Save, 0));
}

#[test]
fn the_pictures_of_a_package_wait_for_the_next_start() {
    let pictures = |old: &[u8], names: &[&str]| {
        let mut flipper = Flipper::new(old);
        flipper.card.put(PICTURES, b"of the version before");
        let mut files = good();
        let mut text = files["update.fuf"].clone();
        text.extend(b"Splashscreen: splash.bin\n");
        files.insert("update.fuf".to_owned(), text);
        for name in names {
            files.insert((*name).to_owned(), name.as_bytes().repeat(400));
        }
        flipper.put("it", &files);
        flipper.ask("it");
        flipper.update().expect("it is installed");
        assert!(flipper.card.file(UNTOLD).is_some());
        let there = flipper.card.file(PICTURES)?;
        names.iter().copied().find(|name| there == name.as_bytes().repeat(400)).map(str::to_owned)
    };
    let (ours, theirs) = (ours(2, PAGE), theirs(4, 10 * PAGE));
    let both = ["splash.bin", "firstboot.bin"];
    assert_eq!(pictures(&ours, &both).as_deref(), Some("splash.bin"));
    assert_eq!(pictures(&theirs, &both).as_deref(), Some("firstboot.bin"));
    assert_eq!(pictures(&theirs, &both[..1]).as_deref(), Some("splash.bin"));
    // One that it names and does not have.
    assert_eq!(pictures(&ours, &[]), None);
}

fn momentum(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/momentum").join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn package_of_momentum() -> Files {
    ["update.fuf", "firmware.dfu", "updater.bin", "resources.tar.gz"]
        .map(|name| (name.to_owned(), momentum(&format!("package/{name}"))))
        .into()
}

/// The package was made with Momentum's own scripts.
#[test]
fn a_package_that_momentum_made_is_read() {
    let files = package_of_momentum();
    // It is smaller than the part of ours that always stays, so a whole firmware takes its place.
    let small = checked(&files, &DEVICE).expect_err("no firmware is that small");
    assert_eq!((small.reason, small.part), (Reason::NotWhole, Some(Part::Firmware)));
    let mut files = files;
    files.insert("firmware.dfu".to_owned(), dfu(Page::START, &theirs(4, 12 * PAGE)));
    let checked = checked(&files, &DEVICE).expect("a package");
    let package = checked.package;
    assert_eq!((&*package.info, package.target, &*package.loader), ("mntm-test", 7, "updater.bin"));
    assert_eq!((&*package.resources, checked.is_ours), ("resources.tar.gz", false));
    let mut reader = PackageReader::new();
    reader.read(&files["update.fuf"]).expect("a description");
    reader.finish().expect("all of it");
    let options = reader.options().expect("the option bytes");
    assert_eq!(
        (options.reference[..4].to_vec(), options.compared[..4].to_vec()),
        (vec![0xaa, 0x79, 0x8f, 0x0d], vec![0xff, 0x7f, 0x8f, 0x0f])
    );
    // Those that Momentum would write. No page has the address of an option byte, so they are only read.
    assert_eq!(options.corrected[..4], [0x00, 0x7e, 0x8f, 0x0f]);
    // This device has others, and that is told and refuses nothing.
    assert!(checked.has_other_options);
}

#[test]
fn a_firmware_is_packed_as_momentum_packs_it() {
    assert!(dfu(Page::START, &momentum("firmware.bin")) == momentum("package/firmware.dfu"));
}

#[test]
fn the_archive_of_momentum_is_the_same_in_both_of_its_packings() {
    let unpack = |name: &str, bytes: &[u8]| {
        let (mut unpacker, mut work) = (Unpacker::new(name), Box::new(Workspace::new()));
        let mut all = Vec::new();
        // In pieces that end anywhere.
        for mut piece in bytes.chunks(77) {
            loop {
                let bytes = work.unpack(&mut unpacker, &mut piece).expect("an archive");
                if bytes.is_empty() {
                    break;
                }
                all.extend_from_slice(bytes);
            }
        }
        unpacker.finish().expect("all of it");
        all
    };
    let gzip = unpack("resources.tar.gz", &momentum("package/resources.tar.gz"));
    let heatshrink = unpack("resources.ths", &momentum("resources.ths"));
    assert!(gzip == heatshrink);
    assert!(gzip.len().is_multiple_of(512) && gzip.len() > 10_000);
}

#[test]
fn the_files_of_a_package_of_momentum_go_where_it_puts_them() {
    for name in ["resources.tar.gz", "resources.ths"] {
        let flipper = Flipper::new(&ours(2, PAGE));
        let path = if name.ends_with("ths") { name.to_owned() } else { format!("package/{name}") };
        flipper.card.put(name, &momentum(&path));
        let mut storage = Storage::new(flipper.card.clone());
        let mut work = Box::new(Workspace::new());
        let kept = finish(async {
            storage.mount().await.expect("a card");
            let kept = oxiflipper_update::put_files(&mut storage, name, 0, &mut work, &mut |_, _| {}).await;
            storage.unmount().await.expect("a card");
            kept
        });
        assert_eq!(kept, Ok(0));
        let card = &flipper.card;
        assert_eq!(card.file("apps/Games/snake.fap").map(|bytes| bytes.len()), Some(5000));
        let ir = b"Filetype: IR library file\nVersion: 1\n# Model\n".repeat(40);
        assert_eq!(card.file("infrared/assets/tv.ir"), Some(ir));
        let deep = "apps_data/a folder with a name that is long/and one more in it/of thirty letters/empty.txt";
        assert_eq!(card.file(deep), Some(Vec::new()));
        assert!(card.file("Manifest").is_some_and(|list| list.starts_with(b"V:0\nT:1766620800\n")));
        assert_eq!(card.names("update"), Vec::<String>::new());
    }
}

/// The part of it that runs from RAM would write the radio stack and the option bytes, so ours is the only one that is
/// started, also for this package.
#[test]
fn the_updater_of_another_firmware_is_never_started() {
    let mut flipper = Flipper::new(&ours(2, PAGE));
    let other = theirs(4, 10 * PAGE);
    flipper.put("mntm", &package_of_another(&other).files());
    flipper.ask("mntm");
    assert_eq!(flipper.boot(), common::Boot::Firmware);
    flipper.put("ours", &package(Some(&ours(3, PAGE)), &[]).files());
    flipper.ask("mntm");
    assert_eq!(flipper.boot(), common::Boot::Updater);
    flipper.update().expect("the way to the other one");
    assert!(flipper.chip.has(&other));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Whatever is on the card, nothing is written outside of our part, and nothing panics.
    #[test]
    fn a_package_with_wrong_bytes_never_reaches_the_rest_of_the_flash(
        file in 0..4_usize,
        changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..6),
        mends in any::<bool>(),
    ) {
        let mut files = good();
        let name = ["update.fuf", "firmware.dfu", "resources.tar.gz", "updater.bin"][file];
        let bytes = files.get_mut(name).expect("a file");
        for (at, value) in &changes {
            // The heads are where the sizes are.
            let room = if name == "firmware.dfu" { 11 + 274 + 8 } else { bytes.len() };
            let at = at.index(room);
            bytes[at] = *value;
        }
        if mends && name == "firmware.dfu" {
            let length = bytes.len();
            let sum = !Crc::of(&bytes[..length - 4]);
            bytes[length - 4..].copy_from_slice(&sum.to_le_bytes());
        }
        let mut flipper = Flipper::new(&ours(2, PAGE));
        flipper.put("it", &files);
        flipper.ask("it");
        let outside = Page::COUNT as usize * PAGE;
        let before = flipper.chip.bytes[outside..].to_vec();
        let result = flipper.update();
        prop_assert!(flipper.chip.bytes[outside..] == before);
        prop_assert!(result.is_ok() || flipper.chip.power.writes == 0);
    }
}
