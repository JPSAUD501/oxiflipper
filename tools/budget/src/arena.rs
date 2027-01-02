// SPDX-License-Identifier: GPL-3.0-only

//! Adds up everything that is in the arena at the same moment, in the finished firmware. Each part, app and driver may be
//! small enough by itself and together they are not, and a trial of one of them never shows that.
//!
//! The blocks go where the device puts them, because one in the middle makes two rooms of one. That also depends on what
//! was there before, so a [walk] opens everything that has room with nothing there before, one after the other.

mod facts;
mod known;
mod place;
mod recipes;
mod walk;

use std::error::Error;
use std::process::ExitCode;

use oxiflipper_pack::number;

use crate::oversized::{Host, Linked, Which};
use crate::table::{left, list, row};
use facts::{Facts, Found};
use known::Known;
use place::{Ask, NoRoom, Outcome, Stage};
use recipes::{Open, Uses};
use walk::{Lasts, Walked, walk};

/// How many of the tightest ones are shown block by block.
const SHOWN: usize = 4;

/// What of an [`Open`] is there.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Much {
    Screen,
    Work,
}

/// One of the moments of a case.
struct Moment<'a> {
    open: &'a Open,
    much: Much,
    has_program: bool,
    /// What comes after all of that.
    more: &'a [Ask],
}

/// All of the cases, and what is there in each of them.
struct Arena {
    facts: Facts,
    always: Vec<Ask>,
    console: Ask,
    lock: Vec<Ask>,
    /// Each part with each set of its drivers.
    parts: Vec<Open>,
}

impl Arena {
    fn play(&self, moment: &Moment<'_>, stage: &mut Stage) -> Result<(), NoRoom> {
        let Moment { open, much, has_program, more } = *moment;
        let program = (has_program && !open.has_cable).then_some(&self.console);
        let work = if much == Much::Work { &open.work[..] } else { &[] };
        let all = self.always.iter().chain(program).chain(&open.room).chain(&open.code).chain(work).chain(more);
        stage.take_all(all, &mut Vec::new())?;
        stage.leaves(open.needs)
    }

    fn ends(&self, moment: &Moment<'_>) -> Outcome {
        Outcome::with_all(&self.facts.arena, |stage| self.play(moment, stage))
    }

    fn blocks_of(&self, open: &Open) -> Vec<Ask> {
        let program = (!open.has_cable).then_some(&self.console);
        let all = self.always.iter().chain(program).chain(&open.room).chain(&open.code).chain(&open.work);
        all.cloned().collect()
    }
}

/// A line of a table.
struct Case {
    open: Open,
    moments: Vec<Outcome>,
}

impl Case {
    fn name(&self) -> &str {
        &self.open.name
    }

    fn left(&self) -> i64 {
        self.worst().map_or(0, Outcome::left)
    }

    fn fits(&self) -> bool {
        self.left() >= 0
    }

    fn worst(&self) -> Option<&Outcome> {
        self.moments.iter().min_by_key(|outcome| outcome.left())
    }

    /// What has no room, or that it is in pieces.
    fn note(&self) -> String {
        match self.worst() {
            Some(Outcome::Short { what, .. }) => format!("no room for {what}"),
            Some(Outcome::Left { free, gaps, .. }) if gaps.len() > 1 => {
                format!("{} free in {} pieces", number(*free as u64), gaps.len())
            }
            _ => String::new(),
        }
    }
}

