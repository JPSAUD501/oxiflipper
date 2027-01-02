// SPDX-License-Identifier: GPL-3.0-only

//! As `src/interface.rs`, with all that the finished one turns with each key: the programs, the theme, the lock, the
//! notices, the first screen, the updates and the beacon.

use core::{
    future::poll_fn,
    mem::MaybeUninit,
    pin::{Pin, pin},
    task::{Context, Poll},
};

use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_catalog::System;
use oxiflipper_design::{Key, Signal};
use oxiflipper_foreman::Numbers;
use oxiflipper_operations::Host as Lends;
use oxiflipper_parts::{
    identity::Panel,
    keys::{BOUNCE, Contacts},
};
use oxiflipper_ports::{Battery as _, finding::Finding as _};
use oxiflipper_protocol::{
    Knows, Operations, Write, Writer,
    oxi::{ConnectionForget, Operation, ProblemCode, Reply, Request},
};
use oxiflipper_rescue::Mode;
use oxiflipper_services::battery::Notice;
use oxiflipper_ui::{Begun, Beside, Order, Permit, SdCard, Shell, Told};

use crate::{
    areas::{App, Areas, Over, over, system, waits_for_modules_on},
    calendar,
    card::Keeper,
    display, feedback, handed,
    header::modules,
    keys::{self, Keys},
    light::{self, Wish},
    people::Guests,
    platform::{
        chosen::{self, Chosen, Keepers},
        condition, guise,
        jobs::Foreman,
        link::Host,
        presence::Presence,
        roles::Roles,
        rooms::Slot,
        theme::Wardrobe,
    },
    ports::{self, store::Store},
    power,
    restart::restart,
    rooms::{Rooms, Shelves},
    shared::DisplayAndCard,
    slips::Found,
    trial::Trial,
    turns::Turns,
};

/// For as long as a contact bounces, in the time of the tasks.
const SETTLES: Duration = Duration::from_millis(BOUNCE as u64);

static TYPED: signal::Signal<CriticalSectionRawMutex, ()> = signal::Signal::new();

/// A key or a letter came from a computer. It counts as use, also when no screen takes it.
pub fn typed() {
    TYPED.signal(());
}

pub struct Wires {
    pub display: display::Wires,
    pub panel: Panel,
    pub bus: &'static Turns<DisplayAndCard>,
    pub keys: keys::Wires,
}

/// Who hears of what the person does.
pub struct Around {
    pub shell: &'static mut Shell<App>,
    pub foreman: &'static Foreman,
    pub settings: Keepers,
    pub keeper: &'static Keeper,
    pub roles: &'static Roles,
    pub shelves: &'static Shelves,
    pub slot: Slot,
    pub wardrobe: &'static Wardrobe,
}

/// What ended the wait of the loop.
enum Came {
    /// The display can take a picture.
    Free,
    /// It is time to look at everything.
    Turn,
    Typed,
    News,
    Arrived(Result<(), ProblemCode>),
    Card(SdCard),
}

