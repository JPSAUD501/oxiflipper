// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Error, Fault, Field, Header, Kind, Part, Place, Value};
use oxiflipper_stays::Stays;

use crate::{Dark, Form, Size, Text};

// Any version is read, because Momentum does not look at it either.
const KINDS: &[Kind<()>] = &[Kind { name: "Flipper Animation", versions: 0..=u32::MAX, kind: () }];

/// What the `meta.txt` of an animation says. Its pictures and its bubbles stay on the card.
///
/// It has two parts. The passive one goes around by itself, and the active one plays when a person presses a key.
#[derive(Clone, Debug)]
pub struct Animation {
    pub size: Size,
    passive: u8,
    active: u8,
    /// Which picture shows at each step, first of the passive part and then of the active one.
    order: [u8; Self::MOST_STEPS],
    /// How many times the active part plays in a row.
    pub cycles: u8,
    /// How many steps there are in a second, when a person did not ask for another speed.
    pub per_second: u8,
    /// How many seconds it stays before another one takes its place.
    pub seconds: u16,
    /// How many seconds have to pass after the active part before it can play again.
    pub rest: u16,
    pub dark: Dark,
    sets: [Set; Self::MOST_SETS],
    set_count: u8,
}

/// Bubbles that show one after the other.
#[derive(Clone, Copy, Debug)]
struct Set {
    place: Place,
    /// The step at which its first bubble shows.
    first: u8,
}

/// What the dolphin says, and where. It is as wide as its text, so whoever draws it measures that.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Bubble {
    /// The number of its set.
    pub slot: u8,
    /// The left and the top of the bubble, in dots of the whole display.
    pub x: u8,
    pub y: u8,
    pub text: Text<{ Self::LONGEST_TEXT }>,
    pub tail: Option<Tail>,
    /// The first and the last step at which it shows. The steps of the active part go on counting in each cycle.
    pub first: u8,
    pub last: u8,
    /// Where the next bubble of the file is, if there is one. It belongs to the same set when it has the same slot.
    pub next: Place,
}

/// Where the corner that points at the dolphin comes out of a bubble.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Tail {
    LeftTop,
    LeftCenter,
    LeftBottom,
    RightTop,
    RightCenter,
    RightBottom,
    CenterTop,
    CenterBottom,
}

/// Reads a whole `meta.txt`.
///
/// A bubble that is wrong is an error and is left out, and the animation plays without it.
#[derive(Debug)]
pub struct AnimationReader {
    form: Form,
    header: Header<()>,
    line: u32,
    width: Option<u8>,
    height: Option<u8>,
    passive: Option<u8>,
    active: Option<u8>,
    order: [u8; Animation::MOST_STEPS],
    order_count: Option<usize>,
    cycles: Option<u8>,
    per_second: Option<u8>,
    seconds: Option<u16>,
    rest: Option<u16>,
    dark: Dark,
    bubbles: BubbleReader,
    last_slot: Option<u8>,
    sets: [Set; Animation::MOST_SETS],
    set_count: usize,
    is_silent: bool,
}

/// Reads the bubbles of a `meta.txt` one by one. It starts at the place of any of them.
#[derive(Debug, Default)]
pub struct BubbleReader {
    draft: Option<Draft>,
}

#[derive(Clone, Copy, Debug)]
struct Draft {
    place: Place,
    slot: u8,
    x: Option<u8>,
    y: Option<u8>,
    text: Option<Text<{ Bubble::LONGEST_TEXT }>>,
    across: Option<Side>,
    along: Option<Side>,
    first: Option<u8>,
    last: Option<u8>,
}

#[derive(Clone, Copy, Debug)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
    Center,
}

impl Animation {
    /// In both parts together.
    pub const MOST_STEPS: usize = 255;
    pub const MOST_SETS: usize = 20;

    pub const fn passive(&self) -> u8 {
        self.passive
    }

    pub const fn active(&self) -> u8 {
        self.active
    }

    /// The number of the picture that shows at this step. The first picture for a step that there is not.
    pub fn picture(&self, step: usize) -> u8 {
        let steps = usize::from(self.passive) + usize::from(self.active);
        self.order[..steps].get(step).copied().unwrap_or(0)
    }

    /// Where the sets of one part are.
    pub(crate) fn sets(&self, is_active: bool) -> impl Iterator<Item = Place> + Clone {
        let sets = &self.sets[..usize::from(self.set_count)];
        sets.iter().filter(move |set| (set.first >= self.passive) == is_active).map(|set| set.place)
    }
}

impl Bubble {
    /// As the file has it, before `\n` becomes the end of a line.
    pub const LONGEST_TEXT: usize = 100;
}

