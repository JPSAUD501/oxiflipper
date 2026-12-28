// SPDX-License-Identifier: GPL-3.0-only

//! All that flies, runs and goes by, with no time and no display in it. It goes on in steps of a dot. The numbers are
//! from the ledger, which has them from Momentum's game. A place is the top left corner of a thing, and a thing that
//! comes in from the right is still beside the display. Upright the hall is higher, and what is over that of Momentum has a
//! place under zero, so the floor and all that is on it stay the same.

use oxiflipper_kit::Random;

/// Where the flyer is, from the left.
pub const FLYER: i32 = 37;
pub const FLYER_HEIGHT: i32 = 15;
const LOWEST: i32 = 49;
pub const ROCKET_WIDTH: i32 = 26;
const ROCKET_HEIGHT: i32 = 12;
/// A rocket that is farther away than this is only announced.
pub const IN_SIGHT: i32 = 128;
const COIN: i32 = 7;
/// From one coin to the next.
const APART: i32 = 8;
/// As much as there is between the highest place of a flyer and the floor.
const SMOKE: usize = 56;
/// Steps for each metre.
pub const METER: u32 = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Square,
    Wave,
    Slope,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnWall {
    Vent,
    Door,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Scientist {
    /// From the left, in half dots.
    x: i32,
    /// To the left in each step, in half dots.
    pace: i32,
    pub is_down: bool,
}

/// What comes in from the right after a step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum New {
    OnWall(OnWall),
    /// The corner of the shape, down and to the right.
    Coins(Shape, i32, i32),
    /// Its top.
    Rocket(i32),
    /// How many half dots it goes in each step.
    Scientist(i32),
}

/// What a step did that the person has to know.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Went {
    On,
    Hit,
}

/// A few things of a kind. One that finds no room does not come.
#[derive(Clone)]
struct Few<T, const ROOM: usize>([Option<T>; ROOM]);

impl<T: Copy, const ROOM: usize> Few<T, ROOM> {
    const fn new() -> Self {
        Self([None; ROOM])
    }

    fn all(&self) -> impl Iterator<Item = T> {
        self.0.iter().copied().flatten()
    }

    fn add(&mut self, new: T) {
        if let Some(place) = self.0.iter_mut().find(|place| place.is_none()) {
            *place = Some(new);
        }
    }

    /// Moves them, or takes away what is over.
    fn go(&mut self, mut each: impl FnMut(T) -> Option<T>) {
        self.0.iter_mut().for_each(|place| *place = place.take().and_then(&mut each));
    }
}

#[derive(Clone)]
pub struct World {
    /// How much higher the hall is than Momentum's.
    pub higher: i32,
    /// The top of the flyer.
    pub y: i32,
    speed: f32,
    /// In steps.
    pub distance: u32,
    /// Those of this game.
    pub coins: u32,
    flying: Few<Place, 30>,
    rockets: Few<Place, 5>,
    scientists: Few<Scientist, 6>,
    smoke: Few<Place, SMOKE>,
    on_wall: Few<(OnWall, i32), 3>,
}

impl Shape {
    /// Where each coin is from the corner, in coins.
    const fn coins(self) -> &'static [(i32, i32)] {
        match self {
            Self::Square => &[(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1), (0, 2), (1, 2), (2, 2)],
            Self::Wave => &[(0, 1), (1, 2), (2, 3), (3, 2), (4, 1), (5, 0), (6, 1), (7, 2)],
            Self::Slope => &[(0, 0), (1, 1), (2, 2), (3, 3), (4, 4)],
        }
    }
}

impl OnWall {
    pub const fn width(self) -> i32 {
        match self {
            Self::Vent => 12,
            Self::Door => 27,
        }
    }

    pub const fn top(self) -> i32 {
        match self {
            Self::Vent => 14,
            Self::Door => 36,
        }
    }
}

impl Scientist {
    const WIDTH: i32 = 9;
    const LYING_WIDTH: i32 = 14;

    pub const fn place(&self) -> Place {
        Place { x: self.x / 2, y: if self.is_down { 54 } else { 49 } }
    }

    pub const fn looks_right(&self) -> bool {
        self.pace <= 2
    }

    fn knocked(self, smoke: &Few<Place, SMOKE>) -> Self {
        let is_under = |smoke: Place| {
            (self.x..=self.x + 2 * Self::WIDTH).contains(&(2 * smoke.x)) && (LOWEST..=63).contains(&smoke.y)
        };
        if self.is_down || !smoke.all().any(is_under) {
            return self;
        }
        // It goes away with the ground.
        Self { pace: 2, is_down: true, ..self }
    }

