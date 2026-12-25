// SPDX-License-Identifier: GPL-3.0-only

//! The rules, in the order of Momentum's, so that the same random numbers give the same game. The space is always as
//! the display is built, 128 by 64, whichever way the device is held: only which way is up changes.

use core::f32::consts::{FRAC_PI_2, PI};

use heapless::Vec;
use oxiflipper_kit::Random;

#[cfg(test)]
mod tests;

pub const WIDTH: f32 = 128.0;
pub const HEIGHT: f32 = 64.0;

/// Milliseconds.
pub const TICK: u32 = 100;
const MOST_ROCKS: usize = 32;
const MOST_BULLETS: usize = 50;
const MOST_GIFTS: usize = 3;
/// Without burst fire.
const MOST_SHOTS: usize = 5;
/// How many ships there can be apart from the one that flies.
const MOST_SPARE: u8 = 5;
const SPARE_AT_START: u8 = 2;

const SHIP_SIZE: f32 = 4.0;
const DRONE_SIZE: f32 = 3.0;
const BULLET_SIZE: f32 = 1.5;
const GIFT_SIZE: f32 = 10.0;
/// A rock that is not larger goes away at once.
const DUST: f32 = 6.0;

/// Ticks.
const CRASH: u8 = 15;
const BULLET_LIFE: u8 = 30;
const DRONE_LIFE: u16 = 300;
/// How long a gift lies there.
pub const GIFT_WAITS: u16 = 200;

/// What moves, and comes back on the other side when it leaves the display.
#[derive(Clone, Copy)]
pub struct Body {
    pub x: f32,
    pub y: f32,
    vx: f32,
    vy: f32,
}

impl Body {
    const fn still(x: f32, y: f32) -> Self {
        Self { x, y, vx: 0.0, vy: 0.0 }
    }

    fn go(&mut self) {
        self.x = around(self.x + self.vx, WIDTH);
        self.y = around(self.y + self.vy, HEIGHT);
    }

    fn distance(&self, x: f32, y: f32) -> f32 {
        let (dx, dy) = (self.x - x, self.y - y);
        libm::sqrtf(dx * dx + dy * dy)
    }
}

fn around(mut place: f32, size: f32) -> f32 {
    while place < 0.0 {
        place += size;
    }
    while place >= size {
        place -= size;
    }
    place
}

/// Everything is round, as far as this goes.
fn do_touch((x1, y1, size1): (f32, f32, f32), (x2, y2, size2): (f32, f32, f32)) -> bool {
    let (dx, dy, sizes) = (x1 - x2, y1 - y2, size1 + size2);
    dx * dx + dy * dy < sizes * sizes
}

pub struct Ship {
    pub body: Body,
    /// Zero looks down, on a display that lies as it was built.
    pub angle: f32,
}

impl Ship {
    fn new(is_upright: bool) -> Self {
        let angle = if is_upright { FRAC_PI_2 } else { PI };
        Self { body: Body::still(WIDTH / 2.0, HEIGHT / 2.0), angle }
    }

    /// Where its nose points to.
    pub fn heading(&self) -> (f32, f32) {
        (-libm::sinf(self.angle), libm::cosf(self.angle))
    }

    const fn round(&self) -> (f32, f32, f32) {
        (self.body.x, self.body.y, SHIP_SIZE)
    }
}

pub struct Rock {
    pub body: Body,
    pub angle: f32,
    spin: f32,
    pub size: f32,
    /// What gives it its shape.
    pub shape: u8,
}

impl Rock {
    const fn round(&self) -> (f32, f32, f32) {
        (self.body.x, self.body.y, self.size)
    }
}

pub struct Bullet {
    pub body: Body,
    left: u8,
    /// The drone shot it, so it does not count against the ones of the ship.
    is_from_drone: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Shield,
    Ship,
    Burst,
    Bomb,
    Drone,
}

impl Kind {
    const ALL: [Self; 5] = [Self::Shield, Self::Ship, Self::Burst, Self::Bomb, Self::Drone];

    /// For how many ticks it is good once it is picked up. A bomb is over at once, but there is no other gift in its
    /// place for as long as this.
    pub const fn lasts(self) -> u16 {
        match self {
            Self::Burst => 200,
            _ => 400,
        }
    }
}

pub struct Gift {
    pub kind: Kind,
    pub x: f32,
    pub y: f32,
    /// It was picked up, and works.
    pub is_used: bool,
    /// Ticks, until it goes away or until it stops working.
    pub left: u16,
}

