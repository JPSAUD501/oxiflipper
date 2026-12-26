// SPDX-License-Identifier: GPL-3.0-only

//! The settings from the first key to what the device is told to do, with keys and with a program. Only the device is a
//! pretend one, and all else is what runs on the real one.

use std::cell::RefCell;
use std::ops::ControlFlow;
use std::rc::Rc;

use oxiflipper_area_home as home;
use oxiflipper_area_settings as settings;
use oxiflipper_catalog::{Found, System, Work};
use oxiflipper_design::{Fit, HOLD, Key, Turn};
use oxiflipper_ports::{
    Clock as _, Desk, Files, Slot, Stop,
    machine::{CardIs, Deed, Erase, Start, Trouble},
    serve,
};
use oxiflipper_pretend::{Card, Clock, Machine, Tasks};
use oxiflipper_protocol::oxi::{
    AlarmAnswer, AlarmAnswerAnswer, AlarmDelete, AlarmSave, CardFormat, JobFound, Operation, ProblemCode, Reply,
    Request, ScreenContent, SettingsGet, SettingsList, SettingsSet,
};
use oxiflipper_shortcuts::{List, MENU, each, edit};
use oxiflipper_storage::{Stamp, Storage};
use oxiflipper_ui::{
    Code, Ending, Guest as _, Language, Order, Reply as Said, SdCard, Settings, Told, Tries, Yes,
    options::Kind,
    settings::{Alarm, Alarms, DateOrder, Days, Hours, LockAfter, OwnName},
};
use oxiflipper_whole::Wiped;

mod device;

use device::Device;

/// Friday.
const NOW: Stamp = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 32, second: 0 };
const PASSCODE: [Key; 4] = [Key::Up, Key::Up, Key::Left, Key::Ok];

/// Whoever has the drivers: one work at a time, each by [`settings::run`].
struct Port {
    device: Device,
    world: World,
    ringer: settings::Ringer,
}

struct World {
    clock: Clock,
    machine: Machine,
    card: Card,
    /// For the works and for the lists.
    desks: &'static [Desk; 2],
    tasks: Tasks<'static>,
    going: Option<Going>,
    jobs: u32,
    /// How each work ended.
    endings: Vec<Ending>,
}

struct Going {
    number: u32,
    stop: Rc<Stop>,
    told: Rc<RefCell<Vec<Told<settings::Found>>>>,
}

impl World {
    fn new() -> Self {
        let pretend = oxiflipper_pretend::Device::new();
        pretend.clock.set_date(NOW);
        let [desks, slots]: [&'static [Desk; 2]; 2] =
            [(); 2].map(|()| &*Box::leak(Box::new([Desk::new(), Desk::new()])));
        let mut tasks = Tasks::new();
        let (card, clock) = (pretend.card.clone(), pretend.clock.clone());
        tasks.add(async move {
            let storage = RefCell::new(Storage::new(card));
            serve(async || storage.borrow_mut(), &[&desks[0], &desks[1], &slots[0]], &clock).await;
        });
        tasks.add(async { Slot::new(&slots[0]).mount().await.expect("a card") });
        Self {
            clock: pretend.clock,
            machine: pretend.machine,
            card: pretend.card,
            desks,
            tasks,
            going: None,
            jobs: 0,
            endings: Vec::new(),
        }
    }

    fn begin(&mut self, order: Order<Work>) {
        let Work::Settings(work) = order.work else { panic!("nothing else has any work") };
        let going = Going { number: order.number, stop: Rc::default(), told: Rc::default() };
        let (clock, machine) = (self.clock.clone(), self.machine.clone());
        let (stop, told) = (going.stop.clone(), going.told.clone());
        let mut files = Files::new(&self.desks[0]);
        self.tasks.add(async move {
            let mut tell = |what| told.borrow_mut().push(what);
            let ports = (&clock as _, &machine as _, &mut files);
            let ending = settings::run(work, order.permit, ports, &stop, &mut tell).await;
            told.borrow_mut().push(Told::Over(ending));
        });
        self.going = Some(going);
    }

    /// Writes what was done to the favorites and to the menu, as whoever has the card does before each work.
    fn keep_lists(&mut self, device: &mut Device) {
        for (list, rows) in [(List::Favorites, &mut device.shell.favorites), (List::Menu, &mut device.shell.home.menu)]
        {
            while let Some(change) = rows.next().cloned() {
                let mut files = Files::new(&self.desks[1]);
                self.tasks.add(async move { edit(&mut files, list, &change).await.expect("room") });
                self.tasks.settle();
                rows.is_done();
            }
        }
    }

    /// All that the card has of a list.
    fn read_list(&mut self, list: List) -> Vec<oxiflipper_ui::Target> {
        let all = Rc::new(RefCell::new(Vec::new()));
        let (into, mut files) = (all.clone(), Files::new(&self.desks[1]));
        self.tasks.add(async move {
            let add = |_, target| {
                into.borrow_mut().push(target);
                ControlFlow::Continue(())
            };
            each(&mut files, list, add).await.expect("a card");
        });
        self.tasks.settle();
        all.take()
    }

    fn text(&self, path: &str) -> String {
        String::from_utf8(self.card.file(path).expect("it is there")).expect("text")
    }

    /// Goes on for a moment, and begins what is wanted next.
    fn run(&mut self, device: &mut Device) {
        self.keep_lists(device);
        self.tasks.run_for(&self.clock, 10);
        loop {
            let Some(going) = &self.going else {
                let begin = |_: &Work| {
                    self.jobs += 1;
                    Some(self.jobs)
                };
                let Some(order) = device.order(begin) else { return };
                self.begin(order);
                self.tasks.settle();
                continue;
            };
            if !device.shell.wants(going.number) {
                going.stop.stop();
                self.tasks.settle();
            }
            let told: Vec<_> = going.told.borrow_mut().drain(..).collect();
            let mut is_over = false;
            for what in told {
                if let Told::Over(ending) = what {
                    self.endings.push(ending);
                    is_over = true;
                }
                device.shell.tell(going.number, what.of(|found| Some(Found::Settings(found))).expect("it is ours"));
            }
            if !is_over {
                return;
            }
            self.going = None;
        }
    }
}

impl Port {
    fn new() -> Self {
        Self::held(Turn::Landscape, Language::English)
    }

