// SPDX-License-Identifier: GPL-3.0-only

//! An app in the real shell: who gets which key, what happens behind the quick panel, how it closes, and the questions that
//! it asks. The app is a made-up one that answers what a test says, and the card is in memory.

use std::{
    cell::{Cell, RefCell},
    future::pending,
    rc::Rc,
};

use oxiflipper_calls::{Answer, Call, Called, Crosses, DESK, Did, Ends, Event, Reader, Request, Wish, Writer};
use oxiflipper_design::{DELAY, HOLD, Key, REPEAT, Signal, Touch, Turn};
use oxiflipper_kit::{
    self as kit, Battery, Clock, DateTime, Deed, End as Typing, Glow, Hours, NoRandom, Note, Order, Rgb, Rights, Sound,
    Through, Typed,
};
use oxiflipper_ports::{Desk, Files, Slot, WakerSlot, serve};
use oxiflipper_pretend::{Clock as Hand, Device, Tasks};
use oxiflipper_sandbox::{Beside, Cage, Door, End, Game, Guest, Home, Left, Visit, World, catch_up, run};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{
    App, Change, Device as Around, Favorites, Language, Nature, NoWork, Settings, Shell, Shown, settings::LockAfter,
};

/// What the app does with an event.
#[derive(Clone)]
enum Does {
    Says(Did<'static>),
    /// The same, and from now on each key is for a game, or not.
    Plays(Did<'static>, bool),
    /// It wants to be woken at this time.
    Wakes(u32),
    /// It asks for this, and then goes on.
    Asks(Request<'static>, Box<Does>),
    /// It comes to no end, and the cage stops it after two seconds.
    Hangs,
    /// It takes this long to say it.
    Works(u64, Did<'static>),
}

/// What the app hears and does, for a test to look at.
struct Puppet {
    desk: Vec<u8>,
    act: Box<dyn FnMut(&Event<'_>) -> Does>,
    then: Option<Does>,
    is_playing: bool,
    clock: Hand,
}

impl Puppet {
    async fn do_it(&mut self, does: Does) -> Left {
        let (did, wakes) = match does {
            Does::Says(did) => (did, None),
            Does::Plays(did, is_playing) => {
                self.is_playing = is_playing;
                (did, None)
            }
            Does::Wakes(time) => (Did::Stay, Some(time)),
            Does::Asks(request, then) => {
                self.then = Some(*then);
                let mut to = Writer::new(&mut self.desk);
                to.put(request);
                return left(Call::Ask, to.length());
            }
            Does::Works(milliseconds, did) => {
                let clock: &dyn oxiflipper_ports::Clock = &self.clock;
                clock.sleep(milliseconds).await;
                (did, None)
            }
            Does::Hangs => {
                let clock: &dyn oxiflipper_ports::Clock = &self.clock;
                clock.sleep(2_000).await;
                return Left::Hung;
            }
        };
        let is_playing = self.is_playing;
        let mut to = Writer::new(&mut self.desk);
        to.put(did);
        to.put(is_playing);
        to.put(false);
        to.put(wakes);
        to.put(None::<u8>);
        // A page with a word, and nothing else that a screen can have.
        to.put(false);
        to.put("Title");
        to.put(false);
        [None::<u8>; 6].into_iter().for_each(|part| to.put(part));
        to.put(5_u8);
        to.put("Word");
        left(Call::Next, to.length())
    }
}

fn left(call: Call, length: usize) -> Left {
    Left::Called { number: call.number(), length: length as u32 }
}

impl Cage for Puppet {
    fn desk(&mut self) -> &mut [u8] {
        &mut self.desk
    }

    async fn call(&mut self, length: usize) -> Left {
        let does = {
            let called = Called::read(&mut Reader::new(&self.desk[..length])).expect("the firmware says it right");
            (self.act)(&called.event)
        };
        self.do_it(does).await
    }

    async fn go_on(&mut self, _: usize) -> Left {
        let then = self.then.take().expect("it asked for something");
        self.do_it(then).await
    }
}

struct Mute;

impl Sound for Mute {
    fn play(&mut self, _: &[Note]) -> usize {
        0
    }
    fn add(&mut self, _: &[Note]) -> usize {
        0
    }
    fn stream(&mut self, _: u32) -> bool {
        false
    }
    fn stop(&mut self) {}
}

impl kit::Device for Mute {
    fn light(&mut self, _: Option<Glow>) {}
    fn blink(&mut self, _: Rgb, _: u16) {}
    fn vibrate(&mut self, _: &[u16]) -> usize {
        0
    }
    fn backlight(&mut self, _: Option<u8>) {}
    fn random_bytes(&mut self, _: &mut [u8]) -> Result<(), NoRandom> {
        Err(NoRandom)
    }
    fn did(&mut self, _: Deed) {}
}

struct Outside<'a> {
    clock: &'a Hand,
    /// Whether the light and the sound are the app's.
    is_lent: &'a Cell<bool>,
}

impl World for Outside<'_> {
    fn time(&self) -> u32 {
        self.clock.time() as u32
    }
    fn clock(&self) -> Clock {
        Clock { time: DateTime::from_seconds(0), millisecond: 0, hours: Hours::Day, order: Order::DayMonthYear }
    }
    fn battery(&self) -> Battery {
        Battery::default()
    }
    async fn until(&self, time: u32) {
        let clock: &dyn oxiflipper_ports::Clock = self.clock;
        clock.until(time.into()).await;
    }
    async fn hungry(&self) -> u32 {
        pending().await
    }
    fn feed(&self, _: u32, _: &[i16]) {}
    fn lend(&self, is_on: bool) {
        self.is_lent.set(is_on);
    }
    fn felt(&self) {}
}

/// The screen that the app was opened from.
struct Menu;

impl App for Menu {
    type Work = NoWork;
    type Found = NoWork;

    fn nature(&self) -> Nature {
        Nature::STILL
    }
    fn show(&self, to: &mut Shown<'_>, _: &Settings, _: &Favorites) {
        to.view("menu", &oxiflipper_design::View::new("Menu", oxiflipper_design::Content::Loading("")));
    }
    fn touch(&mut self, _: Touch, _: bool, _: &mut Around<'_>) -> Change {
        Change::Stay
    }
    fn end(&mut self, _: &mut Around<'_>) -> Change {
        Change::Stay
    }
    fn stop(&mut self, _: &mut Around<'_>) -> Change {
        Change::Stay
    }
    fn home(&mut self, _: &mut Around<'_>) {}
    fn work(&self) -> Option<NoWork> {
        None
    }
}

struct Way<'a> {
    visit: &'a Visit<'a>,
    end: &'a Cell<Option<Result<(), End>>>,
}

impl Door for Way<'_> {
    fn with<T>(&self, act: impl FnOnce(&Visit<'_>) -> T) -> Option<T> {
        self.end.get().is_none().then(|| act(self.visit))
    }
}

/// The device with the app open in it.
struct Play<'a> {
    tasks: Tasks<'a>,
    shell: Shell<Beside<Menu, Way<'a>>>,
    game: Game,
    clock: Hand,
    end: &'a Cell<Option<Result<(), End>>>,
    is_lent: &'a Cell<bool>,
}

impl Play<'_> {
    fn wait(&mut self, milliseconds: u32) {
        for _ in 0..milliseconds.div_ceil(10) {
            self.tasks.run_for(&self.clock, 10);
            self.game.tick(&mut self.shell, self.clock.time() as u32);
            catch_up(&mut self.shell);
            self.shell.picture();
        }
    }

    fn down(&mut self, key: Key) {
        self.game.down(&mut self.shell, key, self.clock.time() as u32);
    }

    fn up(&mut self, key: Key) {
        self.game.up(&mut self.shell, key, self.clock.time() as u32);
    }

    /// One tap from who looks at what it does before the next.
    fn press(&mut self, key: Key) {
        self.down(key);
        self.wait(60);
        self.up(key);
        self.wait(700);
    }

    fn hold(&mut self, key: Key) {
        self.down(key);
        self.wait(HOLD + 20);
        self.up(key);
        self.wait(60);
    }
}

type Heard = Rc<RefCell<Vec<String>>>;

/// Opens an app that does this, on a card that a test may fill, and lets the test use the device.
fn with_app(
    fill: impl FnOnce(&Device),
    mut act: impl FnMut(&Event<'_>) -> Does + 'static,
    test: impl FnOnce(&mut Play<'_>, &Heard),
) {
    let device = Device::new();
    fill(&device);
    let heard = Heard::default();
    let hears = heard.clone();
    let act = move |event: &Event<'_>| {
        hears.borrow_mut().push(format!("{event:?}"));
        act(event)
    };
    let (desk, person) = (Desk::new(), Desk::new());
    let desks = [&desk, &person];
    let (shell, end, is_lent) = (WakerSlot::new(), Cell::new(None), Cell::new(false));
    let visit = Visit::new(&shell, kit::Language::English, Turn::Landscape);
    let storage = RefCell::new(Storage::new(device.card.clone()));
    let puppet =
        Puppet { desk: vec![0; DESK], act: Box::new(act), then: None, is_playing: false, clock: device.clock.clone() };
    let world = Outside { clock: &device.clock, is_lent: &is_lent };
    let home = Home::new(Files::new(&desk), "mine", Rights::NONE, None).expect("the name is short");
    let mut tasks = Tasks::new();
    tasks.add(serve(async || storage.borrow_mut(), &desks, &device.clock));
    let (visit, ends) = (&visit, &end);
    tasks.add(async move {
        Slot::new(desks[1]).mount().await.expect("a card");
        let mut guest = Guest::new(puppet, home, Mute, Mute, visit.screen());
        ends.set(Some(run(&mut guest, visit, &world, None, 0).await));
    });
    let mut settings = Settings::new(Language::English, Turn::Landscape);
    settings.lock.after = LockAfter::Never;
    let shell = Shell::new(Beside::new(Menu, Way { visit, end: ends }), settings);
    let mut play =
        Play { tasks, shell, game: Game::default(), clock: device.clock.clone(), end: ends, is_lent: &is_lent };
    play.wait(700);
    heard.borrow_mut().clear();
    test(&mut play, &heard);
}

fn says(did: Did<'static>) -> Does {
    Does::Says(did)
}

#[test]
fn an_app_that_answers_late_gets_the_keys_in_their_order_and_a_second_back_closes_it() {
    // It is busy for a second and a half, and then goes on.
    let act = |event: &Event<'_>| match event {
        Event::Open { .. } => Does::Wakes(1_000),
        Event::Wake => Does::Works(1_500, Did::Moved),
        _ => says(Did::Moved),
    };
    with_app(
        |_| (),
        act,
        |play, heard| {
            play.wait(400);
            play.press(Key::Down);
            play.down(Key::Back);
            play.up(Key::Back);
            assert_eq!(heard.take(), ["Wake"]);
            play.wait(1_000);
            assert_eq!(heard.take(), ["Touch { touch: Press(Down), is_ok: false }", "Back"]);
            assert_eq!(play.end.get(), None);
        },
    );
    let act = |event: &Event<'_>| match event {
        Event::Touch { .. } => Does::Hangs,
        _ => says(Did::Moved),
    };
    with_app(
        |_| (),
        act,
        |play, _| {
            play.press(Key::Down);
            // Two quick ones are two steps back.
            for _ in 0..2 {
                play.down(Key::Back);
                play.wait(50);
                play.up(Key::Back);
                play.wait(50);
            }
            assert_eq!(play.end.get(), None);
            play.wait(450);
            play.down(Key::Back);
            play.up(Key::Back);
            play.wait(20);
            assert_eq!(play.end.get(), Some(Ok(())), "the person wanted that");
        },
    );
}

