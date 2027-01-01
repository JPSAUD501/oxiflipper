//! What becomes of a card that goes in, comes out and hangs, with everything that can be dropped halfway. The card is
//! the one of the tests of the storage, made of the specification.

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use std::{
    cell::{Cell, RefCell},
    future::{Future, poll_fn},
    pin::{Pin, pin},
    rc::Rc,
    task::{Context, Poll, Waker},
};

use embassy_futures::{
    join::join,
    select::{Either, select},
};
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use oxiflipper_card::{Keeper, Outside, SIZES, Seen, State, Step};
use oxiflipper_ports::{Clock, Desk, Files, Folder, serve};
use oxiflipper_storage::{Blocks, Error, Stamp, Storage, System, sd};

#[path = "../../storage/tests/fake_card/mod.rs"]
mod fake_card;

use fake_card::{Fake, Kind, Socket};

/// The clock moves on by so many microseconds each time that everything was asked to go on.
const STEP: u32 = 50;

#[derive(Clone)]
struct World {
    now: Rc<Cell<u32>>,
    has_open_app: Rc<Cell<bool>>,
    card: Rc<RefCell<Fake>>,
}

impl Outside for World {
    fn has_card(&self) -> bool {
        !self.card.borrow().is_gone()
    }

    fn now(&self) -> u32 {
        self.now.get()
    }

    fn date(&self) -> Stamp {
        Stamp { year: 2026, month: 12, day: 25, hour: 13, minute: 7, second: 42 }
    }

    async fn wait(&self, millis: u32) {
        let end = self.now.get() + millis * 1000;
        poll_fn(|_| if self.now.get() >= end { Poll::Ready(()) } else { Poll::Pending }).await;
    }

    fn has_open_app(&self) -> bool {
        self.has_open_app.get()
    }
}

impl Clock for World {
    fn now(&self) -> u64 {
        u64::from(self.now.get() / 1000)
    }

    fn date(&self) -> Stamp {
        Outside::date(self)
    }

    fn poll_until(&self, _: &mut Context<'_>, moment: u64) -> Poll<()> {
        if Clock::now(self) >= moment { Poll::Ready(()) } else { Poll::Pending }
    }
}

type Keep = Keeper<NoopRawMutex, Socket, World>;

struct Bench {
    world: World,
    keeper: &'static Keep,
    /// What the device has as a task.
    task: RefCell<Pin<Box<dyn Future<Output = ()>>>>,
}

impl Bench {
    /// With a card that has a file system and one file, and nothing done yet.
    fn new() -> Self {
        let bench = Self::blank(Kind::Large);
        let mut files = Storage::new(sd::Card::new(Socket(bench.world.card.clone())));
        fake_card::run(async {
            files.format("Mine", 1, &mut |_| {}).await.unwrap();
            let mut save = files.save("tv.ir").await.unwrap();
            save.write(&[7; 3000]).await.unwrap();
            save.finish().await.unwrap();
            files.unmount().await.unwrap();
        });
        bench
    }

    fn blank(kind: Kind) -> Self {
        let card = Rc::new(RefCell::new(Fake::new(kind)));
        let world = World { now: Rc::default(), has_open_app: Rc::default(), card: card.clone() };
        let keeper: &'static Keep = Box::leak(Box::new(Keeper::new(Socket(card), world.clone())));
        Self { world, keeper, task: RefCell::new(Box::pin(async { keeper.run().await })) }
    }

    /// Runs the keeper beside this, until it is done or for so many milliseconds.
    fn run_for<T>(&self, millis: u32, future: impl Future<Output = T>) -> Option<T> {
        let mut future = pin!(future);
        let mut context = Context::from_waker(Waker::noop());
        let end = self.world.now.get() + millis * 1000;
        while self.world.now.get() < end {
            let left = (end - self.world.now.get()).div_ceil(STEP) as usize;
            if let Poll::Ready(value) = fake_card::poll(left, future.as_mut()) {
                return Some(value);
            }
            assert!(self.task.borrow_mut().as_mut().poll(&mut context).is_pending());
            self.world.now.set(self.world.now.get() + STEP);
        }
        None
    }

    fn run<T>(&self, future: impl Future<Output = T>) -> T {
        self.run_for(60_000, future).unwrap()
    }

    fn pass(&self, millis: u32) {
        self.run_for(millis, std::future::pending::<()>());
    }

