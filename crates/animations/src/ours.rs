// SPDX-License-Identifier: GPL-3.0-only

//! The dolphin of the firmware, for when nothing plays from the card. It is the puppet of the design system, and what it
//! does is written down in `moves` as a few numbers, so it never jumps from one pose to another: a key turns it from
//! wherever it is just then.
//!
//! It lives by the time since the last key. First it looks where that was, then it does something of its own now and then,
//! gets sleepy, and sleeps before the light of the display goes off. In the dark nothing of it moves, so nothing has to be
//! drawn.

mod moves;
mod things;
mod upright;

use core::cell::Cell;

use oxiflipper_design::{
    Area, Canvas, Drawing, FRAME, Key, LINE, Line, Moment, Motion, Weight,
    dolphin::{
        Dolphin, Eye, Mood, sine,
        water::{Sea, Splash, Wading, nearest, turns},
    },
    drawing,
};
use oxiflipper_packs::Tail;
use oxiflipper_stays::Stays;

pub use things::{Hour, Thing};

use crate::{balloon, balloon_size};
use moves::{
    BLOWS, COMES_UP, DIPS, DIVES, DOZES, FOLLOWS, LOOKS_AROUND, Move, PUSHES, Pose, REJOICES, SLAPS, STRETCHES, SWIMS,
    TURNS, WAKES, WORRIES, looks, quick, soft,
};

/// What it does next. After that it lives on by itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Does {
    /// Nothing special.
    Rests,
    /// It looks where the key is. When it was asleep it wakes up first.
    Looks(Key),
    /// Once, out of the water and in again.
    Leaps,
}

/// How things are around it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct World {
    pub hour: Hour,
    /// It is warm at the charger.
    pub is_charging: bool,
    /// Nobody did anything with it for days.
    pub is_weary: bool,
    /// The points that it has. When there are more than the last time that somebody saw it, something worked.
    pub points: u32,
}

/// What it says.
#[derive(Clone, Copy)]
pub struct Says<'a> {
    pub words: &'a str,
    /// In front of the mark of Right, when that key does something about it.
    pub press: Option<&'a str>,
    /// What is wrong. Without one it is good news, and it is glad.
    pub thing: Option<Thing>,
    /// For so long after a key, in milliseconds.
    pub lasts: Option<u32>,
}

/// The mark and not its name, because the name is another one when the device is held another way.
const TO_RIGHT: Drawing = drawing!("#..." "##.." "###." "####" "###." "##.." "#...");

/// What it says, as its bubble has it.
struct Bubble {
    lines: Line,
    /// Where the mark of Right is, from the left of its letters.
    mark: Option<i32>,
}

impl Bubble {
    fn of(says: Says<'_>) -> Self {
        let (words, press) = (says.words, says.press);
        // The spaces are the place of the mark.
        let lines =
            press.map_or_else(|| Line::of(words), |press| Line::from_format(format_args!("{words}\n{press}    ")));
        Self { lines, mark: press.map(|press| Weight::Regular.width(press) + 4) }
    }

    fn size(&self) -> (i32, i32) {
        balloon_size(self.lines.as_str())
    }

    /// The size is never more than the display, so a place inside it stays.
    fn draw(&self, canvas: &mut Canvas<'_>, (x, y): (i32, i32), tail: Tail) {
        let (wide, tall) = self.size();
        let x = x.min(canvas.width() - wide).max(0);
        balloon(canvas, x, y, self.lines.as_str(), Some(tail));
        if let Some(mark) = self.mark {
            canvas.draw(&TO_RIGHT, x + 4 + mark, y + tall - LINE);
        }
    }
}

/// The dolphin, between two pictures.
#[derive(Stays)]
pub struct Ours {
    does: Does,
    since: u32,
    /// How it was as that began.
    from: Option<Seen>,
    /// How it was in the last picture of it. A key turns it from there, whatever it was doing.
    seen: Cell<Option<Seen>>,
}

