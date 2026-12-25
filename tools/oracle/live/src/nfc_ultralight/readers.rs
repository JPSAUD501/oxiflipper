// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;

use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::{Chosen, Dialog, Frame, Reaction, Tag, Technology, Told, Trouble, a};
use oxiflipper_ultralight::{Card, Counters, Limit, Mirror, Model, Reading, Secret, Settings, Writing};
use serde_json::Value;

use super::{OurCard, a_card, file, loaded, talk, text};
use crate::chance::Chance;
use crate::nfc_base::{hex, unhex};
use crate::oracle::Oracle;
use crate::tally::Tally;

/// Momentum's card, as one of ours. It hears the whole conversation again for each frame, so nothing of it stays behind.
struct TheirCard<'a> {
    oracle: &'a RefCell<&'a mut Oracle>,
    card: String,
    words: Vec<String>,
    is_awake: bool,
}

impl<'a> TheirCard<'a> {
    fn new(oracle: &'a RefCell<&'a mut Oracle>, card: &Card) -> Self {
        Self { oracle, card: file(card), words: Vec::new(), is_awake: false }
    }

    fn ask(&self) -> Value {
        let question = format!("nfc-ultralight card {} {}", self.card, self.words.join(" "));
        match self.oracle.borrow_mut().ask(&question) {
            Ok(answer) => answer,
            Err(crash) => panic!("{} at {question}", crash.0),
        }
    }

    fn saved(&self) -> String {
        saved(&self.ask())
    }
}

fn saved(answer: &Value) -> String {
    answer["saved"].as_str().expect("the card is saved").to_owned()
}

impl Tag for TheirCard<'_> {
    fn chosen(&mut self, _: Chosen) {
        if self.is_awake {
            // The reader sent it to sleep first. That is not for a family, but Momentum's card has all of it.
            self.words.push("+5000".to_owned());
        }
        self.words.push("wake".to_owned());
        self.is_awake = true;
    }

    fn field_lost(&mut self) {
        self.words.push("off".to_owned());
        self.is_awake = false;
    }

    fn told(&mut self, told: Told<'_>, answer: &mut Frame) -> Reaction {
        let Told::Checked(frame) = told else { return Reaction::Silence };
        self.words.push(format!("+{}", hex(frame)));
        let value = self.ask();
        let lines = talk(&value);
        let asked = lines.iter().rposition(|line| line.starts_with("reader ")).expect("it was asked");
        let is_last = lines.last() == Some(&"asleep");
        self.is_awake = !is_last;
        let Some(said) = lines[asked..].iter().find_map(|line| line.strip_prefix("card ")) else {
            return if is_last { Reaction::Sleep } else { Reaction::Silence };
        };
        match said.split_once('/') {
            Some((byte, bits)) => answer.push_bits(unhex(byte)[0], bits.parse().expect("a number of bits")),
            None => {
                let said = unhex(said);
                answer.extend(&said[..said.len() - 2]);
            }
        }
        Reaction::Send { has_checksum: !said.contains('/'), is_last }
    }
}

/// Momentum's reader with our card. The oracle has no way to ask us in the middle, so it is told what our card would say, until
/// that is what it was told.
fn their_reader(oracle: &mut Oracle, question: &str, original: &Card) -> (Value, Card) {
    let mut answers: Vec<String> = Vec::new();
    for _ in 0..1000 {
        let value = match oracle.ask(&format!("{question} {}", answers.join(" "))) {
            Ok(value) => value,
            Err(crash) => panic!("{} at {question}", crash.0),
        };
        let mut card = original.clone();
        let mut ours = OurCard::new(&mut card);
        let (mut said, mut heard) = (Vec::new(), Vec::new());
        for line in talk(&value) {
            match (line.strip_prefix("reader "), line.strip_prefix("card ")) {
                (Some(question), _) => said.push(ours.hears(question).unwrap_or("-".to_owned())),
                (_, Some(answer)) => heard.push(answer),
                _ => ours.feels(line),
            }
        }
        if said == heard {
            return (value, card);
        }
        answers = said;
    }
    panic!("the two never agree: {question}")
}