/// `only` is a case whose blocks are shown, and nothing else.
pub fn look(only: Option<&str>) -> Result<ExitCode, Box<dyn Error>> {
    let linked = Linked::build(Which::Whole(&Host::ALL))?;
    let apps = linked.workspace.packages(&[])?;
    let facts = Facts::read(&linked, &apps)?;
    let mut parts = Vec::new();
    for file in facts.parts.keys().filter(|file| recipes::is_screen(file)) {
        parts.extend(recipes::open(&facts, file)?);
    }
    let (always, console) = (recipes::always(&facts)?, recipes::console(&facts)?);
    let arena = Arena { always, console, lock: recipes::lock(&facts)?, parts, facts };

    let parts = arena.cases_of_parts()?;
    let scripts = arena.cases_of_scripts()?;
    let apps = arena.cases_of_apps()?;
    let commands = arena.cases_of_commands()?;
    let beside = arena.beside(&parts)?;
    let unknown = recipes::unknown(&arena.facts);
    let apart = recipes::apart(&arena.facts)?;
    if let Some(name) = only {
        let all = [&parts, &scripts, &apps, &commands];
        let case = all.into_iter().flatten().find(|case| stem(case.name()) == stem(name));
        println!("{}", arena.table_of(case.ok_or_else(|| format!("there is no case {name}"))?));
        return Ok(ExitCode::SUCCESS);
    }

    let free = arena.facts.arena.len() - arena.always.iter().map(|ask| ask.layout.size()).sum::<usize>();
    println!("## The arena\n");
    println!(
        "{} bytes, of which the first screen and the sessions leave {}. What is left is the largest single block that \
         could still come. **−** is what is missing: how much larger the arena would have to be.\n",
        number(arena.facts.arena.len() as u64),
        number(free as u64)
    );
    print(&["A part", "Its screen", "Its largest work", "A program too", "And locked"], &parts);
    print(&["A script from its screen", "For the script", "With a program"], &scripts);
    print(&["An app", "Left", "With a program"], &apps);
    print(&["Asked by a program, over the first screen", "Left"], &commands);
    println!("{beside}");
    println!("{}\n", table(&format!("Apart, in {} bytes", number(place::APART as u64)), &apart));

    let all = [&parts, &scripts, &apps, &commands].into_iter().flatten();
    let walked = arena.walk(all.filter(|case| case.fits()).map(|case| &case.open))?;
    say_walk(&walked);

    let mut tightest: Vec<_> = [&parts, &scripts, &commands].into_iter().flatten().collect();
    tightest.sort_by_key(|case| case.left());
    println!("### The tightest, block by block\n");
    let fits = tightest.iter().filter(|case| case.fits()).take(SHOWN);
    for case in tightest.iter().take(SHOWN).chain(fits) {
        println!("{}\n", arena.table_of(case));
    }

    why_missing();
    let mut wrong: Vec<_> = unknown
        .iter()
        .map(|what| {
            format!(
                "Nobody counts this block: {what}. \
         tools/budget/src/arena/recipes.rs has to say when it is there."
            )
        })
        .collect();
    let apart = Stage::new(arena.facts.arena.clone()).take_all(&apart, &mut Vec::new());
    wrong.extend(
        apart.err().map(|NoRoom { what, .. }| format!("{what} has no room beside what else is apart: `APART`.")),
    );
    wrong.extend(arena.too_much_beside());
    wrong.extend(against_known(&[parts, scripts, commands], &apps, &walked));
    if wrong.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    println!("### Wrong\n");
    wrong.iter().for_each(|line| println!("- {line}"));
    Ok(ExitCode::FAILURE)
}

fn stem(name: &str) -> &str {
    name.strip_suffix(".mod").unwrap_or(name)
}

/// What is missing and not [known], and what is known and fits.
fn against_known(groups: &[Vec<Case>], apps: &[Case], walked: &Walked) -> Vec<String> {
    let is_known = |name: &str| known::CASES.iter().any(|known| known.cases.contains(&name));
    let mut wrong = Vec::new();
    for case in groups.iter().flatten() {
        let (name, missing) = (stem(case.name()), number(case.left().unsigned_abs()));
        match (case.fits(), is_known(name)) {
            (false, false) => wrong.push(format!("`{name}` has no room: {missing} bytes are missing.")),
            (true, true) => wrong.push(format!("`{name}` fits now, so it goes out of arena/known.rs.")),
            _ => {}
        }
    }
    wrong.extend(walked.troubles.iter().map(|(name, trouble)| {
        format!("`{name}` has room, and not after {}: {}.", trouble.after, missing(&trouble.lacks))
    }));
    let known = known::CASES.iter().flat_map(|known| known.cases);
    let gone = known.filter(|name| !groups.iter().flatten().any(|case| stem(case.name()) == **name));
    wrong.extend(gone.map(|name| format!("There is no `{name}` any more, so it goes out of arena/known.rs.")));
    let closed = apps.iter().filter(|app| !app.fits()).count();
    if closed != known::APPS {
        let (all, known) = (apps.len(), known::APPS);
        wrong.push(format!("{closed} of {all} apps do not open, and arena/known.rs says {known}. {}", known::WHY_APPS));
    }
    wrong
}

