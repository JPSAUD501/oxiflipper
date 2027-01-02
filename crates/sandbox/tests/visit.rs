// SPDX-License-Identifier: GPL-3.0-only

//! An app in the real shell: who gets which key, what happens behind the quick panel, how it closes, and the questions that
//! it asks. The app is a made-up one that answers what a test says, and the card is in memory.

mod puppet;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use oxiflipper_calls::{Answer, Asks, Did, Ends, Event, Request, Wish};
use oxiflipper_design::{DELAY, Frame, HOLD, Key, REPEAT, Signal, Touch, Turn};
use oxiflipper_kit::{self as kit, By, End as Typing, Next, Refusal, Right, Rights, Through, Typed};
use oxiflipper_ports::{Desk, Slot, serve};
use oxiflipper_pretend::{Clock as Hand, Device, Served, Tasks};
use oxiflipper_sandbox::{Bell, Beside, Door, Drawer, End, Game, Guest, Home, Stage, TypeDesk, Visit, catch_up, run};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{
    App, Change, Device as Around, Favorites, Language, Nature, NoWork, Settings, Shell, Shown, settings::LockAfter,
};

use puppet::{Does, Memory, Mute, Outside, Puppet};

/// The screen that the app was opened from.
struct Menu;

impl App for Menu {
    type Work = NoWork;
    type Found = NoWork;
    type Picture = &'static mut oxiflipper_ui::LentPicture;
    type Home = Box<oxiflipper_ui::AtHome>;

    fn at_home(&mut self) -> Self::Home {
        Box::default()
    }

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
    /// What the app wants to have opened after it.
    opens: &'a RefCell<Option<Next>>,
    is_lent: &'a Cell<bool>,
    memory: &'a Memory,
}