/// Lets one of our readers talk with a card through air that loses and breaks one in so many answers.
fn talk_with<D: Dialog<a::Identity>>(
    dialog: D,
    chip: &mut a::Chip<TheirCard<'_>>,
    chance: &mut Chance,
    bad: Option<usize>,
) -> (Result<(), Trouble>, D) {
    let mut reader = a::Reader::new(dialog);
    let harm = |_: &Frame| match bad {
        Some(count) if chance.one_in(count) => chance.pick(&[Harm::Lose, Harm::Break]),
        _ => Harm::None,
    };
    assert!(meet(&mut reader, &mut [(Technology::A, chip)], harm, 20_000), "it never ends");
    (reader.result().expect("it is over"), reader.into_dialog())
}

/// What a reader is told about a tag, and what Momentum's is.
fn a_secret(chance: &mut Chance, card: &Card) -> (Option<Secret>, String) {
    let is_right = !chance.one_in(4);
    let secret = match (card.model(), card.password()) {
        _ if chance.one_in(3) => None,
        (Model::UltralightC, _) => {
            let key = if is_right { card.key().expect("the card is whole") } else { [9; 16] };
            Some(Secret::Key { key, random: [3; 8] })
        }
        (_, Some((password, _))) => Some(Secret::Password(if is_right { password } else { [9; 4] })),
        _ => None,
    };
    let word = match secret {
        None => "-".to_owned(),
        Some(Secret::Password(password)) => hex(&password),
        Some(Secret::Key { key, .. }) => hex(&key),
    };
    (secret, word)
}

/// Momentum's reader with its own card and with ours, and our reader with Momentum's card.
pub fn reading(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Vec<Tally> {
    let mut their_tally = Tally::new("Momentum's reader with our card and with its own");
    let mut our_tally = Tally::new("Our reader and Momentum's with Momentum's card");
    let mut bad_tally = Tally::new("Our reader with Momentum's card in good air and in bad");
    for at in 0..count {
        let model = Model::ALL[at % Model::ALL.len()];
        let card = a_card(chance, model);
        let (secret, word) = a_secret(chance, &card);
        let about = || format!("{model:?} with {word}, {:?}", card.settings());

        let question = format!("nfc-ultralight ultralight read {} {word}", file(&card));
        let theirs = match oracle.ask(&question) {
            Ok(theirs) => theirs,
            Err(crash) => {
                their_tally.differ(&format!("it stops at {}", crash.0), None, about);
                continue;
            }
        };
        let (ours, _) = their_reader(oracle, &question, &card);
        let why = why_cards(&card);
        compare(&mut their_tally, why, &ending(&ours), &ending(&theirs), about);

        let oracle = RefCell::new(&mut *oracle);
        let mut read_through = |bad| {
            let mut read = Card::new();
            let mut ends = Vec::new();
            for _ in 0..40 {
                let dialog = match secret {
                    Some(secret) => Reading::new(&mut read).open_with(secret),
                    None => Reading::new(&mut read),
                };
                let mut chip = a::Chip::new(card.identity, TheirCard::new(&oracle, &card));
                let (result, _) = talk_with(dialog, &mut chip, chance, bad);
                ends.push(result);
                if result.is_ok() {
                    break;
                }
            }
            (ends, read)
        };
        let (ends, read) = read_through(None);
        let ours = format!("{}\n{}", if ends == [Ok(())] { "read" } else { "failed" }, text(&read));
        let why = why_readers(&card, &read, &loaded(&saved(&theirs)));
        compare(&mut our_tally, why, &ours, &ending(&theirs), about);
        let (_, again) = read_through(Some(12));
        let why = why_in_bad_air(&card, &again, &read);
        compare(&mut bad_tally, why, &text(&again), &text(&read), about);
    }
    vec![their_tally, our_tally, bad_tally]
}

/// Why Momentum's reader can get another file from our card than from Momentum's.
fn why_cards(card: &Card) -> Option<&'static str> {
    let settings = card.settings();
    let has = |what: fn(&Settings) -> bool| settings.as_ref().is_some_and(what);
    match card.model() {
        Model::NtagI2c1k | Model::NtagI2c2k => Some("the registers are on other pages of Momentum's card"),
        Model::UltralightC if card.page(43).is_some_and(|page| page[0] & 1 != 0) => {
            Some("Momentum's card keeps pages from being read that are only guarded from writing")
        }
        Model::NtagI2cPlus2k if has(|it| it.closes_sector_1 || it.guards_sector_1) => {
            Some("Momentum's card leaves out what the tag says about its second sector")
        }
        Model::NtagI2cPlus1k | Model::NtagI2cPlus2k if has(|it| it.guards_reading) => {
            Some("Momentum's card guards the second sector, the late locks and the registers")
        }
        Model::NtagI2cPlus2k => Some("Momentum's card hides the pages of the password in the second sector too"),
        _ => None,
    }
}

