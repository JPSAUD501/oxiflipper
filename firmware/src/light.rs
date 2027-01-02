// SPDX-License-Identifier: GPL-3.0-only

//! The light of three colors and the one behind the display, or the three LEDs that a person put in its place.

use core::convert::Infallible;

use embassy_futures::select::select;
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_design::{Color, FULL, Light, Pattern, Text};
use oxiflipper_parts::{
    engine::{self, Program},
    light::{self, ADDRESS, Way},
};
use oxiflipper_ports::bench::{Refused, Wrong};
use oxiflipper_services::{
    battery::Use,
    colors::{LIGHTS, Look, Rgb, Told},
    glow::{Comfort, Glow, Guest, Layers, Saying, Seen, Shown},
    log::Level,
};

use crate::{
    bus::{Bus, Error, Step},
    calendar, log,
    shared::Motor,
    strip,
    turns::Turns,
};

/// How the screen wants both to be.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Wish {
    pub says: Option<Saying>,
    pub is_display_lit: bool,
    pub is_calling: bool,
}

impl Wish {
    /// From what the shell says now, and since when.
    pub fn of(says: Option<(Pattern, u32)>, is_display_lit: bool) -> Self {
        Self {
            says: says.map(|(pattern, since)| Saying::of(&pattern, since)),
            is_display_lit,
            is_calling: says.is_some_and(|(pattern, _)| pattern.insists),
        }
    }
}

struct State {
    layers: Layers,
    /// How far the start is, until the screen says something.
    start: Option<Color>,
    /// What a job says over the screen, since when.
    said: Option<(Pattern, Instant)>,
    /// The same in a color of its own, up to then.
    own: Option<(Rgb, Instant)>,
    /// How a job wants the light of the display, whatever the screen says.
    display: Option<bool>,
    /// What both of these have shown.
    seen: Seen,
    comfort: Comfort,
    /// What the LEDs that the person put there show.
    colors: Option<Look>,
    /// Whether the pin of the motor is their wire. It still is when the person no longer has them, until they are off.
    has_wire: bool,
    /// The same as `colors`, while the person tries colors out.
    trial: Option<[Rgb; LIGHTS]>,
}

static STATE: CriticalSectionMutex<State> = CriticalSectionMutex::new(State {
    layers: Layers {
        screen: None,
        is_display_lit: false,
        is_calling: false,
        guest: NO_GUEST,
        battery: None,
        alarm: None,
        is_dark: false,
    },
    // The drivers go. Before that it was green, from the part that starts this firmware.
    start: Some(Color::White),
    said: None,
    own: None,
    display: None,
    seen: Seen::NOTHING,
    comfort: Comfort::MOST,
    colors: None,
    has_wire: false,
    trial: None,
});
/// No light goes out faster than the eye follows, in milliseconds.
pub const GOES_OUT: u32 = 160;
/// Nobody but the firmware sets the lights.
pub const NO_GUEST: Guest = Guest { color: None, display: None, is_alone: false, blinks: false };
/// What was wrong when a guest that is alone last set them.
static TROUBLE: CriticalSectionMutex<Option<Trouble>> = CriticalSectionMutex::new(None);
static CHANGED: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static WENT_OUT: Signal<CriticalSectionRawMutex, ()> = Signal::new();

#[derive(Clone)]
enum Trouble {
    NoAnswer,
    Wrong(Wrong),
}

fn change(act: impl FnOnce(&mut State)) {
    STATE.lock(|state| {
        act(state);
        // Now, because it can be gone again before the task looks.
        look(state, Instant::now());
    });
    CHANGED.signal(());
}

/// The start came to its next step. It counts for nothing any more once the screen is there.
pub fn starts(step: Color) {
    change(|state| state.start = state.start.and(Some(step)));
}

pub fn wish(wish: Wish) {
    change(|state| {
        state.start = None;
        state.layers.screen = wish.says;
        state.layers.is_display_lit = wish.is_display_lit;
        state.layers.is_calling = wish.is_calling;
    });
}

/// How an app that is on the screen sets both, or a test of them.
pub fn lend(guest: Guest) {
    TROUBLE.lock(|trouble| *trouble = None);
    change(|state| state.layers.guest = guest);
}