impl Gift {
    const fn round(&self) -> (f32, f32, f32) {
        (self.x, self.y, GIFT_SIZE)
    }
}

pub struct Drone {
    pub body: Body,
    /// Where it shot last.
    pub heading: (f32, f32),
    pub left: u16,
}

/// What the person does during a tick.
#[derive(Clone, Copy, Default)]
pub struct Hands {
    pub left: bool,
    pub right: bool,
    pub pushes: bool,
    pub brakes: bool,
    pub fires: bool,
}

/// What a tick brought, for whoever has to be told.
#[derive(Default)]
pub struct Tick {
    pub picked: Option<Kind>,
    /// The shield broke a rock.
    pub is_hit: bool,
    pub has_crashed: bool,
    /// The last ship is gone, and nothing goes on any more.
    pub is_end: bool,
}

pub struct Game {
    pub ship: Ship,
    /// The ships that are left after this one.
    pub spare: u8,
    pub score: u32,
    /// The last ship was hit.
    is_over: bool,
    /// The ticks until the ship that was hit is gone.
    crash: u8,
    pub is_pushing: bool,
    /// Ticks since the last shot.
    since_shot: u8,
    is_odd: bool,
    pub rocks: Vec<Rock, MOST_ROCKS>,
    pub bullets: Vec<Bullet, MOST_BULLETS>,
    pub gifts: Vec<Gift, MOST_GIFTS>,
    pub drone: Option<Drone>,
}

impl Game {
    /// `is_upright` is that the device is held so that the display is taller than wide.
    pub fn new(is_upright: bool) -> Self {
        Self {
            ship: Ship::new(is_upright),
            spare: SPARE_AT_START,
            score: 0,
            is_over: false,
            crash: 0,
            is_pushing: false,
            since_shot: u8::MAX,
            is_odd: false,
            rocks: Vec::new(),
            bullets: Vec::new(),
            gifts: Vec::new(),
            drone: None,
        }
    }

    /// From 0, when nothing happened to the ship, to 1, when it is gone.
    pub fn wreck(&self) -> Option<f32> {
        (self.crash > 0).then(|| 1.0 - f32::from(self.crash) / f32::from(CRASH))
    }

    pub fn uses(&self, kind: Kind) -> bool {
        self.gifts.iter().any(|gift| gift.is_used && gift.kind == kind)
    }

    pub fn tick(&mut self, hands: Hands, is_upright: bool, random: &mut Random) -> Tick {
        let mut tick = Tick::default();
        if self.crash > 0 {
            self.ship.angle += 0.5;
            self.crash -= 1;
            if self.crash == 0 {
                if self.is_over {
                    tick.is_end = true;
                } else {
                    self.begin_again(is_upright);
                }
            }
            return tick;
        }
        self.steer(hands);
        if hands.fires {
            self.fire();
        }
        self.since_shot = self.since_shot.saturating_add(1);
        self.ship.body.go();
        self.move_bullets();
        self.rocks.iter_mut().for_each(turn_and_go);
        self.age_gifts();
        self.move_drone();
        self.hit_with_bullets(random);
        self.hit_with_ship(random, &mut tick);
        self.pick_up(&mut tick);
        let is_drone_hit = self.drone.as_ref().is_some_and(|drone| {
            let round = (drone.body.x, drone.body.y, DRONE_SIZE);
            self.rocks.iter().any(|rock| do_touch(round, rock.round()))
        });
        if is_drone_hit {
            self.drone = None;
        }
        // The more there are, the less often comes another.
        if self.rocks.is_empty() || random.below(5000) < 30 / (1 + self.rocks.len() as u32) {
            self.add_rock(random);
        }
        // The better it goes, the less often comes a gift.
        if random.below(100) < 100_u32.saturating_sub(self.score.saturating_mul(5)).max(10) {
            self.add_gift(is_upright, random);
        }
        self.is_odd = !self.is_odd;
        tick
    }

    /// With the next ship, and nothing else in space.
    fn begin_again(&mut self, is_upright: bool) {
        self.ship = Ship::new(is_upright);
        self.since_shot = u8::MAX;
        self.rocks.clear();
        self.bullets.clear();
        self.gifts.clear();
        self.drone = None;
    }

