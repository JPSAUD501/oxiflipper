// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Animation, Drawing, Hold, Icon, Portrait,
    act::{self, Act},
    action::{Action, ROW},
    canvas::{Area, Canvas},
    frame::{Fit, Ink},
    glide::{Part, RUNS},
    letters::{Align, LINE, Label, Name, Weight, count_lines, splits_word},
    list::Row,
    motion,
    numerals::{NUMERAL_HEIGHT, Numerals, Size, numerals_width},
    pins,
    scene::{self, Ending, Scene},
};

/// One picture and what it means: a thing in use, what happened, what to do now. The words are ours. The thing they are
/// about is in the title, by its name, and what is known about it goes in [`Details`](crate::Details). A held OK is for
/// every word here, "for 1 h", so what counts by itself goes in `progress`, and never in the words.
#[derive(Clone, Copy)]
pub struct Message<'a> {
    pub picture: Picture<'a>,
    pub heading: &'a str,
    pub body: &'a str,
    pub progress: Option<Progress>,
}

#[derive(Clone, Copy)]
pub enum Picture<'a> {
    /// What it is about. Beside a [`Progress`] it is what the work is done to, so a card is read and a file is copied.
    /// [`Icon::Check`], [`Icon::Warning`] and [`Icon::Stop`] say how something ended, and come out of what the picture
    /// before them showed.
    Icon(Icon),
    /// The device is sending, answering a reader or typing right now. The icon says what as, and that decides what is
    /// seen: a card goes to a reader, a remote sends light, and from anything else go waves.
    Emitting(Icon),
    /// It is listening, or waiting for this to come near.
    Receiving(Icon),
    /// What goes on, when the icon alone does not say it.
    Goes(Scene),
    /// How this ended, for what is over in a moment, such as a file that went into the trash.
    Ended(Ending, Scene),
    /// Where on the device to hold what this is about, before anything begins. It comes once, and stays.
    Hold(Hold),
    /// The same while the device listens, or answers a reader. Waves go in or out.
    Holding(Hold),
    /// An empty list: our dolphin comes up out of empty water and looks around.
    Dolphin,
    /// For the few other moments in which it comes in, such as the end of a long job.
    Act(Act),
    Large(&'a Drawing<'a>),
    /// The same for one that moves: what the person has to do with the device, or what it is doing now. It goes on for
    /// as long as it is there.
    Moving(Animation<'a>),
    /// The dolphin of the person, as old as it is by now.
    Portrait(Portrait),
    /// The one number that all of it is about, with the words under it: a code to type somewhere else, the time that an
    /// alarm is for. Unlike the others it does not give way to the words, because it is what the person came for.
    Number(&'a str),
    /// The same, for the time that an alarm rings. It shakes with the light and the notes.
    Rings(&'a str),
    /// The pins at the top of the device, and what goes to each: "9 Power". It goes first when there is little room, so
    /// the words say the same.
    Pins(&'a [(u8, &'a str)]),
}

#[derive(Clone, Copy)]
pub enum Progress {
    /// From 0 to 100. A glint goes through what is done, and then a gap along the edge of what is not, so that nobody
    /// takes a slow job for one that stopped.
    Known(u8),
    /// The same for what stands still: a job that the person stopped, or how far something is.
    Paused(u8),
    /// What is left of a time that goes by, from 100 to 0. It gets shorter, and nothing goes through it, because nothing
    /// is being done.
    Left(u8),
    Unknown,
}

/// In less than this nobody would see a glint.
const NARROW: i32 = 16;
/// How long nothing moves before the glint begins again, as the way it would have gone. Longer, and the work seems to
/// stand.
const REST: i32 = 16;

/// A long job with an end, such as an update. A dolphin leaps along the sea, as far as the job is.
#[derive(Clone, Copy)]
pub struct Journey<'a> {
    pub heading: &'a str,
    pub body: &'a str,
    /// From 0 to 100.
    pub percent: u8,
}

