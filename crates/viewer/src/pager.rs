// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Area, Canvas, Ink, Key, Touch};
use oxiflipper_kit::{Ask, Both, Files, Language, Trouble};

use crate::document::Document;

/// How a file is laid out in rows, for one way to hold the device. It only asks for what is around the row.
pub trait Flow {
    /// How many are in sight, one or more.
    fn rows(&self) -> u32;
    /// Where the row that starts here ends.
    fn end(&self, document: &Document, start: u32) -> u32;
    /// A place where a row starts, here or before.
    fn anchor(&self, document: &Document, at: u32) -> u32;
}

/// Where the line of text that has this place starts. None is that this is too far back to know.
pub fn line_start(document: &Document, at: u32) -> Option<u32> {
    let (from, before) = document.before(at);
    match before.iter().rposition(|byte| *byte == b'\n') {
        Some(end) => Some(from + end as u32 + 1),
        None => (from == 0).then_some(0),
    }
}

/// Goes through a [`Document`]. It keeps the first row in sight as a place in the file, which holds when the device is
/// turned.
#[derive(Clone, Copy, Default)]
pub struct Pager {
    top: u32,
}

impl Pager {
    pub const fn top(self) -> u32 {
        self.top
    }

    /// Up and Down go row by row, and Left and Right page by page. A page begins with the last row of the one before.
    pub fn touch(
        &mut self,
        touch: Touch,
        flow: &impl Flow,
        document: &mut Document,
        files: &mut dyn Files,
    ) -> Result<(), Trouble> {
        let (Touch::Press(key) | Touch::Repeat(key)) = touch else { return Ok(()) };
        let page = (flow.rows() - 1).max(1);
        document.look(self.top, files)?;
        match key {
            Key::Up => self.top = back(self.top, 1, flow, document, files)?,
            Key::Left => self.top = back(self.top, page, flow, document, files)?,
            Key::Down | Key::Right if self.sees_until(flow, document) < document.size() => {
                let over = if key == Key::Down { 1 } else { page };
                self.top = (0..over).fold(self.top, |start, _| next(start, flow, document));
                document.look(self.top, files)?;
                self.settle(flow, document, files)?;
            }
            _ => {}
        }
        document.look(self.top, files)
    }

    /// Puts the row that has this place at the top, or as near to it as the end of the file lets it.
    pub fn go_to(
        &mut self,
        at: u32,
        flow: &impl Flow,
        document: &mut Document,
        files: &mut dyn Files,
    ) -> Result<(), Trouble> {
        self.top = row_of(at.min(document.size().saturating_sub(1)), flow, document, files)?;
        document.look(self.top, files)?;
        self.settle(flow, document, files)?;
        document.look(self.top, files)
    }

    /// Goes only as far as it takes to have this place in sight.
    pub fn show(
        &mut self,
        at: u32,
        flow: &impl Flow,
        document: &mut Document,
        files: &mut dyn Files,
    ) -> Result<(), Trouble> {
        document.look(self.top, files)?;
        if at < self.top {
            self.top = row_of(at, flow, document, files)?;
        } else if at >= self.sees_until(flow, document) {
            let row = row_of(at, flow, document, files)?;
            self.top = back(row, flow.rows() - 1, flow, document, files)?;
        }
        document.look(self.top, files)
    }

    /// Where what is in sight ends.
    pub fn sees_until(self, flow: &impl Flow, document: &Document) -> u32 {
        (0..flow.rows()).fold(self.top, |start, _| next(start, flow, document))
    }

    /// There is no room under the end of the file while something is over the top.
    fn settle(&mut self, flow: &impl Flow, document: &mut Document, files: &mut dyn Files) -> Result<(), Trouble> {
        if self.sees_until(flow, document) >= document.size() {
            let last = row_of(document.size().saturating_sub(1), flow, document, files)?;
            self.top = self.top.min(back(last, flow.rows() - 1, flow, document, files)?);
        }
        Ok(())
    }
}

/// The start of the next row, or the end of the file.
fn next(start: u32, flow: &impl Flow, document: &Document) -> u32 {
    if start >= document.size() { document.size() } else { flow.end(document, start).max(start + 1) }
}

/// The start of the row that has this place.
pub fn row_of(at: u32, flow: &impl Flow, document: &mut Document, files: &mut dyn Files) -> Result<u32, Trouble> {
    document.look(at, files)?;
    let mut start = flow.anchor(document, at);
    loop {
        let end = next(start, flow, document);
        if end > at || end == start {
            return Ok(start);
        }
        start = end;
    }
}

fn back(
    mut top: u32,
    rows: u32,
    flow: &impl Flow,
    document: &mut Document,
    files: &mut dyn Files,
) -> Result<u32, Trouble> {
    for _ in 0..rows {
        let Some(before) = top.checked_sub(1) else { break };
        top = row_of(before, flow, document, files)?;
    }
    Ok(top)
}

/// This many hundredths of a size, as the person answered [`ask_percent`].
pub fn part_of(size: u32, percent: i32) -> u32 {
    (u64::from(size) * percent.clamp(0, 100) as u64 / 100) as u32
}

pub fn ask_percent(at: u32, size: u32, language: Language) -> Ask {
    const TITLE: Both<&str> = Both { english: "How far into it", portuguese: "Até que ponto" };
    let number = (u64::from(at) * 100 / u64::from(size.max(1))) as i32;
    Ask::Number { title: TITLE.of(language), least: 0, most: 100, number, unit: "%" }
}

/// What [`draw_bar`] takes on the right.
pub const BAR: i32 = 4;

/// Where in the file the person is, on the right edge. There is none when all of it is in sight. It looks like the one
/// of the design system, which only its own lists and pages have.
pub fn draw_bar(canvas: &mut Canvas<'_>, from: u32, to: u32, size: u32) {
    if from == 0 && to >= size {
        return;
    }
    let (x, height) = (canvas.width() - 1, canvas.height());
    for y in (0..height).step_by(2) {
        canvas.dot(x, y, Ink::Dark);
    }
    let shown = to.saturating_sub(from);
    let length = ((u64::from(shown) * height as u64 / u64::from(size.max(1))) as i32).max(6);
    // It touches the end only when there is nothing after it.
    let hidden = i64::from(size.saturating_sub(shown)).max(1);
    let top = (i64::from(height - length) * i64::from(from) / hidden) as i32;
    canvas.fill(Area::new(x - 1, top, 2, length), Ink::Dark);
}