impl Default for AnimationReader {
    fn default() -> Self {
        Self::new()
    }
}

impl AnimationReader {
    pub const fn new() -> Self {
        Self::of(Form::Wide)
    }

    /// For one with pictures of this form.
    pub const fn of(form: Form) -> Self {
        Self {
            form,
            header: Header::new(KINDS),
            line: 1,
            width: None,
            height: None,
            passive: None,
            active: None,
            order: [0; Animation::MOST_STEPS],
            order_count: None,
            cycles: None,
            per_second: None,
            seconds: None,
            rest: None,
            dark: Dark::Turns,
            bubbles: BubbleReader { draft: None },
            last_slot: None,
            sets: [Set { place: Place::START, first: 0 }; Animation::MOST_SETS],
            set_count: 0,
            is_silent: false,
        }
    }

    /// Says what is wrong with this part. It can always go on, and [`finish`](Self::finish) tells if there is an animation.
    pub fn read(&mut self, part: &Part<'_>) -> Result<(), Error> {
        self.line = part.place.line;
        self.header.read(part)?;
        if self.header.missing().is_some() {
            return Ok(());
        }
        let place = self.bubbles.draft.map(|draft| draft.place);
        if let Some(bubble) = self.bubbles.read(part)? {
            return self.add(bubble, place.unwrap_or(part.place));
        }
        // The keys of a bubble are others.
        let Some(Field { key, value }) = part.field else { return Ok(()) };
        match key {
            "Width" => self.width = Some(one_to(value, self.form.most().0)?),
            "Height" => self.height = Some(one_to(value, self.form.most().1)?),
            "Passive frames" => self.passive = Some(value.numbers().one()?),
            "Active frames" => self.active = Some(value.numbers().one()?),
            "Frames order" => self.read_order(value, part.is_first)?,
            "Active cycles" => self.cycles = Some(byte(value)?),
            "Frame rate" => self.per_second = Some(byte(value)?),
            "Duration" => self.seconds = Some(double(value)?),
            "Active cooldown" => self.rest = Some(double(value)?),
            Dark::KEY => self.dark = Dark::read(value)?,
            // Another number is no news: the bubbles say themselves how many there are.
            "Bubble slots" => self.is_silent = byte(value)? == 0,
            _ => {}
        }
        Ok(())
    }

    fn read_order(&mut self, value: Value<'_>, is_first: bool) -> Result<(), Error> {
        let from = if is_first { 0 } else { self.order_count.unwrap_or(0) };
        self.order_count = None;
        let mut count = from;
        for picture in value.numbers() {
            *self.order.get_mut(count).ok_or(value.error(Fault::TooMany))? = picture?;
            count += 1;
        }
        self.order_count = Some(count);
        Ok(())
    }

    fn add(&mut self, bubble: Bubble, place: Place) -> Result<(), Error> {
        if self.last_slot == Some(bubble.slot) {
            return Ok(());
        }
        let too_many = Error { line: place.line, fault: Fault::TooMany };
        *self.sets.get_mut(self.set_count).ok_or(too_many)? = Set { place, first: bubble.first };
        self.set_count += 1;
        self.last_slot = Some(bubble.slot);
        Ok(())
    }

    /// What is wrong with the last bubble, when the file ends in the middle of it.
    pub fn unfinished(&self) -> Option<Error> {
        self.bubbles.finish()
    }

    /// The animation, or why there is none.
    pub fn finish(self) -> Result<Animation, Error> {
        let error = |fault| Error { line: self.line, fault };
        let missing = |key| error(Fault::Missing(key));
        if let Some(fault) = self.header.missing() {
            return Err(error(fault));
        }
        let width = self.width.ok_or(missing("Width"))?;
        let height = self.height.ok_or(missing("Height"))?;
        let passive = self.passive.ok_or(missing("Passive frames"))?;
        let active = self.active.ok_or(missing("Active frames"))?;
        let count = self.order_count.ok_or(missing("Frames order"))?;
        match usize::from(passive) + usize::from(active) {
            0 => return Err(error(Fault::TooFew)),
            steps if count < steps => return Err(error(Fault::TooFew)),
            steps if count > steps => return Err(error(Fault::TooMany)),
            _ => {}
        }
        Ok(Animation {
            size: Size::of(self.form, width.into(), height.into()).map_err(|_| error(Fault::OutOfRange))?,
            passive,
            active,
            order: self.order,
            cycles: self.cycles.ok_or(missing("Active cycles"))?,
            per_second: self.per_second.ok_or(missing("Frame rate"))?,
            seconds: self.seconds.ok_or(missing("Duration"))?,
            rest: self.rest.ok_or(missing("Active cooldown"))?,
            dark: self.dark,
            sets: self.sets,
            set_count: if self.is_silent { 0 } else { self.set_count as u8 },
        })
    }
}