    fn pull_out(&self) {
        self.world.card.borrow_mut().faults.gone_after = Some(0);
        sd::Slot::power_cycle(&mut Socket(self.world.card.clone())).unwrap();
    }

    fn put_in(&self) {
        self.world.card.borrow_mut().faults.gone_after = None;
    }

    fn is_ready(&self) -> bool {
        matches!(self.keeper.state(), State::Ready { .. })
    }

    fn has(&self, path: &str) -> Result<(), Error> {
        self.run(async { self.keeper.files().await.stat(path).await.map(|_| ()) })
    }
}

#[test]
fn a_card_is_there_when_it_is_put_in_and_only_then() {
    let bench = Bench::new();
    bench.pull_out();
    bench.pass(1000);
    assert_eq!((bench.keeper.state(), bench.has("tv.ir")), (State::Empty, Err(Error::Gone)));
    for _ in 0..2 {
        bench.put_in();
        bench.pass(1000);
        assert_eq!(bench.has("tv.ir"), Ok(()));
        bench.pull_out();
        bench.pass(1000);
        assert_eq!(bench.has("tv.ir"), Err(Error::Gone));
    }
}

#[test]
fn whoever_asks_when_the_device_starts_waits_for_the_card() {
    assert_eq!(Bench::new().has("tv.ir"), Ok(()));
}

#[test]
fn each_change_of_the_card_is_heard_once_by_all() {
    let bench = Bench::new();
    let mut listeners = [(); 2].map(|()| bench.keeper.listen());
    let mut heard = |millis: u32| {
        listeners.each_mut().map(|listener| {
            let seen = RefCell::new(Vec::new());
            bench.run_for(millis, async {
                loop {
                    let next = listener.next().await;
                    seen.borrow_mut().push(next);
                }
            });
            seen.into_inner()
        })
    };
    const READY: Seen = Seen::Ready { serial: 7 };
    // That it is being read nobody hears: this card does all of it at once, and only then lets the others go on.
    assert_eq!(heard(1000), [[READY], [READY]]);
    bench.run(bench.keeper.release()).unwrap();
    assert_eq!(heard(1000), [[Seen::Missing], [Seen::Missing]]);
    // It is out for them already.
    bench.pull_out();
    assert_eq!(heard(1000), [[], []]);
    bench.put_in();
    assert_eq!(heard(1000), [[READY], [READY]]);
    bench.run(bench.keeper.format(&mut |_| {})).unwrap();
    assert_eq!(heard(5000), [[], []]);
}

#[test]
fn a_card_pulled_out_in_the_middle_of_a_save_keeps_what_was() {
    let bench = Bench::new();
    bench.pass(1000);
    for bytes in (0..60_000).step_by(1777) {
        let before = bench.run(async { bench.keeper.files().await.stat("tv.ir").await.unwrap().size });
        let now = bench.world.card.borrow().bytes;
        bench.world.card.borrow_mut().faults.gone_after = Some(now + bytes);
        let saved = bench.run(async {
            let mut files = bench.keeper.files().await;
            let mut save = files.save("tv.ir").await?;
            for part in 0..40 {
                save.write(&[part; 900]).await?;
            }
            save.finish().await
        });
        bench.pull_out();
        bench.pass(1000);
        assert_eq!(bench.keeper.state(), State::Empty);
        bench.put_in();
        bench.pass(1000);
        let after = bench.run(async { bench.keeper.files().await.stat("tv.ir").await.unwrap().size });
        let new = 40 * 900;
        assert!(after == new || saved.is_err() && after == before, "{bytes}: {saved:?}, {before} and then {after}");
        // The next one starts from a small file again.
        bench.run(async {
            let mut files = bench.keeper.files().await;
            files.save("tv.ir").await.unwrap().finish().await.unwrap();
        });
    }
}

const AREA: Folder = Folder::new("infrared");

