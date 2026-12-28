// SPDX-License-Identifier: GPL-3.0-only

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use std::{
    cell::RefCell,
    future::poll_fn,
    pin::Pin,
    rc::Rc,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    task::{Context, Poll, Wake, Waker},
};

use embassy_futures::join::join3;
use embassy_time::{Duration, MockDriver};
use oxiflipper_bluetooth::{Address, Name, Pairing};
use oxiflipper_design::Text;
use oxiflipper_hid::{Buttons, Key, Keyboard as Keys, Lamps, Media, Modifiers, Mouse, Report, Slots, UsbIdentity};
use oxiflipper_ports::{
    Gone, Keyboard, Me, NotReady,
    computer::{Asker, Computer, Down, Identity, Link, Remote, Role, State, Way},
};
use oxiflipper_typist::{Owner, Standing, Typist, Ways, What, Wire};

/// All tests share the clock.
static TIME: Mutex<()> = Mutex::new(());

const CABLE: Me = Me::Cable(UsbIdentity { vendor: 1, product: 2, manufacturer: Name::EMPTY, name: Name::EMPTY });
const BLUETOOTH: Me =
    Me::Bluetooth { address: None, name: Name::EMPTY, pairing: Pairing::CompareCodes, remembers: true };

/// Something that others wait for.
#[derive(Default)]
struct Watched<T> {
    value: RefCell<T>,
    wakers: RefCell<Vec<Waker>>,
}

impl<T> Watched<T> {
    fn change<R>(&self, change: impl FnOnce(&mut T) -> R) -> R {
        self.wakers.borrow_mut().drain(..).for_each(Waker::wake);
        change(&mut self.value.borrow_mut())
    }

    fn poll(&self, cx: &Context<'_>, is_so: impl FnOnce(&T) -> bool) -> Poll<()> {
        if is_so(&self.value.borrow()) {
            return Poll::Ready(());
        }
        self.wakers.borrow_mut().push(cx.waker().clone());
        Poll::Pending
    }

    async fn until(&self, is_so: impl Fn(&T) -> bool) {
        poll_fn(|cx| self.poll(cx, &is_so)).await;
    }
}

#[derive(Default)]
struct Line {
    is_here: bool,
    is_asleep: bool,
    /// It lets a keyboard wake it.
    may_wake: bool,
    /// The computer takes nothing.
    is_stuck: bool,
    lamps: Option<Lamps>,
    heard: Vec<Report>,
}

type Shared = Rc<Watched<Line>>;

struct FakeWire(Shared);

impl Wire for FakeWire {
    async fn here(&self) {
        self.0.until(|line| line.is_here).await;
    }

    async fn gone(&self) {
        self.0.until(|line| !line.is_here).await;
    }

    fn is_asleep(&self) -> bool {
        self.0.value.borrow().is_asleep
    }

    async fn wake(&self) {
        self.0.change(|line| (line.is_here, line.is_asleep) = (line.may_wake, !line.may_wake));
    }

    async fn send(&mut self, report: Report) -> Result<(), Gone> {
        self.0.until(|line| !line.is_here || !line.is_stuck).await;
        self.0.change(|line| {
            let is_here = line.is_here;
            line.heard.extend(is_here.then_some(report));
            is_here.then_some(()).ok_or(Gone)
        })
    }

    async fn settle(&mut self) {}

    async fn lamps(&self, known: Option<Lamps>) -> Lamps {
        self.0.until(|line| line.lamps.is_some() && line.lamps != known).await;
        self.0.value.borrow().lamps.unwrap_or_default()
    }
}

#[derive(Default)]
struct Outside {
    has_free_computer: bool,
    /// Something else has the radio.
    radio: bool,
    taken: Option<(Owner, Way)>,
    is_lost: bool,
    log: Vec<String>,
}

struct FakeWays(Rc<Watched<Outside>>);

impl Outside {
    fn standing(&self) -> Standing {
        if self.is_lost { Standing::Lost } else { Standing::Waits }
    }
}

impl Ways for FakeWays {
    fn has_free_computer(&self) -> bool {
        self.0.value.borrow().has_free_computer
    }

    fn is_radio_taken(&self) -> bool {
        self.0.value.borrow().radio
    }