/// Why the lights are not as the guest that is alone wants them, as far as the part said so by now.
#[expect(dead_code, reason = "no test is opened yet")]
pub fn check() -> Result<(), Refused> {
    match TROUBLE.lock(|trouble| trouble.clone()) {
        None => Ok(()),
        Some(Trouble::NoAnswer) => Err(Refused::Failed),
        Some(Trouble::Wrong(wrong)) => Err(Refused::Wrong(wrong)),
    }
}

/// Says this over the screen. One that lasts goes on until there is another, or none.
pub fn say(pattern: Option<Pattern>) {
    let now = Instant::now();
    change(|state| {
        (state.said, state.own) = (pattern.map(|pattern| (pattern, now)), None);
        // With none, whoever said something is gone.
        state.display = state.display.filter(|_| pattern.is_some());
    });
}

/// The same with one light in this color, for so many milliseconds.
pub fn shine_in(color: Rgb, milliseconds: u16) {
    let end = Instant::now() + Duration::from_millis(milliseconds.into());
    change(|state| (state.said, state.own) = (None, Some((color, end))));
}

/// The light of the display is on, or off, until [`say`] has nothing more to say.
pub fn keep_display(is_lit: bool) {
    change(|state| state.display = Some(is_lit));
}

/// The person pressed a key, and sees what it does.
pub fn wake() {
    if STATE.lock(|state| state.display == Some(false)) {
        change(|state| state.display = None);
    }
}

pub fn battery(does: Option<Use>) {
    change(|state| state.layers.battery = does);
}

/// Whether the lights of an alarm that rings are on, and none when it does not ring.
pub fn alarm(is_lit: Option<bool>) {
    change(|state| state.layers.alarm = is_lit);
}

/// The device is about to turn off, and nothing lights any more.
pub fn turn_off() {
    change(|state| state.layers.is_dark = true);
}

/// Waits until that is done, for who restarts the device after it. The LEDs of any color would go on with what they show
/// through an update and the recovery, which know nothing of them. It takes 0.2 s, and has no end when the part of the
/// lights does not answer, so it wants a limit.
pub async fn went_out() {
    WENT_OUT.wait().await;
}

/// How the person likes it.
pub fn set_comfort(comfort: Comfort) {
    change(|state| state.comfort = comfort);
}

pub fn comfort() -> Comfort {
    STATE.lock(|state| state.comfort)
}

/// The person has LEDs of any color behind the display, and this is what they show. None is for the light that every
/// Flipper has.
pub fn set_colors(colors: Option<Look>) {
    change(|state| {
        state.colors = colors;
        state.has_wire |= colors.is_some();
    });
}

/// They show these for now, and what the settings say again with none. Without the LEDs it does nothing.
#[expect(dead_code, reason = "no area that is open shows colors to choose from")]
pub fn try_colors(lights: Option<[Rgb; LIGHTS]>) {
    change(|state| state.trial = lights);
}

/// Whether the pin of the motor is the wire of those LEDs.
pub fn has_colors() -> bool {
    STATE.lock(|state| state.has_wire)
}

#[embassy_executor::task(name = "light")]
pub async fn run(bus: &'static Bus, motor: &'static Turns<Motor>) {
    let mut told = Told::default();
    loop {
        let Err(error) = shine(bus, motor, &mut told).await;
        TROUBLE.lock(|trouble| *trouble = Some(Trouble::NoAnswer));
        // The device works in the dark too, so it goes on.
        log::say!(Level::Warning, "light", "it does not answer: {error:?}");
        Timer::after_secs(1).await;
    }
}

/// When what is said now is over, if it ends by itself. A pattern that is over is forgotten.
fn end_of_said(now: Instant) -> Option<Instant> {
    let end = |(pattern, since): &(Pattern, Instant)| {
        (!pattern.lasts()).then(|| *since + Duration::from_millis(pattern.length().into()))
    };
    STATE.lock(|state| {
        state.said = state.said.filter(|said| end(said).is_none_or(|end| now < end));
        state.own = state.own.filter(|(_, end)| now < *end);
        // Only one of them is there.
        state.own.map(|(_, end)| end).or(state.said.as_ref().and_then(end))
    })
}