fn missing(NoRoom { what, lacks }: &NoRoom) -> String {
    format!("{} bytes are missing for {what}", number(*lacks as u64))
}

fn say_walk(walked: &Walked) {
    println!("### One after the other\n");
    println!(
        "{} times one of them opened, in any order. Each time it had room with what lasted then and nothing else there \
         before, it had room there too, except for {}.\n",
        number(walked.opened as u64),
        walked.troubles.len()
    );
}

/// The reasons, with how many cases each has.
fn why_missing() {
    println!("### Known\n");
    for Known { why, cases } in known::CASES {
        println!("- {}. {why}", cases.len());
    }
    println!("- {} apps. {}\n", known::APPS, known::WHY_APPS);
}

fn print(title: &[&str], cases: &[Case]) {
    println!("{}", list(title.iter().copied().chain(["What has no room"])));
    println!("| ---{} | --- |", " | ---:".repeat(title.len() - 1));
    for case in cases {
        let cells = case.moments.iter().map(|outcome| signed(outcome.left()));
        let cells: Vec<_> = std::iter::once(case.name().to_owned()).chain(cells).chain([case.note()]).collect();
        println!("{}", list(cells.iter().map(String::as_str)));
    }
    let fit = cases.iter().filter(|case| case.fits()).count();
    println!("\n{fit} of {} fit.\n", cases.len());
}

fn signed(left: i64) -> String {
    let size = left.unsigned_abs();
    if left < 0 { self::left(size, 0) } else { self::left(0, size) }
}

fn sorted(mut cases: Vec<Case>) -> Vec<Case> {
    cases.sort_by_key(Case::left);
    cases
}

impl Arena {
    fn case(&self, open: Open, moments: &[(Much, bool, &[Ask])]) -> Case {
        let ends = |&(much, has_program, more)| self.ends(&Moment { open: &open, much, has_program, more });
        Case { moments: moments.iter().map(ends).collect(), open }
    }

    /// Without a program and with one.
    fn case_of_work(&self, open: Open) -> Case {
        self.case(open, &[(Much::Work, false, &[]), (Much::Work, true, &[])])
    }

    fn cases_of_parts(&self) -> Found<Vec<Case>> {
        let moments: [(Much, bool, &[Ask]); 4] = [
            (Much::Screen, false, &[]),
            (Much::Work, false, &[]),
            (Much::Work, true, &[]),
            (Much::Work, true, &self.lock),
        ];
        let mut cases: Vec<Case> = Vec::new();
        for open in &self.parts {
            let case = self.case(open.clone(), &moments);
            // Of the works with different drivers the tightest counts.
            match cases.iter_mut().find(|other| other.name() == case.name()) {
                Some(other) if other.left() <= case.left() => {}
                Some(other) => *other = case,
                None => cases.push(case),
            }
        }
        Ok(sorted(cases))
    }

    /// What is left is what the script has for itself.
    fn cases_of_scripts(&self) -> Found<Vec<Case>> {
        let kinds: [(_, &[Uses]); 8] = [
            ("a script with screens", &[]),
            ("a script with pins", &[Uses::Pins]),
            ("a script with a radio", &[Uses::Radio]),
            ("a script with pins and a radio", &[Uses::Pins, Uses::Radio]),
            ("a script that types", &[Uses::Typing]),
            ("a script with files", &[Uses::Files]),
            ("a script with files, pins and a radio", &[Uses::Files, Uses::Pins, Uses::Radio]),
            ("a script with a disk image", &[Uses::Image]),
        ];
        let cases = kinds.into_iter().map(|(name, uses)| {
            let (open, engine) = recipes::runs(&self.facts, name, uses)?;
            let mut case = self.case_of_work(open);
            for outcome in &mut case.moments {
                if let Outcome::Left { widest, free, .. } = outcome {
                    *widest -= engine;
                    *free -= engine;
                }
            }
            Ok(case)
        });
        Ok(sorted(cases.collect::<Found<_>>()?))
    }

