// SPDX-License-Identifier: GPL-3.0-only

//! From a package on the card to the updater and back, on a device that is made up.

#[path = "../../update/tests/common/mod.rs"]
mod common;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::task::{Context, Poll};

use common::{Boot, Chip as Flash, Cut, Flipper, ours, package, package_of_another, theirs};
use oxiflipper_packages::{
    Agreed, Last, OnCard, Outcome, Own, Place, Ports, RadioStack, Settings, Stayed, Walk, Weighed, Yes, hand_over,
    is_file, told, untold, weigh,
};
use oxiflipper_ports::{
    Charge, Desk, Permit, PlainFiles, Sheet, Stand, Stop,
    machine::{Chip, Deed, Machine, Told, Trouble},
    serve,
};
use oxiflipper_pretend::{Device, Tasks, standing};
use oxiflipper_rescue::{Journal, PAGE, POINTER, Page, State};
use oxiflipper_storage::{Fault, Storage};
use oxiflipper_update::{LAST, Part, Problem, Reason, Step, Workspace};
use oxiflipper_updating::{ASKED, Reader};

/// It ends when it is told to install, and nothing else here asks it for anything.
#[derive(Default)]
struct Pretend {
    deeds: RefCell<Vec<Deed>>,
}

const THERE: [u8; 6] = [1, 20, 0, 0, 0, 3];

impl Machine for Pretend {
    fn chip(&self) -> Chip {
        Chip { target: 7, end: Page::COUNT, options: [0; 128], radio: Some(THERE) }
    }

    fn poll_do(&self, _: &mut Context<'_>, what: &Deed, _: &mut dyn FnMut(u32, u32)) -> Poll<Result<Told, Trouble>> {
        self.deeds.borrow_mut().push(*what);
        Poll::Pending
    }

    fn give_up(&self) {}
}

struct Given;
impl Permit for Given {}

struct Room {
    device: Device,
    machine: Rc<Pretend>,
    flipper: Flipper,
}

const UNSIGNED: Agreed = Agreed { other_options: false, unsigned: true };

impl Room {
    fn new(flash: &[u8]) -> Self {
        let device = Device::new();
        let (chip, card) = (Flash::new(flash, &device.card), device.card.clone());
        let flipper = Flipper { chip, card, ..Flipper::new(flash) };
        Self { device, machine: Rc::default(), flipper }
    }

    fn put(&self, name: &str, package: &BTreeMap<String, Vec<u8>>) -> Place {
        self.flipper.put(name, package);
        Place::whole(&format!("update/{name}/update.fuf")).expect("a place")
    }

    /// As long as the device takes for all of it. None when it is still at it then, as when it was told to end.
    fn run<T: 'static>(&self, work: impl FnOnce(Stand<'_>, Ports<'_>) -> T + 'static) -> Option<T> {
        let done = Rc::new(Cell::new(None));
        let (mut tasks, desk) = (Tasks::new(), &*Box::leak(Box::new(Desk::new())));
        tasks.add(async {
            let storage = RefCell::new(Storage::new(self.device.card.clone()));
            let sheet: &'static Sheet = Box::leak(Box::default());
            serve(async || storage.borrow_mut(), &[desk], sheet, &self.device.clock).await
        });
        let (device, machine, ends) = (self.device.clone(), self.machine.clone(), done.clone());
        tasks.add(standing(move |here| {
            let ports = Ports {
                card: desk,
                clock: &device.clock,
                battery: &device.battery,
                machine: &*machine,
                needed: oxiflipper_modules::Needed::NOTHING,
                own: Own { store: &device.store, chosen: &device.store },
            };
            let stop = Stop::new();
            let here = Stand::new(here, &stop);
            // One that is gone says so to whoever asks for a file.
            _ = PlainFiles::new(desk, here).mount();
            ends.set(Some(work(here, ports)));
        }));
        tasks.settle();
        tasks.run_for(&self.device.clock, 10_000);
        // What is dropped after this comes to its end, and the device is off by then.
        done.take()
    }

    fn weigh(&self, place: &Place) -> Weighed {
        let (written, place) = (self.device.card.written(), place.clone());
        let weighed = self.run(move |here, ports| {
            let card = &mut OnCard::new(PlainFiles::new(ports.card, here), None);
            weigh(card, ports, &place, &mut Box::new(Workspace::new()))
        });
        assert_eq!(self.device.card.written(), written, "something was written");
        weighed.expect("it ends").expect("a card that is read")
    }

    /// None when the device ended.
    fn hand_over(&self, weighed: &Weighed, agreed: Agreed) -> Option<Stayed> {
        let weighed = weighed.clone();
        self.run(move |here, ports| {
            let yes = Yes { permit: &Given, agreed, by_program: false, reader: Reader::default() };
            hand_over(here, ports, &weighed, yes)
        })
    }

    /// What the person is told at a start, who then knows it.
    fn start(&mut self) -> Option<Last> {
        self.start_with(Settings::Kept)
    }

    fn start_with(&mut self, settings: Settings) -> Option<Last> {
        let journal = Journal::read(&mut self.flipper.chip);
        self.run(move |here, ports| {
            let files = PlainFiles::new(ports.card, here);
            let last = untold(files, ports.machine.chip(), journal.state(), settings).expect("a card that is read");
            told(files).expect("a card that is written");
            last
        })
        .expect("it ends")
    }
}