    fn take(&mut self, owner: Owner, what: &What, takes_over: bool) -> Result<(), NotReady> {
        self.0.change(|outside| {
            assert_eq!(outside.taken, None, "what there was is given back before");
            if what.way() == Way::Bluetooth && outside.radio {
                if !takes_over {
                    return Err(in_use("Radio test"));
                }
                outside.radio = false;
            }
            outside.taken = Some((owner, what.way()));
            outside.is_lost = false;
            outside.log.push(format!("{owner:?} on {:?}", what.way()));
            Ok(())
        })
    }

    fn standing(&self) -> Standing {
        self.0.value.borrow().standing()
    }

    fn poll_changed(&self, cx: &mut Context<'_>, known: Standing) -> Poll<()> {
        self.0.poll(cx, |outside| outside.taken.is_some() && outside.standing() != known)
    }

    fn rests(&mut self, _: bool) {}

    fn give_back(&mut self) {
        self.0.change(|outside| {
            outside.taken = None;
            outside.log.push("nothing".into());
        });
    }
}

#[derive(Default)]
struct Flag(AtomicBool);

impl Wake for Flag {
    fn wake(self: Arc<Self>) {
        self.0.store(true, SeqCst);
    }
}

struct Task<T> {
    future: Pin<Box<dyn Future<Output = T>>>,
    is_awake: Arc<Flag>,
}

impl<T> Task<T> {
    fn new(future: impl Future<Output = T> + 'static) -> Self {
        Self { future: Box::pin(future), is_awake: Arc::new(Flag(true.into())) }
    }

    /// As an executor does it: not before somebody woke it.
    fn go(&mut self) -> Option<Poll<T>> {
        let waker = self.is_awake.clone().into();
        self.is_awake.0.swap(false, SeqCst).then(|| self.future.as_mut().poll(&mut Context::from_waker(&waker)))
    }
}

struct World {
    typist: Rc<Typist<FakeWays>>,
    outside: Rc<Watched<Outside>>,
    cable: Shared,
    air: Shared,
    driver: Task<()>,
    _time: MutexGuard<'static, ()>,
}

impl World {
    fn new() -> Self {
        let time = TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let (outside, cable, air) = <(Rc<Watched<Outside>>, Shared, Shared)>::default();
        let ways = FakeWays(outside.clone());
        let typist = Rc::new(Typist::new(ways, Address([1, 2, 3, 4, 5, 6]), Name::new("Oxi")));
        let driver = Self::driver(&typist, &cable, &air);
        let mut world = Self { typist, outside, cable, air, driver, _time: time };
        world.settle();
        world
    }

    fn driver(typist: &Rc<Typist<FakeWays>>, cable: &Shared, air: &Shared) -> Task<()> {
        let (typist, cable, air) = (typist.clone(), FakeWire(cable.clone()), FakeWire(air.clone()));
        Task::new(async move {
            let play = async |way, mut wire| {
                loop {
                    let turn = typist.turn_on(way).await;
                    typist.serve(turn, &mut wire).await;
                }
            };
            join3(typist.run(), play(Way::Cable, cable), play(Way::Bluetooth, air)).await;
        })
    }

    fn settle(&mut self) {
        let turns = std::iter::from_fn(|| self.driver.go()).take(1000).count();
        assert!(turns < 1000, "it wakes itself for ever");
    }

    fn wait(&mut self, milliseconds: u64) {
        for _ in 0..milliseconds {
            MockDriver::get().advance(Duration::from_millis(1));
            self.settle();
        }
    }

    /// None when it still waits after some milliseconds.
    fn finish<T>(&mut self, task: &mut Task<T>) -> Option<T> {
        for _ in 0..20 {
            self.settle();
            if let Some(Poll::Ready(result)) = task.go() {
                self.settle();
                return Some(result);
            }
        }
        None
    }

    fn types(&mut self, report: Report) -> Option<Result<(), Gone>> {
        self.finish(&mut self.typing(report))
    }

    fn typing(&self, report: Report) -> Task<Result<(), Gone>> {
        let typist = self.typist.clone();
        Task::new(async move { poll_fn(|cx| Keyboard::poll_send(&mut &*typist, cx, &report)).await })
    }

    fn computer(&mut self, known: Option<u64>) -> Option<Option<u64>> {
        let typist = self.typist.clone();
        self.finish(&mut Task::new(async move { poll_fn(|cx| (&*typist).poll_computer(cx, known)).await }))
    }