    fn held(turn: Turn, language: Language) -> Self {
        let ringer = settings::Ringer::new(&home::ALARM);
        Self { device: Device::new(System::default(), turn, language), world: World::new(), ringer }
    }

    /// With these files on the card, and with the lists of the person read from it.
    fn with(all: &[(&str, &str)]) -> Self {
        let mut port = Self::new();
        all.iter().for_each(|(path, text)| port.world.card.put(path, text.as_bytes()));
        port.world.tasks.settle();
        let [favorites, menu] = [List::Favorites, List::Menu].map(|list| port.world.read_list(list));
        port.device.shell.favorites.fill(favorites.into_iter());
        port.device.shell.home.menu.fill(menu.into_iter());
        port
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| self.world.run(device));
    }

    fn press(&mut self, keys: &[Key]) {
        for key in keys {
            self.device.press_for(*key, 50, &mut |device| self.world.run(device));
        }
    }

    /// The clock goes on for so many seconds, and the alarms hear of it.
    fn live(&mut self, seconds: u32) {
        let Self { device, world, ringer } = self;
        for _ in 0..seconds {
            for _ in 0..5 {
                device.now += 200;
                device.shell.tick(device.now);
                ringer.tick(&mut device.shell, world.clock.date());
            }
            world.clock.set_date(a_second_after(world.clock.date()));
        }
    }

    fn set_clock(&mut self, hour: u8, minute: u8) {
        self.world.clock.set_date(Stamp { hour, minute, second: 0, ..self.world.clock.date() });
    }

    fn add_alarm(&mut self, hour: u8, minute: u8, days: Days) {
        let mut alarm = Alarm::at(hour, minute).expect("it exists");
        alarm.days = days;
        self.device.shell.settings.alarms.put(None, alarm).expect("there is room");
    }

    fn is_ringing(&mut self) -> bool {
        self.device.screen() == "home.alarm"
    }

    /// Opens a page, and gives the person the time to see it.
    fn open(&mut self, name: &str) {
        assert_eq!(self.device.shell.open(name, None), Ok(()), "{name}");
        self.wait(1_000);
    }

    fn has_passcode(&self) -> bool {
        self.device.shell.settings.code.is_some_and(|code| code.is(&PASSCODE))
    }

    /// The words and the value of the selected row.
    fn row(&mut self) -> (String, String) {
        let row = (0..30).step_by(5).find_map(|first| {
            self.device.shell.look(first).lend(|screen| {
                let ScreenContent::Rows(rows) = screen.content else { return None };
                let row = rows.rows.iter().find(|row| row.is_selected)?;
                Some((row.text.map_or("", |text| text.text).to_owned(), row.value.to_owned()))
            })
        });
        row.unwrap_or_default()
    }

    /// Goes down to the row that says this.
    fn go_to(&mut self, words: &str) {
        for _ in 0..30 {
            if self.row().0 == words {
                return;
            }
            self.press(&[Key::Down]);
        }
        panic!("there is no {words} on {}", self.device.screen());
    }

    fn ask(&mut self, request: &Request<'_>, yes: Option<Yes>) -> Result<(), ProblemCode> {
        let number = self.world.jobs + 1;
        let order = self.device.shell.ask(number, request, yes)?;
        self.world.jobs = number;
        self.world.begin(order);
        self.world.run(&mut self.device);
        Ok(())
    }