fn problem(step: Step, reason: Reason, part: Part) -> Option<Problem> {
    Some(step.problem(reason).with(part))
}

#[test]
fn all_that_speaks_against_a_package_is_known_before_anything_is_written() {
    let room = Room::new(&ours(2, 2 * PAGE));
    let whole = package(Some(&ours(3, 2 * PAGE)), &[("apps/snake.txt", "new")]).files();
    let description = String::from_utf8(whole["update.fuf"].clone()).expect("a text");
    let with = |file: &str, bytes: &[u8]| {
        let mut files = whole.clone();
        files.insert(file.to_owned(), bytes.to_vec());
        files
    };
    let said = |from: &str, to: &str| with("update.fuf", description.replace(from, to).as_bytes());
    let mut torn = whole["firmware.dfu"].clone();
    torn[5000] ^= 1;
    let mut without = whole.clone();
    without.remove("resources.tar.gz");
    let too_long = package(Some(&ours(3, usize::from(Page::THEME.start - Page::FIRMWARE) * PAGE + 1)), &[]).files();
    let radio = b"a radio stack";
    let sum = oxiflipper_rescue::Crc::of(radio).to_le_bytes().map(|byte| format!("{byte:02X}")).join(" ");
    let other = |text: &str| {
        text.replace("Radio: \n", "Radio: radio.bin\n")
            .replace("Radio version: 00 00 00 00 00 00", "Radio version: 01 0D 03 00 00 03")
            .replace("Radio CRC: 00 00 00 00", &format!("Radio CRC: {sum}"))
    };
    let mut with_radio = with("update.fuf", other(&description).as_bytes());
    with_radio.insert("radio.bin".to_owned(), radio.to_vec());
    let only = other(&description).replace("Firmware: firmware.dfu", "Firmware: ");
    let mut only_radio = with_radio.clone();
    only_radio.insert("update.fuf".to_owned(), only.replace("resources.tar.gz", "").into_bytes());

    let refused = [
        ("model", said("Target: 7", "Target: 18"), problem(Step::Package, Reason::OtherModel(18), Part::Description)),
        ("old", said("Version: 2", "Version: 1"), problem(Step::Package, Reason::TooOld(1), Part::Description)),
        ("half", said("Target: 7\n", ""), problem(Step::Package, Reason::NotWhole, Part::Description)),
        ("torn", with("firmware.dfu", &torn), problem(Step::Check, Reason::Damaged, Part::Firmware)),
        ("without", without, problem(Step::Check, Reason::NotWhole, Part::Resources)),
        ("long", too_long, problem(Step::Check, Reason::Outside, Part::Firmware)),
        ("radio", only_radio, problem(Step::Bluetooth, Reason::Outside, Part::Radio)),
    ];
    for (name, files, expected) in refused {
        let weighed = room.weigh(&room.put(name, &files));
        assert_eq!(weighed.against.problem, expected, "{name}");
        assert!(matches!(room.hand_over(&weighed, UNSIGNED), Some(Stayed::Against(_))), "{name}");
    }

    // The rest of a package with another radio stack is as good as any.
    let weighed = room.weigh(&room.put("with radio", &with_radio));
    assert_eq!(weighed.package.radio, RadioStack::Stays { there: Some(THERE), brings: [1, 13, 3, 0, 0, 3] });
    assert!(!weighed.against.stops(UNSIGNED));

    // Three things at once: other option bytes, a low battery and no room.
    let many: Vec<_> = (0..300).map(|number| (format!("apps/{number}.txt"), "a")).collect();
    let many: Vec<_> = many.iter().map(|(name, text)| (name.as_str(), *text)).collect();
    room.device.card.put("large", &vec![1; 8 << 20]);
    let mut full = package(Some(&ours(3, 2 * PAGE)), &many).files();
    let options = |bytes: &str| [bytes; 128].join(" ");
    let (one, all) = (options("01"), options("FF"));
    let lines = format!("OB reference: {one}\nOB mask: {all}\nOB write mask: {all}\n");
    full.entry("update.fuf".to_owned()).or_default().extend(lines.into_bytes());
    room.device.battery.set(Charge { percent: Some(29), is_charging: false });
    let weighed = room.weigh(&room.put("full", &full));
    let against = weighed.against;
    assert_eq!((against.battery, against.has_other_options), (Some(29), true));
    assert!(matches!(against.problem, Some(Problem { reason: Reason::NoRoom(1..), .. })), "{against:?}");
    assert!(room.machine.deeds.borrow().is_empty());
}