    fn gone(mut self) -> Option<Self> {
        if !self.is_down && self.x < 2 * 64 {
            self.pace = 1;
        }
        self.x -= self.pace;
        let width = if self.is_down { Self::LYING_WIDTH } else { Self::WIDTH };
        (self.x > -2 * width).then_some(self)
    }
}

/// How many steps are between two chances of a rocket.
const fn rocket_gap(distance: u32) -> u32 {
    if distance < 5_000 { (1_280_000 - 232 * distance) / 5_000 } else { 24 }
}

const fn is_hit(flyer: i32, rocket: Place) -> bool {
    // Only its front half counts.
    25 <= rocket.x && rocket.x <= 45 && flyer - ROCKET_HEIGHT <= rocket.y && rocket.y <= flyer + FLYER_HEIGHT
}

impl World {
    pub const fn new() -> Self {
        Self {
            higher: 0,
            y: 32,
            speed: 0.0,
            distance: 0,
            coins: 0,
            flying: Few::new(),
            rockets: Few::new(),
            scientists: Few::new(),
            smoke: Few::new(),
            on_wall: Few::new(),
        }
    }

    /// The device was turned. What flew is gone, and before the first step the flyer is in the middle.
    pub fn fit(&mut self, higher: i32) {
        if higher != self.higher {
            self.higher = higher;
            self.y = if self.distance == 0 { 32 - higher / 2 } else { self.y.max(-higher) };
            (self.flying, self.rockets) = (Few::new(), Few::new());
        }
    }

    pub const fn meters(&self) -> u32 {
        self.distance / METER
    }

    pub fn coins_in_sight(&self) -> impl Iterator<Item = Place> {
        self.flying.all()
    }

    pub fn rockets(&self) -> impl Iterator<Item = Place> {
        self.rockets.all()
    }

    pub fn scientists(&self) -> impl Iterator<Item = Scientist> {
        self.scientists.all()
    }

    pub fn smoke(&self) -> impl Iterator<Item = Place> {
        self.smoke.all()
    }

    /// Each with its left side.
    pub fn on_wall(&self) -> impl Iterator<Item = (OnWall, i32)> {
        self.on_wall.all()
    }

    pub fn step(&mut self, is_up: bool) -> Went {
        self.fly(is_up);
        self.distance = self.distance.saturating_add(1);

        let flyer = self.y;
        self.flying.go(|Place { x, y }| {
            if (30..=48).contains(&x) && (flyer - COIN..=flyer + FLYER_HEIGHT).contains(&y) {
                self.coins += 1;
                return None;
            }
            (x > 1 - COIN).then_some(Place { x: x - 1, y })
        });
        self.smoke.go(|Place { x, y }| (y <= 62).then_some(Place { x, y: y + 2 }));
        self.scientists.go(|scientist| scientist.knocked(&self.smoke).gone());
        let mut has_hit = false;
        self.rockets.go(|rocket| {
            has_hit |= is_hit(flyer, rocket);
            let x = rocket.x - 2;
            (x >= -ROCKET_WIDTH).then_some(Place { x, ..rocket })
        });
        self.on_wall.go(|(kind, x)| (x > 1 - kind.width()).then_some((kind, x - 1)));
        if has_hit { Went::Hit } else { Went::On }
    }

    /// The height is a whole number, and what is left over is lost each time, toward the top.
    fn fly(&mut self, is_up: bool) {
        self.speed += if is_up { -0.4 } else { 0.3 };
        self.y = ((self.y + self.higher) as f32 + self.speed) as i32 - self.higher;
        if !(-self.higher..=LOWEST).contains(&self.y) {
            (self.y, self.speed) = (self.y.clamp(-self.higher, LOWEST), 0.0);
        }
    }

    /// The smoke of this step, from 0 to 3 dots to the right.
    pub fn puff(&mut self, aside: i32) {
        self.smoke.add(Place { x: FLYER + aside, y: self.y + FLYER_HEIGHT - 1 });
    }

    /// Asks chance what comes after this step.
    pub fn arrive(&mut self, is_up: bool, random: &mut Random) {
        if self.distance.is_multiple_of(64) && random.below(3) == 0 {
            self.add(New::OnWall(if random.below(7) == 0 { OnWall::Door } else { OnWall::Vent }));
        }
        if self.distance.is_multiple_of(48) && random.below(2) == 0 {
            let shape = match random.below(3) {
                0 => Shape::Square,
                1 => Shape::Wave,
                _ => Shape::Slope,
            };
            let down = random.below((24 + self.higher) as u32) as i32 - self.higher;
            self.add(New::Coins(shape, down, random.below(16) as i32));
        }
        // Twice as many where there is twice as much room to get past them.
        let is_higher = self.higher > 0;
        if self.distance.is_multiple_of(rocket_gap(self.distance)) && (is_higher || random.below(2) == 0) {
            self.add(New::Rocket(random.below((52 + self.higher) as u32) as i32 - self.higher));
        }
        let free = self.scientists.0.iter().filter(|place| place.is_none()).count();
        if (0..free).any(|_| random.below(100) == 0) {
            self.add(New::Scientist(1 + random.below(4) as i32));
        }
        if is_up {
            self.puff(random.below(4) as i32);
        }
    }

