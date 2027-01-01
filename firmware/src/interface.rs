// SPDX-License-Identifier: GPL-3.0-only

//! Runs the shell: keys, time and what the jobs say go in. What the person sees, hears and feels comes out, and what is to
//! be done.

use core::{
    future::{Future, pending, poll_fn},
    mem::MaybeUninit,
    task::{Context, Poll},
};

use embassy_futures::select::{Either, Either3, Either4, select, select3, select4};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_design::{Key, Signal};
use oxiflipper_parts::{
    identity::Panel,
    keys::{BOUNCE, Contacts},
};
use oxiflipper_rescue::Mode;
use oxiflipper_services::battery::Notice;
use oxiflipper_ui::{Begun, Shell};

use crate::{
    areas::{App, Areas, waits_for_modules_on},
    calendar,
    card::Keeper,
    display, feedback,
    header::modules,
    keys::{self, Keys},
    light::{self, Wish},
    platform::{
        chosen::{self, Chosen, Keepers},
        condition,
        jobs::Foreman,
        presence::Presence,
        roles::Roles,
        rooms::Slot,
        theme::Wardrobe,
    },
    ports::store::Store,
    power,
    restart::restart,
    rooms::{Rooms, Shelves},
    shared::DisplayAndCard,
    trial::Trial,
    turns::Turns,
};

/// For as long as a contact bounces, in the time of the tasks.
const SETTLES: Duration = Duration::from_millis(BOUNCE as u64);

static TYPED: signal::Signal<CriticalSectionRawMutex, ()> = signal::Signal::new();

/// A key or a letter came from a computer. It counts as use, also when no screen takes it.
#[expect(dead_code, reason = "no program on a computer types yet")]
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
    loop {
        chosen.look(shell);
        foreman.round(shell);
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
        let (is_due, is_locked) = (shell.is_due(), shell.is_locked());
        let came = select4(
            only_if(is_due, display::is_free()),
            only_if(contacts.is_at_rest(), keys.close()),
            // The keys go before the news, or a job with much to say would keep them waiting.
            select3(TYPED.wait(), poll_fn(|cx| hear(foreman, shell, cx)), select(shelves.news(), slot.next())),
            select3(Timer::at(next), only_if(!is_locked, chosen.news()), wardrobe.news()),
        )
        .await;
        if let Either4::First(()) = came {
            if has_drawn {
                trial.shows(Instant::now());
            }
            if let Some(picture) = shell.picture() {
                display::show(picture).await;
                has_drawn = true;
            }
            continue;
        }
        let mut is_typed = false;
        let is_news = match came {
            Either4::Third(Either3::First(())) => {
                is_typed = true;
                false
            }
            Either4::Third(Either3::Second(())) => true,
            Either4::Third(Either3::Third(Either::First(how))) => {
                shell.arrived(how);
                true
            }
            Either4::Third(Either3::Third(Either::Second(card))) => {
                shell.sd_card(card);
                true
            }
            _ => false,
        };
        if is_news {
            shell.tick(millis(Instant::now()));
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
        match touch {
            Some((key, true)) => shell.down(key, millis(now)),
            Some((key, false)) => shell.up(key, millis(now)),
            None => shell.tick(millis(now)),
        }
        if is_typed {
            shell.typed(millis(now));
        }
        power::used(now.checked_sub(Duration::from_millis(shell.unused_for().into())).unwrap_or(Instant::MIN));
        // Nobody keeps the record of the lock yet, so it says that a wrong passcode could not be counted.
        if let Some(record) = shell.lock_to_keep() {
            shell.lock_is_kept(&record, false);
        }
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
            foreman.round(shell);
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

/// Tells the shell what a job says. Everything that the shell does is on top of the loop, and what a job says is large, so
/// the loop does not get it.
#[inline(never)]
fn hear(foreman: &Foreman, shell: &mut Shell<App>, cx: &mut Context<'_>) -> Poll<()> {
    foreman.poll_news(cx).map(|news| {
        shell.tell(news.number, news.told);
    })
}

/// There is one of them. A second one is on the stack for a moment while it is made, so a task that did this would need the
/// room for that each time that it runs.
#[inline(never)]
pub fn shell(
    place: &'static mut MaybeUninit<Shell<App>>,
    begun: Begun<Areas, Rooms>,
    store: &Store,
) -> &'static mut Shell<App> {
    let shell = Shell::new_in(place, || App::with(begun), chosen::first(store));
    (shell.has.volume, shell.has.light, shell.has.turn_off) = (true, true, true);
    shell
}

/// Apart, because the text of the time is made in there.
#[inline(never)]
fn look_at_the_device(shell: &mut Shell<App>) {
    shell.condition = Some(condition::now(&shell.settings.clock));
}

/// What does not count is never done.
async fn only_if<T>(counts: bool, future: impl Future<Output = T>) -> T {
    if counts { future.await } else { pending().await }
}

/// The clock of the interface goes round every 49 days, which it allows for.
fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}