    /// An answer that is there at once, as a program gets it.
    fn answer(&mut self, request: &Request<'_>) -> Result<String, ProblemCode> {
        let mut given = String::new();
        let now = self.world.clock.date();
        let shell = (&mut self.device.shell, &mut self.ringer);
        settings::answer(shell, request, now, &mut |reply| given = format!("{reply:?}"))?;
        Ok(given)
    }
}

fn a_second_after(now: Stamp) -> Stamp {
    match now {
        Stamp { second: 0..59, .. } => Stamp { second: now.second + 1, ..now },
        Stamp { minute: 0..59, .. } => Stamp { minute: now.minute + 1, second: 0, ..now },
        Stamp { hour: 0..23, .. } => Stamp { hour: now.hour + 1, minute: 0, second: 0, ..now },
        _ => Stamp { day: now.day + 1, hour: 0, minute: 0, second: 0, ..now },
    }
}

/// A pause goes over midnight here, which is another day.
#[test]
fn an_alarm_is_put_off_and_then_stopped() {
    let mut port = Port::new();
    port.device.shell.settings.lock.after = LockAfter::Never;
    port.set_clock(23, 54);
    port.add_alarm(23, 55, Days::NONE);
    port.live(59);
    assert!(!port.is_ringing());
    port.live(2);
    assert!(port.is_ringing());
    port.press(&[Key::Back]);
    port.live(1);
    port.open("settings.alarms");
    assert_eq!(port.row(), ("23:55".to_owned(), "Rings 00:04".to_owned()));
    port.live(9 * 60 - 5);
    assert!(!port.is_ringing());
    port.live(10);
    assert!(port.is_ringing(), "it was only put off");
    port.press(&[Key::Ok]);
    port.live(1);
    assert!(!port.is_ringing());
    let alarm = port.device.shell.settings.alarms.get(0).expect("it stays in the list");
    assert!(!alarm.is_on && alarm.again().is_none(), "it rings only once: {alarm:?}");
}

#[test]
fn an_alarm_rings_on_its_days_and_gives_up() {
    let mut port = Port::new();
    // It is a Friday.
    port.set_clock(6, 59);
    port.add_alarm(7, 0, Days::WEEKEND);
    port.add_alarm(7, 1, Days::WEEK);
    port.live(61);
    assert!(!port.is_ringing());
    port.live(60);
    assert!(port.is_ringing());
    port.press(&[Key::Up]);
    port.live(30);
    assert!(!port.is_ringing(), "it rang in this minute already");
    port.world.clock.set_date(Stamp { day: 26, hour: 7, minute: 0, ..NOW });
    port.live(9 * 60 + 50);
    assert!(port.is_ringing());
    port.live(20);
    assert!(!port.is_ringing(), "nobody is there");
    assert!(port.device.shell.settings.alarms.iter().all(|alarm| alarm.is_on));
}

#[test]
fn a_program_answers_the_alarm() {
    let mut port = Port::new();
    let answer = |answer| Request::AlarmAnswer(AlarmAnswer { answer });
    assert_eq!(port.answer(&answer(AlarmAnswerAnswer::Stop)), Err(ProblemCode::NotFound));
    port.add_alarm(6, 0, Days::EVERY);
    port.add_alarm(14, 32, Days::EVERY);
    port.live(1);
    assert!(port.is_ringing());
    assert!(port.answer(&answer(AlarmAnswerAnswer::Later)).expect("it rings").contains("rings_in: 9"));
    assert!(!port.is_ringing());
    // The one that was put off goes to the place of the other, and the clock goes an hour on. Neither makes it forget.
    assert!(port.answer(&Request::AlarmDelete(AlarmDelete { number: 1 })).is_ok());
    port.set_clock(15, 32);
    port.live(1);
    let list = port.answer(&Request::AlarmList).expect("it can always be read");
    assert!(list.contains("minute: 32") && list.contains("rings_in: 9"), "{list}");
    port.live(9 * 60);
    assert!(port.is_ringing());
    assert!(port.answer(&answer(AlarmAnswerAnswer::Stop)).expect("it rings").contains("rings_in: 0"));
    port.live(10 * 60);
    assert!(!port.is_ringing());
}

/// A program does not end what the person does with it.
#[test]
fn a_program_turns_the_device_off() {
    let mut port = Port::new();
    assert_eq!(port.answer(&Request::DeviceOff), Err(ProblemCode::Unsupported));
    port.device.shell.has.turn_off = true;
    port.world.machine.set_hanging(true);
    port.open("settings.card.speed");
    port.press(&[Key::Ok]);
    assert_eq!(port.answer(&Request::DeviceOff), Err(ProblemCode::Busy));
    port.press(&[Key::Back]);
    // That Back also stopped the program that had opened the page.
    port.wait(oxiflipper_ui::REFUSED_FOR);
    assert_eq!(port.answer(&Request::DeviceOff).err(), None);
    port.wait(5_000);
    assert!(port.device.shell.is_off());
}

