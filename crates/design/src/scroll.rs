// SPDX-License-Identifier: GPL-3.0-only

//! What is longer than the display and gets read line by line: which of its lines are in sight, and how they get there.

use core::cell::Cell;
use oxiflipper_stays::Stays;

use crate::{
    canvas::{Area, Canvas},
    frame::Ink,
    keys::{Key, Touch},
    letters::LINE,
    list::scroll_bar,
};

/// Which of several texts, and how far into it. A text that changes does not move the ones after it.
pub(crate) type Place = (usize, usize);

/// What is laid out in lines, of which only a few are in sight. It keeps none of them: each one says where the next one
/// starts.
pub(crate) trait Lines {
    /// Where the first one starts, if there is any.
    fn first(&self) -> Option<Place>;

    /// How tall the line is that starts here, and where the next one starts, which is a place further on.
    fn after(&self, at: Place) -> (i32, Option<Place>);

    fn draw(&self, canvas: &mut Canvas<'_>, at: Place, y: i32);
}

/// What the text with the number 1 is a part of.
pub(crate) struct Around {
    /// The last of its lines is the last of all.
    pub has_end: bool,
    /// The line with this byte is in black.
    pub mark: Option<usize>,
    /// How many bytes the whole has. Nobody knows how many lines that are, so the bar goes by them. Nothing when all of it
    /// is at hand.
    pub whole: usize,
}

/// How far into a text the person is. It is a place in the text and not a number of lines, because the lines are others
/// when the device is turned.
#[derive(Clone, Default, Debug, Stays)]
pub struct Scroll {
    /// Where the first line in sight starts.
    at: Cell<Place>,
    /// The lines to go over in the next picture, which knows where they are.
    steps: Cell<i32>,
    /// The same in pages. Only the picture knows how many lines a page has.
    pages: Cell<i32>,
    /// Whoever comes to the end stays there, whatever comes after it.
    follows: Cell<bool>,
}

/// All that a [`Scroll`] knows, for one that is somewhere else.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reached {
    pub at: (usize, usize),
    /// What the next picture still has to go over.
    pub steps: i32,
    pub pages: i32,
    /// Whether whoever comes to the end stays there.
    pub follows: bool,
}

/// The end of a text, wherever that is by now.
const END: Place = (usize::MAX, usize::MAX);

impl Scroll {
    pub const fn reached(&self) -> Reached {
        Reached { at: self.at.get(), steps: self.steps.get(), pages: self.pages.get(), follows: self.follows.get() }
    }

    pub fn reach(&self, Reached { at, steps, pages, follows }: Reached) {
        self.at.set(at);
        self.steps.set(steps);
        self.pages.set(pages);
        self.follows.set(follows);
    }

    /// This many lines under the start.
    pub const fn down(lines: i32) -> Self {
        Self { steps: Cell::new(lines), ..Self::from((0, 0)) }
    }

    /// The line with this byte of a [`Page`](crate::Page).
    pub const fn at(byte: usize) -> Self {
        Self::from((1, byte))
    }

    /// The end of a [`Page`](crate::Page) that grows. It goes on with what comes, until the person goes up, and again
    /// once they are back at the end.
    pub const fn end() -> Self {
        Self { follows: Cell::new(true), ..Self::from(END) }
    }

    const fn from(at: Place) -> Self {
        Self { at: Cell::new(at), steps: Cell::new(0), pages: Cell::new(0), follows: Cell::new(false) }
    }

    /// Where in the whole of a [`Page`](crate::Page) the first line in sight starts, in bytes. What the device keeps
    /// of a file has to be around it. At an end that grows it is more than there is.
    pub const fn place(&self) -> usize {
        let (of, start) = self.at.get();
        if of == 0 { 0 } else { start }
    }

    /// Whether what comes next is in sight.
    pub fn is_at_end(&self) -> bool {
        self.at.get() == END
    }

    /// Up and Down go line by line, and Left and Right page by page. A page ends with the line that the next one begins
    /// with, so nobody goes over a line that was not there.
    pub fn touch(&self, touch: Touch) {
        let (Touch::Press(key) | Touch::Repeat(key)) = touch else { return };
        let (count, by) = match key {
            Key::Up => (&self.steps, -1),
            Key::Down => (&self.steps, 1),
            Key::Left => (&self.pages, -1),
            Key::Right => (&self.pages, 1),
            Key::Ok | Key::Back => return,
        };
        count.set(count.get().saturating_add(by));
    }