/// How large an icon is: three times its size, or two where there is less room.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scale {
    Huge = 3,
    Large = 2,
}

impl Scale {
    const ALL: [Self; 2] = [Self::Huge, Self::Large];

    pub(crate) const fn icon(self) -> i32 {
        self as i32 * Icon::SIZE
    }

    /// The largest one for a picture over some words, and what is left then over it and under them. `size` is how tall
    /// the picture is, and `room` what the words leave.
    pub(crate) fn over(room: i32, size: impl Fn(Self) -> i32) -> Option<(Self, i32)> {
        let left = |scale| room - size(scale) - AIR;
        // A huge one that is close to the title looks as if it did not fit.
        let least = |scale| if scale == Self::Huge { 5 } else { 0 };
        Self::ALL.into_iter().map(|scale| (scale, left(scale))).find(|(scale, left)| *left >= least(*scale))
    }

    pub(crate) fn draw(self, canvas: &mut Canvas<'_>, drawing: &Drawing<'_>, x: i32, y: i32) {
        match self {
            Self::Huge => canvas.draw_huge(drawing, x, y),
            Self::Large => canvas.draw_large(drawing, x, y),
        }
    }
}

/// Between a picture and the words under it.
pub(crate) const AIR: i32 = 7;

/// Where something this much shorter than its place goes, from the top. The middle that a person sees is over the one
/// that a ruler finds, and what is much shorter still hangs near the title.
pub(crate) fn above(left: i32) -> i32 {
    (left * 2 / 5).min(24)
}

/// What moves in a picture.
enum Happens {
    Goes(Scene),
    Ended(Ending, Option<Scene>),
}

impl Picture<'_> {
    /// In a place that is this wide and this tall. The dolphin takes what there is, and all else is as large as it is.
    fn size(&self, scale: Scale, (room, tall): (i32, i32)) -> (i32, i32) {
        match self {
            Self::Icon(_) | Self::Emitting(_) | Self::Receiving(_) | Self::Goes(_) | Self::Ended(..) => {
                (scale.icon(), scale.icon())
            }
            // The water ends before the words, and before the line at the foot.
            Self::Dolphin | Self::Act(_) => (room.min(60) - 4, tall.clamp(28, 44) - 1),
            Self::Hold(_) | Self::Holding(_) => (Hold::WIDTH, Hold::HEIGHT),
            Self::Large(drawing) => (drawing.width(), drawing.height()),
            Self::Moving(animation) => (animation.width(), animation.height()),
            Self::Portrait(_) => Portrait::SIZE,
            Self::Number(number) | Self::Rings(number) => (numerals_width(number), NUMERAL_HEIGHT),
            Self::Pins(_) => (0, 0),
        }
    }

    /// This one, and then what says it in less room, when there is not enough for it.
    fn or_smaller(&self) -> impl Iterator<Item = Self> {
        let smaller = match self {
            Self::Hold(hold) => Some(hold.small(false)),
            Self::Holding(hold) => Some(hold.small(true)),
            _ => None,
        };
        [Some(*self), smaller].into_iter().flatten()
    }

    /// What goes on, or how it ended, where the picture says so.
    fn happens(&self, progress: Option<Progress>) -> Option<Happens> {
        Some(match self {
            Self::Icon(Icon::Check) => Happens::Ended(Ending::Done, None),
            Self::Icon(Icon::Warning) => Happens::Ended(Ending::Failed, None),
            Self::Icon(Icon::Stop) => Happens::Ended(Ending::Stopped, None),
            Self::Icon(icon) => Happens::Goes(progress.and_then(|_| Scene::worked_on(*icon))?),
            Self::Emitting(icon) => Happens::Goes(Scene::sent_by(*icon)),
            Self::Receiving(icon) => Happens::Goes(Scene::heard_by(*icon)),
            Self::Goes(scene) => Happens::Goes(*scene),
            Self::Ended(ending, scene) => Happens::Ended(*ending, Some(*scene)),
            _ => return None,
        })
    }

    /// It is as large as [`Self::size`] says. Its middle is in the middle of `place`, and in this row.
    fn draw(
        &self,
        canvas: &mut Canvas<'_>,
        scale: Scale,
        place: Area,
        middle: i32,
        (width, height): (i32, i32),
        progress: Option<Progress>,
    ) {
        let area = Area::new(place.center(width, height).x, middle - height / 2, width, height);
        let Area { x, y, .. } = area;
        match (self.happens(progress), self) {
            (Some(Happens::Goes(what)), _) => scene::play(canvas, place, middle, what, progress),
            (Some(Happens::Ended(ending, of)), _) => scene::end(canvas, scale, place, middle, ending, of),
            (None, Self::Icon(icon)) => scale.draw(canvas, &canvas.icon(*icon), x, y),
            (None, Self::Hold(hold) | Self::Holding(hold)) => {
                hold.draw(&mut canvas.part(area), matches!(self, Self::Holding(_)));
            }
            (None, Self::Dolphin) => act::look_around(&mut canvas.part(area)),
            (None, Self::Act(act)) => act.draw(&mut canvas.part(area)),
            (None, Self::Large(drawing)) => canvas.draw(drawing, x, y),
            (None, Self::Moving(animation)) => canvas.play_since(animation, canvas.frame.moment.age, x, y),
            (None, Self::Portrait(portrait)) => portrait.draw(&mut canvas.part(area)),
            // They are over their words, and not beside them: see `Message::draw_under`.
            _ => {}
        }
    }
}

