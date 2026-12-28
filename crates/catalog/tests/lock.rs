// SPDX-License-Identifier: GPL-3.0-only

//! The lock with somebody who keeps what it has to find again, and a battery that can come out at any moment.

use std::task::{Context, Poll, Waker};

use oxiflipper_catalog::System;
use oxiflipper_design::{Color, Key, Turn};
use oxiflipper_ports::{
    Store as _,
    machine::{Deed, Erase as Deletes, Machine as _, Trouble},
};
use oxiflipper_pretend::{Machine, Store};
use oxiflipper_ui::{Code, Erase, Erased, Language, LockRecord, Unreadable};

use crate::device;

use device::Device;

const PASSCODE: [Key; 4] = [Key::Up, Key::Up, Key::Left, Key::Ok];
const WRONG: [Key; 4] = [Key::Down; 4];
const RECORD: &str = "lock";
const YEAR: u64 = 365 * 24 * 3600;

/// How far whoever keeps the record gets with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Keeps {
    /// The power goes before anything is written.
    Nothing,
    /// The power goes after that, and before the shell hears of it.
    AndSaysNothing,
    AndSaysSo,
}

struct Flipper {
    device: Device,
    store: Store,
    machine: Machine,
    keeps: Keeps,
    /// The choice of the person, for the device as it is after each start.
    erases: bool,
    /// Seconds since 1970, by the clock of the device.
    clock: u64,
    is_erasing: bool,
    /// Everything is gone, so whoever did that starts the device again.
    is_empty: bool,
}

impl Flipper {
    fn new(erases: bool) -> Self {
        let pretend = oxiflipper_pretend::Device::new();
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        let (store, machine) = (pretend.store, pretend.machine);
        let mut flipper = Self {
            device,
            store,
            machine,
            keeps: Keeps::AndSaysSo,
            erases,
            clock: 50 * YEAR,
            is_erasing: false,
            is_empty: false,
        };
        flipper.device.shell.settings.code = Code::new(&PASSCODE);
        flipper.device.shell.settings.lock.erase_after_ten = erases;
        flipper.device.shell.lock();
        flipper.wait(1_000);
        flipper
    }

    fn kept(&self) -> LockRecord {
        self.found().and_then(Result::ok).expect("it was kept")
    }

    fn found(&self) -> Option<Result<LockRecord, Unreadable>> {
        self.store.get(RECORD).map(|bytes| LockRecord::from_bytes(&bytes))
    }

    /// The battery is out, and in again. All that was only in memory is gone.
    fn restart(&mut self) {
        self.device = Device::new(System::default(), Turn::Landscape, Language::English);
        self.is_erasing = false;
        self.keeps = Keeps::AndSaysSo;
        self.machine.give_up();
        if core::mem::take(&mut self.is_empty) {
            let record = LockRecord { erase: Erase::Over(Erased::All), ..LockRecord::default() };
            self.store.put(RECORD, record.to_bytes());
        }
        let found = self.found();
        let shell = &mut self.device.shell;
        shell.settings.lock.erase_after_ten = self.erases;
        if let Some(condition) = &mut shell.condition {
            condition.clock = self.clock;
        }
        if let Some(found) = found {
            shell.bring_back_lock(found, 0);
        }
        shell.start_up(0);
        // Whoever has the driver begins at once.
        let Self { device, store, machine, keeps, is_erasing, is_empty, .. } = self;
        run(store, machine, *keeps, is_erasing, is_empty, device);
    }

    fn wait(&mut self, milliseconds: u32) {
        let Self { device, store, machine, keeps, is_erasing, is_empty, .. } = self;
        device.wait_and(milliseconds, &mut |device| run(store, machine, *keeps, is_erasing, is_empty, device));
    }

    fn press(&mut self, keys: &[Key]) {
        self.press_for(keys, 50);
    }

    fn press_for(&mut self, keys: &[Key], milliseconds: u32) {
        let Self { device, store, machine, keeps, is_erasing, is_empty, .. } = self;
        for key in keys {
            let mut meanwhile = |device: &mut Device| run(store, machine, *keeps, is_erasing, is_empty, device);
            device.press_for(*key, milliseconds, &mut meanwhile);
        }
    }

    /// Goes from the lock, or from where the last one was asked for, to where one is.
    fn give(&mut self, keys: &[Key]) {
        if self.device.screen() == "lock" {
            self.press(&[Key::Back]);
        }
        self.press(keys);
    }