    fn cases_of_apps(&self) -> Found<Vec<Case>> {
        let apps = self.facts.apps.iter();
        let cases = apps.map(|(id, memory)| Ok(self.case_of_work(recipes::app(&self.facts, id, *memory)?)));
        Ok(sorted(cases.collect::<Found<_>>()?))
    }

    fn cases_of_commands(&self) -> Found<Vec<Case>> {
        let commands = recipes::commands(&self.facts)?.into_iter();
        Ok(sorted(commands.map(|open| self.case(open, &[(Much::Work, true, &[])])).collect()))
    }

    /// For how many of the parts that fit there is still room for one more thing.
    fn beside(&self, cases: &[Case]) -> Found<String> {
        let fits = |open: &&Open| cases.iter().any(|case| case.name() == open.name && case.fits());
        let parts: Vec<_> = self.parts.iter().filter(fits).collect();
        let title = format!("Beside one of the {} parts that fit", cases.iter().filter(|case| case.fits()).count());
        let mut lines =
            vec![row([&title, "Bytes", "Its screen", "Its largest work"]), "| --- | ---: | ---: | ---: |".to_owned()];
        for (name, more) in recipes::beside(&self.facts)? {
            let count = |much| {
                let has_room = |open: &&&Open| {
                    let moment = Moment { open, much, has_program: true, more: &more };
                    self.play(&moment, &mut Stage::new(self.facts.arena.clone())).is_ok()
                };
                // One with two sets of drivers counts when there is room beside both.
                let mut without: Vec<_> = parts.iter().filter(|open| !has_room(open)).map(|open| &open.name).collect();
                without.dedup();
                let mut all: Vec<_> = parts.iter().map(|open| &open.name).collect();
                all.dedup();
                (all.len() - without.len()).to_string()
            };
            let size = number(more.iter().map(|ask| ask.layout.size() as u64).sum());
            lines.push(row([&name, &size, &count(Much::Screen), &count(Much::Work)]));
        }
        Ok(lines.join("\n") + "\n")
    }

    fn walk<'a>(&self, all: impl Iterator<Item = &'a Open>) -> Found<Walked> {
        let lasts = recipes::lasts(&self.facts)?.into_iter().map(|(often, asks)| Lasts { asks, often });
        Ok(walk(self, &all.collect::<Vec<_>>(), &lasts.collect::<Vec<_>>()))
    }

    /// The shell only keeps so much free for the works of an area.
    fn too_much_beside(&self) -> Option<String> {
        let all_of = |open: &Open| open.work.iter().chain(&self.lock).map(|ask| ask.layout.size()).sum::<usize>();
        let (most, open) = self.parts.iter().map(|open| (all_of(open), &open.name)).max()?;
        let is_too_much = most > oxiflipper_modules::BESIDE;
        is_too_much.then(|| format!("The works of {open} take {} bytes: `BESIDE`.", number(most as u64)))
    }

    fn table_of(&self, case: &Case) -> String {
        table(&format!("{}, {} left", case.name(), signed(case.left())), &self.blocks_of(&case.open))
    }
}

/// Block by block.
fn table(title: &str, blocks: &[Ask]) -> String {
    let mut lines = vec![row([title, "Bytes", "From"]), "| --- | ---: | --- |".to_owned()];
    let size = |ask: &Ask| ask.layout.size() as u64;
    lines.extend(blocks.iter().map(|ask| row([&ask.what, &number(size(ask)), ask.end.said()])));
    lines.push(row(["together", &number(blocks.iter().map(size).sum()), ""]));
    lines.join("\n")
}