/// What the person saw of it last.
#[derive(Clone, Copy, Stays)]
struct Seen {
    /// When, and since when it was there all the time.
    at: u32,
    opened: u32,
    points: u32,
    /// Something had worked as it came.
    is_proud: bool,
    is_asleep: bool,
    /// How much of the time its water stood still, in milliseconds.
    stood: u32,
    /// The row of the water.
    row: f32,
    dolphin: Dolphin,
    /// How much of the thing beside it is out of the water, from 0 to 1.
    thing: f32,
    splash: Splash,
}

const SIZE: f32 = 48.0;
/// How it lies in the water, in degrees: its heading, how it is bent, and how it holds its head.
const FLOATS_UP: f32 = 7.0;
const FLOATS_BENT: f32 = 20.0;
const FLOATS_NOD: f32 = 6.0;
/// The surface is this far under the middle of its body. So one sees its back, its fin, its eye and its beak, and not its
/// belly nor its tail.
const FLOATS: i32 = 1;
/// From the middle to its tail and to its beak.
const BEHIND: i32 = 38;
const AHEAD: i32 = 20;

/// All of it since the last key, in milliseconds. It gets sleepy, and sooner at night, and the light of the display goes off
/// 30 seconds after the key. By then it moves no more.
const SLEEPY: u32 = 20_000;
const SLEEPY_AT_NIGHT: u32 = 11_000;
const SLOWS: u32 = 27_000;
const STANDS: u32 = 30_000;
/// What it does of its own: when the first thing begins, and how long after it the next one does.
const FIRST: u32 = 3_400;
const EACH: u32 = 5_600;
/// How long it takes to turn from what it did to what it does now, and to swim to where it belongs.
const TURNS_TO: f32 = 260.0;
const GOES_TO: f32 = 700.0;
/// How long it flies, and how long it is under the water before it comes up.
const FLIES: u32 = 1_100;
const UNDER: u32 = 240;
/// Without a picture for so long, the person saw something else meanwhile.
const AWAY: u32 = 400;

impl Default for Ours {
    fn default() -> Self {
        Self::new()
    }
}

impl Ours {
    pub const fn new() -> Self {
        Self { does: Does::Rests, since: 0, from: None, seen: Cell::new(None) }
    }

    pub fn turns_to(&mut self, does: Does, now: u32) {
        (self.does, self.since, self.from) = (does, now, self.seen.get());
    }

    /// All that there is of it, on the whole canvas. The upper line is for the clock and the battery.
    pub fn draw(&self, canvas: &mut Canvas<'_>, world: World, says: Option<Says<'_>>) {
        let moment = canvas.moment();
        let is_still = moment.motion == Motion::Less;
        let mut score = self.play(moment, world, says);
        let (row, dolphin) = if canvas.is_portrait() {
            upright::draw(canvas, &mut score, world, says)
        } else {
            across(canvas, &mut score, world, says)
        };
        if !is_still {
            if score.time < STANDS {
                canvas.moves(FRAME);
            }
            let last = score.splashes.iter().filter(|splash| splash.is_on(score.clock));
            let splash = last.min_by_key(|splash| score.clock.wrapping_sub(splash.at)).copied().unwrap_or(Splash::NONE);
            let seen =
                Seen { at: moment.now, points: world.points, row, dolphin, thing: score.thing, splash, ..score.seen };
            self.seen.set(Some(seen));
        }
    }

