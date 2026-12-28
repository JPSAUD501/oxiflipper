// SPDX-License-Identifier: GPL-3.0-only

//! Animations from a card to the screen, with the clock moved by hand.

use std::cell::RefCell;

use oxiflipper_animations::{Act, Bench, Paused, Picture, Piece, Play, Tools, play};
use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_design::{Canvas, Frame, Moment, Text, Turn};
use oxiflipper_packs::{Conditions, Form, Pace, Stay, Together};
use oxiflipper_ports::{Desk, Files, Slot, serve};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_storage::{Error, Storage};

struct Room {
    device: Device,
    desks: [Desk; 2],
    jobs: Runner<Play, Piece, 2>,
    act: RefCell<Act>,
    next: RefCell<Picture>,
    ended: RefCell<Option<Result<(), Error>>>,
}

impl Room {
    fn new() -> Self {
        Self {
            device: Device::new(),
            desks: [Desk::new(), Desk::new()],
            jobs: Runner::new(),
            act: RefCell::default(),
            next: RefCell::default(),
            ended: RefCell::default(),
        }
    }

    /// An animation of two pictures in a second, with so many of both parts. Picture 3 has its only dot in column 3.
    fn put(&self, folder: &str, name: &str, order: &str, parts: (usize, usize), rest: &str) {
        for (number, file) in self.put_text(folder, name, order, parts, rest) {
            self.device.card.put(&format!("{folder}/{name}/frame_{number}.bm"), &file);
        }
    }

    /// The same with all pictures in one file, as those for the display held upright always are.
    fn put_together(&self, folder: &str, name: &str, order: &str, parts: (usize, usize)) {
        let (mut places, mut pictures) = ([0; Together::PLACES], Vec::new());
        for (number, file) in self.put_text(folder, name, order, parts, "Bubble slots: 0\n") {
            let place = (Together::PLACES + pictures.len()) as u32;
            places[Together::at(number) as usize..][..Together::PLACE].copy_from_slice(&place.to_le_bytes());
            pictures.extend(file);
        }
        self.device.card.put(&format!("{folder}/{name}/frames.bms"), &[&places[..], &pictures].concat());
    }

    /// Gives the pictures by their numbers.
    fn put_text(&self, folder: &str, name: &str, order: &str, parts: (usize, usize), rest: &str) -> Vec<(u8, Vec<u8>)> {
        let (passive, active) = parts;
        let text = format!(
            "Filetype: Flipper Animation\nVersion: 1\n\nWidth: 16\nHeight: 8\nPassive frames: {passive}\n\
             Active frames: {active}\nFrames order: {order}\nActive cycles: 1\nFrame rate: 2\nDuration: 60\n\
             Active cooldown: 5\n\n{rest}"
        );
        self.device.card.put(&format!("{folder}/{name}/meta.txt"), text.as_bytes());
        let picture = |number: &str| {
            let number: u8 = number.parse().expect("a number");
            let mut rows = [0_u8; 16];
            rows[usize::from(number / 8)] = 1 << (number % 8);
            (number, [&[0], &rows[..]].concat())
        };
        order.split(' ').map(picture).collect()
    }

    fn list(&self, folder: &str, names: &[&str]) {
        let entry = |name: &&str| {
            format!("\nName: {name}\nMin butthurt: 0\nMax butthurt: 14\nMin level: 1\nMax level: 3\nWeight: 3\n")
        };
        let entries: String = names.iter().map(entry).collect();
        let text = format!("Filetype: Flipper Animation Manifest\nVersion: 1\n{entries}");
        self.device.card.put(&format!("{folder}/manifest.txt"), text.as_bytes());
    }

    /// The column of the picture that shows, and what the dolphin says.
    fn seen(&self) -> (Option<usize>, Option<String>) {
        let act = self.act.borrow();
        let mut frame = Frame::new();
        // The bubble would be over it.
        let mut silent = act.clone();
        silent.hear(Piece::Bubble(None), &mut Picture::new());
        silent.draw(&mut Canvas::new(&mut frame, Turn::Landscape, Moment::default()));
        ((0..16).find(|x| frame.is_dark(*x, 56)), act.says().map(str::to_owned))
    }

    fn start(&self, number: u32, work: Play) {
        let job = Job { number, effect: Effect::Reads, needs: Needs::NOTHING, work };
        self.jobs.start(job).expect("nothing else runs");
    }
}