#[test]
fn a_time_is_set_and_a_page_goes_on_showing_it() {
    let mut port = Port::new();
    port.open("settings.clock");
    assert_eq!(port.row(), ("Time".to_owned(), "14:32".to_owned()));
    port.press(&[Key::Ok, Key::Right, Key::Up, Key::Ok]);
    assert_eq!((port.device.screen().as_str(), port.row().1.as_str()), ("settings.clock", "15:32"));
    let deeds = port.world.machine.deeds();
    assert_eq!(deeds, [Deed::SetDate(Stamp { hour: 15, ..NOW })]);
    // Another one may set the clock while the page is on.
    port.world.clock.set_date(Stamp { hour: 9, minute: 5, ..NOW });
    port.wait(1_500);
    assert_eq!(port.row().1, "09:05");
}

/// The day that the person chose is there again when the month has it.
#[test]
fn a_short_month_does_not_change_the_day_for_good() {
    let mut port = Port::new();
    port.world.clock.set_date(Stamp { month: 1, day: 31, ..NOW });
    port.open("settings.clock");
    port.press(&[Key::Down, Key::Ok, Key::Down]);
    let mut day = |key| {
        port.press(&[key]);
        let date = port.world.clock.date();
        (date.month, date.day)
    };
    assert_eq!([day(Key::Right), day(Key::Right)], [(2, 28), (3, 31)]);
}

#[test]
fn the_card_is_let_go_and_used_again() {
    let mut port = Port::new();
    port.open("settings.card");
    port.go_to("Take it out");
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "settings.card.out");
    // The same card again, and then another one that is put in.
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "settings.card");
    port.go_to("Take it out");
    port.press(&[Key::Ok]);
    port.world.machine.set_card(CardIs::None);
    port.wait(3_000);
    port.world.machine.set_card(CardIs::InUse(Machine::card()));
    port.wait(3_000);
    assert_eq!(port.device.screen(), "settings.card");
    assert_eq!(port.world.machine.deeds(), [Deed::Release, Deed::TakeBack, Deed::Release]);
}

#[test]
fn to_format_needs_the_second_answer_and_goes_to_its_end() {
    let mut port = Port::new();
    port.open("settings.card.format");
    port.press(&[Key::Ok]);
    assert_eq!(port.world.machine.deeds(), [], "the first answer keeps it");

    port.open("settings.card.format");
    port.press(&[Key::Down, Key::Ok]);
    let format = Deed::Erase(Erase::Card { serial: Some(Machine::card().serial) });
    assert_eq!(port.world.machine.deeds(), [format]);
    assert_eq!((port.world.endings.last(), port.world.machine.given_up()), (Some(&Ending::Done), 0));
    assert_eq!(port.device.screen(), "settings.card.ready");
    // It waits for the person, because what this version keeps on a card went too.
    port.wait(10_000);
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "update.repair");
}

#[test]
fn back_stops_the_measure_and_then_leaves() {
    let mut port = Port::new();
    port.world.machine.set_hanging(true);
    port.open("settings.card.speed");
    port.press(&[Key::Ok, Key::Back]);
    assert!(port.world.endings.contains(&Ending::Stopped));
    assert_eq!(port.world.machine.given_up(), 1);
    let screen = port.device.screen();
    assert_eq!(screen, "settings.card.speed");
    port.press(&[Key::Back]);
    assert_ne!(port.device.screen(), screen);
}

