// SPDX-License-Identifier: GPL-3.0-only

use std::any::Any;
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process::ExitCode;

use proptest::strategy::{BoxedStrategy, Strategy, ValueTree};
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

use crate::{Oracle, Trouble};

const TIMES: u32 = 2_000;
/// After as many differences, the first ones are worth more than the next.
const MOST_SHOWN: usize = 5;
/// How many smaller inputs are tried for each difference.
const MOST_TRIES: u32 = 3_000;

/// One thing that we and Momentum both do.
pub trait Subject {
    type Input: Clone + Debug + 'static;
    type Answer: PartialEq + Debug + 'static;

    const NAME: &'static str;
    /// It gets one in so many of the inputs that were asked for, when Momentum takes long to answer.
    const SHARE: u32 = 1;
    /// The first one that fits a difference is its reason.
    const ON_PURPOSE: &'static [Difference<Self::Input, Self::Answer>];

    /// Good inputs and damaged ones. The strategy also knows how to make them simpler.
    fn inputs() -> BoxedStrategy<Self::Input>;
    fn ours(input: &Self::Input) -> Self::Answer;
    fn theirs(oracle: &mut Oracle, input: &Self::Input) -> Result<Self::Answer, Trouble>;

    /// Inputs that are a step shorter than this one, for what the strategy cannot take apart. See [`without_a_piece`].
    fn shorter(_input: &Self::Input) -> Vec<Self::Input> {
        Vec::new()
    }
}

/// Where we do something else than Momentum because we want to.
pub struct Difference<I, A> {
    pub why: &'static str,
    /// Gets the input, our answer and Momentum's. It should say no when anything else differs too. One that does not look
    /// at the answers forgives every mistake in the inputs that it takes, so nothing is found in those. Better than such an
    /// entry is a question that leads Momentum around the difference, where there is one.
    pub is: fn(&I, &A, &A) -> bool,
}

/// The list with one piece of it cut out, for every piece: all of it, then its halves, and so on down to single items.
pub fn without_a_piece<T: Clone>(list: &[T]) -> Vec<Vec<T>> {
    let mut shorter = Vec::new();
    let mut size = list.len();
    while size > 0 {
        for start in (0..list.len()).step_by(size) {
            let end = (start + size).min(list.len());
            shorter.push([&list[..start], &list[end..]].concat());
        }
        size /= 2;
    }
    shorter
}