impl BubbleReader {
    /// Gives a bubble as soon as all of it was read, or says what is wrong with it. Both are about the last one that
    /// started before this part, also when the next one starts here.
    pub fn read(&mut self, part: &Part<'_>) -> Result<Option<Bubble>, Error> {
        let Some(Field { key, value }) = part.field else { return Ok(None) };
        if key == "Slot" {
            let before = self.finish();
            self.draft = None;
            self.draft = Some(Draft::new(part.place, value.numbers().one()?));
            return before.map_or(Ok(None), Err);
        }
        let Some(draft) = &mut self.draft else { return Ok(None) };
        let read = draft.read(key, value).map(|()| {
            let next = Place { offset: part.end(), line: part.place.line + 1 };
            draft.bubble(next).ok().filter(|_| part.is_last)
        });
        if !matches!(read, Ok(None)) {
            self.draft = None;
        }
        read
    }

    /// What is wrong with the last bubble, when the file ends in the middle of it.
    pub fn finish(&self) -> Option<Error> {
        let draft = self.draft?;
        let missing = draft.bubble(draft.place).err()?;
        Some(Error { line: draft.place.line, fault: Fault::Missing(missing) })
    }
}

impl Draft {
    fn new(place: Place, slot: u8) -> Self {
        Self { place, slot, x: None, y: None, text: None, across: None, along: None, first: None, last: None }
    }

    fn read(&mut self, key: &str, value: Value<'_>) -> Result<(), Error> {
        match key {
            "X" => self.x = Some(byte(value)?),
            "Y" => self.y = Some(byte(value)?),
            "Text" => {
                let text = Text::new(value.text()?).ok_or(value.error(Fault::TooLong))?;
                self.text = Some(text.with_lines());
            }
            "AlignH" => self.across = Some(Side::read(value)?),
            "AlignV" => self.along = Some(Side::read(value)?),
            "StartFrame" => self.first = Some(byte(value)?),
            "EndFrame" => self.last = Some(byte(value)?),
            _ => {}
        }
        Ok(())
    }

    /// Or the key that is not there yet.
    fn bubble(&self, next: Place) -> Result<Bubble, &'static str> {
        Ok(Bubble {
            slot: self.slot,
            x: self.x.ok_or("X")?,
            y: self.y.ok_or("Y")?,
            text: self.text.ok_or("Text")?,
            tail: Tail::at(self.across.ok_or("AlignH")?, self.along.ok_or("AlignV")?),
            first: self.first.ok_or("StartFrame")?,
            last: self.last.ok_or("EndFrame")?,
            next,
        })
    }
}

impl Side {
    /// The five words go for both keys, as in Momentum.
    fn read(value: Value<'_>) -> Result<Self, Error> {
        Ok(match value.text()? {
            "Left" => Self::Left,
            "Right" => Self::Right,
            "Top" => Self::Top,
            "Bottom" => Self::Bottom,
            "Center" => Self::Center,
            _ => return Err(value.error(Fault::Unknown)),
        })
    }
}

impl Tail {
    /// A bubble whose sides do not go together has none.
    fn at(across: Side, along: Side) -> Option<Self> {
        Some(match (across, along) {
            (Side::Left, Side::Top) => Self::LeftTop,
            (Side::Left, Side::Center) => Self::LeftCenter,
            (Side::Left, Side::Bottom) => Self::LeftBottom,
            (Side::Right, Side::Top) => Self::RightTop,
            (Side::Right, Side::Center) => Self::RightCenter,
            (Side::Right, Side::Bottom) => Self::RightBottom,
            (Side::Center, Side::Top) => Self::CenterTop,
            (Side::Center, Side::Bottom) => Self::CenterBottom,
            _ => return None,
        })
    }
}

/// A number that is too large is as large as it can be. Momentum keeps its lowest bits.
pub(crate) fn byte(value: Value<'_>) -> Result<u8, Error> {
    double(value).map(|number| number.min(u8::MAX.into()) as u8)
}

fn double(value: Value<'_>) -> Result<u16, Error> {
    let number: u32 = value.numbers().one()?;
    Ok(number.min(u16::MAX.into()) as u16)
}

fn one_to(value: Value<'_>, most: u8) -> Result<u8, Error> {
    let number = value.numbers().one()?;
    if (1..=most).contains(&number) { Ok(number) } else { Err(value.error(Fault::OutOfRange)) }
}
