// SPDX-License-Identifier: GPL-3.0-only

//! The line that says how the device is: battery, clock, and a mark for each thing that is not as usual.

use crate::{
    Drawing,
    canvas::{Area, Canvas},
    drawing,
    frame::Ink,
    letters::{Align, LINE, Weight},
    line::Text,
    theme::Face,
};
use oxiflipper_stays::Stays;

/// How the device is. It takes the width of what is in it. Where a title leaves too little room the clock goes first,
/// and then the marks from the last one on. The battery stays.
#[derive(Clone, Copy, Default)]
pub struct Status<'a> {
    /// Empty for no clock.
    pub time: &'a str,
    pub battery: Battery,
    /// The ones that matter most come first.
    pub marks: &'a [Mark],
    /// How strong what a radio hears is right now, from 0 to 4. It is at the end of the line, and stays as the battery does.
    pub strength: Option<u8>,
    pub ground: Ground,
}

/// What is not as usual. What goes as it always does has no mark.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    /// Something came that the person has not seen.
    Waiting,
    /// The device is locked, and a cable or Bluetooth can still use it.
    OpenWhileLocked,
    Locked,
    /// There is no card that can be used.
    NoCard,
    /// Nothing vibrates or sounds.
    Silent,
    /// A phone or a computer is connected by Bluetooth.
    Connected,
    /// The card is being read, and is not to be taken out.
    Reading,
    /// There are 5 V on the header.
    FiveVolts,
    /// A computer has a file of the card as a disk, and the cable is not to be pulled out.
    Disk,
    /// It says where it is to whoever looks for it.
    Beacon,
    /// A radio listens beside what the screen is about.
    Listening,
    /// The place is read from a GPS.
    Gps,
    /// A program is connected by the cable.
    Cable,
    /// One on a module that is on the header.
    Module,
    /// A program gets the picture of the display.
    Watched,
}

impl Mark {
    pub const ALL: [Self; 15] = [
        Self::Waiting,
        Self::OpenWhileLocked,
        Self::Locked,
        Self::NoCard,
        Self::Silent,
        Self::Connected,
        Self::Reading,
        Self::FiveVolts,
        Self::Disk,
        Self::Beacon,
        Self::Listening,
        Self::Gps,
        Self::Cable,
        Self::Module,
        Self::Watched,
    ];

    const fn drawing(self) -> &'static Drawing<'static> {
        match self {
            Self::Waiting => &WAITING,
            Self::OpenWhileLocked => &OPEN,
            Self::Locked => &LOCKED,
            Self::NoCard => &NO_CARD,
            Self::Silent => &SILENT,
            Self::Connected => &CONNECTED,
            Self::Reading => &READING,
            Self::FiveVolts => &FIVE_VOLTS,
            Self::Disk => &DISK,
            Self::Beacon => &BEACON,
            Self::Listening => &LISTENING,
            Self::Gps => &GPS,
            Self::Cable => &CABLE,
            Self::Module => &MODULE,
            Self::Watched => &WATCHED,
        }
    }
}

/// What the line is on.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Ground {
    #[default]
    Plain,
    /// It hangs from the edge of the display.
    Framed,
    /// Light on dark.
    Dark,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Battery {
    /// From 0 to 100. There is none when the battery does not answer.
    pub charge: Option<u8>,
    pub is_charging: bool,
    /// It never charges to its end, by a choice of the person, so that it lasts longer.
    pub is_limited: bool,
    pub gauge: Gauge,
}

/// How the charge is shown.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub enum Gauge {
    #[default]
    Bar,
    BarAndNumber,
    Number,
    NumberOnBlack,
    ThreeBlocks,
    FiveBlocks,
    Hidden,
}

const WAITING: Drawing<'static> = drawing!("..###.." ".##.##." "###.###" "###.###" "#######" ".##.##." "..###..");
const OPEN: Drawing<'static> = drawing!(".##...." "#..#..." "#..####" "...####" "...#.##" "...####" "...####");
const LOCKED: Drawing<'static> = drawing!(".###." "#...#" "#...#" "#####" "##.##" "##.##" "#####");
const NO_CARD: Drawing<'static> =
    drawing!("####....." "#..##...." "#...#...." "#...#.#.#" "#...#..#." "#...#.#.#" "#####....");
const CONNECTED: Drawing<'static> = drawing!("..#.." "..##." "#.#.#" ".###." "#.#.#" "..##." "..#..");
const READING: Drawing<'static> =
    drawing!("####...." "#..##..." "#...#.#." "#...#.##" "#...#.#." "#...#..." "#####...");
const FIVE_VOLTS: Drawing<'static> =
    drawing!("###.#...#" "#...#...#" "##..#...#" "..#.#...#" "..#..#.#." "#.#..#.#." ".#....#..");