#[test]
fn an_app_that_hangs_ends_alone() {
    let act = |event: &Event<'_>| match event {
        Event::Touch { .. } => Does::Hangs,
        _ => says(Did::Moved),
    };
    with_app(
        |_| (),
        act,
        |play, _| {
            play.press(Key::Down);
            play.wait(2_000);
            assert_eq!(play.end.get(), Some(Err(End::Hung)));
            // The screen under it is there again.
            assert!(play.shell.draw() != Default::default() && !play.shell.app().is_playing() && !play.is_lent.get());
        },
    );
}

/// It goes on there without light and sound, and what it says waits for the person.
#[test]
fn behind_the_quick_panel_an_app_goes_on_and_is_closed_from_there() {
    let act = |event: &Event<'_>| match event {
        Event::Open { .. } | Event::Pause => Does::Wakes(3_000),
        Event::Wake => says(Did::Says(Signal::Alarm)),
        _ => says(Did::Stay),
    };
    with_app(
        |_| (),
        act,
        |play, heard| {
            assert!(play.is_lent.get());
            play.hold(Key::Back);
            assert!(!play.is_lent.get());
            assert_eq!(heard.take(), ["Pause"]);
            play.wait(3_000);
            assert_eq!(heard.take(), ["Wake"]);
            assert_eq!(play.shell.started(), None);
            play.press(Key::Back);
            assert!(play.is_lent.get() && play.shell.started() == Some(Signal::Alarm.pattern()));
            play.hold(Key::Back);
            heard.take();
            // Over the first row is the last one, which closes it.
            play.press(Key::Up);
            play.press(Key::Ok);
            assert_eq!((heard.take(), play.end.get()), (vec!["Leave".to_owned()], Some(Ok(()))));
        },
    );
}