#[embassy_executor::task(name = "screen")]
pub async fn run(wires: Wires, around: Around) {
    let Wires { display, panel, bus, keys } = wires;
    let Around { shell, foreman, settings, keeper, roles, shelves, mut slot, wardrobe } = around;
    let store = settings.store;
    display::start(display, bus, panel);
    let mut chosen = Chosen::bring_back(shell, settings);
    let mut presence = Presence::new(roles, keeper);
    let mut keys = Keys::new(keys);
    let (mut contacts, mut wish) = (Contacts::default(), Wish::default());
    // One that was for an alarm is not for the shell when it comes up either.
    let mut taken = None::<Key>;
    // Whether the battery was low, and empty. The person hears of both, and nobody lets their screens come yet.
    let mut had = (false, false);
    // When the shell was told the time, and when somebody looked at the contacts.
    let mut now = Instant::now();
    let mut looked = now;
    shell.start_up(millis(now));
    // What the light said about the start ends here.
    light::wish(wish);
    let mut trial = Trial::default();
    let mut has_drawn = false;
    // `people.rs` made them, and `src/start.rs` does not know of them yet.
    let guests = handed::<&'static mut Guests>();
    // A command of the cable and a job of the screens never have the same radio.
    let lends = Lends::new(&guests.calls.turns, foreman.runners());
    let mut rounds = Rounds::begin(shell, guests);
    let mut over = Over::new();
    loop {
        over.catch_up(shell);
        chosen.look(shell);
        lends.look(shell);
        rounds.go(shell, guests, foreman);
        presence.look(shell);
        wardrobe.choose(&shell.settings.look.theme);
        wardrobe.dress(|theme| shell.wear(theme));

        let new = Wish::of(shell.says_now(), shell.is_lit());
        if new != wish {
            wish = new;
            light::wish(wish);
        }
        if let Some(pattern) = shell.started() {
            feedback::play(pattern);
        }

        // One that is due waits for the display, and the keys go on meanwhile. What is drawn then is the newest picture.
        let rests = Duration::from_millis(shell.rests_for().into());
        let next = now + if shell.is_due() { SETTLES } else { rests };
        let next = if contacts.is_at_rest() { next } else { next.min(looked + SETTLES) };
        let (is_due, is_locked, is_at_rest) = (shell.is_due(), shell.is_locked(), contacts.is_at_rest());
        let came = {
            let (mut free, mut closes) = (pin!(display::is_free()), pin!(keys.close()));
            let (mut typed, mut arrives, mut card) = (pin!(TYPED.wait()), pin!(shelves.news()), pin!(slot.next()));
            let (mut due, mut chosen_news) = (pin!(Timer::at(next)), pin!(chosen.news()));
            let (mut sessions, mut dressed) = (pin!(guests.sessions.changed()), pin!(wardrobe.news()));
            let (mut lock, mut moves) = (pin!(guests.lock.has_news()), pin!(ports::device::moves()));
            let mut did = pin!(over.did());
            // One poll for all of them. As futures inside of futures they would each be there with a state of their own.
            poll_fn(|cx| {
                if is_due && free.as_mut().poll(cx).is_ready() {
                    return Poll::Ready(Came::Free);
                }
                if is_at_rest && closes.as_mut().poll(cx).is_ready() {
                    return Poll::Ready(Came::Turn);
                }
                // The keys go before the news, or a job with much to say would keep them waiting.
                if typed.as_mut().poll(cx).is_ready() {
                    return Poll::Ready(Came::Typed);
                }
                if hear(foreman, guests.host, shell, cx).is_ready() {
                    return Poll::Ready(Came::News);
                }
                if let Poll::Ready(how) = arrives.as_mut().poll(cx) {
                    return Poll::Ready(Came::Arrived(how));
                }
                if let Poll::Ready(card) = card.as_mut().poll(cx) {
                    return Poll::Ready(Came::Card(card));
                }
                let turns: [Pin<&mut dyn Future<Output = ()>>; 6] =
                    [due.as_mut(), sessions.as_mut(), dressed.as_mut(), lock.as_mut(), moves.as_mut(), did.as_mut()];
                let is_turn = turns.into_iter().any(|turn| turn.poll(cx).is_ready())
                    || lends.poll_called(cx).is_ready()
                    || !is_locked && chosen_news.as_mut().poll(cx).is_ready();
                if is_turn { Poll::Ready(Came::Turn) } else { Poll::Pending }
            })
            .await
        };
        if let Came::Free = came {
            if has_drawn {
                trial.shows(Instant::now());
            }
            if let Some(picture) = shell.picture() {
                display::show(picture).await;
                has_drawn = true;
                guests.host.drawn(shell);
            }
            continue;
        }
        let mut is_typed = false;
        let is_news = match came {
            Came::Typed => {
                is_typed = true;
                false
            }
            Came::News => true,
            Came::Arrived(how) => {
                shell.arrived(how);
                true
            }
            Came::Card(card) => {
                shell.sd_card(card);
                true
            }
            Came::Free | Came::Turn => false,
        };
        if is_news {
            over.tick(shell, millis(Instant::now()));
            // The keys need their time between two looks, so they are read when it is over.
            continue;
        }
        now = Instant::now();
        trial.goes_on(now);

        let mut touch = None;
        if contacts.is_at_rest() || now >= looked + SETTLES {
            looked = now;
            touch = contacts.read(keys.closed());
        }
        if touch.is_none() {
            touch = ports::device::next_move().map(|by_program| (by_program.key, by_program.is_down));
        }
        if let Some((_, is_down)) = touch {
            store.key_pressed();
            feedback::key(is_down);
        }
        match touch {
            Some((key, true)) => {
                // The shell does not hear of the key that ends an alarm.
                power::used(now);
                light::wake();
                if calendar::ringing().is_some() {
                    if key == Key::Back {
                        calendar::snooze()
                    } else {
                        calendar::stop()
                    }
                    taken = Some(key);
                    touch = None;
                }
            }
            Some((key, false)) if taken == Some(key) => (taken, touch) = (None, None),
            _ => {}
        }
        if let Some((key, true)) = touch
            && guests.offer.is_shown()
        {
            match (key, shell_permit()) {
                (Key::Ok, Some(permit)) => guests.offer.agree(&permit, oxiflipper_updating::Reader::default()),
                _ => guests.offer.refuse(),
            }
            touch = None;
        }
        match touch {
            Some((Key::Back, true)) => _ = guests.host.back(shell, now),
            Some((key, true)) => over.down(shell, key, millis(now)),
            Some((key, false)) => over.up(shell, key, millis(now)),
            None => over.tick(shell, millis(now)),
        }
        if is_typed {
            shell.typed(millis(now));
        }
        power::used(now.checked_sub(Duration::from_millis(shell.unused_for().into())).unwrap_or(Instant::MIN));
        if let Some((key, is_down)) = touch {
            ports::device::moved(oxiflipper_device::Move { key, is_down });
        }
        guests.host.ringer().tick(shell, calendar::now());
        modules::listen(waits_for_modules_on(shell.app()));
        look_at_the_device(shell);
        let power = power::known();
        let has = (power.is_low, power.empty != Notice::None);
        if has.0 && !had.0 || has.1 && !had.1 {
            feedback::play(Signal::Attention.pattern());
        }
        had = has;
        if shell.is_off() {
            // Nobody wants the job any more, and what was chosen last is written on the way out.
            rounds.go(shell, guests, foreman);
            chosen.look(shell);
            power::turn_off();
        }
        if power::is_cut() {
            // A key turns it on again.
            while keys.closed() != 0 {
                Timer::after_millis(20).await;
            }
            keys.close().await;
            restart(Mode::Normal).await;
        }
    }
}