/// The comparisons of one crate, by the name of its folder in `protocols`. Called from the `main` of its `tests/oracle.rs`.
///
/// The words after `cargo oracle` are names of crates to compare, or all of them if there is none, `--times` for how many
/// inputs each subject gets, and `--seed` for other inputs.
pub fn run(name: &str, compare: impl FnOnce(&mut Run)) -> ExitCode {
    let wish = match Wish::read(std::env::args().skip(1)) {
        Ok(wish) => wish,
        Err(wrong) => {
            eprintln!("{wrong}. Use it like this: cargo oracle [NAME...] [--times NUMBER] [--seed NUMBER]");
            return ExitCode::FAILURE;
        }
    };
    // Each crate is a program of its own, and none knows the others.
    let protocols = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../protocols");
    if let Some(unknown) = wish.names.iter().find(|name| !protocols.join(name).join("tests/oracle.rs").exists()) {
        eprintln!("There is nothing to compare in protocols/{unknown}");
        return ExitCode::FAILURE;
    }
    if !wish.names.is_empty() && !wish.names.iter().any(|wanted| wanted == name) {
        return ExitCode::SUCCESS;
    }
    println!("\n{name}: {} inputs each, seed {}", wish.times, wish.seed);
    let mut run = Run { oracle: Oracle::start(), times: wish.times, seed: wish.seed, is_same: true };
    compare(&mut run);
    if run.is_same { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

pub struct Run {
    oracle: Oracle,
    times: u32,
    seed: u64,
    is_same: bool,
}

impl Run {
    pub fn compare<S: Subject>(&mut self) {
        let oracle = &mut self.oracle;
        let report = Report::of::<S>(self.seed, self.times.div_ceil(S::SHARE), |input| {
            let answer = S::theirs(oracle, input);
            (answer, oracle.last_question().to_owned())
        });
        self.is_same &= report.different.is_empty();
        print!("{}", report.text::<S>());
    }
}

#[derive(Debug)]
struct Wish {
    names: Vec<String>,
    times: u32,
    seed: u64,
}

impl Wish {
    fn read(mut words: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut wish = Self { names: Vec::new(), times: TIMES, seed: 1 };
        while let Some(word) = words.next() {
            let mut number = || {
                let word = words.next().unwrap_or_default();
                word.parse::<u64>().map_err(|error| format!("\"{word}\" is not a number: {error}"))
            };
            match word.as_str() {
                "--times" => wish.times = u32::try_from(number()?).map_err(|error| error.to_string())?,
                "--seed" => wish.seed = number()?,
                option if option.starts_with('-') => return Err(format!("There is no option {option}")),
                _ => wish.names.push(word),
            }
        }
        Ok(wish)
    }
}

/// Momentum's answer, and the question that it was.
type Asked<A> = (Result<A, Trouble>, String);

enum Verdict {
    Same,
    OnPurpose(usize),
    Trouble(String),
    Different { ours: String, theirs: String, question: String },
}

impl Verdict {
    fn on<S: Subject>(input: &S::Input, ask: &mut impl FnMut(&S::Input) -> Asked<S::Answer>) -> Self {
        let (theirs, question) = ask(input);
        let theirs = match theirs {
            Ok(theirs) => theirs,
            Err(trouble) => return Self::Trouble(trouble.to_string()),
        };
        let ours = match catch_unwind(AssertUnwindSafe(|| S::ours(input))) {
            Ok(ours) if ours == theirs => return Self::Same,
            Ok(ours) => {
                if let Some(reason) = S::ON_PURPOSE.iter().position(|known| (known.is)(input, &ours, &theirs)) {
                    return Self::OnPurpose(reason);
                }
                format!("{ours:?}")
            }
            Err(panic) => format!("a panic: {}", words_of(&*panic)),
        };
        Self::Different { ours, theirs: format!("{theirs:?}"), question }
    }
}

fn words_of(panic: &(dyn Any + Send)) -> &str {
    let text = panic.downcast_ref::<String>().map(String::as_str);
    text.or(panic.downcast_ref::<&str>().copied()).unwrap_or("without words")
}

#[derive(Debug, Default)]
struct Report {
    same: u32,
    /// How often each reason of the list was one.
    on_purpose: Vec<u32>,
    /// What Momentum could not answer, and how often.
    troubles: BTreeMap<String, u32>,
    /// Each one ready to be read.
    different: Vec<String>,
}

impl Report {
    fn of<S: Subject>(seed: u64, times: u32, mut ask: impl FnMut(&S::Input) -> Asked<S::Answer>) -> Self {
        let mut bytes = [0; 32];
        bytes[..8].copy_from_slice(&seed.to_le_bytes());
        let rng = TestRng::from_seed(RngAlgorithm::ChaCha, &bytes);
        let mut runner = TestRunner::new_with_rng(Config::default(), rng);
        let inputs = S::inputs();

        let mut report = Self { on_purpose: vec![0; S::ON_PURPOSE.len()], ..Self::default() };
        for _ in 0..times {
            let mut tree = inputs.new_tree(&mut runner).expect("the strategy makes an input");
            match Verdict::on::<S>(&tree.current(), &mut ask) {
                Verdict::Same => report.same += 1,
                Verdict::OnPurpose(reason) => report.on_purpose[reason] += 1,
                Verdict::Trouble(trouble) => *report.troubles.entry(trouble).or_default() += 1,
                Verdict::Different { .. } => {
                    let text = smallest::<S>(&mut tree, &mut ask);
                    if !report.different.contains(&text) {
                        report.different.push(text);
                    }
                    if report.different.len() == MOST_SHOWN {
                        break;
                    }
                }
            }
        }
        report
    }

    fn text<S: Subject>(&self) -> String {
        let mut text = format!("  {}: {} the same\n", S::NAME, self.same);
        for (difference, count) in S::ON_PURPOSE.iter().zip(&self.on_purpose) {
            text += &format!("    {count} differ on purpose: {}\n", difference.why);
        }
        for (trouble, count) in &self.troubles {
            text += &format!("    {count} without an answer of Momentum, {trouble}\n");
        }
        for different in &self.different {
            text += &format!("  DIFFERENT\n{different}");
        }
        if self.different.len() == MOST_SHOWN {
            text += "  It stopped here, and there may be more.\n";
        }
        text
    }
}

/// Looks for a smaller input that still differs, and says how.
fn smallest<S: Subject>(
    tree: &mut impl ValueTree<Value = S::Input>,
    ask: &mut impl FnMut(&S::Input) -> Asked<S::Answer>,
) -> String {
    let mut tries = 0;
    let mut differs = |input: &S::Input| {
        tries += 1;
        if tries > MOST_TRIES {
            return None;
        }
        match Verdict::on::<S>(input, ask) {
            Verdict::Different { ours, theirs, question } => Some((ours, theirs, question)),
            _ => None,
        }
    };

    let mut input = tree.current();
    let mut found = differs(&input);
    let mut can_go_on = tree.simplify();
    while can_go_on {
        let smaller = tree.current();
        can_go_on = if let Some(difference) = differs(&smaller) {
            (input, found) = (smaller, Some(difference));
            tree.simplify()
        } else {
            tree.complicate()
        };
    }
    while let Some((smaller, difference)) =
        S::shorter(&input).into_iter().find_map(|smaller| differs(&smaller).map(|difference| (smaller, difference)))
    {
        (input, found) = (smaller, Some(difference));
    }

    match found {
        Some((ours, theirs, question)) => {
            format!("    input:    {input:?}\n    question: {question}\n    ours:     {ours}\n    Momentum: {theirs}\n")
        }
        None => format!("    input:    {input:?}\n    It differed once, and was the same when asked again.\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The largest of some numbers, by someone who cannot do 13 and wants 7 to win.
    struct Largest;

    impl Subject for Largest {
        type Input = Vec<u8>;
        type Answer = Option<u8>;
        const NAME: &'static str = "largest";
        const ON_PURPOSE: &'static [Difference<Vec<u8>, Option<u8>>] =
            &[Difference { why: "seven wins", is: |input, ours, _| input.contains(&7) && *ours == Some(7) }];

        fn inputs() -> BoxedStrategy<Vec<u8>> {
            prop::collection::vec(0..20_u8, 0..12).boxed()
        }

        fn ours(input: &Vec<u8>) -> Option<u8> {
            assert!(!input.contains(&13), "it is unlucky");
            if input.contains(&7) { Some(7) } else { input.iter().max().copied() }
        }

        fn theirs(_: &mut Oracle, _: &Vec<u8>) -> Result<Option<u8>, Trouble> {
            unreachable!("the test has answers of its own")
        }

        fn shorter(input: &Vec<u8>) -> Vec<Vec<u8>> {
            without_a_piece(input)
        }
    }

    #[test]
    fn a_difference_comes_with_the_smallest_input_that_shows_it() {
        let report = Report::of::<Largest>(1, 500, |input: &Vec<u8>| {
            let answer = match input.as_slice() {
                [.., 1] => Err(Trouble::Crash("one".into())),
                // A mistake: the last number does not count when it is large.
                [before @ .., last] if *last > 15 => Ok(before.iter().max().copied()),
                all => Ok(all.iter().max().copied()),
            };
            (answer, format!("largest {input:?}"))
        });
        assert!(report.same > 0 && report.on_purpose[0] > 0, "{report:?}");
        assert!(report.troubles.contains_key("crash: one"), "{report:?}");
        let shown = |input: &str, ours: &str, theirs: &str| {
            format!(
                "    input:    {input}\n    question: largest {input}\n    ours:     {ours}\n    Momentum: {theirs}\n"
            )
        };
        assert!(report.different.contains(&shown("[16]", "Some(16)", "None")), "{report:?}");
        assert!(report.different.contains(&shown("[13]", "a panic: it is unlucky", "Some(13)")), "{report:?}");
    }

    #[test]
    fn a_list_loses_each_piece_once() {
        assert_eq!(without_a_piece(&[1, 2, 3]), [vec![], vec![2, 3], vec![1, 3], vec![1, 2]]);
        assert_eq!(without_a_piece::<u8>(&[]), Vec::<Vec<u8>>::new());
    }
}
