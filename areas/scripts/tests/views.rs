// SPDX-License-Identifier: GPL-3.0-only

//! What a script puts on its screens, dot by dot where it draws, and what it hears of the person there.

use oxiflipper_area_scripts::{Act, END, Found, ListOf, Made as Screen, Press, Refusal, Side, Work};
use oxiflipper_design::{Key, Text, Weight};
use oxiflipper_script::{Fault, Kind};

use stage::{Room, Stage, outcome, room};

#[allow(dead_code, reason = "the tests of the engine want more of it")]
mod stage;

const ON_CARD: &str = "apps/Scripts/x.js";

/// A picture of 5 by 3 dots, as other tools for the Flipper write it.
const PICTURE: [u8; 15] = [11, 0, 0, 0, 5, 0, 0, 0, 3, 0, 0, 0, 0b10101, 0b01010, 0b11111];
const SEEN: [&str; 3] = ["# # #", " # # ", "#####"];

/// A script that shows this screen and prints all that it hears of it.
fn with(view: &str, hears: &str) -> String {
    let heard = match hears {
        "" => String::new(),
        _ => format!("loop.subscribe({hears}, function (_, heard) {{ print(JSON.stringify(heard)); }});"),
    };
    format!(
        "let loop = require('event_loop'), gui = require('gui'), icons = require('gui/icon');
let ours = icons.loadFxbm('/ext/ours.fxbm');
let view = {view};
{heard}
gui.viewDispatcher.switchTo(view);
loop.run();"
    )
}

fn begun<'r>(room: &'r Room, source: &str) -> Stage<'r> {
    let mut stage = Stage::new(room, &[(ON_CARD, source.as_bytes()), ("ours.fxbm", &PICTURE)]);
    stage.run.look = 0;
    stage.begin(true);
    stage.wait(100);
    stage
}

/// All that the script printed until now.
fn printed(stage: &mut Stage) -> String {
    stage.wait(100);
    stage.pause();
    stage.does(Work::Printed { from: END });
    stage.text().0
}

/// The dots on the display, which is this wide.
struct Dots(Vec<u8>, usize);

impl Dots {
    fn of(stage: &Stage) -> Self {
        let mut all = vec![0; 1024];
        for found in &stage.found {
            if let Found::Dots(from, dots) = found {
                all[usize::from(*from)..][..dots.len()].copy_from_slice(dots);
            }
        }
        Self(all, if stage.shows().1 == &Screen::Panel { 64 } else { 128 })
    }

    fn is_dark(&self, x: usize, y: usize) -> bool {
        let at = y * self.1 + x;
        self.0[at / 8] >> (at % 8) & 1 == 1
    }

    /// A part of it as text.
    fn part(&self, left: usize, top: usize, width: usize, height: usize) -> Vec<String> {
        let row = |y| (left..left + width).map(|x| if self.is_dark(x, y) { '#' } else { ' ' }).collect();
        (top..top + height).map(row).collect()
    }

    /// The first and the last column and row with something, between these rows.
    fn edges(&self, rows: std::ops::Range<usize>) -> [usize; 4] {
        let dark: Vec<_> =
            rows.flat_map(|y| (0..self.1).map(move |x| (x, y))).filter(|(x, y)| self.is_dark(*x, *y)).collect();
        let (columns, rows) = (dark.iter().map(|dot| dot.0), dark.iter().map(|dot| dot.1));
        [columns.clone().min(), columns.max(), rows.clone().min(), rows.max()]
            .map(|edge| edge.expect("there is something"))
    }
}

fn drawn(children: &str) -> Dots {
    let room = room();
    let stage = begun(&room, &with(&format!("require('gui/widget').makeWith({{}}, [{children}])"), ""));
    Dots::of(&stage)
}