impl Message<'_> {
    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        // "For 1 h" is not "for 8 h".
        [self.heading, self.body].into_iter().for_each(|words| canvas.aim_with_words(words));
        match self.picture {
            Picture::Number(_) | Picture::Rings(_) | Picture::Pins(_) => self.draw_under(canvas),
            _ => self.draw_about(self.body.into(), false, canvas),
        }
    }

    /// With the picture over the words, across the whole display, whichever way it is held.
    fn draw_under(&self, canvas: &mut Canvas<'_>) {
        const LEAST: i32 = 4;
        let mut area = canvas.area();
        self.draw_progress(canvas, &mut area);
        let words = area.inset(Self::edge(canvas.is_portrait()), 0);
        let lines = |words, weight| count_lines(words, area.width - 2, weight) * LINE;
        let tall = lines(self.heading, Weight::Bold) + lines(self.body, Weight::Regular);
        let room = area.height - tall - if tall > 0 { LEAST } else { 0 };
        let mut picture = 0;
        match self.picture {
            Picture::Number(number) | Picture::Rings(number) => {
                canvas.frame.said.aim_with(number);
                let number = Numerals::of(number);
                let size = Size::for_room(&number, area.width, room);
                let (wide, high) = size.of(&number);
                if wide > area.width || high > room {
                    canvas.worsen(Fit::Broken);
                }
                picture = high;
                let aside = if let Picture::Rings(_) = self.picture { scene::shake(canvas) } else { 0 };
                let place = Area { x: area.x + aside, ..area };
                let y = area.y + ((room - high).max(0) + 1) / 2;
                canvas.part(place).write_number(&number, size, area.width, y);
            }
            Picture::Pins(pins) => {
                let high = pins::height(pins, area.width);
                if high <= room {
                    picture = high;
                    let place = Area { y: area.y + (room - high) / 2, height: high, ..area };
                    pins::draw(&mut canvas.part(place), pins);
                } else {
                    // Nobody can do without it, as they can without an icon.
                    canvas.worsen(Fit::Broken);
                }
            }
            _ => {}
        }
        let left = (room - picture).max(0);
        let above = (left + 1) / 2 + picture + if picture > 0 && tall > 0 { LEAST } else { 0 };
        let mut words = Area { y: words.y + above, height: words.height - above, ..words };
        let heading = canvas.write_lines(self.heading, words, Align::Center, Weight::Bold);
        words.take_top(heading * LINE);
        canvas.write_lines(self.body, words, Align::Center, Weight::Regular);
    }

    pub(crate) fn draw_progress(&self, canvas: &mut Canvas<'_>, area: &mut Area) {
        if let Some(progress) = self.progress {
            // Two dots under it, and one over it, which with the air of the last line of text is as much.
            let place = area.take_bottom(ROW - 1).inset(4, 0);
            progress.draw(&mut canvas.part(Area { y: place.y + 1, height: 7, ..place }));
        }
    }

    /// What it needs when it is this wide. The picture can go, and the words cannot.
    pub(crate) fn least_height(&self, width: i32, portrait: bool) -> i32 {
        let width = width - 2 * Self::edge(portrait);
        let words = count_lines(self.heading, width, Weight::Bold) + count_lines(self.body, width, Weight::Regular);
        let number = if let Picture::Number(_) | Picture::Rings(_) = self.picture { NUMERAL_HEIGHT + 4 } else { 0 };
        number + words * LINE + if self.progress.is_some() { ROW - 1 } else { 0 }
    }

    const fn edge(portrait: bool) -> i32 {
        if portrait { 1 } else { 2 }
    }

    /// With this in the place of its body. `is_found` is for what was found just now.
    fn draw_about(&self, body: Label<'_>, is_found: bool, canvas: &mut Canvas<'_>) {
        let lines = |width| count_lines(self.heading, width, Weight::Bold) + body.lines(width, Weight::Regular);
        // Without a picture over them, the words are in the middle of their height.
        let words = |canvas: &mut Canvas<'_>, mut area: Area, align, is_under: bool| {
            if !is_under {
                area.take_top((area.height - lines(area.width) * LINE).max(0) / 2);
            }
            let heading = canvas.write_lines(self.heading, area, align, Weight::Bold);
            area.take_top(heading * LINE);
            canvas.write_target(body, area, align, Weight::Regular);
        };
        let draw =
            |canvas: &mut Canvas<'_>, picture: Picture<'_>, scale, place: Area, middle: i32, size: (i32, i32)| {
                // Nothing that moves touches the words, or the edge of the display.
                let place = place.inset(3, 0);
                picture.draw(canvas, scale, place, middle, size, self.progress);
                if is_found {
                    scene::shine(canvas, scale, place, middle);
                }
            };
        let mut area = canvas.area();
        self.draw_progress(canvas, &mut area);
        // The words matter more than the picture, so a long text gets its place.
        let alone = area.inset(Self::edge(canvas.is_portrait()), 0);
        if canvas.is_portrait() {
            let room = area.height - lines(alone.width) * LINE;
            let wide = area.width;
            let size = |picture: &Picture<'_>, scale| picture.size(scale, (wide, room - AIR));
            let fitting = self.picture.or_smaller().find_map(|picture| {
                let (scale, left) = Scale::over(room, |scale| size(&picture, scale).1)?;
                Some((picture, scale, left))
            });
            let Some((picture, scale, left)) = fitting else {
                return words(canvas, alone, Align::Center, false);
            };
            let size = size(&picture, scale);
            let height = size.1;
            let place = area.take_top(above(left) + height + AIR);
            let middle = place.y + above(left) + height / 2;
            draw(canvas, picture, scale, Area { height: place.height - 1, ..place }, middle, size);
            return words(canvas, Area { x: alone.x, width: alone.width, ..area }, Align::Center, true);
        }
        // The words begin at the same place on every screen of a kind. A picture gives way before they are close to the
        // lines over and under them, and before it breaks what the heading says.
        for picture in self.picture.or_smaller() {
            let moves = picture.happens(self.progress).is_some();
            let wide = |scale| match (picture, scale) {
                // It ends in its water, and that is as wide as its place.
                (Picture::Dolphin | Picture::Act(_), Scale::Huge) => 44,
                (Picture::Dolphin | Picture::Act(_), Scale::Large) => 36,
                // It has its air in it, and the words stay clear of it.
                (Picture::Hold(_) | Picture::Holding(_), _) => Hold::WIDTH + 3,
                // What moves needs some room on each side.
                (_, Scale::Huge) if moves => 44,
                (_, Scale::Large) if moves => 32,
                _ => (if scale == Scale::Huge { 40 } else { 28 }).max(picture.size(scale, (0, 0)).0 + 6),
            };
            let title = |scale| count_lines(self.heading, area.width - wide(scale) - 2, Weight::Bold);
            let least_title = title(Scale::Large);
            for scale in Scale::ALL {
                let mut beside = area;
                let place = beside.take_left(wide(scale));
                let size = picture.size(scale, (place.width, area.height));
                beside.width -= 2;
                let tall = lines(beside.width) * LINE;
                let least = if scale == Scale::Huge { (tall + LINE).max(36) } else { tall };
                if area.height < size.1.max(least) || title(scale) > least_title {
                    continue;
                }
                draw(canvas, picture, scale, place, place.y + place.height / 2, size);
                return words(canvas, beside, Align::Left, false);
            }
        }
        words(canvas, alone, Align::Left, false);
    }
}