#[test]
fn what_did_not_work_says_so_and_can_be_done_again() {
    let mut port = Port::new();
    port.open("settings.advanced");
    port.go_to("Reset");
    port.press(&[Key::Ok]);
    port.world.machine.fail_with(Trouble::Failed);
    port.press(&[Key::Down, Key::Ok]);
    assert_eq!(port.world.endings.last(), Some(&Ending::Failed(ProblemCode::Failed)));
    assert_eq!(port.world.machine.deeds(), []);
    // What came by itself is seen before a key counts.
    port.wait(1_000);
    port.press(&[Key::Back]);
    assert_eq!(port.row().0, "Reset");
    port.press(&[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(port.world.machine.deeds(), [Deed::Erase(Erase::Settings)]);
}

#[test]
fn a_passcode_is_given_twice_and_wrong_ones_make_the_person_wait() {
    let mut port = Port::new();
    port.open("settings.lock");
    port.press(&[Key::Ok]);
    port.press(&[Key::Ok]);
    // It offers six steps first, and four are two rows higher.
    port.press(&[Key::Up, Key::Up, Key::Ok]);
    port.press(&PASSCODE);
    port.press(&[Key::Up; 4]);
    assert!(port.device.shell.settings.code.is_none(), "the second one was another one");
    port.press(&PASSCODE);
    port.press(&PASSCODE);
    assert!(port.has_passcode());

    port.press(&[Key::Ok, Key::Ok]);
    port.go_to("Remove");
    port.press(&[Key::Ok]);
    let mut wrong = 0;
    let wait = |port: &Port| port.device.shell.settings.tries.wait(port.device.now);
    while wait(&port) == 0 {
        port.press(&[Key::Down; 4]);
        wrong += 1;
        assert!(wrong < 20, "there is no wait");
    }
    // To leave and to come again is not the way around it.
    port.press(&[Key::Back, Key::Ok]);
    port.press(&PASSCODE);
    assert!(port.has_passcode());
    port.wait(wait(&port) + 100);
    port.press(&PASSCODE);
    assert!(port.device.shell.settings.code.is_none());
    assert_eq!(port.device.shell.settings.tries, Tries::default());
}

#[test]
fn a_program_gets_what_it_asked_for() {
    let mut port = Port::new();
    let mut ask = |request: &Request<'_>| {
        port.ask(request, None).expect("nothing is in its way");
        port.wait(500);
        let found = format!("{:?}", port.device.shell.found());
        port.wait(3_000);
        found
    };
    let battery = ask(&Request::BatteryRead);
    assert!(battery.contains("percent: 82") && battery.contains("milliamps_out: 45"), "{battery}");
    let card = ask(&Request::CardRead);
    assert!(card.contains("SanDisk") && card.contains("free_kilobytes: 12400000"), "{card}");
    let speeds = ask(&Request::CardMeasure);
    assert!(speeds.contains("block: 512"), "{speeds}");
    assert!(ask(&Request::CardRelease).contains("Released"));
    assert!(ask(&Request::CardUse).contains("InUse"));
    assert!(!port.world.endings.iter().any(|ending| matches!(ending, Ending::Failed(_))));
}

/// The card alone does not say it: it is in the files.
#[test]
fn a_program_reads_how_much_is_in_the_trash() {
    let mut port = Port::with(&[(".trash/12/gate.sub", "a gate"), (".trash/12-6.txt", "")]);
    port.ask(&Request::CardRead, None).expect("nothing is in its way");
    port.wait(500);
    let JobFound::CardRead(found) = port.device.shell.found() else { panic!("there is a card") };
    assert_eq!((found.trash_count, found.trash_kilobytes, found.is_blocked), (1, 1, false));
}

#[test]
fn a_program_is_told_why_there_is_no_answer() {
    let mut port = Port::new();
    port.world.machine.set_card(CardIs::None);
    port.ask(&Request::CardRead, None).expect("nothing is in its way");
    port.wait(100);
    assert_eq!(port.world.endings.first(), Some(&Ending::Failed(ProblemCode::NoCard)));
    port.wait(3_000);
    port.world.machine.set_power(None);
    port.world.endings.clear();
    port.ask(&Request::BatteryRead, None).expect("nothing is in its way");
    port.wait(100);
    assert_eq!(port.world.endings.first(), Some(&Ending::Failed(ProblemCode::Failed)));
}

#[test]
fn a_program_erases_only_with_the_yes_to_that() {
    let mut port = Port::new();
    let format = Request::CardFormat(CardFormat { serial: Machine::card().serial });
    for request in [&format, &Request::DeviceReset, &Request::DeviceWipe] {
        assert_eq!(port.ask(request, None), Err(ProblemCode::Refused));
    }
    port.device.shell.come_for(Operation::CardFormat, "Claude", "CARTAO").expect("there is a question for it");
    port.wait(1_000);
    port.press(&[Key::Down, Key::Ok]);
    let Some((_, Said::Yes(yes))) = port.device.shell.reply(|_| true) else { panic!("it was a yes") };
    assert_eq!(port.world.machine.deeds(), [], "the yes alone does nothing");
    assert_eq!(port.ask(&format, Some(yes)), Ok(()));
    port.wait(500);
    assert_eq!(port.world.machine.deeds(), [Deed::Erase(Erase::Card { serial: Some(Machine::card().serial) })]);
    let JobFound::CardFormat(found) = port.device.shell.found() else { panic!("it was formatted") };
    assert_eq!((found.free_kilobytes_before, found.free_kilobytes_after), (12_400_000, 31_900_000));
}

/// Neither by its name nor by the keys of the screens.
#[test]
fn a_program_never_changes_what_is_only_for_the_person() {
    let kept = |port: &Port| {
        let mut kept = vec![format!("{}", port.has_passcode())];
        port.device.shell.each_setting(&mut |group, setting| {
            if setting.is_only_for_person {
                kept.push(format!("{group}.{} {}", setting.key, setting.now));
            }
        });
        kept
    };
    for page in ["settings.lock", "settings.advanced"] {
        for (down, key) in (0..14).flat_map(|down| [Key::Ok, Key::Right].map(|key| (down, key))) {
            let mut port = Port::new();
            port.device.shell.settings.code = Code::new(&PASSCODE);
            let before = kept(&port);
            port.open(page);
            for key in vec![Key::Down; down].into_iter().chain([key, Key::Down, Key::Ok]) {
                // Some keys are refused, and what counts is what they did.
                let _ = port.device.shell.press_key(0, key, false);
            }
            assert_eq!(kept(&port), before, "{page}, {down} {key:?}");
        }
    }
    let mut port = Port::new();
    let set = SettingsSet { key: "mods.send", value: "never", ..SettingsSet::default() };
    assert_eq!(port.answer(&Request::SettingsSet(set)), Err(ProblemCode::Refused));
}

#[test]
fn a_program_reads_and_changes_a_setting() {
    let mut port = Port::new();
    let set = |value, was| Request::SettingsSet(SettingsSet { key: "display.light", value, was, is_first: false });
    let light = |port: &Port| port.device.shell.settings.display.light.get();
    let before = light(&port).to_string();
    assert_eq!(port.answer(&set("40", "41")), Err(ProblemCode::Changed));
    assert_eq!(port.answer(&set("400", "")), Err(ProblemCode::Invalid));
    let changed = port.answer(&set("40", &before)).expect("it can be that");
    assert!(changed.contains("after: \"40\""), "{changed}");
    assert_eq!(light(&port), 40);
    let first = SettingsSet { key: "display.light", is_first: true, ..SettingsSet::default() };
    assert!(port.answer(&Request::SettingsSet(first)).is_ok());
    assert_eq!(light(&port).to_string(), before);
    let gone = Request::SettingsGet(SettingsGet { key: "display.smell" });
    assert_eq!(port.answer(&gone), Err(ProblemCode::NotFound));
}

/// Also those that a card of Momentum does not have, and those of each area.
#[test]
fn a_program_changes_all_but_what_only_the_person_may() {
    let port = &mut Port::new();
    let mut all = Vec::new();
    port.device.shell.each_setting(&mut |group, setting| {
        let other = match setting.kind {
            Kind::Switch => if setting.now == "on" { "off" } else { "on" }.to_owned(),
            Kind::Choice(give) => {
                let mut keys = (0..).map_while(give).map(|(key, _)| key);
                keys.find(|key| *key != setting.now).expect("there are two").to_owned()
            }
            Kind::Number { least, most, .. } => {
                [least, most].map(|end| end.to_string()).into_iter().find(|end| end != setting.now).expect("two ends")
            }
            Kind::Text { most } => "1".repeat(most),
            Kind::Color => "#010203".to_owned(),
        };
        // Those have requests of their own.
        if group != "alarms" {
            all.push((format!("{group}.{}", setting.key), setting.is_only_for_person, setting.now.to_owned(), other));
        }
    });
    for (name, is_only_for_person, before, other) in all {
        let set = SettingsSet { key: &name, value: &other, was: &before, is_first: false };
        let done = port.answer(&Request::SettingsSet(set)).map(|_| ());
        assert_eq!(done, if is_only_for_person { Err(ProblemCode::Refused) } else { Ok(()) }, "{name}");
        let mut now = None;
        port.device.shell.each_setting(&mut |group, setting| {
            if name.split_once('.') == Some((group, setting.key)) {
                now = Some(setting.now.to_owned());
            }
        });
        assert_eq!(now, Some(if is_only_for_person { before } else { other }), "{name}");
    }
}

#[test]
fn a_program_gets_every_setting_once() {
    let port = &mut Port::new();
    let mut there = Vec::new();
    port.device.shell.each_setting(&mut |group, setting| {
        if group != "alarms" {
            there.push(format!("{group}.{}", setting.key));
        }
    });
    let (mut listed, mut after) = (Vec::new(), 0);
    loop {
        let request = Request::SettingsList(SettingsList { page: "", after });
        let mut next = 0;
        let give = &mut |reply: Reply<'_>| {
            let Reply::SettingsList(list) = reply else { panic!("it was asked for a list") };
            listed.extend(list.settings.iter().map(|setting| setting.key.to_owned()));
            next = list.next;
        };
        settings::answer((&mut port.device.shell, &mut port.ringer), &request, NOW, give)
            .expect("it can always be read");
        if next == 0 {
            break;
        }
        after = next;
    }
    assert_eq!(listed, there);
    assert!(there.len() + Alarms::MOST <= settings::News::MOST, "nobody would hear of the last ones");
    for key in there {
        assert!(port.answer(&Request::SettingsGet(SettingsGet { key: &key })).is_ok(), "{key}");
    }
}