    /// Works out what it does now.
    fn play(&self, moment: Moment, world: World, says: Option<Says<'_>>) -> Score {
        let now = moment.now;
        let seen = self.seen.get();
        // It was there all the time, unless another screen came and went.
        let is_new = seen.is_none_or(|seen| {
            let ago = now.wrapping_sub(seen.at);
            ago > AWAY && moment.age < ago
        });
        let opened = seen.filter(|_| !is_new).map_or(now.wrapping_sub(moment.age), |seen| seen.opened);
        let is_proud = match seen {
            Some(seen) if is_new => world.points > seen.points,
            Some(seen) => seen.is_proud,
            None => false,
        };
        let (since, open) = (now.wrapping_sub(self.since), now.wrapping_sub(opened));
        let comes = open < since;
        let time = since.min(open);
        let from = self.from.filter(|_| !comes);

        // Once it sleeps all of it gets slower, until it stands.
        let part = time.saturating_sub(SLOWS).min(STANDS - SLOWS) as f32 / (STANDS - SLOWS) as f32;
        let slowed = SLOWS + (part * (1.0 - part / 2.0) * (STANDS - SLOWS) as f32) as u32;
        let lives = if time < SLOWS { time } else { slowed };
        let stood = from.map_or(0, |from| from.stood).wrapping_add(time - lives);
        let sleepy = if world.hour == Hour::Night { SLEEPY_AT_NIGHT } else { SLEEPY };
        let is_glad_of_news = says.is_some_and(|says| says.thing.is_none());
        let is_asleep = lives >= sleepy + DOZES.long && !is_glad_of_news;

        let mut score = Score {
            from,
            time,
            clock: now.wrapping_sub(stood),
            pose: rests(world),
            splashes: [Splash::NONE; 4],
            leap: None,
            wonder: None,
            said: says.map_or(0.0, |_| 1.0),
            thing: 0.0,
            pushed: 0.0,
            is_asleep,
            seen: Seen {
                at: now,
                opened,
                points: world.points,
                is_proud,
                is_asleep,
                stood,
                row: 0.0,
                dolphin: Dolphin::new(0.0, 0.0, SIZE),
                thing: 0.0,
                splash: Splash::NONE,
            },
        };
        if let Some(from) = from {
            score.splashes[0] = from.splash;
        }

        // What is said is gone after a while, and it swims back to the middle.
        let quiet =
            says.and_then(|says| says.lasts).map(|lasts| lives.saturating_sub(lasts)).filter(|quiet| *quiet > 0);
        if let Some(quiet) = quiet {
            score.said = 1.0 - soft((quiet as f32 + 1.0) / 1_800.0);
            score.pose.beat += 14.0 * (1.0 - soft((quiet as f32 - 1_100.0) / 700.0));
        }
        if says.is_some_and(|says| says.thing.is_some()) {
            let before = from.map_or(0.0, |from| from.thing);
            let here = before + (1.0 - before) * soft(lives as f32 / 520.0);
            score.thing = quiet.map_or(here, |quiet| 1.0 - soft(quiet as f32 / 700.0));
        }
        if moment.motion == Motion::Less {
            score.rest(says.is_some() && quiet.is_none(), is_glad_of_news);
            return score;
        }

        let does = if !comes {
            self.does
        } else if is_proud {
            Does::Leaps
        } else {
            Does::Rests
        };
        // What it does before it lives by itself again.
        let mut busy = 0;
        match does {
            Does::Leaps => {
                // One that was not there leaps out of the water at once.
                let dives = if comes || from.is_none() { 0 } else { DIVES.long };
                let (lands, up) = (dives + FLIES, dives + FLIES + UNDER);
                score.leap = Some(lives as i32 - dives as i32);
                if lives < dives {
                    score.add(&DIVES, lives);
                } else if lives >= lands {
                    score.add(&COMES_UP, lives.saturating_sub(up));
                }
                score.hit(lives, dives + 130, -24, 3);
                // Its head goes in first, and its tail last.
                score.hit(lives, lands - 280, 14, 2);
                score.hit(lives, lands - 90, 21, 3);
                busy = up + COMES_UP.long;
            }
            Does::Rests | Does::Looks(_) if comes => {
                score.add(&COMES_UP, lives);
                busy = COMES_UP.long;
            }
            Does::Rests => {}
            Does::Looks(key) if from.is_some_and(|from| from.is_asleep) => {
                score.add(&WAKES, lives);
                let eye = &mut score.pose.dolphin.eye;
                if (640..1_200).contains(&lives) {
                    (eye.ahead, eye.up) = match key {
                        Key::Up => (0.0, 1.0),
                        Key::Down => (0.0, -2.0),
                        Key::Left => (-2.0, 0.0),
                        Key::Right | Key::Ok | Key::Back => (1.0, 0.0),
                    };
                }
                busy = WAKES.long;
            }
            Does::Looks(key) => {
                score.add(looks(key), lives);
                busy = looks(key).long;
            }
        }
        if is_glad_of_news {
            if lives > busy.saturating_sub(300) {
                score.add(&REJOICES, lives);
            }
        } else if says.is_some() && quiet.is_none() {
            if let Some(worries) = lives.checked_sub(busy) {
                let worries = worries % WORRIES.long;
                score.add(&WORRIES, worries);
                // The thing goes with the push, and comes back.
                let (at, long) = PUSHES;
                let pushed = worries.saturating_sub(at) as f32 / long as f32;
                score.pushed = 3.0 * quick(4.0 * pushed) * (1.0 - soft(pushed));
            }
        } else {
            score.live(lives, now.wrapping_sub(time), sleepy, says.is_some(), world);
        }
        if !is_asleep {
            let lid = &mut score.pose.dolphin.eye.lid;
            *lid = lid.max(blink(score.clock));
        }
        score
    }
}