impl Progress {
    pub(crate) fn draw(self, canvas: &mut Canvas<'_>) {
        let (Self::Known(percent) | Self::Paused(percent) | Self::Left(percent)) = self else {
            return motion::swim(canvas, canvas.frame.moment.age);
        };
        canvas.outline(canvas.area());
        let inside = canvas.area().inset(2, 2);
        let done = inside.width * i32::from(percent.min(100)) / 100;
        let done = Area { width: canvas.glide(Part::Percent, done, RUNS), ..inside };
        canvas.fill(done, Ink::Dark);
        if let Self::Known(_) = self {
            /// How many milliseconds it takes for a dot.
            const PACE: u32 = 20;
            let age = canvas.frame.moment.age;
            // From one end to the other, whatever is done, so that its pace is the same all along.
            let glint = inside.x + (motion::moving(canvas, age) / PACE) as i32 % (inside.width + REST);
            if done.width >= NARROW && glint + 2 < done.right() {
                canvas.fill(Area { x: glint, width: 2, ..inside }, Ink::Clear);
            } else {
                // Over what is still to be done it goes on along the edge.
                let edge = Area { height: 1, ..inside.inset(0, -2) };
                canvas.part(edge).fill(Area::new(glint - inside.x, 0, 4, 1), Ink::Clear);
            }
        }
    }
}