    fn begin(&mut self, me: Me, takes_over: bool) -> Result<(), NotReady> {
        let result = (&*self.typist).begin(&me, takes_over);
        self.settle();
        result
    }

    fn rest(&mut self) {
        Keyboard::rest(&mut &*self.typist);
        self.settle();
    }

    fn arrive(&mut self, way: Way) {
        self.line(way).change(|line| line.is_here = true);
        self.settle();
    }

    fn go_away(&mut self, way: Way) {
        self.line(way).change(|line| line.is_here = false);
        self.settle();
    }

    fn line(&self, way: Way) -> &Shared {
        match way {
            Way::Cable => &self.cable,
            Way::Bluetooth => &self.air,
        }
    }

    /// Since the last time. All that comes with a computer that is new says that nothing is down.
    fn heard(&self, way: Way) -> Vec<Report> {
        self.line(way).change(|line| std::mem::take(&mut line.heard))
    }

    fn log(&self) -> Vec<String> {
        self.outside.change(|outside| std::mem::take(&mut outside.log))
    }

    fn join(&mut self, way: Option<Way>, by: Asker) {
        self.typist.join(&Role { way, name: Name::EMPTY, identity: Identity::Common }, by);
        self.settle();
    }

    /// One job of the remote, as each key of the person makes one.
    fn presses(&mut self, down: Down) {
        let typist = self.typist.clone();
        let mut job = Task::new(async move {
            for report in
                [Report::Keyboard(down.keyboard), Report::Mouse(Mouse { buttons: down.buttons, ..Mouse::default() })]
            {
                poll_fn(|cx| Computer::poll_send(&*typist, cx, report)).await.unwrap();
            }
        });
        self.finish(&mut job).unwrap();
    }

    fn link(&self) -> Option<Link> {
        self.typist.now().map(|State { link, .. }| link)
    }
}

fn key(key: Key) -> Report {
    Report::Keyboard(Down::keys(Modifiers::NONE, Some(key)).keyboard)
}

fn nothing() -> Report {
    Report::Keyboard(Keys::default())
}

fn in_use(who: &str) -> NotReady {
    NotReady::InUse(Text::of(who))
}

fn all_up() -> Vec<Report> {
    vec![nothing(), Report::Media(Slots::default()), Report::Mouse(Mouse::default())]
}

#[test]
fn a_script_types_and_leaves_nothing_down() {
    let mut world = World::new();
    world.begin(CABLE, false).unwrap();
    assert_eq!(world.computer(None), None);
    assert_eq!(world.types(key(Key::A)), Some(Err(Gone)), "nobody is there");

    world.arrive(Way::Cable);
    let since = world.computer(None).unwrap();
    assert_eq!(world.heard(Way::Cable), all_up());
    for report in [key(Key::A), nothing(), key(Key::A)] {
        assert_eq!(world.types(report), Some(Ok(())));
    }
    world.rest();
    assert_eq!(world.heard(Way::Cable), [key(Key::A), nothing(), key(Key::A), nothing()]);

    // After a pause it is still the same computer.
    world.wait(900);
    world.begin(CABLE, false).unwrap();
    assert_eq!(world.computer(None), Some(since));
    world.rest();
    world.wait(999);
    assert_eq!(world.log(), ["Script on Cable"]);
    world.wait(1);
    assert_eq!(world.log(), ["nothing"]);
}

#[test]
fn what_the_computer_missed_is_said_once_and_no_key_stays_down() {
    let mut world = World::new();
    world.begin(CABLE, false).unwrap();
    world.arrive(Way::Cable);
    let since = world.computer(None).unwrap();
    assert_eq!(world.types(key(Key::A)), Some(Ok(())));

    // It goes and comes back in the middle of a report, faster than the script looks.
    world.cable.change(|line| line.is_stuck = true);
    let mut typing = world.typing(key(Key::TAB));
    assert_eq!(world.finish(&mut typing), None);
    world.heard(Way::Cable);
    world.go_away(Way::Cable);
    world.cable.change(|line| line.is_stuck = false);
    world.arrive(Way::Cable);
    assert_eq!(world.finish(&mut typing), Some(Err(Gone)));
    assert_eq!(world.heard(Way::Cable), all_up());
    assert_ne!(world.computer(since).unwrap(), None);
    assert_eq!(world.types(key(Key::ENTER)), Some(Ok(())));
    assert_eq!(world.heard(Way::Cable), [key(Key::ENTER)]);
}

