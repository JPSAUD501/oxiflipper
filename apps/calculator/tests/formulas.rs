// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calculator::{
    Calculator,
    formula::{Formula, Operator, Refusal, Token},
    function::Function,
    work::{Trouble, work_out},
};
use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

#[test]
fn a_key_only_gives_what_makes_sense() {
    use Operator::{Minus, Over, Plus, Times};
    use Token::{Answer, Close, Comma, Digit, Open, Pi, Point};
    let [atan2, sqrt] = [Function::Atan2, Function::Sqrt].map(Token::Function);
    let [plus, minus, times, over] = [Plus, Minus, Times, Over].map(Token::Operator);
    let mut full = vec![Digit(1); 41];
    full.push(plus);
    for (keys, text, refused) in [
        // Two values side by side are multiplied.
        (vec![Digit(2), Pi, Digit(3), Open, Answer], "2*pi*3*(Ans", 0),
        (vec![Point, Digit(5), Point, Digit(5)], "0.55", 1),
        (vec![Pi, Point, Digit(5)], "pi*0.5", 0),
        // Another operator takes the place of the last, and a minus may be a sign.
        (vec![times, Digit(1), plus, times, over, Digit(2)], "1/2", 1),
        (vec![minus, Digit(1), times, minus, plus, Digit(2)], "-1+2", 0),
        (vec![minus, times], "-", 1),
        (vec![Open, Close, Digit(1), Close, Close], "(1)", 2),
        // A comma only goes where a function takes two values, and there it has to be.
        (vec![atan2, Digit(1), Close, Comma, Digit(2), Comma, Close], "atan2(1,2)", 2),
        (vec![atan2, sqrt, Digit(4), Comma, Close, Comma, Digit(2)], "atan2(sqrt(4),2", 1),
        (full, "1111111111111111111111111111111111111111", 2),
    ] {
        let mut formula = Formula::EMPTY;
        let count = keys.iter().filter(|key| formula.put(**key).is_err()).count();
        assert_eq!((formula.written().as_str(), count), (text, refused));
        assert_eq!(Formula::read(text), Some(formula), "{text} comes back from a file as it was");
    }
    let mut full = Formula::read(&"1".repeat(39)).expect("it fits");
    assert_eq!(full.put(Pi), Err(Refusal::Full), "there is no room for its × too");
    assert_eq!(full.written().count(), 39);
}

#[test]
fn what_has_no_answer_says_why() {
    use Trouble::{AlmostZero, DividedByZero, NoAnswer, TooLarge, Unfinished};
    for (formula, answer) in [
        ("1+", Err(Unfinished)),
        ("atan2(1", Err(Unfinished)),
        ("1/0", Err(DividedByZero)),
        ("5%0", Err(DividedByZero)),
        ("1/(0.1+0.2-0.3)", Err(DividedByZero)),
        ("0^-1", Err(DividedByZero)),
        ("99^999", Err(TooLarge)),
        ("fac(171)", Err(TooLarge)),
        ("ncr(99999,5000)", Err(TooLarge)),
        ("exp(-999)", Err(AlmostZero)),
        ("sqrt(-1)", Err(NoAnswer)),
        ("ln(0)", Err(NoAnswer)),
        ("tan(pi/2)", Err(NoAnswer)),
        ("fac(2.5)", Err(NoAnswer)),
        ("ncr(2,3)", Err(NoAnswer)),
        // The last digit of a number in here is never quite right, and that is not for the person to see.
        ("0.3%0.1", Ok(0.0)),
        ("sin(pi)", Ok(0.0)),
        ("floor(4.35*100)", Ok(435.0)),
        ("0^0", Ok(1.0)),
        ("2*(3+4", Ok(14.0)),
    ] {
        assert_eq!(work_out(&Formula::read(formula).expect("the keys give it"), 0.0), answer, "{formula}");
    }
}

fn open(last: Option<&str>) -> Stage<Calculator> {
    let mut slot = Slot::new(Card::In(&[]));
    if let Some(last) = last {
        slot.put("last.txt", last.as_bytes());
    }
    Stage::new(slot, Language::English, Turn::Landscape)
}

/// From the 5 to "=", and it.
const EQUALS: [Key; 5] = [Key::Down, Key::Down, Key::Left, Key::Left, Key::Ok];

#[test]
fn it_goes_on_from_the_last_answer_with_all_of_its_digits() {
    let file = |last: &str| format!("Filetype: Oxiflipper Calculator Last\nVersion: 1\nLast: {last}\n");
    let mut stage = open(Some(&file("0e0 1/3")));
    EQUALS.iter().for_each(|key| stage.press(*key));
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert_eq!(stage.slot().text("last.txt"), Some(file("3.333333333333333e-1 Ans").as_str()));
}

#[test]
fn a_file_of_someone_else_stays_as_it_is() {
    let mut stage = open(Some("Milk, eggs\n"));
    stage.press(Key::Ok);
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert_eq!(stage.slot().text("last.txt"), Some("Milk, eggs\n"));
}