/// On its side, where the display is wide: it floats, and what is under the water is not seen. Gives the row of the water and
/// how the dolphin is, for the next picture.
fn across(canvas: &mut Canvas<'_>, score: &mut Score, world: World, says: Option<Says<'_>>) -> (f32, Dolphin) {
    let is_still = canvas.moment().motion == Motion::Less;
    let layout = Layout::of(canvas, score.said);

    // Where it floats, and how the water has it there.
    let place = quick(score.time as f32 / GOES_TO);
    let row = score.from.map_or(layout.row, |from| from.row + (layout.row - from.row) * place);
    for splash in &mut score.splashes[1..] {
        splash.x += nearest(layout.x) as i16;
    }
    let sea = Sea::new(nearest(row), score.clock, if is_still { &[] } else { &score.splashes });
    let mut dolphin = score.dolphin(is_still);
    let (ahead, up) = dolphin.at;
    // Under the water and in the air the swell does nothing to it.
    let floats = (1.0 - up.abs() / 14.0).max(0.0);
    let x = layout.x + ahead * layout.reach;
    // To get its head up it lets its tail down.
    dolphin.heading += sea.slope(x) * floats + 1.4 * up.clamp(0.0, 8.0) * floats;
    dolphin.at = (x, row - FLOATS as f32 - up + sea.sinks(x) * floats);
    dolphin = score.turned(dolphin);
    let flies = score.leap.filter(|time| (0..FLIES as i32).contains(time)).map(|time| time as f32 / FLIES as f32);
    if let Some(part) = flies {
        dolphin = flight(&layout, part, dolphin);
    }

    let sky = Area::new(0, LINE, canvas.width(), sea.row - LINE);
    if says.is_none() {
        world.hour.draw(canvas, sky, score.clock);
    }
    let mut beside = None;
    if world.is_charging && says.is_none() {
        let y = sea.row - 7 + nearest(sea.sinks(114.0));
        things::put(canvas, &things::BUOY, 108, y);
        beside = Some(Wading::floats(114.0, 6.0));
    }
    if world.is_charging {
        things::steam(canvas, sea.row, &layout.warm, score.clock);
    }
    match score.wonder {
        Some((Wonder::Calf, part)) => calf(canvas, &layout, part),
        Some((Wonder::Star, part)) => things::star(canvas, sky, part),
        None => {}
    }
    dolphin.draw(canvas);
    sea.draw_drops(canvas);
    if let Some(part) = flies {
        drips(canvas, &sea, &layout, part, dolphin);
    }
    if let Some(thing) = says.and_then(|says| says.thing) {
        let thing = thing.drawing(score.clock);
        let left = nearest(layout.x) + AHEAD;
        let x = left + (canvas.width() - left - thing.width()) / 2 + nearest(score.pushed);
        let half = (thing.width() / 2) as f32;
        let middle = x as f32 + half;
        let sinks = sea.sinks(middle) + (1.0 - score.thing) * (thing.height() + 4) as f32;
        things::put(canvas, thing, x, sea.row - thing.height() + 5 + nearest(sinks));
        beside = (score.thing > 0.4).then_some(Wading::floats(middle, half));
    }
    let surface = row + 1.0 + sea.sinks(dolphin.at.0);
    Sea { wading: &[dolphin.wades(surface), beside], ..sea }.draw(canvas);
    if score.is_asleep {
        let (x, y) = dolphin.at;
        things::snores(canvas, (nearest(x) + AHEAD - 2, nearest(y) - 14), score.clock);
    }
    if let Some(says) = says.filter(|_| score.said >= 1.0) {
        layout.say(canvas, &Bubble::of(says));
    }
    (row, dolphin)
}