/// These Momentum's card shows as if they were the password, in the wrong sector.
fn is_blotted(model: Model, page: u16) -> bool {
    model == Model::NtagI2cPlus2k && (465..467).contains(&page)
}

/// Every page that a reader has is the one of the card, but for what the settings lay over them.
fn is_true(read: &Card, card: &Card) -> bool {
    let has_mirror = card.settings().is_some_and(|it| it.mirror != Mirror::None);
    let shows =
        |at: &u16| !is_blotted(card.model(), *at) && (!has_mirror || !card.model().user_pages()[0].contains(at));
    let is_right = |at: u16| read.page(at).is_none_or(|page| Some(page) == card.page(at));
    (0..read.total()).filter(shows).all(is_right) && read.version == card.version
}

/// Why our reader has more than Momentum's, or something else.
fn why_readers(card: &Card, ours: &Card, theirs: &Card) -> Option<&'static str> {
    let hidden = card.model().hidden();
    let pages = |of: &Card| (0..of.total()).filter(|at| !hidden.contains(at)).map(|at| of.page(at)).collect::<Vec<_>>();
    let count = |of: &Card| pages(of).into_iter().flatten().count();
    if !is_true(ours, card) {
        return None;
    }
    if count(ours) > count(theirs) {
        return Some("Momentum's reader gives up at the first page that it may not read");
    }
    if hidden.clone().any(|at| theirs.page(at).is_some() && ours.page(at).is_none()) {
        return Some("Momentum's reader takes the zeros that a tag has for a password to be one");
    }
    if pages(ours) != pages(theirs) {
        let shows_counter =
            |it: Settings| it.counts_readings && matches!(it.mirror, Mirror::Counter | Mirror::UidAndCounter);
        return card
            .settings()
            .is_some_and(shows_counter)
            .then_some("a tag counts after its first answer, and in ours are more of the pages that show the counter");
    }
    match card.model().counters() {
        Counters::Readings => Some("Momentum's reader asks an NTAG for a flag that only an Ultralight EV1 has"),
        Counters::Three => Some("Momentum's reader takes the counters for guarded when it can not read the settings"),
        Counters::None => None,
    }
}

fn why_in_bad_air(card: &Card, bad: &Card, good: &Card) -> Option<&'static str> {
    if !is_true(bad, card) {
        return None;
    }
    let is_missing = |at: u16| bad.page(at).is_none() && good.page(at).is_some();
    if (0..good.total()).any(is_missing) {
        // The settings can be behind the password too.
        let may_count = bad.settings().is_none_or(|it| it.limit != Limit::None);
        return may_count
            .then_some("a password that was not heard is not sent again when the tag may count the wrong ones");
    }
    if (good.counters, good.tearing) != (bad.counters, bad.tearing) && card.model().counters() == Counters::Three
        || good.signature != bad.signature
    {
        return Some("a question that nothing ever comes back to is one that the tag does not know");
    }
    let counts = card.settings().is_some_and(|it| it.counts_readings);
    counts.then_some("the tag counts one reading more each time that it loses the field")
}

/// How a reader of Momentum's ended, with the card that it has then.
fn ending(answer: &Value) -> String {
    format!("{}\n{}", answer["outcome"].as_str().expect("it has an outcome"), saved(answer))
}

fn compare(tally: &mut Tally, why: Option<&str>, ours: &str, theirs: &str, about: impl Fn() -> String) {
    if ours == theirs {
        return tally.same(ours.lines().next().unwrap_or_default());
    }
    let lines = || ours.lines().zip(theirs.lines()).filter(|(ours, theirs)| ours != theirs);
    let what = lines().next().map_or("a line", |(ours, _)| ours.split(':').next().unwrap_or_default());
    let what = what.trim_end_matches(|letter: char| letter.is_ascii_digit());
    tally.differ(what, why, || format!("{} {:?}", about(), lines().take(8).collect::<Vec<_>>()));
}

