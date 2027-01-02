// SPDX-License-Identifier: GPL-3.0-only

//! The light of three colors and the one behind the display, or the three LEDs that a person put in its place.

use core::convert::Infallible;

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
    time::rest,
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
        state.look(Instant::now());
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

#[embassy_executor::task(name = "light", embassy_executor = oxiflipper_firmware_lasting)]
pub async fn run(bus: &'static Bus, motor: &'static Turns<Motor>) {
    let mut lights = Lights::off(Told::NOTHING);
    loop {
        let Err(error) = shine(bus, motor, &mut lights).await;
        TROUBLE.lock(|trouble| *trouble = Some(Trouble::NoAnswer));
        // The device works in the dark too, so it goes on. The LEDs are not of this part, and keep what they have.
        log::say!(Level::Warning, "light", "it does not answer: {error:?}");
        Timer::after_secs(1).await;
        lights = Lights::off(lights.told);
    }
}

impl State {
    /// What all of them show, and when to look again for a color that has to stay until then.
    fn look(&mut self, now: Instant) -> (Shown, Instant) {
        let mut layers = self.layers;
        layers.is_display_lit = self.display.unwrap_or(layers.is_display_lit);
        let mut stays = Instant::MAX;
        if let Some((color, _)) = self.own.filter(|(_, end)| now < *end) {
            (layers.screen, layers.guest.color) = (None, Some(color));
        } else {
            let said = self.said.map(|(pattern, since)| Saying::of(&pattern, since.as_millis() as u32));
            let start = self.start.map(|color| Saying { color, light: Light::Steady, since: 0 });
            let (screen, again) = self.seen.next(said.or(layers.screen).or(start), now.as_millis());
            layers.screen = screen;
            stays = again.map_or(stays, Instant::from_millis);
        }
        (layers.shown(), stays)
    }
}

/// What both lights show and were told.
struct Lights {
    shown: Shown,
    /// How bright the person wants the one of three colors, from 0 to 100.
    strength: u8,
    /// Since when that one shows it.
    since: Instant,
    /// What its registers were told: red, green and blue, and which of them an engine has.
    registers: ([u8; 3], u8),
    /// What the part has to hear for it.
    tells: Tells,
    /// How bright the display is on its way, and where that ends. From 0 to 255, as the next one.
    level: u8,
    end: u8,
    /// What the part was told about the display, which is dark when other LEDs have its place.
    white: u8,
    look: Option<Look>,
    /// Where a rainbow is in its round, and since when.
    hue: u8,
    moved: Instant,
    told: Told,
    has_night: bool,
    goes_out: bool,
    /// What was last looked at, for who is alone with them.
    looked: Option<(Shown, u8)>,
    /// When something is over, or goes on.
    next: Instant,
}

/// An engine without a program is dark, so the registers have the light meanwhile.
struct Tells {
    still: [light::Write; 3],
    programs: [Program; 3],
    /// How many of the steps have to be done: none, those of the registers, or all.
    steps: usize,
}

/// How much red, green and blue there is in this when it is full.
fn color_of(glow: Glow) -> [u8; 3] {
    match glow {
        Glow::Dark => [0; 3],
        Glow::Still(color) | Glow::Blinks(color) => color.into(),
        Glow::Says(Saying { color, .. }) => light::mix(color),
    }
}

impl Lights {
    fn off(told: Told) -> Self {
        Self {
            shown: Shown { glow: Glow::Dark, display: 0, way: Way::Quick, is_forced: false },
            strength: 0,
            since: Instant::MIN,
            registers: ([0; 3], 0),
            tells: Tells { still: [[0; 2]; 3], programs: [Program::NOTHING; 3], steps: 0 },
            level: 0,
            end: 0,
            white: 0,
            look: None,
            hue: 0,
            moved: Instant::MIN,
            told,
            has_night: false,
            goes_out: false,
            looked: None,
            next: Instant::MIN,
        }
    }