#[test]
fn an_app_that_does_not_close_is_over_after_two_seconds() {
    // It answers only after three, so nobody but the person's wish ends it.
    let act = |event: &Event<'_>| match event {
        Event::Touch { .. } => Does::Asks(Request::Size { name: "a" }, Box::new(Does::Hangs)),
        _ => says(Did::Stay),
    };
    with_app(
        |_| (),
        act,
        |play, _| {
            play.hold(Key::Back);
            play.press(Key::Up);
            play.press(Key::Ok);
            assert_eq!(play.end.get(), Some(Ok(())));
        },
    );
    let act = |event: &Event<'_>| if matches!(event, Event::Leave) { Does::Hangs } else { says(Did::Stay) };
    with_app(
        |_| (),
        act,
        |play, _| {
            play.hold(Key::Back);
            play.press(Key::Up);
            play.down(Key::Ok);
            play.up(Key::Ok);
            play.wait(1_900);
            assert_eq!(play.end.get(), None);
            play.wait(200);
            assert_eq!(play.end.get(), Some(Ok(())));
        },
    );
}

#[test]
fn a_game_hears_each_key_go_down_and_up_and_none_after_it() {
    let act = |event: &Event<'_>| match event {
        Event::Open { .. } => Does::Plays(Did::Opened, true),
        Event::Touch { touch: Touch::Press(Key::Ok), .. } => Does::Plays(Did::Opened, false),
        _ => says(Did::Moved),
    };
    with_app(
        |_| (),
        act,
        |play, heard| {
            let touch = |touch: &str| format!("Touch {{ touch: {touch}, is_ok: false }}");
            play.down(Key::Left);
            play.down(Key::Up);
            play.wait(DELAY + REPEAT / 2);
            play.up(Key::Left);
            play.up(Key::Up);
            play.wait(20);
            let all = ["Press(Left)", "Press(Up)", "Repeat(Up)", "Repeat(Left)", "Release(Left)", "Release(Up)"];
            assert_eq!(heard.take(), all.map(touch));
            // The key that ends it comes up on another screen.
            play.press(Key::Ok);
            assert_eq!(heard.take(), [touch("Press(Ok)")]);
            play.press(Key::Down);
            assert_eq!(heard.take(), [touch("Press(Down)")]);
        },
    );
}

