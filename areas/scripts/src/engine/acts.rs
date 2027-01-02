// SPDX-License-Identifier: GPL-3.0-only

//! What the person does on a screen of a script, and what the script hears of it.
//!
//! It is code of its own beside what [tells](super::screens) of the screen, because a script goes on in between.

use core::ops::{ControlFlow, Range};

use oxiflipper_design::{Action, Button, Drawing, Key, Panel, Touch, Turn, drawing};
use oxiflipper_script::{Class, Fault, List, Value, Values};

use super::devices::{Device, Job};
use super::drawing::{number, word};
use super::gui::Screens;
use super::kinds::{Sort, property, thing};
use super::life::{How, What};
use super::screens::{Seen, is_control};
use crate::work::{Act, Press, Side};

/// What a script made with [`Screens`], for who hears what the person does there.
#[derive(Default)]
pub struct Acted(pub Seen);

/// How many buttons of a panel can be reached.
const BUTTONS: usize = 32;

/// It has nothing that a script finds.
pub const CLASSES: &[Class] = &[];

impl Screens {
    /// Another one of its values is the one of this row now.
    fn select(&mut self, values: &mut dyn Values, at: u8, row: usize, value: u32) -> Result<(), Fault> {
        if let Some(child) = self.child(values, at, row) {
            let value = values.new_number(value.into())?;
            values.replace(child, thing!(Values.defaultSelected), value);
            self.has_changed(at);
        }
        Ok(())
    }

    /// The next thing from this row on that is a button. Both screens that are a picture have at the first place what a thing is.
    fn next_button(&self, values: &dyn Values, at: u8, rows: &mut Range<usize>) -> Option<(usize, List)> {
        const _: () = assert!(thing!(Widget.element) == thing!(Panel.type));
        let mut buttons = rows.filter_map(|row| Some((row, self.child(values, at, row)?)));
        buttons.find(|button| word(values, button.1, thing!(Panel.type)) == b"button")
    }

    fn has_button(&self, values: &dyn Values, at: u8, key: &str) -> bool {
        let mut rows = 0..self.count(values, at);
        while let Some((_, button)) = self.next_button(values, at, &mut rows) {
            if word(values, button, thing!(Widget.button)) == key.as_bytes() {
                return true;
            }
        }
        false
    }

    /// Which thing of a panel this button is, by the place among the buttons.
    fn button(&self, values: &dyn Values, at: u8, selected: usize) -> Option<u32> {
        let mut rows = 0..self.count(values, at);
        for _ in 0..selected {
            self.next_button(values, at, &mut rows)?;
        }
        self.next_button(values, at, &mut rows).map(|button| button.0 as u32)
    }

    /// The button that an arrow goes to from this one.
    fn beside(&self, values: &dyn Values, at: u8, selected: usize, key: Key, is_new: bool) -> usize {
        const NOTHING: Drawing<'static> = drawing!(".");
        let nowhere = Button { x: 0, y: 0, column: 0, row: 0, picture: &NOTHING, selected: None };
        let mut buttons = [nowhere; BUTTONS];
        let (mut count, mut rows) = (0, 0..self.count(values, at));
        for place in &mut buttons {
            let Some((_, button)) = self.next_button(values, at, &mut rows) else { break };
            place.column = number(values, button, thing!(Panel.matrixX));
            place.row = number(values, button, thing!(Panel.matrixY));
            count += 1;
        }
        let action = Action::press("");
        let panel = Panel { fixtures: &[], buttons: &buttons[..count], selected, is_pressed: false, action };
        // The area already turned the key with the picture.
        panel.step(if is_new { Touch::Press(key) } else { Touch::Repeat(key) }, Turn::Portrait)
    }

    /// A key as Momentum tells of one: down, then that it was short or long, and up.
    fn press(&mut self, at: u8, press: Press, what: &dyn Fn(How) -> What) {
        let was_held = self.is_held;
        self.is_held = press == Press::Hold || press == Press::Repeat && was_held;
        let (how, then): (&[How], _) = match press {
            Press::Down => (&[How::Press], None),
            Press::Hold => (&[How::Long], None),
            Press::Repeat => (&[How::Repeat], None),
            Press::Tap => (&[How::Press], (!was_held).then_some(How::Short)),
            Press::Up => (&[], (!was_held).then_some(How::Short)),
        };
        let last = matches!(press, Press::Tap | Press::Up).then_some(How::Release);
        how.iter().copied().chain(then).chain(last).for_each(|how| _ = self.tell(at, what(how)));
    }