    pub fn add(&mut self, new: New) {
        match new {
            New::OnWall(OnWall::Vent) => self.on_wall.add((OnWall::Vent, 160)),
            New::OnWall(OnWall::Door) => self.on_wall.add((OnWall::Door, 151)),
            New::Coins(shape, down, right) => {
                // Those that are on their way out of the display take no room.
                let there = self.flying.all().filter(|coin| coin.x > 0).count();
                if there + shape.coins().len() <= 15 {
                    for (x, y) in shape.coins() {
                        self.flying.add(Place { x: 127 + right + x * APART, y: down + y * APART });
                    }
                }
            }
            New::Rocket(y) => {
                let rocket = Place { x: 2 * IN_SIGHT, y };
                if self.leaves_a_way(rocket) {
                    self.rockets.add(rocket);
                }
            }
            New::Scientist(pace) => self.scientists.add(Scientist { x: 2 * 127, pace, is_down: false }),
        }
    }

    /// Whether a flyer can be at some height while this rocket and those next to it go by. Momentum sends two that
    /// nobody can get past, now and then.
    fn leaves_a_way(&self, rocket: Place) -> bool {
        // As the front half of one counts for 21 dots, one that is farther away than that is over before.
        let next = |other: &Place| rocket.x - other.x < 21;
        let at_once = |rocket: Place| Place { x: 45, ..rocket };
        (-self.higher..=LOWEST).any(|flyer| {
            let mut all = self.rockets.all().filter(next).chain([rocket]);
            !all.any(|rocket| is_hit(flyer, at_once(rocket)))
        })
    }
}

#[cfg(test)]
mod tests {
    use std::vec::Vec;

    use super::*;

    fn numbers(text: &str) -> Vec<i32> {
        text.split_whitespace().map(|number| number.parse().expect("a number")).collect()
    }

    /// Whether OK is down in each step.
    fn keys(text: &str) -> Vec<bool> {
        let lengths = numbers(text).into_iter().enumerate();
        lengths.flat_map(|(at, length)| std::iter::repeat_n(at % 2 == 1, length as usize)).collect()
    }

    /// Each with the step after which it is there.
    fn came(text: &str) -> Vec<(usize, New)> {
        let one = |text: &str| {
            let words: Vec<&str> = text.split(' ').collect();
            let number = |at: usize| words[at].parse::<i32>().expect("a number");
            let new = match words[1] {
                "vent" => New::OnWall(OnWall::Vent),
                "door" => New::OnWall(OnWall::Door),
                "square" => New::Coins(Shape::Square, number(2), number(3)),
                "wave" => New::Coins(Shape::Wave, number(2), number(3)),
                "slope" => New::Coins(Shape::Slope, number(2), number(3)),
                "rocket" => New::Rocket(number(2)),
                "scientist" => New::Scientist((words[2].parse::<f32>().expect("a pace") * 2.0) as i32),
                other => panic!("what is a {other}?"),
            };
            (number(0) as usize, new)
        };
        text.split(", ").map(one).collect()
    }

    /// All that is there, as the recorder writes it.
    fn seen(world: &World) -> Vec<String> {
        let mut all = Vec::new();
        all.extend(world.coins_in_sight().filter(|coin| coin.x > 0).map(|coin| format!("coin {} {}", coin.x, coin.y)));
        all.extend(
            world.rockets().map(
                |Place { x, y }| {
                    if x > IN_SIGHT { format!("alert 121 {y}") } else { format!("missile {x} {y}") }
                },
            ),
        );
        all.extend(world.on_wall().map(|(kind, x)| {
            let name = if kind == OnWall::Vent { "air_vent" } else { "door" };
            format!("{name} {x} {}", kind.top())
        }));
        all.extend(world.scientists().map(|scientist| {
            let Place { x, y } = scientist.place();
            let name = match (scientist.is_down, scientist.looks_right()) {
                (true, _) => "dead_scientist",
                (_, true) => "scientist_right",
                _ => "scientist_left",
            };
            format!("{name} {x} {y}")
        }));
        all
    }

    /// Who came in, once for each place that chance can give to all of the smoke, and the steps in which they fell.
    struct Person {
        now: [Option<Scientist>; 4],
        fell: [Option<i32>; 4],
    }