impl Journey<'_> {
    #[inline(never)]
    pub(crate) fn draw_here(&self, canvas: &mut Canvas<'_>) {
        [self.heading, self.body].into_iter().for_each(|words| canvas.aim_with_words(words));
        let portrait = canvas.is_portrait();
        let mut area = canvas.area().inset(2, 0);
        let lines = |words, weight| count_lines(words, area.width, weight) * LINE;
        let words = lines(self.heading, Weight::Bold) + lines(self.body, Weight::Regular);
        // In portrait there is more room than any leap needs. In landscape a dot stays over the line at the foot.
        let (most, air) = if portrait { (60, 6) } else { (area.height, 1) };
        let way = area.take_top((area.height - words - air - 1).min(most));
        let age = canvas.frame.moment.age;
        let percent = canvas.glide(Part::Percent, i32::from(self.percent), RUNS).clamp(0, 100) as u8;
        motion::travel(&mut canvas.part(way), percent, age);
        area.take_top(air);
        let align = Align::Center;
        let taken = canvas.write_lines(self.heading, area, align, Weight::Bold);
        area.take_top(taken * LINE);
        canvas.write_lines(self.body, area, align, Weight::Regular);
    }
}

/// Something only the person can decide. The title is all of the question, with what cannot be taken back: "Delete for
/// good?". The first answer is the safe one, and it is the one selected at first. All of the others are
/// [`Action::commits`], so they wait until the person could see all of the name. An answer is one word, or two: it has
/// one line.
#[derive(Clone, Copy)]
pub struct Question<'a> {
    pub icon: Icon,
    /// What it is about.
    pub thing: Name<'a>,
    /// What the person has to know before they answer, in a sentence: what goes, and what stays. Mostly the title and
    /// the thing say it all, and then it is empty. In landscape there is room for two lines of it over two answers,
    /// and for one when somebody else asks.
    pub words: &'a str,
    /// Which program asked for it, by its name, when it was not the person. Empty when it was.
    pub by: &'a str,
    pub answers: &'a [Action<'a>],
    pub selected: usize,
}