    /// What both have to be at this moment. What is over by now is forgotten.
    fn look(&mut self, now: Instant) {
        let (shown, comfort) = STATE.lock(|state| {
            let mut next = Instant::MAX;
            // Only one of the two is there.
            if let Some((pattern, since)) = &state.said
                && !pattern.lasts()
            {
                next = *since + Duration::from_millis(pattern.length().into());
                if next <= now {
                    (state.said, next) = (None, Instant::MAX);
                }
            }
            if let Some((_, end)) = state.own {
                next = end;
                if next <= now {
                    (state.own, next) = (None, Instant::MAX);
                }
            }
            let (shown, stays) = state.look(now);
            self.next = next.min(stays);
            self.look = state.colors.map(|look| state.trial.map_or(look, Look::Still));
            self.goes_out = state.layers.is_dark;
            (shown, if shown.is_forced { Comfort::MOST } else { state.comfort })
        });
        self.tells.steps = if (self.shown.glow, self.strength) == (shown.glow, comfort.status) {
            0
        } else {
            self.show(shown.glow, comfort.status)
        };
        self.shown = shown;
        self.has_night = comfort.night.is_some() && self.shown.display != 0;
        let minute = self.has_night.then(calendar::now).map(|now| u16::from(now.hour) * 60 + u16::from(now.minute));
        self.end = (u16::from(comfort.display(minute)) * u16::from(self.shown.display) / 255) as u8;
        self.level = self.shown.way.towards(self.level, self.end);
    }

    /// How much red, green and blue there is now.
    fn level(&self, now: Instant) -> [u8; 3] {
        let part = |part: u8, most: u8| (u16::from(part) * u16::from(most) / u16::from(FULL)) as u8;
        let strength = (u16::from(self.strength.min(100)) * u16::from(FULL) / 100) as u8;
        let level = match self.shown.glow {
            // Between two flashes, where it is for most of the time.
            Glow::Dark | Glow::Blinks(_) => 0,
            Glow::Still(_) => FULL,
            Glow::Says(Saying { light, .. }) => {
                light.level(now.saturating_duration_since(self.since).as_millis() as u32)
            }
        };
        color_of(self.shown.glow).map(|color| part(part(color, strength), level))
    }

    /// Makes what the part has to hear for this, after which it goes on by itself, and gives how many steps that takes.
    fn show(&mut self, glow: Glow, strength: u8) -> usize {
        let now = Instant::now();
        let from = self.level(now);
        let color = color_of(glow);
        let mut is_by_engine = !matches!(glow, Glow::Still(_)) && (glow != Glow::Dark || from != [0; 3]);
        for (at, program) in self.tells.programs.iter_mut().enumerate() {
            let peak = (u16::from(color[at]) * u16::from(strength.min(100)) / 100) as u8;
            let made = match glow {
                Glow::Says(Saying { light, .. }) => Program::of(at as u8, light, peak),
                Glow::Blinks(_) => Some(Program::blink(at as u8, peak)),
                _ => Some(Program::fade(at as u8, from[at], GOES_OUT)),
            };
            is_by_engine &= made.is_some();
            *program = made.unwrap_or(Program::NOTHING);
        }
        (self.shown.glow, self.strength, self.since) = (glow, strength, now);
        let still = if is_by_engine { from } else { self.level(now) };
        let [_, map] = if is_by_engine { engine::BY_ENGINE } else { engine::BY_REGISTER };
        self.registers = (still, map);
        self.tells.still = light::mixed(still, 100);
        if is_by_engine { STEPS } else { 2 }
    }

    /// What the other LEDs have to show, when they do not yet.
    fn colors(&mut self, now: Instant) -> Option<[Rgb; LIGHTS]> {
        // It stands still in the dark.
        if let Some(Look::Moves(rainbow)) = self.look
            && self.level != 0
        {
            let stays = Duration::from_millis(rainbow.stays());
            if now >= self.moved + stays {
                (self.hue, self.moved) = (rainbow.after(self.hue), now);
            }
            self.next = self.next.min(self.moved + stays);
        }
        self.lacks()
    }

    fn lacks(&self) -> Option<[Rgb; LIGHTS]> {
        self.told.lacks(self.look.map(|look| look.shown(self.hue, self.level)))
    }