fn wanted() -> Play {
    Play {
        theme: Text::default(),
        form: Form::Wide,
        pace: Pace { speed: 100, stay: Stay::AsItSays },
        conditions: Conditions { butthurt: 0, level: 1, shows_all: false, is_battery_tired: false, has_card: true },
        pressed: 0,
        others: 0,
        goes_on: None,
    }
}

async fn works(room: &Room) {
    let mut bench = Bench::new();
    loop {
        let (running, first) = room.jobs.next().await;
        let (changes, tell) = (running.changes(), running.tell::<Piece>());
        let mut files = Files::new(&room.desks[0]);
        let tools =
            Tools { files: &mut files, clock: &room.device.clock, random: &room.device.random, bench: &mut bench };
        let takes = || changes.take();
        let ended =
            running.run(&room.device.clock, || running.stop().race(|| play(tools, &first, &takes, &tell))).await;
        *room.ended.borrow_mut() = ended.and_then(Result::ok);
    }
}

fn all_of(room: &Room) -> Tasks<'_> {
    let mut tasks = Tasks::new();
    tasks.add(async {
        let storage = RefCell::new(Storage::new(room.device.card.clone()));
        serve(
            async || storage.borrow_mut(),
            &[&room.desks[0], &room.desks[1]],
            Box::leak(Box::default()),
            &room.device.clock,
        )
        .await
    });
    tasks.add(works(room));
    tasks.add(async {
        loop {
            if let (_, News::Fact(piece)) = room.jobs.news().await {
                room.act.borrow_mut().hear(piece, &mut room.next.borrow_mut());
            }
        }
    });
    tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("a card with files") });
    tasks.settle();
    tasks
}

const HELLO: &str = "Bubble slots: 1\n\nSlot: 0\nX: 20\nY: 2\nText: Hi\\nthere\nAlignH: Left\nAlignV: Bottom\nStartFrame: 2\nEndFrame: 2\n";

#[test]
fn it_goes_round_until_a_key_and_goes_on_where_it_stood() {
    let room = Room::new();
    room.put("dolphin", "Walk", "0 1 5", (2, 1), HELLO);
    room.list("dolphin", &["Walk"]);
    let mut tasks = all_of(&room);
    room.start(1, wanted());
    tasks.settle();
    assert_eq!(room.seen(), (Some(0), None));
    tasks.run_for(&room.device.clock, 500);
    assert_eq!(room.seen(), (Some(1), None));
    tasks.run_for(&room.device.clock, 500);
    assert_eq!(room.seen(), (Some(0), None));

    // The part that a key plays, with what the dolphin says there.
    assert!(room.jobs.change(1, Play { pressed: 1, ..wanted() }));
    tasks.settle();
    assert_eq!(room.seen(), (Some(5), Some("Hi\nthere".to_owned())));
    tasks.run_for(&room.device.clock, 1000);
    assert_eq!(room.seen(), (Some(1), None));

    // Something else opens over it for a long time, and it is still there after that.
    let paused = room.act.borrow().paused();
    assert_eq!(paused.as_ref().map(|paused| (paused.name.as_str(), paused.stood.step)), Some(("Walk", 1)));
    room.jobs.stop(1, Why::Person);
    tasks.run_for(&room.device.clock, 600_000);
    assert_eq!(room.seen(), (Some(1), None));
    room.start(2, Play { goes_on: paused, ..wanted() });
    tasks.settle();
    assert_eq!(room.seen(), (Some(1), None));
    tasks.run_for(&room.device.clock, 500);
    assert_eq!(room.seen(), (Some(0), None));

    room.device.card.pull_out();
    assert!(room.jobs.change(2, Play { theme: Text::of("Rain"), ..wanted() }));
    tasks.settle();
    assert_eq!(room.ended.take(), Some(Err(Error::Gone)));
}

#[test]
fn a_turned_display_has_the_pictures_that_were_drawn_for_it() {
    let room = Room::new();
    room.put("dolphin", "Walk", "0 1 5", (2, 1), "Bubble slots: 0\n");
    room.put_together("dolphin/Walk", "upright", "3 4 6 7", (4, 0));
    room.list("dolphin", &["Walk"]);
    let mut tasks = all_of(&room);
    // The lowest rows of the display that is held upright are its last ones.
    let upright = || {
        let mut frame = Frame::new();
        room.act.borrow().draw(&mut Canvas::new(&mut frame, Turn::Portrait, Moment::default()));
        (0..16).find(|x| frame.is_dark(120, 63 - x))
    };
    let form = Form::Upright;
    room.start(1, wanted());
    tasks.settle();
    assert_eq!((room.seen().0, upright()), (Some(0), Some(0)), "the wide one, until the others are asked for");
    assert!(room.jobs.change(1, Play { form, ..wanted() }));
    tasks.settle();
    assert_eq!((room.seen().0, upright()), (None, Some(3)));
    tasks.run_for(&room.device.clock, 1000);
    assert_eq!(upright(), Some(6));
    assert!(room.jobs.change(1, wanted()));
    tasks.settle();
    assert_eq!(room.seen().0, Some(0));

    // When theirs cannot be read, those for the display held across are still good.
    room.device.card.put("dolphin/Walk/upright/frames.bms", &[0; Together::PLACES]);
    assert!(room.jobs.change(1, Play { form, ..wanted() }));
    tasks.settle();
    assert_eq!(upright(), Some(0));
}