#[test]
fn a_job_that_is_dropped_in_the_middle_lets_go_after_its_last_report() {
    let mut world = World::new();
    world.begin(CABLE, false).unwrap();
    world.arrive(Way::Cable);
    world.heard(Way::Cable);
    world.cable.change(|line| line.is_stuck = true);
    for media in [false, true] {
        let mut down = Slots::default();
        down.press(Media::MUTE);
        let mut typing = world.typing(if media { Report::Media(down) } else { key(Key::A) });
        assert_eq!(world.finish(&mut typing), None);
        drop(typing);
        world.rest();
        // The next one begins before the computer took anything, and still finds all keys up.
        world.begin(CABLE, false).unwrap();
        let mut typing = world.typing(key(Key::ENTER));
        assert_eq!(world.finish(&mut typing), None);
        world.cable.change(|line| line.is_stuck = false);
        assert_eq!(world.finish(&mut typing), Some(Ok(())));
        let (pressed, up) =
            if media { (Report::Media(down), Report::Media(Slots::default())) } else { (key(Key::A), nothing()) };
        let heard = world.heard(Way::Cable);
        assert_eq!(heard.first(), Some(&pressed));
        assert!(heard[1..heard.len() - 1].contains(&up), "{heard:?}");
        assert_eq!(heard.last(), Some(&key(Key::ENTER)));
        world.rest();
        world.heard(Way::Cable);
        world.begin(CABLE, false).unwrap();
        world.cable.change(|line| line.is_stuck = true);
    }
}

#[test]
fn a_remote_keeps_its_keys_down_from_one_job_to_the_next() {
    let mut world = World::new();
    world.join(Some(Way::Bluetooth), Asker::Person);
    world.arrive(Way::Bluetooth);
    assert_eq!(world.link(), Some(Link::Here(Way::Bluetooth)));
    world.heard(Way::Bluetooth);
    let down = Down { buttons: Buttons::LEFT, ..Down::keys(Modifiers::NONE, Some(Key::RIGHT)) };
    world.presses(down);
    world.typist.rest();
    world.wait(49);
    world.join(None, Asker::Person);
    world.wait(100);
    assert_eq!(world.typist.down(), down);
    world.heard(Way::Bluetooth);

    drop(Remote::new(
        &*world.typist,
        &Role { way: None, name: Name::EMPTY, identity: Identity::Common },
        Asker::Person,
    ));
    world.settle();
    world.wait(49);
    assert_eq!(world.heard(Way::Bluetooth), []);
    world.wait(1);
    assert_eq!(world.heard(Way::Bluetooth), [nothing(), Report::Mouse(Mouse::default())]);
    world.wait(4949);
    assert_eq!(world.log(), ["Remote on Bluetooth"]);
    world.wait(1);
    assert_eq!(world.log(), ["nothing"]);
    assert_eq!(world.link(), None);
}

#[test]
fn a_computer_that_sleeps_is_there_and_wakes_when_it_lets_a_keyboard_do_it() {
    let mut world = World::new();
    world.join(Some(Way::Cable), Asker::Person);
    world.cable.change(|line| line.is_asleep = true);
    assert_eq!(world.link(), Some(Link::Waits(Way::Cable)), "it never knew the device");
    world.arrive(Way::Cable);
    assert_eq!(world.link(), Some(Link::Here(Way::Cable)));
    world.go_away(Way::Cable);
    assert_eq!(world.link(), Some(Link::Asleep));
    for (may_wake, link) in [(false, Link::Asleep), (true, Link::Here(Way::Cable))] {
        world.cable.change(|line| line.may_wake = may_wake);
        world.typist.wake();
        world.settle();
        assert_eq!(world.link(), Some(link));
    }
    // A cable that is out is another thing.
    world.go_away(Way::Cable);
    assert_eq!(world.link(), Some(Link::Waits(Way::Cable)));
}