    fn steer(&mut self, hands: Hands) {
        const TURN: f32 = 0.35;
        if hands.left {
            self.ship.angle -= TURN;
        }
        if hands.right {
            self.ship.angle += TURN;
        }
        self.is_pushing = hands.pushes;
        let body = &mut self.ship.body;
        if hands.pushes {
            body.vx -= 0.5 * libm::sinf(self.ship.angle);
            body.vy += 0.5 * libm::cosf(self.ship.angle);
        } else if hands.brakes {
            body.vx *= 0.75;
            body.vy *= 0.75;
        }
    }

    fn fire(&mut self) {
        let is_burst = self.uses(Kind::Burst);
        if self.since_shot < if is_burst { 1 } else { 2 } {
            return;
        }
        self.since_shot = 0;
        if !is_burst && self.bullets.iter().filter(|bullet| !bullet.is_from_drone).count() >= MOST_SHOTS {
            return;
        }
        let (from, (dx, dy)) = (self.ship.body, self.ship.heading());
        let body = Body { x: from.x + dx * 5.0, y: from.y + dy * 5.0, vx: dx * 3.0 + from.vx, vy: dy * 3.0 + from.vy };
        // When there is no room, there are more than enough of them.
        _ = self.bullets.push(Bullet { body, left: BULLET_LIFE, is_from_drone: false });
    }

    fn move_bullets(&mut self) {
        let mut at = 0;
        while let Some(bullet) = self.bullets.get_mut(at) {
            bullet.body.go();
            bullet.left -= 1;
            if bullet.left == 0 {
                self.bullets.swap_remove(at);
            } else {
                at += 1;
            }
        }
    }

    fn age_gifts(&mut self) {
        let mut at = 0;
        while let Some(gift) = self.gifts.get_mut(at) {
            if gift.left == 0 {
                self.gifts.swap_remove(at);
            } else {
                gift.left -= 1;
                at += 1;
            }
        }
    }

    /// It stays near the ship, and shoots at the nearest rock.
    fn move_drone(&mut self) {
        const REACH: f32 = 50.0;
        let Some(drone) = &mut self.drone else { return };
        if drone.left == 0 {
            self.drone = None;
            return;
        }
        drone.left -= 1;
        let (dx, dy) = (self.ship.body.x - 20.0 - drone.body.x, self.ship.body.y - 15.0 - drone.body.y);
        let far = libm::sqrtf(dx * dx + dy * dy);
        if far > 5.0 {
            drone.body.vx = dx / far * 1.5;
            drone.body.vy = dy / far * 1.5;
        } else {
            drone.body.vx *= 0.8;
            drone.body.vy *= 0.8;
        }
        drone.body.go();
        let mut nearest = REACH;
        let mut target = None;
        for rock in &self.rocks {
            let far = drone.body.distance(rock.body.x, rock.body.y);
            if far < nearest {
                (nearest, target) = (far, Some(rock.body));
            }
        }
        let Some(rock) = target.filter(|_| nearest > 0.0 && !self.bullets.is_full()) else { return };
        drone.heading = ((rock.x - drone.body.x) / nearest, (rock.y - drone.body.y) / nearest);
        let body = Body { vx: drone.heading.0 * 3.0, vy: drone.heading.1 * 3.0, ..drone.body };
        _ = self.bullets.push(Bullet { body, left: BULLET_LIFE, is_from_drone: true });
    }

    fn hit_with_bullets(&mut self, random: &mut Random) {
        let mut at = 0;
        while let Some(bullet) = self.bullets.get(at) {
            let round = (bullet.body.x, bullet.body.y, BULLET_SIZE);
            if let Some(rock) = self.rocks.iter().position(|rock| do_touch(rock.round(), round)) {
                self.break_rock(rock, random);
                self.bullets.swap_remove(at);
            } else {
                at += 1;
            }
        }
    }

    fn hit_with_ship(&mut self, random: &mut Random, tick: &mut Tick) {
        let mut at = 0;
        while let Some(rock) = self.rocks.get(at) {
            if !do_touch(rock.round(), self.ship.round()) {
                at += 1;
            } else if self.uses(Kind::Shield) {
                tick.is_hit = true;
                // What is left of it comes to this place or to the end, so all of it is looked at.
                self.break_rock(at, random);
            } else {
                self.crash = CRASH;
                tick.has_crashed = true;
                self.is_over = self.spare == 0;
                self.spare = self.spare.saturating_sub(1);
                return;
            }
        }
    }