const DISK: Drawing<'static> = drawing!("#######" "#.....#" "#.....#" "#.....#" "#######" "...#..." ".#####.");
const BEACON: Drawing<'static> = drawing!(".#...#." "#..#..#" "#.###.#" "#..#..#" ".#.#.#." "...#..." "..###..");
const LISTENING: Drawing<'static> = drawing!(".###." "#...#" "#.#.#" "..#.#" ".#..#" "...#." "..#..");
const GPS: Drawing<'static> = drawing!(".###." "#####" "##.##" "#####" ".###." ".###." "..#..");
const CABLE: Drawing<'static> = drawing!(".#.#." ".#.#." "#####" "#####" ".###." "..#.." "..#..");
const MODULE: Drawing<'static> = drawing!("#.#.#" "#####" "#...#" "#...#" "#...#" "#####" "#.#.#");
const WATCHED: Drawing<'static> =
    drawing!("........." "..#####.." ".#.....#." "#..###..#" ".#.###.#." "..#####.." ".........");
/// From nothing to beside the antenna, with the bars that a row of a list has.
const STRENGTHS: [Drawing<'static>; 5] = [
    drawing!("......." "......." "......." "......." "......." "......." "#.#.#.#"),
    drawing!("......." "......." "......." "......." "......." "#......" "#.#.#.#"),
    drawing!("......." "......." "......." "......." "..#...." "#.#...." "#.#.#.#"),
    drawing!("......." "......." "....#.." "....#.." "..#.#.." "#.#.#.." "#.#.#.#"),
    drawing!("......#" "......#" "....#.#" "....#.#" "..#.#.#" "#.#.#.#" "#.#.#.#"),
];
/// It is this small so that the title keeps its room.
const SILENT: Drawing<'static> = drawing!("...#...." "..##...." "####.#.#" "####..#." "####.#.#" "..##...." "...#....");
/// It has a clear edge of its own, and the charge shows on both sides of it.
const BOLT: Drawing<'static> = drawing!("..#." ".##." "####" ".##." ".#..");

/// From the battery to the clock, and between two marks.
const GAP: i32 = 3;

/// What there is room for.
#[derive(Clone, Copy)]
struct Shown {
    has_time: bool,
    marks: usize,
}

impl Status<'_> {
    /// How much a line around it, or its dark ground, takes on each side.
    const fn edge(&self) -> i32 {
        if let Ground::Plain = self.ground { 0 } else { 3 }
    }

    const fn strength_width(&self) -> i32 {
        if self.strength.is_some() { STRENGTHS[0].width() + GAP } else { 0 }
    }

    fn width_of(&self, shown: Shown) -> i32 {
        let time = if shown.has_time { Weight::Regular.width(self.time) + GAP } else { 0 };
        let marks = self.marks[..shown.marks].iter().map(|mark| mark.drawing().width() + GAP).sum::<i32>();
        let end = self.strength_width() + self.battery.width();
        if !shown.has_time && shown.marks == 0 && end == 0 {
            return 0;
        }
        1 + end + time + if shown.marks > 0 { marks + 1 } else { 0 } + 2 * self.edge()
    }

    fn fitted(&self, room: i32) -> Shown {
        let all = Shown { has_time: !self.time.is_empty(), marks: self.marks.len() };
        let fewer = (0..=self.marks.len()).rev().map(|marks| Shown { has_time: false, marks });
        let shown = core::iter::once(all).chain(fewer).find(|shown| self.width_of(*shown) <= room);
        shown.unwrap_or(Shown { has_time: false, marks: 0 })
    }

    /// Beside a title, when this much is left for it, with the air between the two.
    pub(crate) fn width(&self, room: i32) -> i32 {
        const AIR: i32 = 6;
        match self.width_of(self.fitted(room - AIR)) {
            0 => 0,
            width => width + AIR,
        }
    }

    /// Over a picture that has the whole display. It clears its own place.
    pub fn draw_over(&self, canvas: &mut Canvas<'_>) {
        let width =
            if canvas.is_portrait() { canvas.width() } else { self.width_of(self.fitted(canvas.width())) + GAP };
        let place = Area::new(canvas.width() - width, 0, width, LINE);
        canvas.fill(place, Ink::Clear);
        self.draw(&mut canvas.part(place));
    }

    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        let portrait = canvas.is_portrait();
        let shown = self.fitted(canvas.width());
        let mut right = canvas.width() - 1 - self.edge();
        if let Some(strength) = self.strength {
            let bars = &STRENGTHS[usize::from(strength).min(STRENGTHS.len() - 1)];
            canvas.draw(bars, right - bars.width(), 1);
            right -= bars.width() + GAP;
        }
        self.battery.draw(canvas, right);
        right -= self.battery.width() + if self.battery.width() > 0 { GAP } else { 0 };
        if shown.has_time && portrait {
            canvas.write(self.time, 2 + self.edge(), 1, Align::Left, Weight::Regular);
        } else if shown.has_time {
            canvas.write(self.time, right, 1, Align::Right, Weight::Regular);
            right -= Weight::Regular.width(self.time) + GAP + 1;
        }
        for mark in &self.marks[..shown.marks] {
            let drawing = mark.drawing();
            canvas.draw(drawing, right - drawing.width(), 1);
            right -= drawing.width() + GAP;
        }
        let width = if portrait { canvas.width() } else { self.width_of(shown) };
        let place = Area::new(canvas.width() - width, 0, width, LINE);
        match self.ground {
            Ground::Plain => {}
            Ground::Framed => {
                canvas.fill(Area::new(place.x, 0, 1, LINE - 1), Ink::Dark);
                canvas.fill(Area::new(place.right() - 1, 0, 1, LINE - 1), Ink::Dark);
                canvas.fill(Area::new(place.x + 1, LINE - 1, width - 2, 1), Ink::Dark);
            }
            Ground::Dark => canvas.fill(place, Ink::Flip),
        }
    }
}