#[test]
fn a_script_comes_first_and_the_remote_goes_on_after_it() {
    let mut world = World::new();
    world.join(Some(Way::Cable), Asker::Person);
    world.arrive(Way::Cable);
    world.heard(Way::Cable);
    world.presses(Down::keys(Modifiers::LEFT_ALT, None));

    // Only the person may push the person aside.
    assert_eq!(world.begin(BLUETOOTH, false), Err(in_use("Remote")));
    assert_eq!(world.link(), Some(Link::Here(Way::Cable)));
    world.heard(Way::Cable);
    world.begin(BLUETOOTH, true).unwrap();
    assert_eq!(world.heard(Way::Cable), all_up(), "what the remote had down is up");
    assert_eq!(world.link(), Some(Link::InUse));
    world.rest();
    assert_eq!(world.log(), ["Remote on Cable", "nothing", "Script on Bluetooth", "nothing", "Remote on Cable"]);

    // A remote that nobody uses gives way without a question.
    world.typist.rest();
    world.settle();
    world.begin(BLUETOOTH, false).unwrap();
    world.rest();
    world.wait(1000);
    assert_eq!(world.log(), ["nothing", "Script on Bluetooth", "nothing"]);
}

#[test]
fn an_open_way_goes_to_the_computer_at_the_cable_unless_somebody_is_there() {
    let mut world = World::new();
    world.join(None, Asker::Person);
    assert_eq!(world.link(), Some(Link::Waits(Way::Bluetooth)));
    world.outside.change(|outside| outside.has_free_computer = true);
    world.wait(500);
    assert_eq!(world.link(), Some(Link::Waits(Way::Cable)));
    world.typist.rest();
    world.wait(5000);

    world.outside.change(|outside| outside.has_free_computer = false);
    world.join(None, Asker::Person);
    world.arrive(Way::Bluetooth);
    world.outside.change(|outside| outside.has_free_computer = true);
    world.wait(2000);
    assert_eq!(world.link(), Some(Link::Here(Way::Bluetooth)));
}

#[test]
fn who_lost_the_way_only_gets_it_back_when_it_is_free() {
    let mut world = World::new();
    let lose = |world: &mut World| {
        world.outside.change(|outside| (outside.is_lost, outside.radio) = (true, true));
        world.settle();
    };
    world.outside.change(|outside| outside.radio = true);
    assert_eq!(world.typist.now().map(|state| state.link), Some(Link::InUse));
    world.join(Some(Way::Bluetooth), Asker::Program);
    assert_eq!(world.log(), <[&str; 0]>::default());
    world.join(Some(Way::Bluetooth), Asker::Person);
    lose(&mut world);
    world.wait(2000);
    assert_eq!(world.link(), Some(Link::InUse));
    assert_eq!(world.log(), ["Remote on Bluetooth", "nothing"]);
    world.outside.change(|outside| outside.radio = false);
    world.wait(500);
    assert_eq!(world.link(), Some(Link::Waits(Way::Bluetooth)));
    world.typist.rest();
    world.wait(5000);
    world.log();

    // What the rest of a script types would land somewhere in the middle.
    world.begin(BLUETOOTH, true).unwrap();
    world.arrive(Way::Bluetooth);
    let since = world.computer(None).unwrap();
    lose(&mut world);
    world.outside.change(|outside| outside.radio = false);
    world.wait(2000);
    assert_eq!(world.computer(since), Some(None));
    assert_eq!(world.types(key(Key::A)), Some(Err(Gone)));
    assert_eq!(world.log(), ["Script on Bluetooth", "nothing"]);
}

#[test]
fn a_wire_that_is_dropped_leaves_no_report_behind() {
    let mut world = World::new();
    world.begin(CABLE, false).unwrap();
    world.arrive(Way::Cable);
    world.cable.change(|line| line.is_stuck = true);
    let mut typing = world.typing(key(Key::A));
    assert_eq!(world.finish(&mut typing), None);
    // As when the cable goes out: the owner drops the role wherever it is, and plays it again with the next cable.
    world.driver = World::driver(&world.typist, &world.cable, &world.air);
    world.cable.change(|line| line.is_stuck = false);
    assert_eq!(world.finish(&mut typing), Some(Err(Gone)));
    assert_eq!(world.types(key(Key::ENTER)), Some(Ok(())));
    assert_eq!(world.heard(Way::Cable).last(), Some(&key(Key::ENTER)));
}