/// What it does now, before anybody knows how large the display is.
struct Score {
    from: Option<Seen>,
    /// Since the last key, or since it came.
    time: u32,
    /// Of the water, and of all that goes round.
    clock: u32,
    pose: Pose,
    /// The first one is from before the key. The others are as far from where the dolphin floats as they say.
    splashes: [Splash; 4],
    /// How long ago it left the water for its leap, in milliseconds. It is less than 0 before that.
    leap: Option<i32>,
    wonder: Option<(Wonder, f32)>,
    /// How much of its place is that of a dolphin that says something, from 0 to 1.
    said: f32,
    thing: f32,
    /// How far the thing is from its place, in dots.
    pushed: f32,
    is_asleep: bool,
    seen: Seen,
}

/// What is seen seldom.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wonder {
    /// A small one leaps over it.
    Calf,
    /// A star falls.
    Star,
}

/// How it floats when nothing goes on.
fn rests(world: World) -> Pose {
    let mut dolphin =
        Dolphin { heading: FLOATS_UP, bend: FLOATS_BENT, nod: FLOATS_NOD, ..Dolphin::new(0.0, 0.0, SIZE) };
    if world.is_weary {
        (dolphin.at.1, dolphin.nod, dolphin.tail, dolphin.fin) = (-1.5, -3.0, -12.0, 25.0);
        dolphin.eye.lid = 0.4;
    } else if world.hour == Hour::Night {
        dolphin.eye.lid = 0.2;
    }
    if world.is_charging {
        // It lies back.
        (dolphin.at.1, dolphin.heading) = (dolphin.at.1 - 1.5, 9.0);
    }
    Pose { dolphin, beat: 0.0, wave: 0.0, hop: 0.0, glad: 0.0 }
}

impl Score {
    fn add(&mut self, what: &Move, time: u32) {
        what.add(&mut self.pose, time);
        for hit in what.hits {
            self.splash(time, hit.at(), i16::from(hit.ahead), hit.over, hit.strength);
        }
    }

    fn hit(&mut self, time: u32, at: u32, ahead: i16, strength: u8) {
        self.splash(time, at, ahead, 0, strength);
    }

    fn splash(&mut self, time: u32, at: u32, x: i16, over: u8, strength: u8) {
        let Some(ago) = time.checked_sub(at) else { return };
        let splash = Splash { at: self.clock.wrapping_sub(ago), x, over, strength };
        // An older one that is over makes room. There are never more than three at once.
        if splash.is_on(self.clock)
            && let Some(place) = self.splashes[1..].iter_mut().find(|place| !place.is_on(self.clock))
        {
            *place = splash;
        }
    }

    /// What it does by itself: something now and then, and then it falls asleep. `began` is another number each time.
    fn live(&mut self, lives: u32, began: u32, sleepy: u32, was_worried: bool, world: World) {
        if let Some(dozes) = lives.checked_sub(sleepy) {
            return self.add(&DOZES, dozes);
        }
        let is_calm = world.is_charging || world.is_weary;
        let mut is_busy = false;
        if let Some(own) = lives.checked_sub(FIRST).filter(|_| !was_worried) {
            let (turn, time) = (own / EACH, own % EACH);
            let what = match any(began.wrapping_add(turn)) % 14 {
                0 if !is_calm => &FOLLOWS,
                _ if turn == 0 && world.hour == Hour::Morning && !is_calm => &STRETCHES,
                _ => {
                    const ALL: [&Move; 6] = [&BLOWS, &SWIMS, &LOOKS_AROUND, &SLAPS, &DIPS, &TURNS];
                    // One after the other, from any of them on. A calm one only does the first of each two.
                    let at = (any(began) + turn) as usize;
                    ALL[if is_calm { at % 2 * 2 } else { at % ALL.len() }]
                }
            };
            // It ends what it began before it gets sleepy.
            if lives - time + what.long <= sleepy && time < what.long + 1_000 {
                self.add(what, time);
                is_busy = time < what.long;
                if core::ptr::eq(what, &FOLLOWS) {
                    let wonder = if world.hour == Hour::Night { Wonder::Star } else { Wonder::Calf };
                    self.wonders(wonder, time);
                }
            }
        }
        if world.is_charging && lives > 2_000 && !is_busy {
            self.pose.glad = 1.0;
        } else if lives > 2_200 && !is_busy {
            // Its eye is never at rest for long.
            let eye = &mut self.pose.dolphin.eye;
            match any(self.clock / 1_900) % 8 {
                0 => eye.ahead += 1.0,
                1 => eye.up += 1.0,
                2 => eye.ahead -= 1.0,
                _ => {}
            }
        }
    }