    /// Draws the lines in sight on all of the canvas, and the bar beside them when there are more. Only the person changes
    /// the place: what one way to hold the device cannot show is there again in the other.
    #[inline(never)]
    pub(crate) fn show(&self, lines: &dyn Lines, canvas: &mut Canvas<'_>, around: &Around) {
        let height = canvas.height();
        let (laid, line) = Laid::out(lines, self.at.get());
        let end = laid.end;
        // The first one from which on all fit.
        let furthest = laid.around(&|spot| end.top - spot.top <= height).1;
        let line = line.or_before(furthest);
        let (steps, pages) = (self.steps.take(), self.pages.take());
        let from = line.index.saturating_add_signed(steps as isize).min(furthest.index);
        let mut first = if from == line.index { line } else { laid.around(&|spot| spot.index >= from).1 };
        for _ in 0..pages.unsigned_abs() {
            let next = laid.page(first, height, pages.signum()).or_before(furthest);
            if next.index == first.index {
                break;
            }
            first = next;
        }
        if first.index != line.index && first.index < end.index {
            let is_end = first.index == furthest.index && self.follows.get() && around.has_end;
            self.at.set(if is_end { END } else { first.start });
        }

        let rows = Area { width: canvas.width() - BAR, ..canvas.area() };
        let (mut seen, mut marked) = (None, None);
        let (mut next, mut y) = ((end.index > 0).then_some(first.start), 0);
        while let Some(at) = next {
            let (tall, after) = lines.after(at);
            if y + tall > height {
                break;
            }
            lines.draw(canvas, at, y);
            if let (1, start) = at {
                seen = Some((seen.map_or(start, |(first, _)| first), start));
                marked = if around.mark.is_some_and(|mark| start <= mark) { Some(y) } else { marked };
            }
            (y, next) = (y + tall, after);
        }
        // The last line before the mark has it, unless the mark is under all that is in sight.
        let is_past = around.mark.zip(next).is_some_and(|(mark, (_, next))| next <= mark);
        let marked = marked.filter(|_| !is_past).map(|y| Area { y, height: LINE, ..rows });
        if let Some(line) = marked {
            canvas.fill(line, Ink::Flip);
        }
        if end.index > 0 {
            let left = canvas.scroll_text(first.start, &|place| {
                let spot = laid.around(&|spot| spot.start >= place).1;
                (spot.start == place).then_some(spot.top)
            });
            if left != 0 {
                let upper = laid.around(&|spot| spot.bottom() > first.top - left).1;
                canvas.again(rows, |canvas| {
                    let (mut next, mut y) = (Some(upper.start), upper.top - first.top + left);
                    while let Some(at) = next
                        && y < height
                    {
                        let (tall, after) = lines.after(at);
                        lines.draw(canvas, at, y);
                        (y, next) = (y + tall, after);
                    }
                    if let Some(line) = marked {
                        canvas.fill(Area { y: line.y + left, ..line }, Ink::Flip);
                    }
                });
            }
        }
        if around.whole > 0 {
            let (start, last) = seen.unwrap_or((0, 0));
            bar(canvas, start, last - start, around.whole);
        } else if furthest.index > 0 {
            bar(canvas, first.index, end.index - furthest.index, end.index);
        }
    }

    /// The first line in sight where each has this many bytes, and there may be more of them than anyone can count one by
    /// one.
    pub(crate) fn first_of(&self, count: usize, bytes: usize, shown: usize) -> usize {
        let furthest = count.saturating_sub(shown);
        let line = (self.place() / bytes).min(furthest);
        let page = shown.saturating_sub(1).max(1) as i32;
        let steps = self.steps.take().saturating_add(self.pages.take().saturating_mul(page));
        let next = line.saturating_add_signed(steps as isize).min(furthest);
        if next != line {
            self.at.set(if next == furthest && self.follows.get() { END } else { (1, next * bytes) });
        }
        next
    }
}

/// What the bar at the right takes.
pub(crate) const BAR: i32 = 3;

/// Where what is in sight is in the whole, at the right of the canvas.
#[inline(never)]
pub(crate) fn bar(canvas: &mut Canvas<'_>, first: usize, shown: usize, count: usize) {
    // The bar has fewer dots than that, and a file has more bytes than fit in its sums.
    let by = (count >> 16).max(1);
    let place = canvas.area().take_right(BAR);
    scroll_bar(&mut canvas.part(place), (first / by) as i32, (shown / by) as i32, (count / by) as i32);
}

/// A line among all of them.
#[derive(Clone, Copy, Default)]
struct Spot {
    index: usize,
    start: Place,
    /// How far down it is, and how tall.
    top: i32,
    tall: i32,
}