#[test]
fn an_install_needs_the_battery_and_a_yes_to_all_and_is_told_once_after_it() {
    let new = ours(3, 2 * PAGE);
    let mut room = Room::new(&ours(2, 2 * PAGE));
    let place = room.put("new", &package(Some(&new), &[("apps/snake.txt", "new")]).files());
    assert_eq!(room.start(), None);
    let weighed = room.weigh(&place);

    assert!(matches!(room.hand_over(&weighed, Agreed::default()), Some(Stayed::Against(_))));
    // The person looked at it for a long time.
    room.device.battery.set(Charge { percent: Some(20), is_charging: false });
    assert!(
        matches!(room.hand_over(&weighed, UNSIGNED), Some(Stayed::Against(against)) if against.battery == Some(20))
    );
    assert_eq!(room.device.card.file(POINTER), None);
    room.device.battery.set(Charge { percent: Some(20), is_charging: true });
    assert_eq!(room.hand_over(&weighed, UNSIGNED), None);
    assert_eq!(*room.machine.deeds.borrow(), [Deed::Install]);

    room.flipper.is_asked = true;
    assert_eq!(room.flipper.boot(), Boot::Updater);
    room.flipper.update().expect("an update");
    assert!(room.flipper.chip.has_firmware(&new));
    let last = room.start().expect("it is told");
    assert_eq!((last.result, last.folder.as_str()), (Some(Outcome::Done), "update/new"));
    assert!(last.asked.is_some_and(|asked| !asked.by_program));
    assert_eq!(room.start(), None, "it is told twice");
}

#[test]
fn settings_that_did_not_come_back_are_told_with_the_end_of_the_update() {
    let mut room = Room::new(&ours(2, 2 * PAGE));
    let place = room.put("new", &package(Some(&ours(3, 2 * PAGE)), &[]).files());
    let weighed = room.weigh(&place);
    assert_eq!(room.hand_over(&weighed, UNSIGNED), None);
    room.flipper.is_asked = true;
    room.flipper.update().expect("an update");
    let last = room.start_with(Settings::Lost).expect("it is told");
    assert_eq!((last.result, last.problem), (Some(Outcome::Done), Some(Step::Restore.problem(Reason::Damaged))));
    assert_eq!(room.start_with(Settings::Lost), None, "it is told twice");
}

#[test]
fn another_firmware_goes_the_same_way() {
    let new = theirs(4, 210 * PAGE);
    let mut room = Room::new(&ours(2, 2 * PAGE));
    let place = room.put("mntm", &package_of_another(&new).files());
    let weighed = room.weigh(&place);
    assert!(weighed.against.has_no_updater);
    assert!(matches!(room.hand_over(&weighed, UNSIGNED), Some(Stayed::Against(_))));
    room.put("ours", &package(None, &[("apps/snake.txt", "new")]).files());
    let weighed = room.weigh(&place);
    assert_eq!(room.hand_over(&weighed, UNSIGNED), None);
    room.flipper.is_asked = true;
    assert_eq!(room.flipper.boot(), Boot::Updater);
    room.flipper.update().expect("an update");
    assert!(room.flipper.chip.has(&new));
}

