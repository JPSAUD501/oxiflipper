// SPDX-License-Identifier: GPL-3.0-only

//! The facts of the card in hand with their names, of which the long lists are on the SD card. A list is read in pieces,
//! once for each name, and without it the number stays.

use core::fmt::Write as _;

use oxiflipper_design::Text;
use oxiflipper_known_cards::{Date, Moment, Time, lists::List, lists::Lookup};
use oxiflipper_ports::{Clock, Files};
use oxiflipper_storage::Error;
use oxiflipper_ui::Language;

use super::{file::place, signature};
use crate::{
    card::common_maker,
    facts::{Fact, Style, Value, What},
    held::Dump,
    known::{About, Known, Missing, Said, each, name},
    part::{Cards, Family, takes},
    said,
    terms::{Name, Term},
    work::{Lines, Told},
};

/// The facts one after the other, with the names of the lists that are there.
struct Names<'a, 'f> {
    files: &'a mut Files<'f>,
    dump: &'a mut Dump,
    now: Moment,
    missing: Missing,
}

/// The day of the device. A ticket that is over by then says so.
pub(super) fn now(clock: &dyn Clock) -> Moment {
    let stamp = clock.date();
    let time = Time { hour: stamp.hour, minute: stamp.minute, second: stamp.second };
    Moment { date: Date { year: stamp.year, month: stamp.month, day: stamp.day }, time }
}

impl<'a, 'f> Names<'a, 'f> {
    fn new(files: &'a mut Files<'f>, dump: &'a mut Dump, clock: &dyn Clock) -> Self {
        Self { files, dump, now: now(clock), missing: Missing::default() }
    }

    /// The fact at this place, of those that are wanted. It has its name when there is one.
    async fn get<C: Cards>(&mut self, at: usize, is_wanted: impl Fn(&Said) -> bool) -> Option<Said> {
        let (mut found, mut count) = (None, 0);
        each::<C>(self.dump, self.now, &mut |said| {
            if is_wanted(&said) {
                if count == at {
                    found = Some(said);
                }
                count += 1;
            }
        });
        let mut said = found?;
        if let Some(lookup) = said.find.take()
            && let Some(name) = self.find::<C>(lookup).await
        {
            said.fact.value = Value::Text(name);
        }
        Some(said)
    }

    async fn find<C: Cards>(&mut self, mut lookup: Lookup) -> Option<Text<48>> {
        let list = lookup.list();
        if self.missing.has(list) {
            return None;
        }
        if self.read(&mut lookup).await.is_err() || !lookup.is_right() {
            self.missing.add(list);
            return None;
        }
        Some(match list {
            List::Japan if const { takes::<C>(Family::Felica) } => {
                let station = lookup.found_in_japan()?;
                Text::from_format(format_args!("{}, {}", station.name, station.line))
            }
            _ => Text::of(lookup.found()?.trim()),
        })
    }

    async fn read(&mut self, lookup: &mut Lookup) -> Result<(), Error> {
        let mut file = self.files.open(place(lookup.list().path())?).await?;
        let (mut piece, mut at) = ([0; 256], 0);
        loop {
            let count = self.files.read(&mut file, at, &mut piece).await?;
            if count == 0 || !lookup.read(&piece[..count]) {
                return Ok(());
            }
            at += count as u64;
        }
    }
}

/// Who makes the chips with this number, by the list or by what is known without it.
pub(super) async fn maker<C: Cards>(
    files: &mut Files<'_>,
    dump: &mut Dump,
    clock: &dyn Clock,
    code: u8,
) -> Option<Text<48>> {
    let listed = Names::new(files, dump, clock).find::<C>(Lookup::maker(code)).await;
    listed.or_else(|| common_maker(code).map(Text::of))
}

/// The name of the card, its first facts and what else there is of it. `maker` is the number of one whose name only the
/// list has.
pub(super) async fn known<C: Cards>(
    files: &mut Files<'_>,
    dump: &mut Dump,
    clock: &dyn Clock,
    maker: Option<u8>,
    style: Style,
) -> Known {
    let mut known = Known::of(name::<C>(dump));
    each::<C>(dump, now(clock), &mut |said| match said.about {
        About::Card => known.has_more |= !said.is_first,
        About::Ticket(_) => known.has_tickets = true,
        About::Use(_) => known.has_uses = true,
    });
    let mut names = Names::new(files, dump, clock);
    // One more than there is room for says that there is more.
    for at in 0..=Known::MOST {
        match names.get::<C>(at, |said| said.is_first).await {
            Some(said) => known.push(said.fact),
            None => break,
        }
    }
    if let Some(code) = maker {
        known.maker = names.find::<C>(Lookup::maker(code)).await;
    }
    known.missing = names.missing;
    known.write_title(style);
    known
}