const FILES: usize = 60;

/// More files than are known at once, in no order.
fn many_files(device: &Device) {
    for number in 0..FILES {
        device.card.put(&format!("nfc/Card {:02}.nfc", number * 37 % FILES), b"card");
    }
    device.card.put("nfc/other.txt", b"");
    device.card.put("nfc/Work/Badge.nfc", b"badge");
}

#[test]
fn a_person_finds_any_file_of_a_large_folder() {
    let act = |event: &Event<'_>| match event {
        Event::Touch { touch: Touch::Press(Key::Right), .. } => {
            let ends = Ends::new(&[".nfc"]).expect("it is one");
            says(Did::Ask(Wish::Browse {
                title: "Card",
                ends,
                empty: "",
                top: "/ext/nfc",
                at: Some("/ext/nfc/Card 30.nfc"),
            }))
        }
        _ => says(Did::Moved),
    };
    let choose = |keys: &[Key], file: &str| {
        with_app(many_files, act, |play, heard| {
            play.press(Key::Right);
            heard.take();
            keys.iter().for_each(|key| play.press(*key));
            assert_eq!(heard.take()[..1], [format!("Answered({:?})", Answer::File(file))], "{keys:?}");
        });
    };
    choose(&[Key::Ok], "/ext/nfc/Card 30.nfc");
    choose(&[&[Key::Right; 5][..], &[Key::Down, Key::Ok]].concat(), "/ext/nfc/Card 56.nfc");
    // Past the first one, which is the folder, it goes round to the last one.
    choose(&[&[Key::Left; 7][..], &[Key::Up, Key::Up, Key::Ok]].concat(), "/ext/nfc/Card 58.nfc");
    choose(&[&[Key::Left; 7][..], &[Key::Ok, Key::Ok]].concat(), "/ext/nfc/Work/Badge.nfc");
    // Back leads to the folder that the person was in.
    choose(&[&[Key::Left; 7][..], &[Key::Ok, Key::Back, Key::Down, Key::Ok]].concat(), "/ext/nfc/Card 00.nfc");
}