#[test]
fn one_that_cannot_be_read_gives_its_place_to_the_dolphin_of_the_firmware() {
    let room = Room::new();
    room.put("dolphin", "Walk", "0", (1, 0), "Bubble slots: 0\n");
    room.list("dolphin", &["Walk"]);
    // The theme has a list, so the original ones are not among these.
    room.put("asset_packs/Rain/Anims", "Drops", "6 7", (2, 0), "Bubble slots: 0\n");
    room.device.card.put("asset_packs/Rain/Anims/Drops/frame_7.bm", &[0, 1]);
    room.list("asset_packs/Rain/Anims", &["Drops"]);
    let mut tasks = all_of(&room);
    let rain = || Play { theme: Text::of("Rain"), ..wanted() };
    room.start(1, rain());
    tasks.settle();
    assert_eq!(room.seen(), (None, None), "its second picture ends early");
    // Nothing else changed, so it is not tried again for each key.
    assert!(room.jobs.change(1, Play { pressed: 1, ..rain() }));
    tasks.settle();
    assert!(!room.act.borrow().has_picture());

    // A theme without animations has the original ones.
    assert!(room.jobs.change(1, Play { theme: Text::of("Letters"), ..wanted() }));
    tasks.settle();
    assert_eq!(room.seen(), (Some(0), None));
    // It is for the first three levels.
    let conditions = Conditions { level: 4, ..wanted().conditions };
    let grown = Play { theme: Text::of("Letters"), conditions, ..wanted() };
    assert!(room.jobs.change(1, grown.clone()));
    tasks.settle();
    assert!(!room.act.borrow().has_picture());
    let conditions = Conditions { shows_all: true, ..conditions };
    assert!(room.jobs.change(1, Play { conditions, ..grown }));
    tasks.settle();
    assert_eq!(room.seen(), (Some(0), None));
}

#[test]
fn ours_play_only_where_the_card_has_no_others() {
    let ours = ("asset_packs/Oxi/Anims", "Leap", "3");
    let original = ("dolphin", "Walk", "1");
    for (on_card, column) in [(&[][..], None), (&[ours], Some(3)), (&[ours, original], Some(1))] {
        let room = Room::new();
        for (folder, name, order) in on_card {
            match *folder {
                // As the package has it.
                "dolphin" => room.put(folder, name, order, (1, 0), "Bubble slots: 0\n"),
                _ => room.put_together(folder, name, order, (1, 0)),
            }
            room.list(folder, &[name]);
        }
        let mut tasks = all_of(&room);
        room.start(1, wanted());
        tasks.settle();
        assert_eq!(room.seen().0, column);
    }
}

#[test]
fn another_one_comes_when_it_is_time() {
    let room = Room::new();
    room.put("dolphin", "Walk", "1", (1, 0), "Bubble slots: 0\n");
    room.put("dolphin", "Swim", "2", (1, 0), "Bubble slots: 0\n");
    room.list("dolphin", &["Walk", "Swim"]);
    let mut tasks = all_of(&room);
    let slow = Play { pace: Pace { speed: 25, stay: Stay::Seconds(30) }, ..wanted() };
    room.start(1, slow);
    tasks.settle();
    let (first, _) = room.seen();
    tasks.run_for(&room.device.clock, 29_900);
    assert_eq!(room.seen().0, first);
    tasks.run_for(&room.device.clock, 200);
    let (second, _) = room.seen();
    assert_ne!(second, first, "the one that played does not play again while there is another");
    assert_eq!(room.act.borrow().paused().map(|Paused { name, .. }| name.as_str().len()), Some(4));

    // The person does not have to wait for it.
    let slow = Play { pace: Pace { speed: 25, stay: Stay::Seconds(30) }, others: 1, ..wanted() };
    assert!(room.jobs.change(1, slow));
    tasks.settle();
    assert_eq!(room.seen().0, first);
}
