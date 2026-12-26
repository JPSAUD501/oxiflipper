// SPDX-License-Identifier: GPL-3.0-only

//! The rules, as in Momentum. Boxes come from above, one cell at a time. The person takes two cells, and pushes a box by
//! walking into it. A full row on the floor goes away.

use oxiflipper_kit::Random;

pub const COLUMNS: usize = 12;
pub const ROWS: usize = 6;
/// Milliseconds from one step to the next.
pub const PACE: u32 = 125;
/// The steps that a box takes for a cell.
pub const FALL: u8 = 10;
/// The steps that the person takes for a cell.
pub const STRIDE: u8 = 5;
/// The steps from one box to the next.
const EACH: u8 = 16;
/// The steps until what is left of a broken box is gone.
const DUST: u8 = 6;
const FLOOR: usize = ROWS - 1;
/// The row where a box comes. Over it there is only place for the head of the person.
const TOP: usize = 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Block {
    /// The steps until it is in its cell. It comes from the one over it.
    pub falls: u8,
    pub look: Look,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    /// The number of its picture.
    Whole(u8),
    /// It hurts nobody any more, and is gone in a moment.
    Broken,
}

/// How many pictures of a whole box there are.
pub const LOOKS: usize = 5;

pub type Field = [[Option<Block>; COLUMNS]; ROWS];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Leap {
    None,
    /// For how many steps, from 0 on.
    Up(u8),
    Down(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Person {
    pub column: usize,
    /// The one of the feet. The head is in the one over it.
    pub row: usize,
    pub leap: Leap,
    /// Which way the person walks, and for how many steps, from 1 on.
    pub walk: Option<(Way, u8)>,
    pub faces: Way,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Happened {
    Nothing,
    FullRow,
    /// A box fell on the person.
    Hit,
}

pub struct Game {
    pub field: Field,
    pub person: Person,
    /// How many full rows there were.
    pub rows: u16,
    /// The row on the floor is full, and gone at the next step.
    is_full: bool,
    /// The steps until the next box.
    next: u8,
    dust: u8,
    /// The keys that are down. Of Left and Right the last one counts, and the other once more when that one is up.
    held: Option<Way>,
    under: Option<Way>,
    is_up_held: bool,
}

impl Way {
    const fn from(self, column: usize) -> Option<usize> {
        match self {
            Self::Left => column.checked_sub(1),
            Self::Right if column + 1 < COLUMNS => Some(column + 1),
            Self::Right => None,
        }
    }
}

impl Block {
    const fn is_whole(self) -> bool {
        matches!(self.look, Look::Whole(_))
    }
}

impl Game {
    pub const fn new() -> Self {
        Self {
            field: [[None; COLUMNS]; ROWS],
            person: Person { column: COLUMNS / 2, row: FLOOR, leap: Leap::None, walk: None, faces: Way::Left },
            rows: 0,
            is_full: false,
            next: 0,
            dust: 0,
            held: None,
            under: None,
            is_up_held: false,
        }
    }

    /// The person leaps, and breaks a box that is over them.
    pub fn press_up(&mut self) {
        self.is_up_held = true;
        self.sweep_row();
        self.leap();
    }

    pub fn press_side(&mut self, way: Way) {
        self.under = self.held.filter(|held| *held != way);
        self.held = Some(way);
        self.sweep_row();
        self.walk(way);
    }

    pub const fn release_up(&mut self) {
        self.is_up_held = false;
    }

    pub fn release_side(&mut self, way: Way) {
        let is_other = |held: &Way| *held != way;
        self.under = self.under.filter(is_other);
        self.held = self.held.filter(is_other).or_else(|| self.under.take());
    }

    /// No key is down any more.
    pub const fn let_go(&mut self) {
        (self.held, self.under, self.is_up_held) = (None, None, false);
    }

    fn walk(&mut self, way: Way) {
        self.person.faces = way;
        self.person.walk.get_or_insert((way, 1));
    }

    /// In the highest row there is no place left over the head. Momentum looks for a box there all the same, in memory of
    /// something else.
    fn leap(&mut self) {
        if self.person.leap == Leap::None && self.is_on_ground() && self.person.row > TOP {
            self.person.leap = Leap::Up(0);
        }
    }

    fn is_on_ground(&self) -> bool {
        let Person { column, row, .. } = self.person;
        row == FLOOR || self.field[row + 1][column].is_some()
    }

    fn sweep_row(&mut self) {
        if core::mem::take(&mut self.is_full) {
            self.field[FLOOR] = [None; COLUMNS];
        }
    }

    pub fn step(&mut self, random: &mut Random) -> Happened {
        if let Some(way) = self.held.filter(|_| self.person.walk.is_none()) {
            self.walk(way);
        }
        if self.is_up_held {
            self.leap();
        }
        let is_broken = |block: &Option<Block>| block.is_some_and(|block| !block.is_whole());
        self.dust = if self.field.as_flattened().iter().any(is_broken) { self.dust + 1 } else { 0 };
        if self.dust >= DUST {
            self.dust = 0;
            self.sweep_broken();
        }
        self.advance(|field| {
            let free = |column: &usize| field[TOP][*column].is_none();
            let count = (0..COLUMNS).filter(free).count();
            let column = (0..COLUMNS).filter(free).nth(random.below(count as u32) as usize)?;
            Some((column, random.below(LOOKS as u32) as u8))
        })
    }

    fn sweep_broken(&mut self) {
        for block in self.field.as_flattened_mut() {
            *block = block.filter(|block| block.is_whole());
        }
    }

    /// `chance` gives the column and the picture of a new box.
    fn advance(&mut self, chance: impl FnOnce(&Field) -> Option<(usize, u8)>) -> Happened {
        self.sweep_row();
        self.fall();
        if self.next == 0 {
            self.next = EACH;
            if let Some((column, look)) = chance(&self.field) {
                self.field[TOP][column] = Some(Block { falls: FALL, look: Look::Whole(look) });
            }
        }
        self.next -= 1;
        self.is_full = self.field[FLOOR].iter().all(|block| block.is_some_and(|block| block.falls == 0));
        if self.is_full {
            self.field[FLOOR] = [Some(Block { falls: 0, look: Look::Broken }); COLUMNS];
            self.rows = self.rows.saturating_add(1);
        }
        self.jump();
        self.go();
        if self.head().is_some_and(Block::is_whole) {
            Happened::Hit
        } else if self.is_full {
            Happened::FullRow
        } else {
            Happened::Nothing
        }
    }

    fn head(&self) -> Option<Block> {
        self.field[self.person.row - 1][self.person.column]
    }

    /// From the floor up, so that a stack goes down together.
    fn fall(&mut self) {
        for block in self.field.as_flattened_mut().iter_mut().flatten() {
            block.falls = block.falls.saturating_sub(1);
        }
        for row in (1..ROWS).rev() {
            for column in 0..COLUMNS {
                if self.field[row][column].is_none() && self.field[row - 1][column].is_some_and(|over| over.falls == 0)
                {
                    let over = self.field[row - 1][column].take();
                    self.field[row][column] = over.map(|block| Block { falls: FALL, ..block });
                }
            }
        }
    }

    fn jump(&mut self) {
        match self.person.leap {
            Leap::None if self.is_on_ground() => {}
            Leap::None => self.person.leap = Leap::Down(0),
            Leap::Up(steps) => {
                if steps == 0 {
                    self.person.row -= 1;
                }
                self.person.leap = if steps == STRIDE { Leap::None } else { Leap::Up(steps + 1) };
                let Person { column, row, .. } = self.person;
                for row in &mut self.field[row - 1..=row] {
                    row[column] = row[column].map(|block| Block { look: Look::Broken, ..block });
                }
            }
            Leap::Down(steps) if steps == 0 || steps + 1 == STRIDE => {
                let is_there = self.is_on_ground();
                self.person.leap = match steps {
                    _ if is_there => Leap::None,
                    0 => {
                        self.person.row += 1;
                        Leap::Down(1)
                    }
                    _ => Leap::Down(0),
                };
            }
            Leap::Down(steps) => self.person.leap = Leap::Down(steps + 1),
        }
    }

    fn go(&mut self) {
        self.person.walk = match self.person.walk {
            Some((way, 1)) => self.push(way).map(|column| {
                self.person.column = column;
                (way, 2)
            }),
            Some((way, steps)) if steps < STRIDE => Some((way, steps + 1)),
            _ => None,
        };
    }

    /// Where a step this way leads to, if there is place for it. A box moves on when nothing is on it nor behind it,
    /// and one at a wall does not move at all.
    fn push(&mut self, way: Way) -> Option<usize> {
        let row = self.person.row;
        let to = way.from(self.person.column)?;
        if self.field[row][to].is_none() {
            // Not onto a box that still falls.
            let under = self.field.get(row + 1).and_then(|row| row[to]);
            return under.is_none_or(|under| under.falls == 0).then_some(to);
        }
        let behind = way.from(to)?;
        let is_at_wall = to == 0 || to == COLUMNS - 1;
        if is_at_wall || self.field[row - 1][to].is_some() || self.field[row][behind].is_some() {
            return None;
        }
        self.field[row][behind] = self.field[row][to].take();
        Some(to)
    }
}

#[cfg(test)]
mod tests;
