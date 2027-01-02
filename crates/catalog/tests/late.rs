// SPDX-License-Identifier: GPL-3.0-only

//! Every key on every screen of every area, when there is room for the code of one part and the next one comes late, or is
//! on a card that is out.

use std::thread;

use oxiflipper_catalog::Work;
use oxiflipper_design::{Key, Turn};
use oxiflipper_pretend::Small;
use oxiflipper_ui::{App, Ending, Language, Order, Says, Told, Work as _};

use crate::device;

use device::{Device, System};

/// Long enough to see that it opens, and short enough for what a tap sends.
const LATE: u32 = 400;
/// What only says that something is done is gone by then, also when it came late, and a key counts again.
const SEEN: u32 = 5_000;

struct Stage {
    device: Device,
    memory: Small,
    going: Option<Order<Work>>,
    jobs: u32,
    /// Every work that began, and whether a key had to allow it.
    began: Vec<(String, bool)>,
}

impl Stage {
    fn new(system: System, language: Language) -> Self {
        let memory = system.memory().clone();
        memory.most_codes(1);
        let mut stage = Self {
            device: Device::new(system, Turn::Landscape, language),
            memory,
            going: None,
            jobs: 0,
            began: vec![],
        };
        stage.wait(SEEN);
        stage
    }

    /// Code comes, and works begin. None of them finds anything or ends by itself.
    fn wait_with(&mut self, milliseconds: u32, key: Option<Key>) {
        let Self { device, memory, going, jobs, began } = self;
        let mut meanwhile = |device: &mut Device| {
            if let Some(how) = memory.news(device.now) {
                device.shell.arrived(how);
            }
            if let Some(order) = going.take_if(|order| !device.shell.wants(order.number)) {
                device.shell.tell(order.number, Told::Over(Ending::Stopped));
            }
            if going.is_none()
                && let Some(order) = device.next(|_| {
                    *jobs += 1;
                    Some(*jobs)
                })
            {
                let (name, is_allowed) = (order.work.name().to_owned(), order.permit.is_some());
                // What listens goes with its code, and begins again. What a key allowed is done once.
                if is_allowed || began.last().is_none_or(|(last, _)| *last != name) {
                    began.push((name, is_allowed));
                }
                *going = Some(order);
            }
        };
        if let Some(key) = key {
            device.press_for(key, 50, &mut meanwhile);
        }
        device.wait_and(milliseconds, &mut meanwhile);
    }

    fn wait(&mut self, milliseconds: u32) {
        self.wait_with(milliseconds, None);
    }

    fn press(&mut self, key: Key) {
        self.wait_with(SEEN, Some(key));
    }

    fn reads(&mut self) -> String {
        self.device.shell.look(0).lend(|screen| {
            format!("{} {:?} {:?} {:?} {:?}", screen.name, screen.says, screen.title, screen.content, screen.ok)
        })
    }

    fn is_opening(&self) -> bool {
        self.device.shell.loading().is_some()
    }

    fn is_unsaved(&self) -> bool {
        self.device.shell.app().is_unsaved()
    }

    fn is_critical(&self) -> bool {
        self.device.shell.app().nature().says == Says::Critical
    }
}

fn scenes(language: Language) -> impl Iterator<Item = Stage> {
    let mut all = Vec::new();
    System::scenes(&mut |_, system| all.push(Box::new(system)));
    all.into_iter().map(move |system| Stage::new(*system, language))
}

fn with_every_key(play: impl Fn(Key, Language) + Copy + Send + Sync) {
    thread::scope(|all| {
        for key in Key::ALL {
            for language in Language::ALL {
                all.spawn(move || play(key, language));
            }
        }
    });
}

#[test]
fn a_key_does_the_same_when_its_code_comes_late() {
    with_every_key(|key, language| {
        for (mut soon, mut late) in scenes(language).zip(scenes(language)) {
            let before = soon.reads();
            late.memory.takes(LATE);
            [&mut soon, &mut late].into_iter().for_each(|stage| stage.press(key));
            if late.is_opening() {
                // One that ended by itself led on only now.
                late.wait(2 * LATE);
            }
            assert_eq!(late.reads(), soon.reads(), "{key:?} on {before}");
            assert_eq!(late.began, soon.began, "{key:?} on {before}");
        }
    });
}

/// Back leads to where the person was, or to where it leads from the screen that did not come, and out of the area when that
/// one is not there either. What is saved nowhere is not left for that, and goes on once the card is there.
#[test]
fn back_leads_out_of_what_does_not_come() {
    with_every_key(|key, language| {
        let all = || scenes(language).zip(scenes(language)).filter(|(whole, _)| !whole.is_opening());
        // The second ones are made when the first are gone: all of them at once take gigabytes.
        let both = [true, false].into_iter().flat_map(|is_out_before| all().map(move |stages| (stages, is_out_before)));
        for ((mut whole, mut stage), is_out_before) in both {
            let before = stage.device.screen();
            let is_unsaved = stage.is_unsaved();
            whole.press(key);
            stage.memory.takes(LATE);
            stage.memory.has_card(!is_out_before);
            stage.wait_with(LATE / 2, Some(key));
            stage.memory.has_card(false);
            stage.wait(SEEN);
            if !stage.is_opening() || stage.is_critical() {
                continue;
            }
            [&mut whole, &mut stage].into_iter().for_each(|stage| stage.press(Key::Back));
            if stage.is_opening() {
                assert!(stage.is_unsaved(), "Back after {key:?} on {before} does nothing");
                stage.memory.has_card(true);
                stage.press(Key::Ok);
                assert!(!stage.is_opening() && stage.is_unsaved(), "{key:?} on {before}");
                continue;
            }
            let after = stage.device.screen();
            let area = |screen: &str| screen.split('.').next().map(str::to_owned);
            let is_out = area(&after) != area(&before);
            assert!(
                is_out || after == before || after == whole.device.screen(),
                "Back after {key:?} on {before} leads to {after}"
            );
            assert!(!is_unsaved || stage.is_unsaved() || after != before, "{key:?} on {before} loses something");
        }
    });
}