/// What all of them show, and when to look again for a color that has to stay until then.
fn look(state: &mut State, now: Instant) -> (Shown, Option<Instant>) {
    let layers = Layers { is_display_lit: state.display.unwrap_or(state.layers.is_display_lit), ..state.layers };
    if let Some((color, _)) = state.own.filter(|(_, end)| now < *end) {
        let guest = Guest { color: Some(color), ..layers.guest };
        return (Layers { screen: None, guest, ..layers }.shown(), None);
    }
    let said = state.said.map(|(pattern, since)| Saying::of(&pattern, since.as_millis() as u32));
    let start = state.start.map(|color| Saying { color, light: Light::Steady, since: 0 });
    let (screen, again) = state.seen.next(said.or(layers.screen).or(start), now.as_millis());
    (Layers { screen, ..layers }.shown(), again.map(Instant::from_millis))
}

/// The light of three colors, as the part was told to have it.
struct Lamp {
    glow: Glow,
    /// How bright the person wants it, from 0 to 100.
    strength: u8,
    since: Instant,
    /// What the registers were told: red, green and blue, and which of them an engine has.
    told: ([u8; 3], u8),
}

impl Lamp {
    const OFF: Self = Self { glow: Glow::Dark, strength: 0, since: Instant::MIN, told: ([0; 3], 0) };

    /// How much red, green and blue there is now.
    fn level(&self, now: Instant) -> [u8; 3] {
        let part = |part: u8, most: u8| (u16::from(part) * u16::from(most) / u16::from(FULL)) as u8;
        let strength = (u16::from(self.strength.min(100)) * u16::from(FULL) / 100) as u8;
        match self.glow {
            // Between two flashes, where it is for most of the time.
            Glow::Dark | Glow::Blinks(_) => [0; 3],
            Glow::Still(color) => <[u8; 3]>::from(color).map(|color| part(color, strength)),
            Glow::Says(Saying { color, light, .. }) => {
                let level = light.level(now.saturating_duration_since(self.since).as_millis() as u32);
                light::mix(color).map(|color| part(part(color, strength), level))
            }
        }
    }

    /// What to tell the part for this, after which it goes on by itself. None is that it does so already.
    fn show(&mut self, glow: Glow, strength: u8) -> Option<Tells> {
        if (self.glow, self.strength) == (glow, strength) {
            return None;
        }
        let from = self.level(Instant::now());
        let peaks = |color: [u8; 3]| color.map(|part| (u16::from(part) * u16::from(strength.min(100)) / 100) as u8);
        let programs = match glow {
            Glow::Still(_) => None,
            Glow::Dark => (from != [0; 3]).then(|| from.map(|level| Program::fade(level, GOES_OUT))),
            Glow::Blinks(color) => Some(peaks(color.into()).map(Program::blink)),
            Glow::Says(Saying { color, light, .. }) => {
                let [red, green, blue] = peaks(light::mix(color)).map(|peak| Program::of(light, peak));
                red.zip(green).zip(blue).map(|((red, green), blue)| [red, green, blue])
            }
        };
        *self = Self { glow, strength, since: Instant::now(), ..*self };
        let still = if programs.is_some() { from } else { self.level(Instant::now()) };
        let [_, map] = if programs.is_some() { engine::BY_ENGINE } else { engine::BY_REGISTER };
        self.told = (still, map);
        Some(Tells { still: light::mixed(still, 100), programs })
    }
}

/// An engine without a program is dark, so the registers have the light meanwhile.
struct Tells {
    still: [light::Write; 3],
    programs: Option<[Program; 3]>,
}

/// What the part has, when that is not what it was told.
async fn differs(bus: &Bus, lamp: &Lamp, white: u8) -> Result<Option<Wrong>, Error> {
    let mut has = [0; 5];
    let asks = [Step::Read(light::COLOR, 3), Step::Read(light::DISPLAY, 1), Step::Read(light::MAP, 1)];
    bus.run(ADDRESS, &asks, &mut has).await?;
    let ([red, green, blue], wanted) = lamp.told;
    // By their names in its data sheet.
    let wanted = [
        ("LP5562 B_PWM", blue),
        ("LP5562 G_PWM", green),
        ("LP5562 R_PWM", red),
        ("LP5562 W_PWM", white),
        ("LP5562 LED_MAP", wanted),
    ];
    let wrong = wanted.into_iter().zip(has).find(|((_, expected), measured)| measured != expected);
    Ok(wrong.map(|((what, expected), measured)| Wrong {
        what: Text::of(what),
        measured: measured.into(),
        expected: expected.into(),
    }))
}

