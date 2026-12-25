// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Canvas, Dial, Drawing, Fact, Frame, Keyboard, Keys, Label, Line, Meaning, NamesRead, Pattern, Row, Scroll,
    Side, Signal, Turn, View, free_name, is_same_name, leap, pack, step,
    system::{Lock, Passcode, Prompt, close, draw_start},
};

pub fn call() {
    keep![Canvas::new, Canvas::turn, View::draw, Lock::draw, Passcode::draw, Prompt::draw, view, Row::icon];
    keep![Frame::default, Frame::fit, Frame::offers, Frame::sends, Frame::is_too_soon, Frame::meaning];
    keep![
        Frame::commits,
        Frame::takes,
        Frame::is_answered,
        Frame::names_read,
        Frame::title,
        Frame::names,
        strips,
        NamesRead::is_empty
    ];
    keep![
        Action::press,
        Action::at_once,
        Action::harmless,
        Action::commits,
        Action::sends,
        Meaning::is_for_the_same,
        Side::once,
        Side::shows,
        Fact::new
    ];
    keep![Dial::new, Dial::press, Scroll::down, Scroll::touch, step, leap, Drawing::packed, pack::<1>];
    keep![Keyboard::new, Keyboard::with_lengths, Keyboard::with_text, Keyboard::offer, Keyboard::touch];
    keep![
        Keys::new,
        Keys::down,
        Keys::up,
        Keys::is_down,
        Keys::tick,
        Keys::let_go,
        Keys::touch,
        Keys::is_on_its_way,
        Keys::armed
    ];
    keep![Keys::holding, Turn::pressed, Turn::key, Line::insert, Line::remove, name, is_same_name];
    keep![Signal::pattern, Pattern::lasts, Pattern::length, Pattern::is_lit, draw_start, close];
}

fn view<'a>(title: Label<'a>, content: oxiflipper_design::Content<'a>) -> View<'a> {
    View::new(title, content)
}

fn strips(frame: &Frame) {
    crate::iterator(frame.strips());
}

fn name(wanted: &str, is_taken: &dyn Fn(&str) -> bool) -> Option<Line> {
    free_name(wanted, is_taken)
}