    fn give_wrong(&mut self, times: usize) {
        for _ in 0..times {
            self.wait(self.device.shell.settings.tries.wait() + 100);
            self.give(&WRONG);
        }
    }

    /// All that a person can read.
    fn says(&mut self) -> String {
        self.device.shell.look(0).lend(|screen| format!("{screen:?}"))
    }
}

/// What whoever has the memory does all the time.
fn run(
    store: &mut Store,
    machine: &Machine,
    keeps: Keeps,
    is_erasing: &mut bool,
    is_empty: &mut bool,
    device: &mut Device,
) {
    if *is_empty {
        return;
    }
    let shell = &mut device.shell;
    if let Some(record) = shell.lock_to_keep()
        && keeps != Keeps::Nothing
    {
        let mut bytes = Some(record.to_bytes());
        let is_kept = store.keep(RECORD, &mut |room| {
            bytes.take().map_or(0, |bytes| {
                room[..bytes.len()].copy_from_slice(&bytes);
                bytes.len()
            })
        });
        if keeps == Keeps::AndSaysSo {
            shell.lock_is_kept(&record, is_kept.is_ok());
        }
    }
    if !shell.is_erasing() {
        return;
    }
    *is_erasing = true;
    let mut progress = |done, all| shell.has_erased((done * 100 / all) as u8);
    let cx = &mut Context::from_waker(Waker::noop());
    match machine.poll_do(cx, &Deed::Erase(Deletes::Everything), &mut progress) {
        Poll::Pending => {}
        Poll::Ready(Ok(_)) => (*store, *is_empty) = (Store::default(), true),
        Poll::Ready(Err(_)) => shell.did_not_erase(),
    }
}

#[test]
fn a_wrong_passcode_is_kept_before_the_screen_says_so() {
    for (keeps, wrong) in [(Keeps::Nothing, 0), (Keeps::AndSaysNothing, 1), (Keeps::AndSaysSo, 1)] {
        let mut flipper = Flipper::new(false);
        flipper.keeps = keeps;
        flipper.give(&WRONG);
        let is_said = flipper.says().contains("1 wrong");
        assert_eq!(is_said, keeps == Keeps::AndSaysSo, "{keeps:?}: {}", flipper.says());
        if !is_said {
            // Nor can the right one tell it.
            flipper.press(&PASSCODE);
            assert!(flipper.device.shell.is_locked());
        }
        flipper.restart();
        assert_eq!(flipper.device.shell.settings.tries.wrong(), wrong, "{keeps:?}");
        flipper.wait(3_000);
        flipper.give(&PASSCODE);
        assert!(!flipper.device.shell.is_locked(), "{keeps:?}");
        assert!(flipper.kept().wrong == 0 && !flipper.kept().is_locked);
    }
}

#[test]
fn the_right_one_opens_at_once_and_a_cut_before_it_is_kept_only_locks_it_again() {
    let mut flipper = Flipper::new(false);
    flipper.give_wrong(2);
    flipper.keeps = Keeps::Nothing;
    flipper.give(&PASSCODE);
    assert!(!flipper.device.shell.is_locked());
    flipper.restart();
    assert!(flipper.device.shell.is_locked());
    assert_eq!(flipper.device.shell.settings.tries.wrong(), 2);
}

#[test]
fn the_wait_begins_again_after_a_restart_whatever_the_clock_says() {
    // It lost its time, somebody set it back, and somebody set it ahead.
    for clock in [0, 49 * YEAR, 90 * YEAR] {
        for (wrong, wait) in [(3, 30_000), (6, 60_000), (12, 240_000), (15, 240_000)] {
            let mut flipper = Flipper::new(false);
            flipper.give_wrong(wrong);
            let left = flipper.device.shell.settings.tries.wait();
            assert!((1..=wait).contains(&left), "{wrong}: {left}");
            flipper.wait(left - 1_000);
            flipper.clock = clock;
            flipper.restart();
            assert_eq!(flipper.device.shell.settings.tries.wait(), wait, "{clock}: {wrong}");
            flipper.wait(wait - 2_000);
            flipper.give(&PASSCODE);
            assert!(flipper.device.shell.is_locked(), "{clock}: {wrong}");
            flipper.wait(4_000);
            flipper.give(&PASSCODE);
            assert!(!flipper.device.shell.is_locked(), "{clock}: {wrong}");
        }
    }
}