#[test]
fn a_script_draws_each_shape_where_it_says() {
    let dots = drawn(
        "{ element: 'line', x1: 3, y1: 2, x2: 7, y2: 4 },
        { element: 'rect', x: 20, y: 5, w: 8, h: 6, radius: 2, fill: false },
        { element: 'rect', x: 40, y: 5, w: 4, h: 3, radius: 0, fill: true },
        { element: 'circle', x: 60, y: 20, radius: 3, fill: false },
        { element: 'circle', x: 80, y: 20, radius: 3, fill: true },
        { element: 'icon', x: 100, y: 30, iconData: ours }",
    );
    assert_eq!(dots.part(3, 2, 5, 3), ["#    ", " ##  ", "   ##"]);
    let frame = [" ###### ", "#      #", "#      #", "#      #", "#      #", " ###### "];
    assert_eq!(dots.part(20, 5, 8, 6), frame);
    assert_eq!(dots.part(39, 4, 6, 5), ["      ", " #### ", " #### ", " #### ", "      "]);
    let ring = ["  ###  ", " #   # ", "#     #", "#     #", "#     #", " #   # ", "  ###  "];
    assert_eq!(dots.part(57, 17, 7, 7), ring);
    let disc = ["  ###  ", " ##### ", "#######", "#######", "#######", " ##### ", "  ###  "];
    assert_eq!(dots.part(77, 17, 7, 7), disc);
    assert_eq!(dots.part(100, 30, 5, 3), SEEN);
}

#[test]
fn a_text_is_on_the_side_of_its_place_that_the_script_says() {
    let at = |align: &str, font: &str| {
        let text = format!("{{ element: 'string', x: 64, y: 32, align: '{align}', font: '{font}', text: 'HOH' }}");
        drawn(&text).edges(0..64)
    };
    let wide = Weight::Regular.width("HOH") as usize;
    assert_eq!(at("tl", "secondary"), [64, 63 + wide, 32, 38]);
    assert_eq!(at("cr", "secondary"), [64 - wide, 63, 29, 35]);
    assert_eq!(at("bm", "secondary"), [64 - wide / 2, 63 - wide / 2 + wide, 25, 31]);
    assert_eq!(at("tl", "primary"), [64, 63 + Weight::Bold.width("HOH") as usize, 32, 38]);
}

#[test]
fn a_script_writes_big_numbers_and_texts_of_many_lines() {
    let dots = drawn(
        "{ element: 'string', x: 0, y: 0, align: 'tl', font: 'big_numbers', text: '11' },
        { element: 'string_multiline', x: 60, y: 0, align: 'tl', font: 'secondary', text: 'II\\nII' }",
    );
    // The big ones begin 12 dots after each other.
    assert_eq!(dots.part(0, 0, 12, 20), dots.part(12, 0, 12, 20));
    assert_eq!(dots.part(0, 0, 24, 20).iter().filter(|row| row.contains('#')).count(), 14);
    assert_eq!(dots.part(60, 0, 20, 7), dots.part(60, 10, 20, 7));
    assert!(dots.is_dark(60, 0) && dots.part(60, 7, 20, 3).concat().trim().is_empty());
}

#[test]
fn a_long_text_scrolls_inside_of_its_place() {
    let text = "{ element: 'text_scroll', x: 10, y: 5, w: 40, h: 20, text: 'I\\nII\\nIII\\nIIII' }";
    let room = room();
    let mut stage = begun(&room, &with(&format!("require('gui/widget').makeWith({{}}, [{text}])"), ""));
    let first = Dots::of(&stage);
    stage.act(Act::Key(Key::Down, Press::Down));
    let next = Dots::of(&stage);
    // What was the second line is the first one now, and the mark at the right went down.
    assert_eq!(next.part(10, 5, 30, 7), first.part(10, 15, 30, 7));
    let mark = |dots: &Dots| (5..25).position(|y| dots.is_dark(49, y)).expect("there is a mark");
    assert!(mark(&next) > mark(&first));
}