#[test]
fn a_program_saves_and_deletes_an_alarm() {
    let mut port = Port::new();
    let save = |number, hour, days| Request::AlarmSave(AlarmSave { number, hour, minute: 0, days, is_off: false });
    assert!(port.answer(&save(0, 7, "mon wed mon")).expect("there is room").contains("days: \"mon wed\""));
    assert!(port.answer(&save(0, 15, "")).expect("there is room").contains("number: 2"));
    assert_eq!(port.answer(&save(0, 24, "")), Err(ProblemCode::Invalid));
    assert_eq!(port.answer(&save(1, 7, "someday")), Err(ProblemCode::Invalid));
    assert_eq!(port.answer(&save(3, 7, "")), Err(ProblemCode::NotFound));
    // The second one becomes the first.
    assert!(port.answer(&Request::AlarmDelete(AlarmDelete { number: 1 })).is_ok());
    let alarms = port.device.shell.settings.alarms;
    assert_eq!((alarms.count(), alarms.get(0).map(|alarm| alarm.hour())), (1, Some(15)));
    for _ in alarms.count()..Alarms::MOST {
        assert!(port.answer(&save(0, 6, "")).is_ok());
    }
    assert_eq!(port.answer(&save(0, 6, "")), Err(ProblemCode::Full));
}