impl Spot {
    const fn bottom(self) -> i32 {
        self.top + self.tall
    }

    const fn or_before(self, other: Self) -> Self {
        if self.index < other.index { self } else { other }
    }
}

/// How many places a [`Laid`] keeps.
const KNOWN: usize = 32;

/// Lines that were gone through once, from the first to the last. That is most of what a picture of a long text costs, so
/// it is done one time for each picture. It keeps where some of them start, and whoever looks for another one goes on
/// from there.
struct Laid<'a> {
    lines: &'a dyn Lines,
    /// One of every so many, from the first one on.
    known: [Spot; KNOWN],
    every: usize,
    /// What comes after the last line.
    end: Spot,
}

impl<'a> Laid<'a> {
    /// Also gives the line that this place is in.
    fn out(lines: &'a dyn Lines, at: Place) -> (Self, Spot) {
        let (mut known, mut every) = ([Spot::default(); KNOWN], 1);
        let (mut line, mut end) = (Spot::default(), Spot::default());
        let mut next = lines.first();
        while let Some(start) = next {
            let (tall, after) = lines.after(start);
            (end.start, end.tall) = (start, tall);
            if end.index == 0 || start <= at {
                line = end;
            }
            if end.index & (every - 1) == 0 {
                if end.index == KNOWN * every {
                    every *= 2;
                    (0..KNOWN / 2).for_each(|place| known[place] = known[2 * place]);
                }
                known[end.index / every] = end;
            }
            (end.index, end.top) = (end.index + 1, end.bottom());
            next = after;
        }
        (Self { lines, known, every, end }, line)
    }

    /// The last line that is not past something, and the first one that is. When there is none of the one kind it is the
    /// first line of all, and of the other it is the end.
    #[inline(never)]
    fn around(&self, is_past: &dyn Fn(&Spot) -> bool) -> (Spot, Spot) {
        let known = &self.known[..self.end.index.div_ceil(self.every)];
        let near = known.partition_point(|spot| !is_past(spot)).saturating_sub(1);
        let mut before = known.get(near).copied().unwrap_or_default();
        let mut spot = before;
        while spot.index < self.end.index {
            let (tall, next) = self.lines.after(spot.start);
            spot.tall = tall;
            if is_past(&spot) {
                return (before, spot);
            }
            before = spot;
            let Some(start) = next else { break };
            spot = Spot { index: spot.index + 1, start, top: spot.bottom(), tall };
        }
        (before, self.end)
    }

    /// The first line of the page after the one that starts with this line, or of the one before it. They share a line,
    /// when more than one fits.
    fn page(&self, from: Spot, height: i32, way: i32) -> Spot {
        if way > 0 {
            self.around(&|spot| spot.index > from.index + 1 && spot.bottom() > from.top + height).0
        } else {
            self.around(&|spot| spot.index + 1 >= from.index || spot.top + height >= from.bottom()).1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tall<'a>(&'a [i32]);

    impl Lines for Tall<'_> {
        fn first(&self) -> Option<Place> {
            Some((0, 0))
        }

        fn after(&self, (_, at): Place) -> (i32, Option<Place>) {
            (self.0[at], (at + 1 < self.0.len()).then_some((0, at + 1)))
        }

        fn draw(&self, _: &mut Canvas<'_>, _: Place, _: i32) {}
    }

    /// However tall its lines are.
    #[test]
    fn a_page_has_as_much_as_fits_and_a_line_of_the_one_before() {
        // More of them than anyone knows the places of.
        let tall = [11, 10, 10, 10, 11, 11, 10, 11, 10, 10, 10, 10, 10, 11].repeat(9);
        let sum = |from: usize, to: usize| tall[from..=to].iter().sum::<i32>();
        let lines = Tall(&tall);
        let (laid, _) = Laid::out(&lines, (0, 0));
        for (height, line) in (5..70).flat_map(|height| (0..tall.len()).map(move |line| (height, line))) {
            let spot = laid.around(&|spot| spot.index >= line).1;
            let next = laid.page(spot, height, 1).index;
            let is_last = line + 1 == tall.len();
            assert!(next == line + usize::from(!is_last) || sum(line, next) <= height, "{height} {line}: {next}");
            assert!(next + 1 >= tall.len() || sum(line, next + 1) > height, "{height} {line}: {next}");
            let before = laid.page(spot, height, -1).index;
            assert!(before == line.saturating_sub(1) || sum(before, line) <= height, "{height} {line}: {before}");
            assert!(before == 0 || sum(before - 1, line) > height, "{height} {line}: {before}");
        }
    }
}