    fn wonders(&mut self, wonder: Wonder, time: u32) {
        let (begins, long) = match wonder {
            Wonder::Calf => (320, 1_440),
            Wonder::Star => (480, 640),
        };
        let part = time.saturating_sub(begins) as f32 / long as f32;
        if time > begins && part < 1.0 {
            self.wonder = Some((wonder, part));
        }
        if wonder == Wonder::Calf {
            self.hit(time, begins + 120, -46, 1);
            self.hit(time, begins + long - 120, 46, 2);
        }
    }

    /// On its way there from how it was as the key went down.
    fn turned(&self, dolphin: Dolphin) -> Dolphin {
        let Some(Seen { dolphin: from, .. }) = self.from else { return dolphin };
        let time = self.time as f32;
        let mix = |from: f32, to: f32, part: f32| from + (to - from) * part;
        // The first picture after the key has some of it already, and its eye all of it.
        let (part, place) = (quick((time + 50.0) / TURNS_TO), quick(time / GOES_TO));
        let eye = Eye { lid: mix(from.eye.lid, dolphin.eye.lid, part), ..dolphin.eye };
        let at = (mix(from.at.0, dolphin.at.0, place), mix(from.at.1, dolphin.at.1, place));
        Dolphin { at, eye, ..from.toward(&dolphin, part) }
    }

    /// What there is to see of it when nothing moves.
    fn rest(&mut self, is_said: bool, is_glad: bool) {
        self.clock = 0;
        self.from = None;
        self.splashes = [Splash::NONE; 4];
        let whole = |is_there: bool| if is_there { 1.0 } else { 0.0 };
        (self.said, self.thing) = (whole(is_said), whole(is_said && self.thing > 0.0));
        if is_glad {
            self.pose.glad = 1.0;
        } else if is_said {
            WORRIES.add(&mut self.pose, 0);
        } else if self.is_asleep {
            DOZES.add(&mut self.pose, DOZES.long);
        }
    }

    /// The pose with all that goes round, as the clock of the water has it.
    fn dolphin(&self, is_still: bool) -> Dolphin {
        let Pose { mut dolphin, beat, wave, hop, glad } = self.pose;
        if glad > 0.5 {
            dolphin.eye.mood = Mood::Glad;
        }
        if is_still {
            return dolphin;
        }
        let round = |each: u32| sine(turns(self.clock, each));
        // Its breath lifts it, and more when it sleeps.
        dolphin.at.1 += hop * round(1_040).abs();
        if self.is_asleep {
            dolphin.at.1 += 1.3 * round(4_800);
        } else {
            // It rolls as it swims: its head comes up, its back follows, then its fin, and it sinks a little.
            let rolls = |late: f32| sine(turns(self.clock, 3_400) - late);
            dolphin.at.1 += 1.5 * rolls(0.25);
            dolphin.heading += 3.5 * rolls(0.0);
            dolphin.nod += 2.5 * rolls(-0.08);
            dolphin.tail -= 2.0 * rolls(0.1);
        }
        dolphin.tail += 4.0 * round(2_900) + beat * round(560);
        dolphin.heading -= 0.12 * beat * round(560);
        dolphin.fin += 5.0 * round(3_800) + wave * round(440);
        dolphin
    }
}