async fn shine(bus: &Bus, motor: &Turns<Motor>, told: &mut Told) -> Result<Infallible, Error> {
    const SETTLES: Step<'static> = Step::Wait(engine::SETTLES as u16);
    let mut ended = Ok(());
    // It may not say that it heard the first.
    for steps in [&[Step::Write(&light::RESET)][..], &[Step::Set(&light::START), Step::Wait(light::READY_AFTER as u16)]]
    {
        ended = bus.run(ADDRESS, steps, &mut []).await;
    }
    ended?;

    const STEP: Duration = Duration::from_millis(Way::STEP);
    const MINUTE: Duration = Duration::from_secs(60);
    let (mut lamp, mut level, mut white) = (Lamp::OFF, 0, 0);
    // What was last looked at, for who is alone with them.
    let mut looked = None;
    let (mut hue, mut moved) = (0, Instant::now());
    loop {
        let now = Instant::now();
        let is_said_until = end_of_said(now);
        let (shown, stays, comfort, look, goes_out) = STATE.lock(|state| {
            let (shown, stays) = look(state, now);
            let look = state.colors.map(|look| state.trial.map_or(look, Look::Still));
            let comfort = if shown.is_forced { Comfort::MOST } else { state.comfort };
            (shown, stays, comfort, look, state.layers.is_dark)
        });
        let tells = lamp.show(shown.glow, comfort.status);
        let has_night = comfort.night.is_some() && shown.display != 0;
        let minute = has_night.then(calendar::now).map(|now| u16::from(now.hour) * 60 + u16::from(now.minute));
        let end = (u16::from(comfort.display(minute)) * u16::from(shown.display) / 255) as u8;
        level = shown.way.towards(level, end);
        let newer = if look.is_some() { 0 } else { level };
        {
            let display = light::display(newer);
            let programs = tells.as_ref().and_then(|tells| tells.programs.as_ref());
            let bytes: [_; 3] = core::array::from_fn(|at| {
                programs.and_then(|programs| programs.get(at)).map_or(([0; _], 0), |program| program.bytes(at as u8))
            });
            let [red, green, blue] = bytes.each_ref().map(|(bytes, length)| Step::Write(&bytes[..*length]));
            let all = tells.as_ref().map(|tells| {
                [
                    Step::Set(&tells.still),
                    Step::Set(&[engine::BY_REGISTER, engine::HOLD, engine::IDLE]),
                    SETTLES,
                    Step::Write(&engine::LOAD),
                    SETTLES,
                    red,
                    green,
                    blue,
                    Step::Write(&engine::READY),
                    SETTLES,
                    Step::Set(&[engine::RUN, engine::BY_ENGINE]),
                ]
            });
            let lamp = all.as_ref().map_or(&[][..], |all| if programs.is_some() { all } else { &all[..2] });
            let display = [Step::Write(&display)];
            for steps in [lamp, if white == newer { &[] } else { &display }] {
                bus.run(ADDRESS, steps, &mut []).await?;
            }
        }
        white = newer;
        if tells.is_some_and(|tells| tells.programs.is_some()) {
            lamp.since = Instant::now();
        }

        let now = Instant::now();
        // It stands still in the dark.
        let next = match look {
            Some(Look::Moves(rainbow)) if level != 0 => {
                let stays = Duration::from_millis(rainbow.stays());
                if now >= moved + stays {
                    (hue, moved) = (rainbow.after(hue), now);
                }
                Some(moved + stays)
            }
            _ => None,
        };
        let wanted = look.map(|look| look.shown(hue, level));
        if let Some(lights) = told.lacks(wanted)
            && strip::send(motor, lights).await
        {
            told.tell(lights);
        }
        let is_told = told.lacks(wanted).is_none();
        if is_told && look.is_none() {
            STATE.lock(|state| state.has_wire = state.colors.is_some());
        }

        let alone = STATE.lock(|state| state.layers.guest.is_alone).then_some((shown, white));
        if level == end && looked != alone {
            looked = alone;
            if alone.is_some() {
                let wrong = differs(bus, &lamp, white).await?;
                TROUBLE.lock(|trouble| *trouble = wrong.map(Trouble::Wrong));
            }
        }

        let is_done = level == end && is_told;
        if goes_out && level == 0 && is_told {
            WENT_OUT.signal(());
        }
        // The night may begin or end meanwhile.
        let look_again =
            [(!is_done).then_some(now + STEP), has_night.then_some(now + MINUTE), next, is_said_until, stays];
        let moment = look_again.into_iter().flatten().min().unwrap_or(Instant::MAX);
        select(CHANGED.wait(), Timer::at(moment)).await;
    }
}