impl Play<'_> {
    fn wait(&mut self, milliseconds: u32) {
        for _ in 0..milliseconds.div_ceil(10) {
            self.tasks.run_for(&self.clock, 10);
            self.game.tick(&mut self.shell, self.clock.time() as u32);
            catch_up(&mut self.shell);
            self.shell.show_on(&mut Frame::new());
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
    act: impl FnMut(&Event<'_>) -> Does + 'static,
    test: impl FnOnce(&mut Play<'_>, &Heard),
) {
    with_rights(Rights::NONE, fill, act, |play, heard, _| test(play, heard));
}

/// The same for an app that has these.
fn with_rights(
    rights: Rights,
    fill: impl FnOnce(&Device),
    mut act: impl FnMut(&Event<'_>) -> Does + 'static,
    test: impl FnOnce(&mut Play<'_>, &Heard, &TypeDesk),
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
    let (shell, end, is_lent) = (Bell::new(), Cell::new(None), Cell::new(false));
    let memory = Memory::default();
    let visit = Visit::new(&shell, &memory, kit::Language::English, Turn::Landscape, rights);
    let storage = RefCell::new(Storage::new(device.card.clone()));
    let puppet = Puppet::new(device.clock.clone(), act);
    let world = Outside { clock: &device.clock, is_lent: &is_lent };
    let home = Home::new(&desk, "mine", rights, None).expect("the name is short");
    let served = Served::new(serve(async || storage.borrow_mut(), &desks, Box::leak(Box::default()), &device.clock));
    let served = &served;
    let mut tasks = Tasks::new();
    tasks.add(served.task());
    let (visit, ends, opens) = (&visit, &end, &RefCell::new(None));
    tasks.add(async move {
        Slot::new(desks[1]).mount().await.expect("a card");
        let mut guest = Guest::new(puppet, home, served, Mute, Mute, visit.screen(), visit.window());
        let end = run(&mut guest, visit, &world, None, 0).await;
        ends.set(Some(end.map(|end| *opens.borrow_mut() = end)));
    });
    let mut settings = Settings::new(Language::English, Turn::Landscape);
    settings.lock.after = LockAfter::Never;
    let shell = Shell::new(Beside::new(Menu, Way { visit, end: ends }), settings);
    let (game, clock) = (Game::default(), device.clock.clone());
    let mut play = Play { tasks, shell, game, clock, end: ends, opens, is_lent: &is_lent, memory: &memory };
    play.wait(700);
    heard.borrow_mut().clear();
    test(&mut play, &heard, visit.window().types());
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
fn back_reaches_an_app_that_has_no_room_for_more_keys_and_a_later_one_does_not_close_it() {
    let act = |event: &Event<'_>| match event {
        Event::Open { .. } => Does::Wakes(1_000),
        Event::Wake => Does::Works(1_900, Did::Moved),
        _ => says(Did::Moved),
    };
    with_app(
        |_| (),
        act,
        |play, heard| {
            play.wait(400);
            play.down(Key::Down);
            play.wait(DELAY + 10 * REPEAT);
            play.up(Key::Down);
            play.down(Key::Back);
            play.up(Key::Back);
            assert_eq!(heard.take(), ["Wake"]);
            play.wait(2_000);
            assert_eq!(heard.take().last().map(String::as_str), Some("Back"));
            play.wait(5_000);
            play.press(Key::Back);
            assert_eq!((heard.take(), play.end.get()), (vec!["Back".to_owned()], None));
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
            // The key itself is felt.
            play.shell.started();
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
            let at = Some("/ext/nfc/Card 30.nfc");
            says(Did::Ask(Wish { ends, text: "/ext/nfc", at, ..Wish::new(Asks::File, "Card") }))
        }
        _ => says(Did::Moved),
    };
    let choose = |keys: &[Key], file: &str| {
        with_app(many_files, act, |play, heard| {
            play.press(Key::Right);
            heard.take();
            keys.iter().for_each(|key| play.press(*key));
            assert_eq!(heard.take()[..1], [format!("Answered({:?})", Answer::File(file))], "{keys:?}");
            assert!(play.memory.inside().is_none(), "the app has that memory again");
        });
    };
    choose(&[Key::Ok], "/ext/nfc/Card 30.nfc");
    choose(&[&[Key::Right; 5][..], &[Key::Down, Key::Ok]].concat(), "/ext/nfc/Card 56.nfc");
    // Past the first one, which is the folder, it goes round to the last one.
    choose(&[&[Key::Left; 7][..], &[Key::Up, Key::Up, Key::Ok]].concat(), "/ext/nfc/Card 58.nfc");
    choose(&[&[Key::Left; 7][..], &[Key::Ok, Key::Ok]].concat(), "/ext/nfc/Work/Badge.nfc");
    // Back leads to the folder that the person was in.
    choose(&[&[Key::Left; 7][..], &[Key::Ok, Key::Back, Key::Down, Key::Ok]].concat(), "/ext/nfc/Card 00.nfc");
    // An app that has all the memory hears of nobody who chose.
    with_app(many_files, act, |play, heard| {
        play.memory.is_full.set(true);
        play.press(Key::Right);
        heard.take();
        play.press(Key::Ok);
        assert!(heard.borrow().is_empty());
        play.press(Key::Back);
        assert_eq!(heard.take()[..1], [format!("Answered({:?})", Answer::Nothing)]);
    });
}

#[test]
fn several_files_are_handed_over_in_the_order_of_the_person() {
    let act = |event: &Event<'_>| match event {
        Event::Touch { touch: Touch::Press(Key::Right), .. } => {
            let ends = Ends::new(&[".nfc"]).expect("it is one");
            says(Did::Ask(Wish { ends, text: "/ext/nfc", numbers: [1, 2, 0], ..Wish::new(Asks::Files, "Cards") }))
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
            let ends = Ends::new(&[".txt"]).expect("it is one");
            says(Did::Ask(Wish { ends, text: "gate", ..Wish::new(Asks::Name, "Name") }))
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
    // Back while the card is asked leaves the question, and the next one is for the app.
    with_app(fill, act, |play, heard| {
        play.press(Key::Right);
        [Key::Up, Key::Up, Key::Left].into_iter().for_each(|key| play.press(key));
        heard.take();
        for key in [Key::Ok, Key::Back] {
            play.down(key);
            play.up(key);
        }
        play.wait(700);
        assert_eq!(heard.take(), [format!("Answered({:?})", Answer::Nothing)]);
        play.press(Key::Back);
        assert_eq!((heard.take(), play.end.get()), (vec!["Back".to_owned()], None));
    });
}

#[test]
fn a_person_corrects_the_answer_that_an_app_does_not_take() {
    let act = |event: &Event<'_>| match event {
        Event::Touch { touch: Touch::Press(Key::Right), .. } => {
            says(Did::Ask(Wish { numbers: [2026, 2, 28], ..Wish::new(Asks::Date, "Day") }))
        }
        Event::Answered(Answer::Date([2026, 2, 28])) => says(Did::Refused("It is over")),
        _ => says(Did::Moved),
    };
    with_app(
        |_| (),
        act,
        |play, heard| {
            play.press(Key::Right);
            heard.take();
            play.press(Key::Ok);
            let day = |day| format!("Answered({:?})", Answer::Date([2026, 2, day]));
            assert_eq!(heard.take(), [day(28)]);
            // The day comes first, and its tens are selected. There is no 38th, and nothing is asked about it.
            play.press(Key::Up);
            play.press(Key::Ok);
            assert_eq!(heard.take(), [""; 0]);
            [Key::Down, Key::Down, Key::Ok].into_iter().for_each(|key| play.press(key));
            assert_eq!(heard.take(), [day(18)]);
            play.press(Key::Left);
            assert_eq!(heard.take().len(), 1, "the app has the keys again");
        },
    );
}

#[test]
fn what_an_app_may_not_read_does_not_open_after_it() {
    let act = |event: &Event<'_>| match event {
        Event::Touch { touch: Touch::Press(Key::Right), .. } => {
            says(Did::Open { file: "made/Gate.sub", comes_back: true })
        }
        Event::Touch { .. } => says(Did::Open { file: "/ext/nfc/Casa.nfc", comes_back: false }),
        // Nobody pressed a key.
        Event::Wake => says(Did::Open { file: "made/Gate.sub", comes_back: false }),
        Event::Back => Does::Wakes(0),
        _ => says(Did::Moved),
    };
    for (key, file) in [(Key::Right, Some("/ext/apps_data/mine/made/Gate.sub")), (Key::Down, None), (Key::Back, None)] {
        with_app(
            |_| (),
            act,
            |play, _| {
                play.press(key);
                assert_eq!(play.end.get(), Some(Ok(())));
                assert_eq!(play.opens.borrow().as_ref().map(|next| next.file.as_str()), file);
            },
        );
    }
}

/// It may ask again each time that it hears no.
#[test]
fn an_app_that_asks_to_type_for_ever_leaves_the_others_their_time() {
    let act = |_: &Event<'_>| says(Did::Ask(Wish { numbers: [0, 0, 1], ..Wish::new(Asks::Type(Through::Cable), "") }));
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

#[test]
fn what_a_person_has_typed_begins_with_their_key_and_ends_with_it() {
    let act = |event: &Event<'_>| match event {
        Event::Touch { touch: Touch::Press(Key::Ok | Key::Down), .. } => {
            Does::Offers(Did::Ask(Wish { numbers: [0, 0, 40], ..Wish::new(Asks::Type(Through::Cable), "Text") }))
        }
        _ => Does::Offers(Did::Moved),
    };
    let heard_of = |end, count| format!("Answered({:?})", Answer::Typed(Typed { end, count, left_out: 0 }));
    let nothing = |_: &Device| ();
    with_rights(Rights::NONE.with(Right::Keyboard), nothing, act, |play, heard, desk| {
        // The picture is there after the first key.
        play.press(Key::Right);
        play.press(Key::Down);
        assert_eq!(heard.take()[2..], [heard_of(Typing::NotAllowed, 0)], "Down sends nothing on the picture");

        play.press(Key::Ok);
        let types = desk.take().expect("somebody has to type");
        assert_eq!((types.count, types.takes_over), (40, false));
        desk.cannot(Refusal::InUse(By::Other), "oxi");
        // No key counts for what came right now.
        play.wait(700);
        play.press(Key::Down);
        play.press(Key::Ok);
        assert!(desk.take().is_some_and(|types| types.takes_over), "the person said so");
        desk.is_at(50);
        heard.take();
        play.press(Key::Back);
        assert_eq!((desk.stage(), heard.take()), (Stage::Stops, vec![]), "only the typist knows how far it came");
        desk.over(Typed { end: Typing::Stopped, count: 20, left_out: 0 });
        play.wait(100);
        assert_eq!(heard.take(), [heard_of(Typing::Stopped, 20)]);

        // The panel ends it too, and so does the person who does not take the cable from somebody.
        play.press(Key::Ok);
        play.hold(Key::Back);
        assert!(desk.take().is_none());
        play.press(Key::Back);
        play.press(Key::Ok);
        assert!(desk.take().is_some());
        desk.cannot(Refusal::InUse(By::Other), "oxi");
        // No key counts for what came right now.
        play.wait(700);
        heard.take();
        play.press(Key::Ok);
        assert_eq!(heard.take(), [heard_of(Typing::Stopped, 0)]);
    });
    with_rights(Rights::NONE, nothing, act, |play, heard, desk| {
        play.press(Key::Right);
        play.press(Key::Ok);
        assert!(desk.take().is_none());
        assert_eq!(heard.take()[2..], [heard_of(Typing::NotAllowed, 0)]);
    });
}