#[test]
fn a_restart_is_told_which_one() {
    let mut port = Port::new();
    port.open("settings.battery");
    port.go_to("Restart");
    port.press(&[Key::Ok]);
    assert_eq!(port.world.machine.deeds(), [], "it takes a key that is held");
    port.device.press_for(Key::Ok, HOLD, &mut |device| port.world.run(device));
    assert_eq!(port.world.machine.deeds(), [Deed::Restart(Start::Again)]);
}

/// The scenes have the settings that the device comes with. These are the ones that make its rows longest.
#[test]
fn a_favorite_is_carried_past_all_the_others_and_comes_back_after_it_was_removed() {
    let gate = |number: usize| format!("/ext/subghz/Gate {number:02}.sub\n");
    let text = |numbers: &mut dyn Iterator<Item = usize>| numbers.map(gate).collect::<String>();
    let mut port = Port::with(&[("favorites.txt", &text(&mut (0..15)))]);
    port.open("settings.home");
    port.go_to("Favorites");
    port.press(&[Key::Ok, Key::Down]);
    assert_eq!(port.row().0, "Gate 00");
    port.press(&[Key::Ok, Key::Ok]);
    assert_eq!(port.device.screen(), "settings.home.move");
    port.press(&[Key::Down; 20]);
    port.press(&[Key::Ok]);
    assert_eq!((port.device.screen().as_str(), port.row().0.as_str()), ("settings.home.favorites", "Gate 00"));
    assert_eq!(port.world.text("favorites.txt"), text(&mut (1..15).chain([0])));

    // What stands around it is what stands around it in the file.
    port.press(&[Key::Up]);
    assert_eq!(port.row().0, "Gate 14");
    port.press(&[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(port.device.screen(), "settings.home.removed");
    assert_eq!(port.world.text("favorites.txt"), text(&mut (1..14).chain([0])));
    port.press(&[Key::Ok]);
    assert_eq!((port.device.screen().as_str(), port.row().0.as_str()), ("settings.home.favorites", "Gate 14"));
    assert_eq!(port.world.text("favorites.txt"), text(&mut (1..15).chain([0])));

    // Back while it is carried leaves it where it was.
    port.press(&[Key::Ok, Key::Ok, Key::Up, Key::Up, Key::Back]);
    assert_eq!(port.row().0, "Gate 14");
    assert_eq!(port.world.text("favorites.txt"), text(&mut (1..15).chain([0])));
}

#[test]
fn what_no_card_can_keep_is_not_changed_and_can_be_tried_again() {
    let files = "/ext/subghz/Gate.sub\n/ext/nfc/Work.nfc\n";
    let ready = SdCard::Ready { serial: 1, has_trash: false };
    let mut port = Port::with(&[("favorites.txt", files)]);
    port.open("settings.home.favorites");
    port.press(&[Key::Down, Key::Ok]);
    port.device.shell.sd_card(SdCard::Missing);
    port.press(&[Key::Down, Key::Ok]);
    assert_eq!(port.device.screen(), "settings.home.not-saved");
    port.press(&[Key::Back, Key::Back]);
    assert_eq!(port.row().0, "Gate", "what was read stays on the display");
    port.press(&[Key::Ok, Key::Down, Key::Ok]);
    port.device.shell.sd_card(ready);
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "settings.home.removed");
    assert_eq!(port.world.text("favorites.txt"), "/ext/nfc/Work.nfc\n");

    let mut port = Port::with(&[]);
    port.open("settings.home.arrows");
    port.device.shell.sd_card(SdCard::Missing);
    port.press(&[Key::Ok]);
    port.go_to("Action");
    port.press(&[Key::Ok]);
    port.go_to("Turn off");
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "settings.home.not-saved");
    port.device.shell.sd_card(ready);
    port.press(&[Key::Ok]);
    assert_eq!(port.row().1, "Turn off");
}