#[test]
fn the_keys_of_a_drawing_have_their_words_and_say_when_they_are_used() {
    let buttons =
        "[{ element: 'button', button: 'left', text: 'No' }, { element: 'button', button: 'center', text: 'Go' },
        { element: 'button', button: 'right', text: 'Yes' }]";
    let room = room();
    let source = with(&format!("require('gui/widget').makeWith({{}}, {buttons})"), "view.button");
    let mut stage = begun(&room, &source);
    let dots = Dots::of(&stage);
    let [left, right, top, bottom] = dots.edges(0..64);
    assert_eq!((left, right, bottom), (0, 127, 63));
    assert!(top > 45, "{top}");
    let place = |from| dots.part(from, 63, 1, 1)[0].contains('#');
    assert!(place(5) && !place(40) && place(64) && !place(90) && place(120));
    for (key, press) in [
        (Key::Left, Press::Down),
        (Key::Left, Press::Up),
        (Key::Ok, Press::Down),
        (Key::Ok, Press::Hold),
        (Key::Ok, Press::Up),
    ] {
        stage.act(Act::Key(key, press));
    }
    let heard = |key: &str, how: &str| format!("{{\"key\":\"{key}\",\"type\":\"{how}\"}}");
    let left = ["press", "short", "release"].map(|how| heard("left", how));
    let center = ["press", "long", "release"].map(|how| heard("center", how));
    assert_eq!(printed(&mut stage), [left, center].concat().join("\n"));
}

#[test]
fn a_panel_has_its_things_where_they_belong_and_tells_all_of_a_key() {
    let panel = "require('gui/button_panel').makeWith({ matrixSizeX: 1, matrixSizeY: 2 }, [
        { type: 'label', x: 4, y: 20, font: 'primary', text: 'HOH' },
        { type: 'label', x: 4, y: 40, font: 'secondary', text: 'HOH' },
        { type: 'label', x: 4, y: 60, font: 'keyboard', text: 'HOH' },
        { type: 'icon', x: 50, y: 7, icon: ours },
        { type: 'button', x: 10, y: 80, matrixX: 0, matrixY: 0, icon: ours, iconSelected: icons.getBuiltin('js_script_10px') },
        { type: 'button', x: 10, y: 100, matrixX: 0, matrixY: 1, icon: ours, iconSelected: icons.getBuiltin('js_script_10px') },
    ])";
    let room = room();
    let mut stage = begun(&room, &with(panel, "view.input"));
    let dots = Dots::of(&stage);
    // A label stands on its y.
    let wide = |weight: Weight| 3 + weight.width("HOH") as usize;
    assert_eq!(dots.edges(10..30), [4, wide(Weight::Bold), 13, 19]);
    assert_eq!(dots.edges(30..50), [4, wide(Weight::Regular), 33, 39]);
    assert_eq!(dots.edges(50..70), [4, 4 + 2 * 6 + 3, 53, 59]);
    assert_eq!(dots.part(50, 7, 5, 3), SEEN);
    assert_ne!(dots.part(10, 80, 5, 3), SEEN);
    assert_eq!(dots.part(10, 100, 5, 3), SEEN);

    stage.act(Act::Key(Key::Down, Press::Down));
    let dots = Dots::of(&stage);
    assert_eq!(dots.part(10, 80, 5, 3), SEEN);
    assert_ne!(dots.part(10, 100, 5, 3), SEEN);
    for press in [Press::Down, Press::Up, Press::Down, Press::Hold, Press::Repeat, Press::Up] {
        stage.act(Act::Key(Key::Ok, press));
    }
    let all: Vec<String> = ["press", "short", "release", "press", "long", "repeat", "release"]
        .map(|how| format!("{{\"index\":5,\"type\":\"{how}\"}}"))
        .into();
    assert_eq!(printed(&mut stage), all.join("\n"));
}