#[test]
fn a_try_that_cannot_be_kept_is_not_free() {
    let mut flipper = Flipper::new(true);
    flipper.store.set_busy(true);
    flipper.give(&WRONG);
    assert!(flipper.says().contains("Wait"), "{}", flipper.says());
    flipper.press(&PASSCODE);
    assert!(flipper.device.shell.is_locked());
    // A flash that refuses it is not asked again on every turn.
    assert!(flipper.device.shell.lock_to_keep().is_none());
    flipper.store.set_busy(false);
    flipper.wait(31_000);
    assert_eq!(flipper.kept().wrong, 1);
    flipper.give(&PASSCODE);
    assert!(!flipper.device.shell.is_locked());
}

#[test]
fn ten_wrong_ones_delete_nothing_when_nobody_chose_that() {
    let mut flipper = Flipper::new(false);
    flipper.give_wrong(13);
    flipper.restart();
    flipper.wait(3_000);
    assert_eq!(flipper.device.shell.settings.tries.wrong(), 13);
    assert!(!flipper.is_erasing && flipper.machine.deeds().is_empty());
    flipper.give(&PASSCODE);
    assert!(!flipper.device.shell.is_locked());
}

#[test]
fn what_ten_wrong_ones_delete_goes_on_after_a_cut_and_opens_only_when_all_is_gone() {
    let mut flipper = Flipper::new(true);
    flipper.give_wrong(9);
    assert!(!flipper.is_erasing);
    flipper.wait(flipper.device.shell.settings.tries.wait() + 100);
    flipper.press(&[Key::Back]);
    if flipper.device.screen() == "lock" {
        flipper.press(&[Key::Back]);
    }
    assert!(flipper.says().contains("Last try"), "{}", flipper.says());
    // Nothing goes before it is written down that everything does.
    flipper.keeps = Keeps::AndSaysNothing;
    flipper.give(&WRONG);
    assert!(!flipper.is_erasing && flipper.kept().erase == Erase::Going);

    // The person may have changed their mind, and half of it may be gone. The device cannot know.
    flipper.erases = false;
    flipper.machine.set_hanging(true);
    flipper.restart();
    flipper.device.shell.ask_to_forget(0);
    flipper.wait(3_000);
    assert!(flipper.is_erasing);
    assert_eq!(flipper.device.screen(), "lock.erasing");
    flipper.press(&[Key::Back, Key::Up, Key::Up, Key::Left, Key::Ok]);
    assert!(flipper.device.shell.is_locked() && !flipper.device.shell.starts_again());

    // The card came out. It stays locked, and OK begins again.
    flipper.machine.set_hanging(false);
    flipper.machine.fail_with(Trouble::NoCard);
    flipper.wait(10);
    assert_eq!(flipper.device.screen(), "lock.not-erased");
    flipper.press(&[Key::Back]);
    assert!(flipper.device.shell.is_locked() && !flipper.device.shell.starts_again());
    flipper.press(&[Key::Ok]);
    flipper.wait(200);
    assert!(flipper.is_empty && flipper.device.shell.is_locked());

    // It says what happened until somebody read it, and only once.
    flipper.restart();
    flipper.wait(3_000);
    assert!(flipper.kept() == LockRecord { erase: Erase::Over(Erased::All), is_locked: true, ..LockRecord::default() });
    flipper.restart();
    flipper.wait(3_000);
    assert_eq!(flipper.device.screen(), "lock.erased");
    flipper.press(&[Key::Ok]);
    assert!(!flipper.device.shell.is_locked() && !flipper.device.shell.starts_again());
    assert!(flipper.kept() == LockRecord::default());
}