#[test]
fn several_files_are_handed_over_in_the_order_of_the_person() {
    let act = |event: &Event<'_>| match event {
        Event::Touch { touch: Touch::Press(Key::Right), .. } => {
            let ends = Ends::new(&[".nfc"]).expect("it is one");
            says(Did::Ask(Wish::Several { title: "Cards", ends, empty: "", top: "/ext/nfc", most: 2 }))
        }
        Event::Answered(Answer::OneOf { file: "/ext/nfc/Card 01.nfc", .. }) => {
            Does::Asks(Request::Read { name: "/ext/nfc/Card 01.nfc", from: 0, most: 4 }, Box::new(says(Did::Moved)))
        }
        _ => says(Did::Moved),
    };
    with_app(many_files, act, |play, heard| {
        play.press(Key::Right);
        heard.take();
        // The first row hands them over, and the second is the folder. OK again on one leaves it out.
        for key in [Key::Down, Key::Ok, Key::Down, Key::Down, Key::Ok, Key::Ok, Key::Up, Key::Ok] {
            play.press(key);
        }
        for _ in 0..3 {
            play.press(Key::Up);
        }
        play.press(Key::Ok);
        let one = |file, left| format!("Answered({:?})", Answer::OneOf { file, left });
        assert_eq!(heard.take()[..2], [one("/ext/nfc/Card 00.nfc", 1), one("/ext/nfc/Card 01.nfc", 0)]);
    });
}

#[test]
fn a_name_that_is_taken_is_not_saved_over() {
    let act = |event: &Event<'_>| match event {
        Event::Touch { touch: Touch::Press(Key::Right), .. } => {
            says(Did::Ask(Wish::Name { title: "Name", ends: ".txt", name: "gate", own: None }))
        }
        _ => says(Did::Moved),
    };
    let fill = |device: &Device| {
        device.card.put("apps_data/mine/Gate.txt", b"");
        device.card.put("apps_data/mine/gate 2.txt", b"");
    };
    with_app(fill, act, |play, heard| {
        play.press(Key::Right);
        heard.take();
        for key in [Key::Up, Key::Up, Key::Left, Key::Ok] {
            play.press(key);
        }
        assert!(heard.borrow().is_empty(), "the person sees the other name first");
        play.press(Key::Ok);
        assert_eq!(heard.take()[..1], [format!("Answered({:?})", Answer::Name("gate 3"))]);
    });
}

/// It may ask again each time that it hears no.
#[test]
fn an_app_that_asks_to_type_for_ever_leaves_the_others_their_time() {
    let act = |_: &Event<'_>| says(Did::Ask(Wish::Type { title: "", through: Through::Cable, count: 1 }));
    with_app(
        |_| (),
        act,
        |play, heard| {
            play.wait(1_000);
            let no = Answer::Typed(Typed { end: Typing::NotAllowed, count: 0, left_out: 0 });
            let heard = heard.take();
            assert!(
                heard.len() <= 100 && heard.iter().all(|event| *event == format!("Answered({no:?})")),
                "{}",
                heard.len()
            );
        },
    );
}
