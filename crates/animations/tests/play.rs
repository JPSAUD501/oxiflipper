// SPDX-License-Identifier: GPL-3.0-only

//! Animations from a card to the screen, with the clock moved by hand.

use std::cell::RefCell;

use oxiflipper_animations::{Act, Bench, Paused, Piece, Play, Tools, play};
use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_design::{Canvas, Frame, Moment, Text, Turn};
use oxiflipper_dolphin::theme::{self, Form};
use oxiflipper_packs::{Conditions, Pace, Stay, make};
use oxiflipper_ports::{Desk, Files, Slot, serve};
use oxiflipper_pretend::{Card, Device, Tasks};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_storage::{Error, Storage};

struct Room {
    device: Device,
    desks: [Desk; 2],
    jobs: Runner<Play, Piece, 2>,
    act: RefCell<Act>,
    ended: RefCell<Option<Result<(), Error>>>,
}

impl Room {
    fn new() -> Self {
        Self {
            device: Device::new(),
            desks: [Desk::new(), Desk::new()],
            jobs: Runner::new(),
            act: RefCell::default(),
            ended: RefCell::default(),
        }
    }

    /// An animation of two pictures in a second, with so many of both parts. Picture 3 has its only dot in column 3.
    fn put(&self, folder: &str, name: &str, order: &str, parts: (usize, usize), rest: &str) {
        let (passive, active) = parts;
        let text = format!(
            "Filetype: Flipper Animation\nVersion: 1\n\nWidth: 16\nHeight: 8\nPassive frames: {passive}\n\
             Active frames: {active}\nFrames order: {order}\nActive cycles: 1\nFrame rate: 2\nDuration: 60\n\
             Active cooldown: 5\n\n{rest}"
        );
        self.device.card.put(&format!("{folder}/{name}/meta.txt"), text.as_bytes());
        for number in order.split(' ').map(|number| number.parse::<u8>().expect("a number")) {
            let mut rows = [0_u8; 16];
            rows[usize::from(number / 8)] = 1 << (number % 8);
            let file = [&[0], &rows[..]].concat();
            self.device.card.put(&format!("{folder}/{name}/frame_{number}.bm"), &file);
        }
    }

    /// The same animation that is there as a folder, as one file.
    fn film(&self, folder: &str, name: &str) -> Vec<u8> {
        let file = |file: String| self.device.card.file(&format!("{folder}/{name}/{file}"));
        let text = String::from_utf8(file("meta.txt".into()).expect("it was put there")).expect("a text");
        let pictures: Vec<_> = (0..=255).map_while(|number| file(format!("frame_{number}.bm"))).collect();
        make::film(&text, &pictures, None).expect("it fits")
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
        silent.hear(Piece::Bubble(None));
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
        let mut storage = Storage::new(room.device.card.clone());
        serve(&mut storage, &[&room.desks[0], &room.desks[1]], &room.device.clock).await
    });
    tasks.add(works(room));
    tasks.add(async {
        loop {
            if let (_, News::Fact(piece)) = room.jobs.news().await {
                room.act.borrow_mut().hear(piece);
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
            room.put(folder, name, order, (1, 0), "Bubble slots: 0\n");
            room.list(folder, &[name]);
        }
        let mut tasks = all_of(&room);
        room.start(1, wanted());
        tasks.settle();
        assert_eq!((room.seen().0, room.act.borrow().lacks_files()), (column, column.is_none()));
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

#[test]
fn a_film_plays_as_its_folder_does_and_a_damaged_one_does_not() {
    let drawn = Room::new();
    drawn.put("dolphin", "Walk", "0 1 2", (2, 1), HELLO);
    let film = drawn.film("dolphin", "Walk");
    let damaged = |at: usize| {
        let mut film = film.clone();
        film[at] ^= 1;
        film
    };
    // The last byte of the pictures is in the one that a key shows, and the text comes after it.
    let text = film.len() - drawn.device.card.file("dolphin/Walk/meta.txt").expect("it is there").len();
    for (film, plays) in [(film.clone(), true), (damaged(text - 1), false), (damaged(film.len() - 1), false)] {
        let room = Room::new();
        room.device.card.put("dolphin/Walk.film", &film);
        room.list("dolphin", &["Walk"]);
        let mut tasks = all_of(&room);
        room.start(1, wanted());
        tasks.settle();
        tasks.run_for(&room.device.clock, 500);
        assert!(room.jobs.change(1, Play { pressed: 1, ..wanted() }));
        tasks.settle();
        let shows = if plays { (Some(2), Some("Hi\nthere".to_owned())) } else { (None, None) };
        assert_eq!(room.seen(), shows);
    }
}

/// The animation of ours with the most pictures, on a card of 4 GB, which has clusters of 32 KB. How often a card is asked
/// for each step says how many pictures in a second it can keep up with.
#[test]
fn the_next_picture_costs_a_card_little() {
    let animations = oxiflipper_dolphin::draw(&["Jellyfish"]);
    let steps = animations[0].passive.len();
    // The most for one step, and all of them.
    let played = |form| {
        let mut room = Room::new();
        room.device.card = Card::with_blocks(8 << 20);
        for (path, bytes) in theme::files(&animations, form).expect("a theme") {
            room.device.card.put(&format!("asset_packs/{}/{path}", theme::NAME), &bytes);
        }
        let mut tasks = all_of(&room);
        let conditions = Conditions { shows_all: true, ..wanted().conditions };
        room.start(1, Play { conditions, ..wanted() });
        tasks.settle();
        let (before, mut most) = (room.device.card.read(), 0);
        for _ in 0..steps {
            let before = room.device.card.read();
            tasks.run_for(&room.device.clock, 1000 / u64::from(animations[0].per_second));
            most = most.max(room.device.card.read() - before);
        }
        assert!(room.act.borrow().has_picture());
        (most, room.device.card.read() - before)
    };
    let (most, all) = played(Form::Films);
    assert!(most <= 2 && all <= steps, "a film: {most} at once, and {all} for {steps} steps");
    let (most, all) = played(Form::Folders);
    assert!(most <= 18 && all <= 6 * steps, "a folder: {most} at once, and {all} for {steps} steps");
}