    fn break_rock(&mut self, at: usize, random: &mut Random) {
        let Rock { body, size, .. } = self.rocks.swap_remove(at);
        if size <= DUST {
            self.score += 1;
            return;
        }
        let count = 2 + random.below((size / DUST) as u32);
        let size_of_each = (size / count as f32).max(2.0);
        for _ in 0..count {
            let Some(rock) = self.add_rock(random) else { break };
            rock.body.x = body.x - size / 2.0;
            rock.body.x += random.below(size_of_each as u32) as f32;
            rock.body.y = body.y - size / 2.0;
            rock.body.y += random.below(size_of_each as u32) as f32;
            rock.size = size_of_each;
        }
    }

    /// Away from the ship. None is that there is no room for more.
    fn add_rock(&mut self, random: &mut Random) -> Option<&mut Rock> {
        if self.rocks.is_full() {
            return None;
        }
        let size = 4.0 + random.below(15) as f32;
        let (x, y) = loop {
            let (x, y) = (random.below(WIDTH as u32) as f32, random.below(HEIGHT as u32) as f32);
            if self.ship.body.distance(x, y) >= 20.0 + size {
                break (x, y);
            }
        };
        let body = Body { x, y, vx: 2.0 * (-0.5 + share(random)), vy: 2.0 * (-0.5 + share(random)) };
        let spin = share(random) / 10.0;
        let spin = if self.is_odd { -spin } else { spin };
        let rock = Rock { body, angle: 0.0, spin, size, shape: random.below(256) as u8 };
        self.rocks.push(rock).ok()?;
        self.rocks.last_mut()
    }

    /// Not when there are too many, and not for who has all there is to have.
    fn add_gift(&mut self, is_upright: bool, random: &mut Random) {
        if self.gifts.is_full() || self.spare == MOST_SPARE {
            return;
        }
        let kind = Kind::ALL[random.below(Kind::ALL.len() as u32) as usize];
        let is_there = self.gifts.iter().any(|gift| gift.kind == kind);
        // These two do not always come.
        let comes = !is_there
            && match kind {
                Kind::Ship => random.below(10) != 0,
                Kind::Shield => random.below(4) != 0,
                Kind::Burst | Kind::Bomb | Kind::Drone => true,
            };
        if !comes {
            return;
        }
        let (x, y) = loop {
            let x = random.below((WIDTH - GIFT_SIZE) as u32) as f32;
            let y = random.below((HEIGHT - GIFT_SIZE) as u32) as f32;
            // The score is at the top, whichever side that is.
            let (x, y) = if is_upright { (x.max(GIFT_SIZE), y) } else { (x, y.max(GIFT_SIZE)) };
            let is_near = self.ship.body.distance(x, y) < 20.0 + GIFT_SIZE;
            if !is_near && !self.gifts.iter().any(|gift| do_touch((x, y, GIFT_SIZE), gift.round())) {
                break (x, y);
            }
        };
        _ = self.gifts.push(Gift { kind, x, y, is_used: false, left: GIFT_WAITS });
    }

    fn pick_up(&mut self, tick: &mut Tick) {
        let mut at = 0;
        while let Some(gift) = self.gifts.get_mut(at) {
            if gift.is_used || gift.left == 0 || !do_touch(gift.round(), self.ship.round()) {
                at += 1;
                continue;
            }
            let kind = gift.kind;
            tick.picked = Some(kind);
            (gift.is_used, gift.left) = (true, kind.lasts());
            match kind {
                Kind::Shield | Kind::Burst => {}
                Kind::Ship => self.spare = (self.spare + 1).min(MOST_SPARE),
                Kind::Bomb => {
                    self.score += self.rocks.len() as u32;
                    self.rocks.clear();
                    self.bullets.clear();
                }
                Kind::Drone => {
                    let Body { x, y, .. } = self.ship.body;
                    let drone = self.drone.get_or_insert(Drone {
                        body: Body::still(x + 15.0, y + 10.0),
                        heading: self.ship.heading(),
                        left: 0,
                    });
                    drone.left = DRONE_LIFE;
                }
            }
            if matches!(kind, Kind::Ship | Kind::Drone) {
                self.gifts.swap_remove(at);
            } else {
                at += 1;
            }
        }
    }
}

fn turn_and_go(rock: &mut Rock) {
    const WHOLE: f32 = 2.0 * PI;
    rock.body.go();
    rock.angle += rock.spin;
    if rock.angle < 0.0 {
        rock.angle = WHOLE;
    } else if rock.angle > WHOLE {
        rock.angle = 0.0;
    }
}

/// From 0 up to 1.
fn share(random: &mut Random) -> f32 {
    const PARTS: u32 = 1 << 24;
    random.below(PARTS) as f32 / PARTS as f32
}