#[test]
fn a_cut_while_it_is_handed_over_leaves_the_firmware_and_is_told() {
    let old = ours(2, 2 * PAGE);
    let files = package(Some(&ours(3, 2 * PAGE)), &[]).files();
    let (mut writes, mut were_told) = (0, 0);
    loop {
        let mut room = Room::new(&old);
        let weighed = room.weigh(&room.put("new", &files));
        room.device.card.fail_after(writes, Fault::Gone);
        let is_over = room.hand_over(&weighed, UNSIGNED).is_none();
        room.device.card.heal();
        // The word beside the clock went with the power.
        assert_eq!(room.flipper.boot(), Boot::Firmware, "after {writes} writes");
        let last = room.start();
        if let Some(last) = &last {
            assert_eq!((last.result, last.folder.as_str()), (Some(Outcome::Failed), "update/new"));
            were_told += 1;
        }
        assert_eq!(room.device.card.file(POINTER), None, "after {writes} writes");
        assert_eq!(room.start(), None, "it is told twice");
        assert!(room.flipper.chip.has_firmware(&old));
        if is_over {
            assert!(last.is_some(), "nobody says that it did not begin");
            break;
        }
        writes += 1;
    }
    assert!(writes > 5 && were_told > 0, "{writes} writes, told {were_told} times");
}

/// The new firmware runs then, and nobody may hear that the update failed.
#[test]
fn a_card_that_goes_while_the_files_are_put_in_is_told_as_that() {
    let new = ours(3, 2 * PAGE);
    let files = package(Some(&new), &[("apps/snake.txt", "new")]).files();
    let (mut without_files, mut done) = (0, 0);
    for writes in 0.. {
        let mut room = Room::new(&ours(2, 2 * PAGE));
        let weighed = room.weigh(&room.put("new", &files));
        assert_eq!(room.hand_over(&weighed, UNSIGNED), None);
        // The new firmware is another version.
        let asked = String::from_utf8(room.device.card.file(ASKED).expect("it was asked for")).expect("a text");
        let from = asked.lines().find(|line| line.starts_with("From: ")).expect("a version");
        room.device.card.put(ASKED, asked.replace(from, "From: 0.0.0").as_bytes());
        room.device.card.fail_after(writes, Fault::Gone);
        _ = room.flipper.update();
        room.device.card.heal();
        let is_over = room.device.card.file(POINTER).is_none();
        let state = *Journal::read(&mut room.flipper.chip).state();
        if !matches!(state, State::Files(_) | State::Trying(_)) {
            continue;
        }
        assert!(room.flipper.chip.has_firmware(&new));
        let last = room.start().expect("it is told");
        let expected = if let State::Files(_) = state { Outcome::WithoutFiles } else { Outcome::Done };
        assert_eq!(last.result, Some(expected), "after {writes} writes");
        assert_eq!(room.start(), None, "it is told twice");
        if is_over {
            break;
        }
        *if expected == Outcome::Done { &mut done } else { &mut without_files } += 1;
    }
    assert!(without_files > 0 && done > 0, "{without_files} without files, {done} done");
}

#[test]
fn a_package_is_found_wherever_a_person_puts_it() {
    let room = Room::new(&ours(2, PAGE));
    let walk = || {
        let found = room.run(|here, ports| {
            let (files, mut walk, mut found) = (PlainFiles::new(ports.card, here), Walk::START, Vec::new());
            while let Some(place) = walk.next(files).expect("a card that is read") {
                if is_file(files, place.as_str()).expect("a card that is read") {
                    found.push(place.as_str().to_owned());
                }
            }
            found
        });
        found.expect("it ends")
    };
    for path in ["update/new/update.fuf", "update.fuf", "as it came/update.fuf"] {
        room.device.card.put(path, b"a package");
    }
    // The one at the root is no folder's, and comes last wherever the card has it.
    assert_eq!(walk(), ["update/new/update.fuf", "as it came/update.fuf", "update.fuf"]);
    room.device.card.put("mine.txt", b"no package");
    assert_eq!(walk(), ["update/new/update.fuf", "as it came/update.fuf", "update.fuf"]);
}

#[test]
fn how_it_ended_is_written_before_the_new_firmware_can_start() {
    let files = package(Some(&ours(3, 2 * PAGE)), &[("apps/snake.txt", "new")]).files();
    let update = |cut_after: Option<usize>| {
        let mut flipper = Flipper::new(&ours(2, 2 * PAGE));
        flipper.put("new", &files);
        flipper.ask("new");
        if let Some(writes) = cut_after {
            flipper.chip.cut_after(writes, Cut::Before);
        }
        _ = flipper.update();
        flipper
    };
    // The last write is the note that the firmware is whole, and nothing on the card may still have to follow it.
    let writes = update(None).chip.power.writes;
    let mut flipper = update(Some(writes - 1));
    assert!(flipper.chip.was_cut());
    let last = flipper.card.file(LAST).expect("a word of the updater");
    let last = String::from_utf8_lossy(&last);
    assert!(last.contains("Result: done"), "{last}");
    assert_eq!(flipper.boot(), Boot::Updater);
}
