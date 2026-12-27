// SPDX-License-Identifier: GPL-3.0-only

//! Our results beside those of Momentum's app, and what it shows of them.

use oxiflipper_calculator::{
    formula::Formula,
    work::{Trouble, work_out},
};
use oxiflipper_keypad::Number;

/// What its app shows and what is right. It reads a number with seven digits, cuts the answer to two after the point,
/// and leaves out the zeros right after the point and the one before it.
const WRONG: [(&str, &str, &str); 8] = [
    ("1+0.05", "1.5", "1.05"),
    ("1-1", "", "0"),
    ("1/2", ".50", "0.5"),
    ("4.35*100", "434.99", "435"),
    ("0.1+0.2-0.3", "-", "0"),
    ("2^-1", ".50", "0.5"),
    // It takes the sign and the first power first. In writing, and on any other calculator, they come last.
    ("-2^2", "4", "-4"),
    ("2^3^2", "64", "512"),
];

/// It goes on from a division by zero and from what is too large, as if they were numbers. Over one of them anything is
/// 0, and the rest of a division by one is what was divided. So these look like answers.
const GOES_ON: [&str; 4] = [
    "(2603.375^4%sinh(8896.875)-0.625)+0.75",
    "((7552+6669)%exp(8800.25)*1031.25)-pi%pi",
    "0+0.125*(7384+e/6.625/(0.5*0.75/0))",
    "0.75-((0.125-6/6)%(7.625/0-1.875*0))",
];

fn ours(formula: &str) -> Result<f64, Trouble> {
    let read = Formula::read(formula).unwrap_or_else(|| panic!("the keys do not give {formula}"));
    work_out(&read, 0.0)
}

#[test]
fn a_formula_comes_to_the_same() {
    let golden = oxiflipper_golden::open("apps/calculator");
    let differs = golden.cases().iter().filter_map(|case| {
        let (formula, theirs) = (case.get("formula"), case.get("value"));
        let theirs: f64 = theirs.replace("-nan", "nan").parse().expect("a number");
        let ours = ours(formula);
        let is_same = match ours {
            Ok(ours) => (ours - theirs).abs() <= 1e-12 * theirs.abs().max(1.0),
            Err(Trouble::TooLarge | Trouble::AlmostZero) if theirs == 0.0 => true,
            Err(_) => !theirs.is_finite(),
        };
        let is_known = GOES_ON.contains(&formula) || WRONG.iter().any(|(wrong, ..)| *wrong == formula);
        (!is_same && !is_known).then(|| format!("{formula}: {ours:?}, not {theirs}"))
    });
    assert_eq!(differs.collect::<Vec<_>>(), [""; 0]);
}

#[test]
fn what_it_shows_wrong_is_right_here() {
    let golden = oxiflipper_golden::open("apps/calculator");
    for (formula, theirs, right) in WRONG {
        let case = golden.cases().iter().find(|case| case.get("formula") == formula).expect("it was asked");
        assert_eq!(case.quoted("shows"), theirs.as_bytes(), "{formula}");
        let ours = Number::new(ours(formula).expect("it has an answer")).expect("a number");
        assert_eq!(ours.text(15).as_str(), right, "{formula}");
    }
}