    #[test]
    fn a_game_goes_as_in_momentum() {
        for case in oxiflipper_golden::open("apps/jetpack").cases().iter().filter(|case| case.find("came").is_some()) {
            let name = case.name();
            let came = came(case.get("came"));
            let over = case.get("over").parse().expect("a step");
            // The recorder does not know where chance put the smoke.
            let mut worlds = [const { World::new() }; 4];
            let mut people: Vec<Person> = Vec::new();
            let mut coins = Vec::new();
            for (step, is_up) in (1..=over).zip(keys(case.get("keys"))) {
                if step == over {
                    let mut ours = seen(&worlds[0]);
                    let mut theirs: Vec<&str> = case.get("seen").split(", ").collect();
                    // Who fell is only known later.
                    ours.retain(|text| !text.contains("scientist"));
                    theirs.retain(|text| !text.contains("scientist"));
                    ours.sort_unstable();
                    theirs.sort_unstable();
                    assert_eq!(ours, theirs, "{name}");
                }
                let before = worlds[0].coins;
                let went = worlds.each_mut().map(|world| world.step(is_up))[0];
                assert_eq!(went == Went::Hit, step == over, "{name}, step {step}");
                // Also in the step in which it ends.
                if worlds[0].coins > before {
                    coins.push(format!("{step}:{}", worlds[0].coins));
                }
                for person in &mut people {
                    for ((now, fell), world) in person.now.iter_mut().zip(&mut person.fell).zip(&worlds) {
                        let before = now.is_some_and(|one| !one.is_down);
                        let after = now.map(|one| one.knocked(&world.smoke));
                        if before && after.is_some_and(|one| one.is_down) {
                            *fell = Some(step as i32);
                        }
                        *now = after.and_then(Scientist::gone);
                    }
                }
                for (_, new) in came.iter().filter(|(when, _)| *when == step) {
                    if let New::Scientist(pace) = *new {
                        let one = Scientist { x: 2 * 127, pace, is_down: false };
                        people.push(Person { now: [Some(one); 4], fell: [None; 4] });
                    }
                    worlds.iter_mut().for_each(|world| world.add(*new));
                }
                if is_up {
                    worlds.iter_mut().zip(0..).for_each(|(world, aside)| world.puff(aside));
                }
            }
            assert_eq!(coins.join(" "), case.get("coins"), "{name}");
            // Each one falls in one of the steps between the first and the last that chance can make of it, or maybe not
            // at all. What happens in the last step of the game nobody saw.
            let never = i32::MAX;
            let mut fell = numbers(case.get("knocked"));
            let mut spans: Vec<_> = people.iter().map(|person| person.fell.map(|step| step.unwrap_or(never))).collect();
            spans.sort_unstable_by_key(|steps| steps.iter().max().copied());
            for steps in spans {
                let is_in = |step: &i32| steps.iter().min() <= Some(step) && Some(step) <= steps.iter().max();
                match fell.iter().position(is_in) {
                    Some(at) => _ = fell.remove(at),
                    None => assert!(steps.iter().any(|step| *step >= over as i32), "{name}: {steps:?}"),
                }
            }
            assert!(fell.is_empty(), "{name}: nobody falls in {fell:?}");
        }
    }

    #[test]
    fn the_flyer_goes_up_and_down_as_in_momentum() {
        for case in oxiflipper_golden::open("apps/jetpack").cases().iter().filter(|case| case.find("heights").is_some())
        {
            let mut world = World::new();
            let ours = keys(case.get("keys")).into_iter().map(|is_up| {
                world.step(is_up);
                world.y
            });
            assert_eq!(ours.collect::<Vec<_>>(), numbers(case.get("heights")), "{}", case.name());
        }
    }

    #[test]
    fn rockets_may_come_when_they_do_in_momentum() {
        let golden = oxiflipper_golden::open("apps/jetpack");
        let theirs = golden.cases()[0].get("chances");
        let ours = (1..=6_000).filter(|step: &u32| step.is_multiple_of(rocket_gap(*step))).map(|step| step as i32);
        assert_eq!(ours.collect::<Vec<_>>(), numbers(theirs));
    }

    #[test]
    fn two_rockets_leave_a_way_between_them_or_over_them() {
        // The first one leaves the lower half, and nothing else.
        for (second, comes) in [(37, false), (40, false), (41, true), (12, true), (30, true)] {
            let mut world = World::new();
            world.add(New::Rocket(12));
            world.rockets.go(|rocket| Some(Place { x: rocket.x - 20, ..rocket }));
            world.add(New::Rocket(second));
            assert_eq!(world.rockets().count(), 1 + usize::from(comes), "at {second}");
        }
    }
}