#[test]
fn a_script_hears_which_entry_which_value_and_which_answer() {
    let room = room();
    let menu = "require('gui/menu').makeWith({}, [{ icon: ours, label: 'One' }, { icon: ours, label: 'Two' }])";
    let mut stage = begun(&room, &with(menu, "view.chosen"));
    assert_eq!(stage.shows().1, &Screen::List(ListOf::Menu, 2));
    stage.act(Act::Row(1, Press::Tap));
    assert_eq!(printed(&mut stage), "1");

    let list = "require('gui/vi_list').makeWith({}, [
        { label: 'Lamp', variants: ['Off', 'On'] }, { label: 'Color', variants: ['Red', 'Green', 'Blue'], defaultSelected: 2 }])";
    let room = stage::room();
    let mut stage = begun(&room, &with(list, "view.valueUpdate"));
    let row = |stage: &Stage| (stage.rows()[1].value.as_str().to_owned(), stage.rows()[1].at);
    assert_eq!(row(&stage), ("Blue".into(), 2));
    stage.act(Act::Value(1, 0));
    assert_eq!(row(&stage), ("Red".into(), 0));
    assert_eq!(printed(&mut stage), r#"{"itemIndex":1,"valueIndex":0}"#);

    let dialog = "require('gui/dialog').makeWith({ header: 'Lamp', text: 'Is it on?', left: 'No', center: 'Help', right: 'Yes' })";
    let room = stage::room();
    let mut stage = begun(&room, &with(dialog, "view.input"));
    assert_eq!(stage.shows().1, &Screen::Question(["No", "Help", "Yes"].map(Text::of)));
    stage.act(Act::Answer(Side::Right));
    assert_eq!(printed(&mut stage), "\"right\"");
}

#[test]
fn a_text_can_begin_at_its_end_and_a_keyboard_can_keep_to_names_of_files() {
    let room = room();
    let page = |more: &str| {
        let source = with(&format!("require('gui/text_box').makeWith({{ text: 'First\\nLast'{more} }})"), "");
        let mut stage = Stage::new(&room, &[(ON_CARD, source.as_bytes()), ("ours.fxbm", &PICTURE)]);
        stage.begin(true);
        let Screen::Page { at_end, .. } = *stage.shows().1 else { panic!("it is no page") };
        assert_eq!(stage.text().0, "First\nLast");
        stage.pause();
        stage.does(Work::End);
        at_end
    };
    assert_eq!([page(""), page(", focus: 'start'"), page(", focus: 'end'")], [false, false, true]);

    let room = stage::room();
    let stage = begun(&room, &with("require('gui/text_input').makeWith({ illegalSymbols: false })", ""));
    assert!(matches!(stage.shows().1, Screen::Text { is_free: false, .. }));
}

#[test]
fn the_things_on_a_screen_change_while_the_script_runs() {
    let room = room();
    let source = "let loop = require('event_loop'), gui = require('gui');
let view = require('gui/submenu').makeWith({ header: 'Lamps' }, ['Desk', 'Bed']);
gui.viewDispatcher.switchTo(view);
delay(100);
view.addChild('Door');
delay(100);
view.resetChildren();
delay(100);
view.setChildren(['Garage']);
delay(100);";
    let mut stage = Stage::new(&room, &[(ON_CARD, source.as_bytes())]);
    stage.run.look = 0;
    let mut seen = Vec::new();
    stage.begin(true);
    for _ in 0..4 {
        stage.wait(50);
        let names = stage.rows().iter().map(|row| row.name.as_str()).collect::<Vec<_>>().join(" ");
        seen.push((stage.shows().1.clone(), names));
        stage.found.clear();
        stage.wait(50);
    }
    let list = |count, names: &str| (Screen::List(ListOf::Rows, count), names.to_owned());
    assert_eq!(seen, [list(2, "Desk Bed"), list(3, "Desk Bed Door"), list(0, ""), list(1, "Garage")]);
}

#[test]
fn the_screens_go_behind_what_was_printed_and_come_back() {
    let room = room();
    let source = "let loop = require('event_loop'), gui = require('gui');
gui.viewDispatcher.switchTo(require('gui/submenu').makeWith({ header: 'Lamps' }, ['Desk']));
gui.viewDispatcher.sendTo('back');
print('Behind');
delay(100);
gui.viewDispatcher.sendTo('front');
delay(100);";
    let mut stage = begun(&room, source);
    let shown: Vec<&Screen> = stage
        .found
        .iter()
        .filter_map(|found| if let Found::Shows(shows) = found { Some(&shows.what) } else { None })
        .collect();
    assert_eq!(shown.last(), Some(&&Screen::List(ListOf::Rows, 1)));
    assert!(shown.contains(&&Screen::Printed));
    stage.wait(1000);
}