/// Something the device just found, and what can be done with it: "Signal heard". It looks like a [`Question`], and
/// decides nothing: each action does what it does anywhere else, so a gate that was just heard opens as one that was
/// saved.
#[derive(Clone, Copy)]
pub struct Found<'a> {
    pub icon: Icon,
    pub thing: Name<'a>,
    pub actions: &'a [Action<'a>],
    pub selected: usize,
}

impl Question<'_> {
    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        let Self { icon, thing, words, by, answers, selected } = *self;
        let about = About { icon, thing, words, by, note: None, is_found: false };
        draw_choice(canvas, about, answers.len(), selected, &|at| {
            answers.get(at).map(|answer| if at == 0 { *answer } else { answer.commits() })
        });
    }
}

impl Found<'_> {
    /// `note` is what is known of the thing, one fact to a line.
    #[inline(never)]
    pub(crate) fn draw(&self, note: Option<&str>, canvas: &mut Canvas<'_>) {
        let Self { icon, thing, actions, selected } = *self;
        let about = About { icon, thing, words: "", by: "", note, is_found: true };
        draw_choice(canvas, about, actions.len(), selected, &|at| actions.get(at).copied());
    }
}

/// What a choice is about.
struct About<'a> {
    icon: Icon,
    thing: Name<'a>,
    words: &'a str,
    by: &'a str,
    /// What is only good to know. It may change while a key is down, because nothing is done to it.
    note: Option<&'a str>,
    /// Just now, so its icon shines.
    is_found: bool,
}