/// The page with the lock bits for the pages from 16 on, of the models that Momentum writes to.
fn late_locks(model: Model) -> Option<u16> {
    model.settings().filter(|_| model != Model::Ultralight11).map(|settings| settings - 1)
}

/// Our writer and Momentum's, each with a tag of Momentum's that has something else on it, and Momentum's with ours.
pub fn writing(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Vec<Tally> {
    let mut our_tally = Tally::new("What our writer and Momentum's leave on Momentum's card");
    let mut their_tally = Tally::new("What Momentum's writer leaves on our card and on its own");
    for at in 0..count {
        let model = Model::ALL[at % Model::ALL.len()];
        let (new, card) = (a_card(chance, model), a_card(chance, model));
        let about = || format!("{model:?} locks {:?}, {:?}", card.page(2).map(|page| hex(&page)), card.settings());
        let question = format!("nfc-ultralight ultralight write {} {}", file(&card), file(&new));
        let theirs = match oracle.ask(&question) {
            Ok(theirs) => theirs,
            Err(crash) => {
                their_tally.differ(&format!("it stops at {}", crash.0), None, about);
                continue;
            }
        };
        let outcome = theirs["outcome"].as_str().expect("it has an outcome");
        let after = format!("{outcome}\n{}", theirs["card"].as_str().expect("there was a card"));
        let (value, ours) = their_reader(oracle, &question, &card);
        let ours = format!("{}\n{}", value["outcome"].as_str().expect("it has an outcome"), text(&ours));
        let why = why_cards(&card);
        compare(&mut their_tally, why, &ours, &after, about);

        let oracle = RefCell::new(&mut *oracle);
        let mut chip = a::Chip::new(card.identity, TheirCard::new(&oracle, &card));
        let secret = match model {
            Model::UltralightC => card.key().map(|key| Secret::Key { key, random: [3; 8] }),
            _ => card.password().map(|(password, _)| Secret::Password(password)),
        };
        let (result, writer) = talk_with(Writing::new(&new, secret), &mut chip, chance, None);
        let is_all = result.is_ok() && writer.stayed().next().is_none();
        let ours = format!("{}\n{}", if is_all { "written" } else { "not all" }, chip.tag().saved());
        let left = loaded(&chip.tag().saved());
        let is_user = |at: &u16| model.user_pages().iter().any(|pages| pages.contains(at));
        let is_right = |at: u16| {
            let stayed = writer.stayed().any(|page| page == at);
            // What a tag lays over a page can not be read back, right or wrong. Momentum's has zeros over two more.
            let is_covered = card.settings().is_some_and(|it| it.mirror != Mirror::None) || is_blotted(model, at);
            let is_new = left.page(at) == new.page(at);
            let is_old = left.page(at) == card.page(at);
            match is_user(&at) {
                true if is_covered => is_new || is_old,
                true if !stayed => is_new,
                _ => is_old,
            }
        };
        let is_locked = [Some(2), late_locks(model)].into_iter().flatten().any(|at| {
            let page = card.page(at).expect("the card is whole");
            if at == 2 { page[2..] != [0; 2] } else { page[..2] != [0; 2] }
        });
        let why = if !(0..model.pages()).all(is_right) {
            None
        } else if matches!(model, Model::UltralightC | Model::Ntag203) || model.has_sectors() {
            Some("Momentum's writer has no end for this model")
        } else if outcome == "failed" && card.settings().is_some_and(|it| it.guards_reading) {
            Some("Momentum's writer reads all of the tag first, and has no password for that")
        } else if outcome == "locked" && is_locked {
            Some("Momentum's writer writes nothing when one page is locked")
        } else if outcome == "locked" && model.settings().is_some() {
            Some("Momentum's writer only knows the password from the factory")
        } else {
            None
        };
        compare(&mut our_tally, why, &ours, &after, about);
    }
    vec![our_tally, their_tally]
}