/// The key of the person, for what is not a job of the shell.
fn shell_permit() -> Option<Permit> {
    handed()
}

/// The numbers of the jobs come from the programs.
struct ByPrograms<'g>(&'g mut Host<App>);

/// What is answered whatever screen is on, beside what the programs answer today.
struct Answers;

impl Knows for Answers {
    const KNOWN: Operations = Operations::of(&[
        Operation::ArrowsList,
        Operation::ArrowsReset,
        Operation::ArrowsSet,
        Operation::CrashDelete,
        Operation::CrashList,
        Operation::CrashRead,
        Operation::DolphinGoUp,
        Operation::DolphinRead,
        Operation::DolphinSet,
        Operation::FavoritesAdd,
        Operation::FavoritesList,
        Operation::FavoritesMove,
        Operation::FavoritesRemove,
        Operation::FindRead,
        Operation::FindSave,
        Operation::FindStart,
        Operation::FindStop,
        Operation::HomeOpen,
        Operation::LockNow,
        Operation::LockOpen,
        Operation::LockRead,
        Operation::MenuAdd,
        Operation::MenuList,
        Operation::MenuMove,
        Operation::MenuRemove,
        Operation::MenuReset,
        Operation::NoticeList,
    ]);
}

impl Numbers<App> for ByPrograms<'_> {
    fn order(&mut self, shell: &mut Shell<App>) -> Option<Order<oxiflipper_ui::Ticket>> {
        self.0.order(shell)
    }

    fn number_beside(&mut self) -> u32 {
        self.0.number_beside()
    }

    fn tell(&mut self, number: u32, told: Told<Found>, shell: &mut Shell<App>) {
        self.0.tell(number, told, shell);
    }

    fn back(&mut self, shell: &mut Shell<App>, now: u64) {
        self.0.back(shell, Instant::from_millis(now));
    }
}

/// The colors of the display, for whoever mirrors it.
const COLORS: (u32, u32) = (0x00FF_8C29, 0x001B_120C);

/// What each round needs to know of the one before.
struct Rounds {
    pairing: oxiflipper_area_connection::Pairing,
    news: oxiflipper_area_home::News,
    news_of_settings: oxiflipper_area_settings::News,
}

impl Rounds {
    #[inline(never)]
    fn begin(shell: &mut Shell<App>, guests: &mut Guests) -> Self {
        if let Some(wiped) = guests.lock.bring_back(shell, millis(Instant::now())) {
            come(shell, oxiflipper_area_settings::wiped(wiped));
        }
        shell.welcome();
        Self {
            pairing: oxiflipper_area_connection::Pairing::default(),
            news: oxiflipper_area_home::News::new(shell),
            news_of_settings: oxiflipper_area_settings::News::new(shell),
        }
    }