impl Battery {
    /// How wide its body is, without the pole at its end.
    const fn body(self) -> i32 {
        match self.gauge {
            Gauge::Bar | Gauge::BarAndNumber => 12,
            Gauge::ThreeBlocks => 15,
            Gauge::FiveBlocks => 18,
            Gauge::Number | Gauge::NumberOnBlack | Gauge::Hidden => 0,
        }
    }

    fn number(self) -> Text<8> {
        match (self.charge, self.gauge) {
            (None, _) => Text::from_format(format_args!("−?")),
            (Some(charge), Gauge::Number) => Text::from_format(format_args!("{}%", charge.min(100))),
            (Some(charge), _) => Text::from_format(format_args!("{}", charge.min(100))),
        }
    }

    /// What is written, and how wide that is with its gap. Who does not see a bar for want of an answer reads why.
    fn words(self) -> Option<(Text<8>, i32)> {
        let has_words = match self.gauge {
            Gauge::Hidden => false,
            Gauge::BarAndNumber | Gauge::Number | Gauge::NumberOnBlack => true,
            Gauge::Bar | Gauge::ThreeBlocks | Gauge::FiveBlocks => self.charge.is_none(),
        };
        let number = has_words.then(|| self.number())?;
        let width = Weight::Regular.width(number.as_str());
        Some((number, width))
    }

    /// The bolt has a place of its own where it cannot be in the bar.
    const fn has_bolt_beside(self) -> bool {
        self.is_charging && !matches!(self.gauge, Gauge::Bar | Gauge::BarAndNumber | Gauge::Hidden)
    }

    fn width(self) -> i32 {
        let body = if self.body() > 0 { self.body() + 1 } else { 0 };
        let words = self.words().map_or(0, |(_, width)| match self.gauge {
            Gauge::NumberOnBlack => width + 5,
            _ if body > 0 => width + 2,
            _ => width,
        });
        body + words + if self.has_bolt_beside() { BOLT.width() + 2 } else { 0 }
    }

    /// Up to this column.
    fn draw(self, canvas: &mut Canvas<'_>, right: i32) {
        let mut left = right;
        // The line of a charge that has a limit goes through what is there.
        let mut end = None;
        if self.body() > 0 {
            let body = Area::new(right - 1 - self.body(), 1, self.body(), 7);
            canvas.outline(body);
            canvas.fill(Area::new(body.right(), 3, 1, 3), Ink::Dark);
            self.fill(canvas, body);
            left = body.x - 2;
            end = Some(body.right() - 4);
        }
        if let Some((number, width)) = self.words() {
            if self.gauge == Gauge::NumberOnBlack {
                let body = Area::new(right - 1 - (width + 4), 0, width + 4, 9);
                canvas.write_as(number.as_str(), body.x + 2, 1, Align::Left, Weight::Regular, Face::Percent);
                canvas.select(body);
                canvas.fill(Area::new(body.right(), 3, 1, 3), Ink::Dark);
                (left, end) = (body.x - 2, Some(body.right()));
            } else {
                canvas.write_as(number.as_str(), left, 1, Align::Right, Weight::Regular, Face::Percent);
                left -= width + 2;
            }
        }
        if self.has_bolt_beside() {
            canvas.draw(&BOLT, left - BOLT.width(), 2);
        }
        if let Some(x) = end.filter(|_| self.is_limited) {
            canvas.fill(Area::new(x, 0, 1, 9), Ink::Flip);
        }
    }

    /// What is in the body of a bar.
    fn fill(self, canvas: &mut Canvas<'_>, body: Area) {
        let Some(charge) = self.charge.map(|charge| i32::from(charge.min(100))) else { return };
        let blocks = match self.gauge {
            Gauge::ThreeBlocks => 3,
            Gauge::FiveBlocks => 5,
            _ => 0,
        };
        if blocks > 0 {
            let wide = (body.width - 4 + 1) / blocks - 1;
            // The last one goes when there is nearly nothing left.
            let lit = if charge < 5 { 0 } else { (charge * blocks + 99) / 100 };
            for at in 0..lit {
                canvas.fill(Area::new(body.x + 2 + at * (wide + 1), body.y + 2, wide, 3), Ink::Dark);
            }
        } else if self.is_charging {
            canvas.draw(&BOLT, body.x + 2, body.y + 1);
            // The last of the three parts is only there when it can be unplugged.
            canvas.fill(Area::new(body.x + 7, body.y + 2, 3 * charge / 100, 3), Ink::Dark);
        } else {
            // It looks empty when there is nearly nothing left.
            canvas.fill(Area::new(body.x + 2, body.y + 2, (8 * charge + 50) / 100, 3), Ink::Dark);
        }
    }
}