/// It is damaged, or a later firmware wrote it.
#[test]
fn a_lock_that_cannot_be_read_opens_only_when_everything_is_deleted() {
    let mut flipper = Flipper::new(false);
    let later = [4; LockRecord::SIZE + 4];
    flipper.store.put(RECORD, later);
    flipper.restart();
    flipper.device.shell.ask_to_forget(0);
    flipper.wait(3_000);
    flipper.press(&[Key::Ok]);
    flipper.wait(3_000);
    flipper.press_for(&[Key::Back], 2_000);
    assert!(flipper.device.shell.is_locked());
    flipper.press(&PASSCODE);
    flipper.press(&[Key::Ok]);
    assert!(flipper.device.shell.is_locked() && !flipper.is_erasing);
    // Whoever can read it still opens the device.
    assert_eq!(flipper.store.get(RECORD).as_deref(), Some(&later[..]));

    // Nothing goes before a restart would go on with it.
    flipper.store.set_busy(true);
    assert_eq!(flipper.device.screen(), "lock.lost");
    flipper.press_for(&[Key::Ok], 2_000);
    assert_eq!(flipper.device.screen(), "lock.not-erased");
    assert!(!flipper.is_erasing);
    flipper.store.set_busy(false);
    flipper.machine.set_hanging(true);
    flipper.press(&[Key::Ok]);
    assert!(flipper.is_erasing && flipper.kept().erase == Erase::Going);
    flipper.restart();
    flipper.wait(3_000);
    assert_eq!(flipper.device.screen(), "lock.erasing");
    flipper.machine.set_hanging(false);
    flipper.wait(200);
    assert!(flipper.is_empty);
    flipper.restart();
    flipper.wait(3_000);
    flipper.press(&[Key::Ok]);
    assert!(!flipper.device.shell.is_locked());
}

/// Whoever finds it open has no more tries in the settings than on the lock.
#[test]
fn the_settings_count_in_the_same_place() {
    let mut flipper = Flipper::new(true);
    flipper.give_wrong(2);
    flipper.give(&PASSCODE);
    assert_eq!(flipper.device.shell.open("settings.lock", None), Ok(()));
    flipper.wait(1_000);
    // The passcode, and a new one for it.
    flipper.press(&[Key::Ok, Key::Ok]);
    assert_eq!(flipper.device.screen(), "settings.lock.passcode.current");
    flipper.give_wrong(4);
    flipper.device.shell.lock();
    flipper.wait(100);
    flipper.press(&[Key::Back]);
    assert!(flipper.says().contains("4 wrong"), "{}", flipper.says());
    flipper.give(&PASSCODE);
    // The page is still there, and has ten of its own again.
    assert_eq!(flipper.device.screen(), "settings.lock.passcode.current");
    flipper.give_wrong(9);
    assert!(!flipper.is_erasing);
    flipper.give_wrong(1);
    assert!(flipper.is_erasing && flipper.device.shell.is_locked());
}

#[test]
fn the_light_is_on_while_it_asks_to_take_the_passcode_away() {
    for (answer, is_locked) in [(Key::Back, true), (Key::Ok, false)] {
        let mut flipper = Flipper::new(false);
        flipper.restart();
        flipper.device.shell.ask_to_forget(0);
        flipper.wait(1_000);
        assert_eq!(
            (flipper.device.screen().as_str(), flipper.device.shell.light()),
            ("start.forgot", Some(Color::White))
        );
        flipper.press(&[answer]);
        assert_eq!((flipper.device.shell.is_locked(), flipper.device.shell.light()), (is_locked, None));
    }
}

#[test]
fn a_device_that_starts_locked_has_no_command_line_until_it_is_open() {
    let mut flipper = Flipper::new(false);
    flipper.restart();
    assert!(!flipper.device.shell.is_open_to_the_cable());
    flipper.give(&WRONG);
    assert!(!flipper.device.shell.is_open_to_the_cable());
    flipper.give(&PASSCODE);
    assert!(flipper.device.shell.is_open_to_the_cable());
    flipper.device.shell.lock();
    assert!(!flipper.device.shell.is_open_to_the_cable());
    flipper.device.shell.settings.lock.usb = true;
    assert!(flipper.device.shell.is_open_to_the_cable(), "the person chose that");
}

#[test]
fn the_link_hears_of_the_lock_once_at_each_change() {
    let mut flipper = Flipper::new(false);
    let news = |flipper: &mut Flipper| [flipper.device.shell.lock_news(), flipper.device.shell.lock_news()];
    assert_eq!(news(&mut flipper), [Some(true), None]);
    flipper.give(&WRONG);
    assert_eq!(news(&mut flipper), [None, None]);
    flipper.give(&PASSCODE);
    assert_eq!(news(&mut flipper), [Some(false), None]);
    flipper.restart();
    assert_eq!(news(&mut flipper), [Some(true), None]);
}