    /// All that there is to do before anybody waits again. Apart from the loop, which would keep the room for it.
    #[inline(never)]
    fn go(&mut self, shell: &mut Shell<App>, guests: &mut Guests, foreman: &Foreman) {
        guests.host.turn(shell, COLORS);
        foreman.round_with(shell, &mut ByPrograms(guests.host));
        guests.notices.look(shell);
        if let Some(is_locked) = guests.lock.follow(shell) {
            guests.roles.set_closed(is_locked);
        }
        if let Some(error) = guests.home.look(&mut shell.favorites, &mut shell.home) {
            come(shell, oxiflipper_area_settings::not_saved(error));
        }
        guests.home.tell(shell);
        let clock = Instant::now().as_secs();
        if let Some(arrival) = oxiflipper_area_home::gift(&mut shell.settings, &mut shell.home, clock) {
            come(shell, arrival);
        }
        let link = handed::<oxiflipper_area_connection::Link<'static>>();
        core::hint::black_box(self.pairing.follow(shell, link));
        self.answer(shell, guests);
        if guests.offer.is_shown() {
            core::hint::black_box(guests.offer.look(|weighed| core::ptr::from_ref(weighed).addr()));
        }
        guests.roles.set_me(guise::put_on(&shell.settings, &handed()));
        oxiflipper_catalog::tv_colors(system(shell.app()), &shell.settings.look);
    }

    /// What a program asks for and needs no screen. Nobody passes these on yet.
    #[inline(never)]
    fn answer(&mut self, shell: &mut Shell<App>, guests: &mut Guests) {
        let Ok(request) = handed::<Request<'static>>().read_for::<Answers>() else { return };
        let mut give = |reply: Reply<'_>| reply.by::<Answers>().write(&mut Writer::new(handed()));
        let has = |name: &str| oxiflipper_shortcuts::find(name).is_some();
        _ = core::hint::black_box(oxiflipper_area_home::answer(shell, &request, &has, &mut give));
        if let Some(arrival) = oxiflipper_area_settings::question(handed::<Operation>(), handed()) {
            come(shell, arrival);
        }
        if let Ok(arrival) =
            oxiflipper_area_connection::question(&handed::<ConnectionForget<'_>>(), handed(), guests.links)
        {
            come(shell, arrival);
        }
        self.news.look(shell, &mut |changed| _ = core::hint::black_box(core::ptr::from_ref(&changed).addr()));
        self.news_of_settings
            .look(shell, &mut |changed| _ = core::hint::black_box(core::ptr::from_ref(&changed).addr()));
        let (finder, battery) = (guests.finder, ports::battery::Kept.charge().percent);
        oxiflipper_area_find::set(finder, &system(shell.app()).options.find);
        finder.end(shell.goes_on(Beside::Beacon));
        _ = core::hint::black_box((
            oxiflipper_area_find::turn(shell, finder, handed(), handed()),
            oxiflipper_area_find::answer(finder, battery, handed(), &request, &mut give),
            oxiflipper_area_find::wants_card(finder),
        ));
    }
}

fn come(shell: &mut Shell<App>, arrival: oxiflipper_ui::Arrival) {
    core::hint::black_box(shell.come(arrival).is_ok());
}

/// Tells the shell what a job says. Everything that the shell does is on top of the loop, and what a job says is large, so
/// the loop does not get it.
#[inline(never)]
fn hear(foreman: &Foreman, host: &mut Host<App>, shell: &mut Shell<App>, cx: &mut Context<'_>) -> Poll<()> {
    foreman.poll_news(cx).map(|heard| foreman.hear(heard, shell, &mut ByPrograms(host)))
}

/// There is one of them. A second one is on the stack for a moment while it is made, so a task that did this would need the
/// room for that each time that it runs.
#[inline(never)]
pub fn shell(
    place: &'static mut MaybeUninit<Shell<App>>,
    begun: Begun<Areas, Rooms>,
    store: &Store,
) -> &'static mut Shell<App> {
    let shell = Shell::new_in(place, || over(System::with(begun)), chosen::first(store));
    (shell.has.volume, shell.has.light, shell.has.turn_off) = (true, true, true);
    shell
}

/// Apart, because the text of the time is made in there.
#[inline(never)]
fn look_at_the_device(shell: &mut Shell<App>) {
    shell.condition = Some(condition::now(&shell.settings.clock));
}

/// The clock of the interface goes round every 49 days, which it allows for.
fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}