#[test]
fn what_a_card_wants_can_be_read_before_the_yes() {
    let mut port = Port::new();
    let number = port.device.shell.come(settings::ASKS.scene()).expect("there is room");
    port.wait(1_000);
    port.press(&[Key::Down, Key::Ok]);
    assert_eq!(port.device.screen(), "settings.card.asks.details");
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "settings.card.asks");
    assert!(port.device.shell.reply(|asked| asked == number).is_none(), "reading is no answer");
    port.press(&[Key::Down, Key::Ok]);
    assert!(matches!(port.device.shell.reply(|asked| asked == number), Some((_, Said::Yes(_)))));
}

#[test]
fn an_erase_that_was_cut_short_is_asked_for_again() {
    let mut port = Port::new();
    port.device.shell.come(settings::wiped(Wiped::Halfway)).expect("there is room");
    port.wait(1_000);
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "settings.wipe");
}

#[test]
fn an_arrow_opens_what_was_picked_for_it() {
    let mut port = Port::with(&[]);
    port.open("settings.home.arrows");
    port.go_to("Hold Up");
    assert_eq!(port.row().1, "Nothing");
    port.press(&[Key::Ok]);
    port.go_to("Action");
    port.press(&[Key::Ok]);
    port.go_to("Turn off");
    port.press(&[Key::Ok]);
    assert_eq!(port.row(), ("Hold Up".to_owned(), "Turn off".to_owned()));
    // It opens on what is there now, one list further in each time.
    port.press(&[Key::Ok, Key::Ok]);
    assert_eq!(port.row().0, "Turn off");
    port.press(&[Key::Back, Key::Up, Key::Ok]);
    port.go_to("Settings pages");
    port.press(&[Key::Ok]);
    port.go_to("Battery");
    port.press(&[Key::Ok]);
    assert_eq!(port.row(), ("Hold Up".to_owned(), "Battery".to_owned()));
    port.go_to("Reset");
    port.press(&[Key::Ok, Key::Down, Key::Ok]);
    port.go_to("Hold Up");
    assert_eq!(port.row().1, "Nothing");
}

#[test]
fn the_menu_goes_back_to_how_it_came_and_the_old_one_stays() {
    let theirs = "MenuAppList Version 1\nNFC\nApps\n";
    let mut port = Port::with(&[(".int/.mainmenu_apps.txt", theirs)]);
    port.open("settings.home.menu");
    port.press(&[Key::Down]);
    assert_eq!(port.row().0, "NFC");
    port.go_to("Reset");
    port.press(&[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(port.device.screen(), "settings.home.menu");
    assert_eq!(port.world.text(".int/.mainmenu_apps.old.txt"), theirs);
    assert_eq!(port.device.shell.home.menu.count(), MENU.len());
    port.press(&[Key::Down]);
    assert_eq!(port.row().0, "Mods");
    // One that is there already is not there twice.
    port.press(&[Key::Up, Key::Ok, Key::Ok]);
    port.go_to("Files");
    port.press(&[Key::Ok]);
    assert_eq!(port.row().0, "Files");
    assert_eq!(port.device.shell.home.menu.count(), MENU.len());
}

#[test]
fn every_row_can_be_read_whatever_was_chosen() {
    let mut broken = Vec::new();
    for turn in Turn::ALL {
        for language in Language::ALL {
            let new = || {
                let mut port = Port::held(turn, language);
                let chosen: &mut Settings = &mut port.device.shell.settings;
                (chosen.clock.hours, chosen.clock.date) = (Hours::H12, DateOrder::YearFirst);
                chosen.code = Code::new(&PASSCODE);
                port.device.shell.home.dolphin.set_points(9_999);
                (chosen.dolphin.always_happy, chosen.look.has_color) = (true, true);
                chosen.identity.name = OwnName::new("Wwwwwwww").unwrap_or_default();
                (0..Alarms::MOST)
                    .for_each(|at| _ = chosen.alarms.put(None, Alarm::at(22, at as u8).expect("it exists")));
                port
            };
            for entry in System::cards().find(|card| card.name == "settings").expect("it is there").entries {
                for down in 0..25 {
                    let mut port = new();
                    port.open(&format!("settings.{}", entry.name));
                    port.press(&vec![Key::Down; down]);
                    let row = port.row();
                    let mut check = |port: &mut Port, when: &str| {
                        if port.device.shell.draw().fit() == Fit::Broken {
                            let screen = port.device.screen();
                            broken.push(format!("{screen} {row:?} {when}, {turn:?}, {language:?}"));
                        }
                    };
                    check(&mut port, "there");
                    port.press(&[Key::Ok]);
                    check(&mut port, "after OK");
                    // Past the last one it begins again.
                    let count = port.device.shell.look(0).lend(|screen| match screen.content {
                        ScreenContent::Rows(rows) => rows.count,
                        _ => 0,
                    });
                    if down as u32 >= count.max(3) {
                        break;
                    }
                }
            }
        }
    }
    broken.sort();
    broken.dedup();
    assert!(broken.is_empty(), "{broken:#?}");
}