    /// All of it was told. Says whether somebody who is alone with them waits to hear that the part has it.
    fn is_shown(&mut self, now: Instant) -> bool {
        const STEP: Duration = Duration::from_millis(Way::STEP);
        const MINUTE: Duration = Duration::from_secs(60);
        let (is_told, is_there) = (self.lacks().is_none(), self.level == self.end);
        let is_alone = STATE.lock(|state| {
            if is_told && self.look.is_none() {
                state.has_wire = state.colors.is_some();
            }
            state.layers.guest.is_alone
        });
        if self.goes_out && self.level == 0 && is_told {
            WENT_OUT.signal(());
        }
        if !is_there || !is_told {
            self.next = self.next.min(now + STEP);
        }
        // The night may begin or end meanwhile.
        if self.has_night {
            self.next = self.next.min(now + MINUTE);
        }
        let alone = is_alone.then_some((self.shown, self.white));
        let is_new = is_there && self.looked != alone;
        if is_new {
            self.looked = alone;
        }
        is_new && is_alone
    }

    /// What the part has, when that is not what it was told.
    fn differs(&self, has: [u8; 5]) -> Option<Wrong> {
        let ([red, green, blue], map) = self.registers;
        // By their names in its data sheet.
        const NAMES: [&str; 5] = ["LP5562 B_PWM", "LP5562 G_PWM", "LP5562 R_PWM", "LP5562 W_PWM", "LP5562 LED_MAP"];
        let all = NAMES.into_iter().zip([blue, green, red, self.white, map]).zip(has);
        let ((what, expected), measured) = all.into_iter().find(|((_, expected), measured)| measured != expected)?;
        Some(Wrong { what: Text::of(what), measured: measured.into(), expected: expected.into() })
    }
}

/// What it takes to give the three engines something to do.
const STEPS: usize = 11;

async fn shine(bus: &Bus, motor: &Turns<Motor>, lights: &mut Lights) -> Result<Infallible, Error> {
    const SETTLES: Step<'static> = Step::Wait(engine::SETTLES as u16);
    let mut ended = Ok(());
    // It may not say that it heard the first.
    for steps in [&[Step::Write(&light::RESET)][..], &[Step::Set(&light::START), Step::Wait(light::READY_AFTER as u16)]]
    {
        ended = bus.run(ADDRESS, steps, &mut []).await;
    }
    ended?;
    lights.moved = Instant::now();
    loop {
        lights.look(Instant::now());
        {
            let Tells { still, programs: [red, green, blue], steps } = &lights.tells;
            let color: [_; STEPS] = [
                Step::Set(still),
                Step::Set(&[engine::BY_REGISTER, engine::HOLD, engine::IDLE]),
                SETTLES,
                Step::Write(&engine::LOAD),
                SETTLES,
                Step::Write(red.bytes()),
                Step::Write(green.bytes()),
                Step::Write(blue.bytes()),
                Step::Write(&engine::READY),
                SETTLES,
                Step::Set(&[engine::RUN, engine::BY_ENGINE]),
            ];
            let white = if lights.look.is_some() { 0 } else { lights.level };
            let display = light::display(white);
            let display = [Step::Write(&display)];
            for steps in [&color[..*steps], &display[..usize::from(white != lights.white)]] {
                bus.run(ADDRESS, steps, &mut []).await?;
            }
            lights.white = white;
        }
        let now = Instant::now();
        if lights.tells.steps == STEPS {
            lights.since = now;
        }
        if let Some(colors) = lights.colors(now)
            && strip::send(motor, colors).await
        {
            lights.told.tell(colors);
        }
        if lights.is_shown(now) {
            let mut has = [0; 5];
            let asks = [Step::Read(light::COLOR, 3), Step::Read(light::DISPLAY, 1), Step::Read(light::MAP, 1)];
            bus.run(ADDRESS, &asks, &mut has).await?;
            TROUBLE.lock(|trouble| *trouble = lights.differs(has).map(Trouble::Wrong));
        }
        rest(&CHANGED, lights.next).await;
    }
}