/// A job at each of two desks, with the keeper that the device has.
fn at_desks<T>(bench: &Bench, work: impl AsyncFnOnce([Files<'_>; 2]) -> T) -> T {
    let desks = [Desk::new(), Desk::new()];
    let [first, second] = &desks;
    let all = [first, second];
    bench.run(async {
        match select(
            work(all.map(|desk| Files::new(desk))),
            serve(async || bench.keeper.files().await, &all, Box::leak(Box::default()), &bench.world),
        )
        .await
        {
            Either::First(value) => value,
            Either::Second(_) => unreachable!(),
        }
    })
}

#[test]
fn a_job_hears_that_its_card_is_out_and_goes_on_with_it_later() {
    let bench = Bench::new();
    let path = AREA.path("tv.ir").unwrap();
    let write = async |files: &mut Files<'_>, byte: u8, parts: u8| {
        let mut saving = files.save(path).await?;
        for _ in 0..parts {
            saving.write(&[byte; 900]).await?;
        }
        saving.finish().await
    };
    at_desks(&bench, async |[mut files, mut others]| {
        write(&mut files, 1, 2).await.unwrap();
        let now = bench.world.card.borrow().bytes;
        bench.world.card.borrow_mut().faults.gone_after = Some(now + 20_000);
        assert_eq!(write(&mut files, 2, 40).await, Err(Error::Gone));
        bench.pull_out();
        <dyn Clock>::sleep(&bench.world, 1000).await;
        assert_eq!(others.stat(path).await, Err(Error::Gone));
        bench.put_in();
        <dyn Clock>::sleep(&bench.world, 1000).await;
        assert_eq!(others.stat(path).await.unwrap().size, 1800);
        write(&mut files, 3, 3).await.unwrap();
        assert_eq!(others.stat(path).await.unwrap().size, 2700);
    });
}

/// As a computer does that has a file as its disk, with a job at a desk that wants the same one.
#[test]
fn a_file_that_is_held_is_in_use_until_it_is_dropped() {
    let bench = Bench::new();
    bench.pass(1000);
    bench.run(async { bench.keeper.files().await.make_folder("infrared").await }).unwrap();
    bench.run(async { bench.keeper.files().await.rename("tv.ir", "infrared/tv.ir").await }).unwrap();
    let path = AREA.path("tv.ir").unwrap();
    at_desks(&bench, async |[mut files, _]| {
        let mut held = bench.keeper.hold("infrared/tv.ir").await.unwrap();
        assert_eq!(files.delete(path).await, Err(Error::InUse));
        assert_eq!(bench.keeper.format(&mut |_| {}).await, Err(Error::InUse));
        assert!(bench.is_ready());
        assert!(matches!(bench.keeper.hold("infrared/tv.ir").await, Err(Error::InUse)));
        held.write(1024, &[9; 1500]).await.unwrap();
        drop(held);
        let mut found = [0; 3000];
        let mut file = files.open(path).await.unwrap();
        files.read(&mut file, 0, &mut found).await.unwrap();
        let expected: Vec<u8> = [vec![7; 1024], vec![9; 1500], vec![7; 476]].concat();
        assert!(found == *expected);

        // The same card comes back while the one who had the file still has not noticed.
        let mut held = bench.keeper.hold("infrared/tv.ir").await.unwrap();
        bench.pull_out();
        <dyn Clock>::sleep(&bench.world, 1000).await;
        assert_eq!(held.read(0, &mut found).await, Err(Error::Gone));
        bench.put_in();
        <dyn Clock>::sleep(&bench.world, 1000).await;
        assert_eq!(held.read(0, &mut found).await, Err(Error::Changed));
        files.open(path).await.unwrap();
        drop(held);
        bench.keeper.hold("infrared/tv.ir").await.unwrap();
        files.delete(path).await.unwrap();
    });
}

/// It lost its power, or hangs, and nobody touched it.
#[test]
fn a_card_that_hangs_comes_back_by_itself() {
    let bench = Bench::new();
    bench.pass(1000);
    sd::Slot::power_cycle(&mut Socket(bench.world.card.clone())).unwrap();
    assert_eq!(bench.run(async { bench.keeper.files().await.make_folder("new").await }), Err(Error::Gone));
    bench.pass(1000);
    assert!(bench.is_ready());
    assert_eq!(bench.has("tv.ir"), Ok(()));
}

#[test]
fn a_released_card_waits_for_the_person() {
    let bench = Bench::new();
    bench.pass(1000);
    bench.run(bench.keeper.release()).unwrap();
    bench.pass(5000);
    assert_eq!((bench.keeper.state(), bench.has("tv.ir")), (State::Released, Err(Error::Gone)));
    bench.run(bench.keeper.use_again()).unwrap();
    assert_eq!(bench.has("tv.ir"), Ok(()));

    bench.run(bench.keeper.release()).unwrap();
    bench.pull_out();
    bench.pass(1000);
    assert_eq!(bench.run(bench.keeper.release()), Err(Error::Gone));
    assert_eq!(bench.run(bench.keeper.use_again()), Err(Error::Gone));
    bench.put_in();
    bench.pass(1000);
    assert_eq!(bench.has("tv.ir"), Ok(()));
}

/// As a computer does over USB, which leaves a card that is not the one that was mounted.
#[test]
fn a_card_whose_blocks_somebody_used_is_mounted_again() {
    let bench = Bench::new();
    bench.pass(1000);
    bench.run(async {
        let mut files = bench.keeper.files().await;
        files.unmount().await.unwrap();
        files.run(&mut |files| Ok(files.card().read(0, &mut [[0; 512]])?)).await.unwrap();
    });
    bench.pass(1000);
    assert_eq!(bench.has("tv.ir"), Ok(()));
}

#[test]
fn a_card_without_files_is_formatted_and_not_tried_again() {
    let bench = Bench::blank(Kind::Small);
    bench.pass(1000);
    let unread = State::Unread { step: Step::FileSystem, error: Error::Unknown };
    assert_eq!(bench.keeper.state(), unread);
    let bytes = bench.world.card.borrow().bytes;
    bench.pass(10_000);
    assert_eq!(bench.world.card.borrow().bytes, bytes);

    let mut last = 0;
    bench.run(bench.keeper.format(&mut |done| last = done)).unwrap();
    assert!(last == 100 && bench.is_ready());
    bench.run(async {
        let mut files = bench.keeper.files().await;
        assert!(files.label().await.unwrap().letters().eq("FLIPPER SD".chars()));
        files.create("new").await.unwrap();
        assert_eq!((files.system(), files.stat("new").await.unwrap().modified.year), (Some(System::Fat12), 2026));
    });
}

#[test]
fn a_format_lets_others_ask_and_does_not_touch_the_next_card() {
    let bench = Bench::new();
    bench.pass(1000);
    let heard = RefCell::new(Vec::new());
    let is_over = Cell::new(false);
    bench.run(join(
        async {
            bench.keeper.format(&mut |_| {}).await.unwrap();
            is_over.set(true);
        },
        async {
            while !is_over.get() {
                let error = bench.keeper.files().await.stat("tv.ir").await.err();
                heard.borrow_mut().push(error);
            }
        },
    ));
    let heard = heard.into_inner();
    assert!(heard.iter().filter(|error| **error == Some(Error::InUse)).count() > 4, "{heard:?}");
    assert!(heard.iter().all(|error| matches!(error, None | Some(Error::InUse | Error::NotFound))), "{heard:?}");

    // Another card is put in while whoever formats waits for a turn.
    let bench = Bench::new();
    bench.pass(1000);
    let mut progress = |_| {};
    let mut format = Box::pin(bench.keeper.format(&mut progress));
    let files = match bench.run_for(
        5,
        select(&mut format, async {
            while bench.keeper.state() != State::Formatting {
                bench.world.wait(1).await;
            }
            bench.keeper.files().await
        }),
    ) {
        Some(Either::Second(files)) => files,
        _ => panic!("it takes longer"),
    };
    bench.pull_out();
    assert!(bench.run_for(1000, &mut format).is_none());
    assert_eq!(bench.keeper.state(), State::Empty);
    let other = Bench::new();
    other.pull_out();
    other.put_in();
    bench.world.card.swap(&other.world.card);
    assert!(bench.run_for(1000, &mut format).is_none());
    drop(files);
    assert_eq!(bench.run(format), Err(Error::Gone));
    bench.pass(1000);
    assert!(bench.is_ready());
    assert_eq!(bench.has("tv.ir"), Ok(()));
}

#[test]
fn a_card_that_does_not_answer_is_tried_three_times() {
    let bench = Bench::new();
    // The contact is closed, and nothing comes from it.
    bench.world.card.borrow_mut().faults.is_mute = true;
    bench.pass(10_000);
    assert_eq!(bench.keeper.state(), State::Unread { step: Step::Start, error: Error::Gone });
    assert_eq!(bench.world.card.borrow().power_cycles, 3);
    // It was not pushed in all the way.
    bench.world.card.borrow_mut().faults.is_mute = false;
    bench.run(bench.keeper.use_again()).unwrap();
    assert_eq!(bench.has("tv.ir"), Ok(()));
}

#[test]
fn a_call_that_is_dropped_leaves_a_card_that_works() {
    let millis = |step: u32| step * 3;
    for step in 0.. {
        let bench = Bench::new();
        bench.pass(1000);
        bench.run(bench.keeper.release()).unwrap();
        let is_done = bench.run_for(millis(step), bench.keeper.use_again()).is_some();
        bench.pass(2000);
        // Dropped before its turn came, it never happened.
        assert!(bench.is_ready() || step == 0, "{step}: {:?}", bench.keeper.state());
        if is_done {
            break;
        }
    }
    for step in 0.. {
        let bench = Bench::new();
        bench.pass(1000);
        let is_done = bench.run_for(millis(step), bench.keeper.format(&mut |_| {})).is_some();
        bench.pass(2000);
        let is_cut = matches!(bench.keeper.state(), State::Unread { step: Step::FileSystem, .. });
        assert!(bench.is_ready() || is_cut && !is_done, "{step}: {:?}", bench.keeper.state());
        if is_done {
            break;
        }
    }
}

#[test]
fn a_measurement_leaves_nothing_behind() {
    let bench = Bench::new();
    bench.pass(1000);
    let left = || bench.has(".oxiflip-speed.part");
    let (mut speeds, mut piece) = (vec![], [0; 1024]);
    bench.run(bench.keeper.measure(&mut piece, &mut |speed| speeds.push(speed))).unwrap();
    let sizes: Vec<_> = speeds.iter().map(|speed| (speed.size, speed.is_write)).collect();
    assert_eq!(sizes, SIZES.into_iter().flat_map(|size| [(size, true), (size, false)]).collect::<Vec<_>>());
    assert!(speeds.iter().all(|speed| speed.bytes_per_second > 0));
    assert_eq!(left(), Err(Error::NotFound));

    for step in 0..60 {
        bench.run_for(step * 2, bench.keeper.measure(&mut piece, &mut |_| {}));
        bench.pass(500);
        assert_eq!(left(), Err(Error::NotFound), "{step}");
    }
    // The second one starts before the keeper could clean up after the first.
    bench.run_for(100, bench.keeper.measure(&mut piece, &mut |_| {}));
    bench.run(bench.keeper.measure(&mut piece, &mut |_| {})).unwrap();
    bench.pass(500);
    assert_eq!(left(), Err(Error::NotFound));
}

#[test]
fn what_was_not_whole_when_the_card_was_pulled_out_goes_and_nothing_else() {
    const LEFT: [&str; 4] = [
        ".oxiflip-0.part",
        ".oxiflip-speed.part",
        "apps_data/one/.oxiflip-copy 2.part",
        "apps_data/two/.oxiflip-a.part",
    ];
    const STAY: [&str; 4] = ["film.part", ".oxiflip-note", "apps_data/one/copy.part", "nfc/.oxiflip-0.part"];
    let bench = Bench::new();
    bench.pass(1000);
    let write = |paths: &[&str]| {
        bench.run(async {
            let mut files = bench.keeper.files().await;
            for path in paths {
                let mut save = files.save(path).await.unwrap();
                save.write(&[1; 700]).await.unwrap();
                save.finish().await.unwrap();
            }
        });
    };
    bench.run(async {
        let mut files = bench.keeper.files().await;
        for folder in ["nfc", "apps_data", "apps_data/one", "apps_data/two", "apps_data/three"] {
            files.make_folder(folder).await.unwrap();
        }
    });
    write(&STAY);
    let come_again = |bytes: Option<usize>| {
        bench.pull_out();
        bench.pass(1000);
        let now = bench.world.card.borrow().bytes;
        bench.world.card.borrow_mut().faults.gone_after = bytes.map(|bytes| now + bytes);
        bench.pass(1000);
    };
    // It is pulled out again before all of that is done.
    for bytes in (0..200_000).step_by(4999) {
        write(&LEFT);
        come_again(Some(bytes));
        come_again(None);
        assert_eq!(LEFT.map(|path| bench.has(path)), [Err(Error::NotFound); 4], "{bytes}");
        assert_eq!(STAY.map(|path| bench.has(path)), [Ok(()); 4], "{bytes}");
    }
    // An app that is open goes on with its own when the card is back.
    write(&LEFT);
    bench.world.has_open_app.set(true);
    come_again(None);
    assert_eq!(LEFT.map(|path| bench.has(path).is_ok()), [false, false, true, true]);
    bench.world.has_open_app.set(false);
    bench.has("tv.ir").unwrap();
    bench.pass(1000);
    assert_eq!(LEFT.map(|path| bench.has(path)), [Err(Error::NotFound); 4]);
}
