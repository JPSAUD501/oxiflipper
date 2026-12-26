// SPDX-License-Identifier: GPL-3.0-only

//! The text as rows, against what Momentum makes of its marks, and through a file that is never whole in memory.

use oxiflipper_design::{Key, Line, Touch, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_text_viewer::{
    TextViewer,
    lines::{Lines, Look, Side},
};
use oxiflipper_viewer::{Document, Pager};

const FILE: &str = "/ext/long.txt";

fn open(text: &[u8]) -> (Document, Slot) {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put(FILE, text);
    let name = Line::from_format(format_args!("{FILE}"));
    (Document::open(&name, &mut slot).expect("the file is there"), slot)
}

#[test]
fn a_mark_says_what_it_says_in_momentum() {
    for case in oxiflipper_golden::open("apps/text_viewer").cases() {
        let (document, _) = open(&case.quoted("text"));
        let align = match case.get("side") {
            "left" => Side::Left,
            "center" => Side::Center,
            "right" => Side::Right,
            other => panic!("{other}"),
        };
        let look = Look { is_bold: case.get("font") == "bold", is_even: case.get("font") == "even", align };
        let skips = case.get("skips").parse().expect("a number");
        assert_eq!(Look::read(&document, 0), (look, skips), "{}", case.name());
    }
}

/// Paragraphs of many lengths, and one that is longer than what is in memory.
fn long_text() -> String {
    let mut text: String =
        (0..120).map(|line| format!("{line} é uma linha{}\n", " que segue".repeat(line % 9))).collect();
    text += &"sem fim ".repeat(400);
    text + "\n\nfim"
}

#[test]
fn the_way_up_has_the_rows_of_the_way_down() {
    let text = long_text();
    for is_portrait in [false, true] {
        let (mut document, mut slot) = open(text.as_bytes());
        let (lines, mut pager) = (Lines::new(is_portrait), Pager::default());
        let mut tops = vec![0];
        loop {
            pager.touch(Touch::Press(Key::Down), &lines, &mut document, &mut slot).expect("the card is there");
            if tops.last() == Some(&pager.top()) {
                break;
            }
            tops.push(pager.top());
        }
        assert_eq!(pager.sees_until(&lines, &document), text.len() as u32);
        let long = text.find("sem fim").expect("it is in there") as u32;
        while pager.top() > 0 {
            let before = pager.top();
            pager.touch(Touch::Press(Key::Up), &lines, &mut document, &mut slot).expect("the card is there");
            assert!(pager.top() < before);
            // In the middle of a paragraph that is not whole in memory, the rows may fall otherwise.
            if pager.top() <= long {
                assert_eq!(tops.iter().rfind(|top| **top < before), Some(&pager.top()));
            }
        }
    }
}

#[test]
fn a_file_opens_where_the_person_left_it() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put(FILE, long_text().as_bytes());
    let mut stage = Stage::<TextViewer>::with_file(slot, FILE, Language::English, Turn::Landscape);
    let start = stage.draw();
    (0..5).for_each(|_| stage.press(Key::Right));
    let place = stage.draw();
    assert!(place != start);
    stage.press(Key::Back);
    assert!(stage.has_left());

    let again = Stage::<TextViewer>::with_file(stage.slot().clone(), FILE, Language::English, Turn::Landscape);
    assert!(again.draw() == place);
}