#[test]
fn a_script_sends_numbers_and_values_to_itself_as_many_as_there_is_room_for() {
    let source = "let loop = require('event_loop'), gui = require('gui');
let sent = 0;
for (let at = 0; at < 40; at++) if (gui.viewDispatcher.sendCustom(at)) sent++;
let heard = [];
loop.subscribe(gui.viewDispatcher.custom, function (_, number) { heard.push(number); });
let queue = loop.queue(3);
print(sent >= 16, queue.send('a'), queue.send('b'), queue.send('c'), queue.send('d'));
loop.subscribe(queue.input, function (_, value) { print(value); });
loop.subscribe(loop.timer('oneshot', 100), function () { print(heard.length === sent, heard[0], heard[15]); loop.stop(); });
loop.run();
print(queue.send('e'));";
    let (printed, wrong) = outcome(&[(ON_CARD, source.as_bytes())]);
    assert_eq!((printed.as_str(), wrong), ("true true true true false\na\nb\nc\ntrue 0 15\ntrue", None));
}

#[test]
fn a_file_that_nobody_picked_is_undefined() {
    let room = room();
    let mut stage = begun(&room, "print(require('gui/file_picker').pickFile('/ext', '*'));");
    stage.act(Act::Picked(false));
    stage.does(Work::Printed { from: END });
    assert_eq!(stage.text().0, "undefined");
}

/// There is room for 32 at a time.
#[test]
fn screens_and_pictures_that_a_script_forgets_make_room_for_others() {
    let source = "let loading = require('gui/loading'), icons = require('gui/icon');
for (let at = 0; at < 100; at++) { loading.make(); icons.loadFxbm('/ext/ours.fxbm'); }
print('made');";
    let (printed, wrong) = outcome(&[(ON_CARD, source.as_bytes()), ("ours.fxbm", &PICTURE)]);
    assert_eq!((printed.as_str(), wrong), ("made", None));
}

#[test]
fn what_no_screen_can_have_is_named() {
    let property = |kind| Refusal::WrongProperty(kind).fault();
    let cases = [
        ("text_box').makeWith({ focus: 'middle' })", Refusal::UnknownWord.fault(), "focus"),
        ("text_box').makeWith({ text: 5 })", property(Kind::Text), "text"),
        ("dialog').make().set('header', 5)", property(Kind::Text), "header"),
        (
            "byte_input').makeWith({ length: 2, defaultData: Uint8Array([1, 2, 3]) })",
            Refusal::BadProperty.fault(),
            "defaultData",
        ),
        ("widget').makeWith({}, [{ x: 1, y: 1 }])", Refusal::MissingProperty.fault(), "element"),
        ("widget').makeWith({}, [{ element: 'oval', x: 1 }])", Refusal::WrongElement.fault(), "oval"),
        (
            "widget').makeWith({}, [{ element: 'button', button: 'up', text: 'No' }])",
            Refusal::BadProperty.fault(),
            "button",
        ),
        ("widget').make().addChild(5)", Fault::BadArgument(0), ""),
        ("icon').loadFxbm('/ext/short.fxbm')", Refusal::BadPicture.fault(), "/ext/short.fxbm"),
    ];
    for (source, why, about) in cases {
        let source = format!("require('event_loop'); require('gui'); require('gui/{source};");
        let (_, wrong) = outcome(&[(ON_CARD, source.as_bytes()), ("short.fxbm", &PICTURE[..14])]);
        let wrong = wrong.expect("it is wrong");
        assert_eq!((wrong.why, wrong.about.as_str()), (why, about), "{source}");
    }
}
