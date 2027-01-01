// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Drawing,
    action::Action,
    canvas::{Area, Canvas},
    drawing,
    feel::Place,
    keys::{Key, Touch, Turn},
    letters::{Align, Weight},
    steps::toward,
};

/// A picture that is a button, where whoever made the panel put it.
#[derive(Clone, Copy)]
pub struct Button<'a> {
    pub x: i32,
    pub y: i32,
    /// Its place for the arrows. A column or a row may have nothing in it.
    pub column: i32,
    pub row: i32,
    pub picture: &'a Drawing<'a>,
    /// How it looks while it is selected. Without one, dark and clear are turned around.
    pub selected: Option<&'a Drawing<'a>>,
}

/// What is on a panel and is no button.
#[derive(Clone, Copy)]
pub enum Fixture<'a> {
    Picture {
        x: i32,
        y: i32,
        picture: &'a Drawing<'a>,
    },
    /// The top of its capitals is at `y`.
    Words {
        x: i32,
        y: i32,
        words: &'a str,
        weight: Weight,
    },
}

/// Buttons with pictures at free places, as a script or an app from elsewhere lays them out for a display that is 64
/// dots wide and 128 tall. It is always upright. For a remote of ours there is [`Pad`](crate::Pad). Draw it on a
/// [`Content::Drawing`](crate::Content::Drawing).
#[derive(Clone, Copy)]
pub struct Panel<'a> {
    pub fixtures: &'a [Fixture<'a>],
    pub buttons: &'a [Button<'a>],
    pub selected: usize,
    pub is_pressed: bool,
    /// What OK does with any of them.
    pub action: Action<'a>,
}

/// Turn the device a quarter.
const TURN_IT: Drawing<'static> = drawing!("..###.." ".#...#." "#.....#" "#.....#" "#...#.#" ".#..##." "....###");

impl Panel<'_> {
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let is_turned = !canvas.is_portrait();
        canvas.frame.said.feel.at = Some(Place { at: self.selected, of: 0 });
        self.draw_upright(&mut canvas.upright());
        if is_turned {
            hint(canvas);
        }
        canvas.offer(&self.action, false);
    }

    fn draw_upright(&self, canvas: &mut Canvas<'_>) {
        for fixture in self.fixtures {
            match fixture {
                Fixture::Picture { x, y, picture } => canvas.draw(picture, *x, *y),
                Fixture::Words { x, y, words, weight } => canvas.write(words, *x, *y, Align::Left, *weight),
            }
        }
        for (button, at) in self.buttons.iter().zip(0..) {
            let is_selected = at == self.selected;
            let picture = button.selected.filter(|_| is_selected).unwrap_or(button.picture);
            canvas.draw(picture, button.x, button.y);
            let place = Area::new(button.x, button.y, picture.width(), picture.height());
            if is_selected && button.selected.is_none() {
                canvas.select(place);
            }
            // It gives way under the finger, whatever its picture is.
            if is_selected && self.is_pressed {
                canvas.select(place.inset(2, 2));
            }
        }
    }

    /// Which button is selected after this. `turn` is how the device is held, and the keys go with the panel.
    pub fn step(&self, touch: Touch, turn: Turn) -> usize {
        let (Touch::Press(key) | Touch::Repeat(key)) = touch else { return self.selected };
        if matches!(key, Key::Ok | Key::Back) {
            return self.selected;
        }
        let place = |at: usize| self.buttons.get(at).map(|button| Area::new(button.column, button.row, 1, 1));
        let goes_round = matches!(touch, Touch::Press(_));
        toward(self.buttons.len(), &place, self.selected, turn.upright(key), goes_round)
    }
}

/// In a corner that is free. A panel that has something in all four says for itself which way it goes.
fn hint(canvas: &mut Canvas<'_>) {
    let (right, bottom) = (canvas.width() - TURN_IT.width() - 1, canvas.height() - TURN_IT.height() - 1);
    let corners = [(right, 1), (right, bottom), (1, 1), (1, bottom)];
    let is_free = |(x, y): &(i32, i32)| {
        let place = Area::new(*x, *y, TURN_IT.width(), TURN_IT.height()).inset(-1, -1);
        !(place.y..place.bottom()).any(|y| (place.x..place.right()).any(|x| canvas.is_dark(x, y)))
    };
    if let Some((x, y)) = corners.into_iter().find(is_free) {
        canvas.draw(&TURN_IT, x, y);
    }
}