/// All facts of one part, for a person.
pub(super) async fn lines<C: Cards>(
    files: &mut Files<'_>,
    dump: &mut Dump,
    clock: &dyn Clock,
    about: About,
    style: Style,
) -> Lines {
    let mut lines = Lines::default();
    let mut names = Names::new(files, dump, clock);
    // The last line is for the lists.
    for at in 0..Lines::MOST - 1 {
        let Some(Said { fact: Fact { what, value }, .. }) = names.get::<C>(at, |said| said.about == about).await else {
            break;
        };
        lines.push(what, format_args!("{}", value.say(style)));
    }
    if !names.missing.is_empty() {
        lines.push(What::MissingList, format_args!("{}", names.missing));
    }
    lines
}

/// The facts from this one on, as many as fit, for a program.
pub(super) async fn told<C: Cards>(files: &mut Files<'_>, dump: &mut Dump, clock: &dyn Clock, from: u32) -> Told {
    let mut told = Told {
        name: name::<C>(dump).map(|name| Text::of(name.of(Language::English))).unwrap_or_default(),
        ..Told::default()
    };
    let mut names = Names::new(files, dump, clock);
    let mut at = from;
    while let Some(Said { about, fact, .. }) = names.get::<C>(at as usize, |_| true).await {
        if !told.push(line_of(about, fact).as_str()) {
            told.next = at;
            break;
        }
        at += 1;
    }
    let missing = names.missing;
    if told.next == 0 {
        of_the_chip::<C>(dump, now(clock), from, &mut told).await;
    }
    told.miss(&missing);
    told
}

fn line_of(about: About, Fact { what, value }: Fact) -> Text<128> {
    let mut line = Text::default();
    // It has room for the longest key and the longest value.
    let _ = match about {
        About::Card => write!(line, "{} {}", what.key(), value.plain()),
        About::Ticket(number) => write!(line, "ticket.{}.{} {}", number + 1, what.key(), value.plain()),
        About::Use(number) => write!(line, "use.{}.{} {}", number + 1, what.key(), value.plain()),
    };
    line
}

/// What a person reads as the technical details, after all that somebody knows of the card. What its signature proves takes
/// the longest, so that comes first of these, and only once.
async fn of_the_chip<C: Cards>(dump: &mut Dump, now: Moment, from: u32, told: &mut Told) {
    let mut before = 0;
    each::<C>(dump, now, &mut |_| before += 1);
    if from <= before
        && let Some(is_right) = signature::check::<C>(dump).await
    {
        let Said { about, fact, .. } = signature::said(is_right);
        if !told.push(line_of(about, fact).as_str()) {
            told.next = before;
            return;
        }
    }
    let is_told = signature::of::<C>(dump).is_some();
    let (mut chip, mut rules) = (Lines::default(), Lines::default());
    said::technical::<C>(dump, &mut chip, None, Language::English);
    said::rules_of_card::<C>(dump, &mut rules, Language::English);
    let chip = chip
        .iter()
        .filter(|(name, _)| !is_told || *name != Name::Term(Term::Signature))
        .map(|line| ("technical", line));
    let lines = chip.chain(rules.iter().map(|line| ("rules", line)));
    for (at, (group, (name, value))) in (before + 1..).zip(lines).skip_while(|(at, _)| *at < from) {
        let mut line = Text::<128>::from_format(format_args!("{group}."));
        // "Chip, program" is `chip_program`.
        for (at, word) in name.words().0.split(|letter: char| !letter.is_ascii_alphanumeric()).enumerate() {
            if at > 0 && !word.is_empty() {
                line.push('_');
            }
            word.chars().for_each(|letter| _ = line.push(letter.to_ascii_lowercase()));
        }
        let _ = write!(line, " {value}");
        if !told.push(line.as_str()) {
            told.next = at;
            break;
        }
    }
}