    /// The person pressed a key on one that is a picture.
    fn press_key(&mut self, values: &dyn Values, key: Key, press: Press) {
        let Some((at, view)) = self.seen() else { return };
        let (sort, selected) = (view.sort, view.at);
        match (sort, key) {
            (Sort::Widget, Key::Left | Key::Ok | Key::Right) => {
                let key = match key {
                    Key::Left => "left",
                    Key::Right => "right",
                    _ => "center",
                };
                if self.has_button(values, at, key) {
                    self.press(at, press, &|how| What::Key { key, how });
                }
            }
            (Sort::Widget, Key::Up | Key::Down) if matches!(press, Press::Down | Press::Repeat) => {
                // There are as many lines as there are, and the picture stops at the last one.
                let line = if key == Key::Up { selected.saturating_sub(1) } else { selected + 1 };
                self.go(at, line);
            }
            (Sort::Panel, Key::Ok) => {
                if let Some(index) = self.button(values, at, selected) {
                    self.press(at, press, &|how| What::Input { index, how });
                }
            }
            (Sort::Panel, _) if matches!(press, Press::Down | Press::Repeat) => {
                let selected = self.beside(values, at, selected, key, press == Press::Down);
                self.go(at, selected);
            }
            _ => {}
        }
    }

    /// The person did something on the screen that they see.
    fn hear(&mut self, values: &mut dyn Values, act: Act, typed: &str) -> Result<(), Fault> {
        let Some((at, view)) = self.seen() else { return Ok(()) };
        let sort = view.sort;
        let what = match (sort, act) {
            (Sort::Submenu | Sort::Menu, Act::Row(row, _)) => What::Number(row.into()),
            (Sort::Buttons, Act::Row(row, press)) => {
                let child = self.child(values, at, row as usize);
                let is_control = child.is_some_and(|child| is_control(values, child));
                let was_held = core::mem::replace(&mut self.is_held, press == Press::Hold);
                // One hears the key go down and up, and the other only that it was used. Both hear that it is held.
                let how = match (is_control, press) {
                    (_, Press::Hold) => How::Long,
                    (true, Press::Up) if was_held => return Ok(()),
                    (true, Press::Up | Press::Tap) => How::Short,
                    (true, Press::Down) | (_, Press::Repeat) => return Ok(()),
                    (false, Press::Down) => How::Press,
                    (false, Press::Up) => How::Release,
                    (false, Press::Tap) => {
                        self.tell(at, What::Input { index: row, how: How::Press });
                        How::Release
                    }
                };
                What::Input { index: row, how }
            }
            (Sort::Values, Act::Value(row, value)) => {
                self.select(values, at, row as usize, value)?;
                What::Value { item: row, value }
            }
            (Sort::Text, Act::Typed) => {
                // It is there the next time.
                let typed = values.new_text(typed.as_bytes())?;
                self.put(values, at, property!(Text.defaultText), typed);
                What::Typed
            }
            (Sort::Bytes, Act::Typed) => What::TypedBytes,
            (Sort::Number, Act::Number(number)) => What::Number(number.into()),
            (Sort::Question, Act::Answer(side)) => What::Word(match side {
                Side::Left => "left",
                Side::Center => "center",
                Side::Right => "right",
            }),
            _ => return Ok(()),
        };
        self.tell(at, what);
        Ok(())
    }
}

impl Device for Acted {
    fn acts(
        &mut self,
        values: &mut dyn Values,
        act: Act,
        typed: &str,
        job: Option<&Job>,
    ) -> Result<ControlFlow<Value>, Fault> {
        match (act, job) {
            (Act::Picked(true), Some(Job::Gui(_))) => {
                return values.new_text(typed.as_bytes()).map(ControlFlow::Break);
            }
            (Act::Picked(false), Some(Job::Gui(_))) => {
                return Ok(ControlFlow::Break(Value::UNDEFINED));
            }
            (Act::Key(key, press), _) => self.press_key(values, key, press),
            _ => self.hear(values, act, typed)?,
        }
        Ok(ControlFlow::Continue(()))
    }
}