/// Now and then its lid goes down, and never at the same distance.
fn blink(clock: u32) -> f32 {
    const EACH: u32 = 3_100;
    const LASTS: u32 = 200;
    let begins = 300 + any(clock / EACH) % 2_500;
    match (clock % EACH).checked_sub(begins) {
        Some(time @ 0..LASTS) => (2.0 - (time as f32 - 100.0).abs() / 50.0).clamp(0.0, 1.0),
        _ => 0.0,
    }
}

/// A number that nobody can tell from the one before it.
const fn any(seed: u32) -> u32 {
    let mixed = (seed ^ seed >> 15).wrapping_mul(0x2c1b_3c6d);
    let mixed = (mixed ^ mixed >> 12).wrapping_mul(0x297a_2d39);
    mixed ^ mixed >> 15
}

/// Where all of it is on a display that lies on its side.
struct Layout {
    /// The middle of the dolphin, and the row of the water.
    x: f32,
    row: f32,
    /// How much of the way of a move there is room for.
    reach: f32,
    /// Where it is warm.
    warm: [i32; 3],
}

impl Layout {
    /// `said` is how much it is where it says something, from 0 to 1.
    fn of(canvas: &Canvas<'_>, said: f32) -> Self {
        let (width, height) = (canvas.width(), canvas.height());
        let middle = (width - AHEAD + BEHIND) as f32 / 2.0;
        let aside = (BEHIND + 1) as f32;
        let row = (height - 18) as f32 + 2.0 * said;
        Self { x: middle + (aside - middle) * said, row, reach: 1.0 - 0.6 * said, warm: [10, 24, 100] }
    }

    fn say(&self, canvas: &mut Canvas<'_>, bubble: &Bubble) {
        let (wide, _) = bubble.size();
        let left = nearest(self.x) + AHEAD + 4;
        bubble.draw(canvas, (left + (canvas.width() - left - wide).max(0) / 2, LINE + 2), Tail::LeftBottom);
    }
}

/// How deep the middle of its body is at both ends of its leap.
const DEEP: f32 = 22.0;

/// Goes from the left to the right over the water, and points where it goes.
fn flight(layout: &Layout, part: f32, dolphin: Dolphin) -> Dolphin {
    /// In dots, from one end to the other, and what stays free over the middle of its body.
    const FAR: f32 = 60.0;
    const TOP: f32 = 21.0;
    let rise = (layout.row + DEEP - TOP).min(52.0);
    let at = (layout.x - 6.0 + FAR * (part - 0.5), layout.row + DEEP - rise * 4.0 * part * (1.0 - part));
    // It bends the other way as it goes in.
    let heading = 66.0 - 132.0 * part;
    let tail = 20.0 * sine(part * 1.5 + 0.25);
    Dolphin { at, heading, bend: 48.0, tail, nod: 0.0, fin: 25.0, width: 1.0, eye: Eye::GLAD, ..dolphin }
}

/// Drops fall from its belly and its tail while it is over the water, and stay behind.
fn drips(canvas: &mut Canvas<'_>, sea: &Sea<'_>, layout: &Layout, part: f32, dolphin: Dolphin) {
    const LAST: f32 = 320.0;
    for drop in 0..9 {
        let left = 0.2 + 0.075 * drop as f32;
        let ago = (part - left) * FLIES as f32;
        if (0.0..LAST).contains(&ago) {
            let (x, y) = flight(layout, left, dolphin).at;
            let (behind, under) = [(26.0, 4.0), (9.0, 9.0), (-6.0, 7.0)][drop % 3];
            sea.draw_drop(canvas, (x - behind, y + under), ago);
        }
    }
}

/// A small one leaps over the large one.
fn calf(canvas: &mut Canvas<'_>, layout: &Layout, part: f32) {
    let rise = 46.0;
    let at = (layout.x - 1.0 + 104.0 * (part - 0.5), layout.row + 11.0 - rise * 4.0 * part * (1.0 - part));
    let heading = 58.0 - 116.0 * part;
    Dolphin { heading, bend: 44.0, tail: 14.0 * sine(part * 3.0), ..Dolphin::new(at.0, at.1, 23.0) }.draw(canvas);
}