impl About<'_> {
    /// Bold, when no word of the thing is torn by that.
    fn weight(&self, width: i32, lines: i32) -> Weight {
        let is_torn = splits_word(self.thing.0, width, Weight::Bold);
        if is_torn { Weight::Regular } else { Label::from(self.thing).weight(width, lines) }
    }

    fn shine(&self, canvas: &mut Canvas<'_>, scale: Scale, place: Area, middle: i32) {
        if self.is_found {
            // It touches neither the words nor the edge of the display.
            scene::shine(canvas, scale, place.inset(3, 0), middle);
        }
    }

    /// The thing beside its icon, and on one line under it as many of the facts as there is room for.
    fn draw_beside(&self, note: &str, canvas: &mut Canvas<'_>) {
        const AIR: i32 = 4;
        let mut area = canvas.area();
        let ground = area.take_left(28);
        let place = ground.center(Scale::Large.icon(), Scale::Large.icon());
        Scale::Large.draw(canvas, self.icon.drawing(), place.x, place.y);
        self.shine(canvas, Scale::Large, ground, ground.y + ground.height / 2);
        area.width -= 2;
        let thing = Label::from(self.thing);
        let under = i32::from(!note.is_empty());
        let most = (area.height / LINE - under).max(1);
        let weight = self.weight(area.width, most);
        let lines = thing.lines_up_to(most, area.width, weight);
        area.take_top((area.height - (lines + under) * LINE).max(0) / 2);
        canvas.write_target(thing, area.take_top(lines * LINE), Align::Left, weight);
        let mut x = area.x;
        for fact in note.lines() {
            let wide = Weight::Regular.width(fact);
            if x + wide > area.right() {
                break;
            }
            canvas.write(fact, x, area.y, Align::Left, Weight::Regular);
            x += wide + 2 * AIR;
        }
    }

    fn draw(&self, canvas: &mut Canvas<'_>) {
        // From the mark of a program to its name.
        const BESIDE: i32 = Icon::SIZE + 3;
        canvas.frame.said.aim_at_name(self.thing.0);
        if let (Some(note), false) = (self.note, canvas.is_portrait()) {
            return self.draw_beside(note, canvas);
        }
        if self.words.is_empty() && self.by.is_empty() && self.note.is_none() {
            let picture = Picture::Icon(self.icon);
            return Message { picture, heading: "", body: "", progress: None }.draw_about(
                self.thing.into(),
                self.is_found,
                canvas,
            );
        }
        canvas.aim_with_words(self.words);
        canvas.frame.said.aim_with(self.by);
        let portrait = canvas.is_portrait();
        let mut area = canvas.area().inset(Message::edge(portrait), 0);
        let align = if portrait { Align::Center } else { Align::Left };
        let under = self.note.unwrap_or(self.words);
        let words = count_lines(under, area.width, Weight::Regular);
        // Who asks may take a second line in portrait, where there is room for it.
        let asker = Label::from(Name(self.by));
        let by = asker.lines(area.width - BESIDE, Weight::Regular);
        let by = by.min(if portrait { (area.height / LINE - words - 1).clamp(1, 2) } else { 1 });
        // The sentence has to be whole. A name can go by, so it has the lines that are left.
        let most = (area.height / LINE - words - by).max(1);
        let thing = Label::from(self.thing);
        let weight = if self.note.is_some() { self.weight(area.width, most) } else { thing.weight(area.width, most) };
        let lines = thing.lines_up_to(most, area.width, weight);
        let left = area.height - (lines + words + by) * LINE;
        let scale = if portrait { Scale::over(left, Scale::icon) } else { None };
        if let Some((scale, left)) = scale {
            let top = above(left);
            scale.draw(canvas, self.icon.drawing(), (canvas.width() - scale.icon()) / 2, top);
            let ground = area.take_top(top + scale.icon() + AIR);
            self.shine(canvas, scale, ground, top + scale.icon() / 2);
        } else {
            area.take_top(left.max(0) / 2);
        }
        if by > 0 {
            // First, as the one who speaks.
            let place = area.take_top(by * LINE);
            let wide = asker.width(Weight::Regular).min(place.width - BESIDE);
            let x = if portrait { place.x + (place.width - BESIDE - wide) / 2 } else { place.x };
            canvas.draw(Icon::Program.drawing(), x, place.y);
            let name = Area { x: x + BESIDE, y: place.y + 1, width: wide, height: by * LINE };
            canvas.write_target(asker, name, Align::Left, Weight::Regular);
        }
        canvas.write_target(thing, area.take_top(lines * LINE), align, weight);
        canvas.write_lines(under, area, align, Weight::Regular);
    }
}

/// A thing, with what can be done under it, one to a row.
fn draw_choice<'a>(
    canvas: &mut Canvas<'_>,
    about: About<'_>,
    count: usize,
    selected: usize,
    action: &dyn Fn(usize) -> Option<Action<'a>>,
) {
    let mut area = canvas.area();
    let height = count as i32 * ROW;
    // The air over the first answer goes when that gives the name one more line.
    let over = i32::from((area.height - height) % LINE == LINE - 1);
    let answers = area.take_bottom(height - over);
    canvas.frame.said.is_answered = true;
    about.draw(&mut canvas.part(area));
    let mut canvas = canvas.part(answers);
    let mut draw = |at: usize| {
        let place = Area::new(0, at as i32 * ROW - over, answers.width, ROW);
        if let Some(action) = action(at) {
            Row::answer(action).draw(&mut canvas.part(place), at == selected);
        }
    };
    // The selected one comes last, because all of the others decide what OK may do.
    (0..count).filter(|at| *at != selected).for_each(&mut draw);
    draw(selected);
    canvas.move_cursor();
}
