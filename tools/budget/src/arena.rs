// SPDX-License-Identifier: GPL-3.0-only

//! Adds up everything that is in the arena at the same moment, in the finished firmware. Each part, app and driver may be
//! small enough by itself and together they are not, and a trial of one of them never shows that.
//!
//! The blocks go where the device puts them, because one in the middle makes two rooms of one. That also depends on what
//! was there before: code that nobody uses any more stays until somebody needs its place, and a program that connects
//! while something else is open keeps its block where that was. So every moment is played after everything that the person
//! may have had open, and the worst one counts.

mod facts;
mod known;
mod place;
mod recipes;

use std::error::Error;
use std::process::ExitCode;

use oxiflipper_pack::number;
use oxiflipper_script::Language;

use crate::oversized::{Host, Linked, Which};
use crate::table::{left, list, row};
use facts::{Facts, Found};
use known::Known;
use place::{Ask, NoRoom, Outcome, Stage};
use recipes::Open;

/// How many of the tightest ones are shown block by block.
const SHOWN: usize = 4;

/// What was there before a moment, and left its mark.
#[derive(Clone, Copy)]
enum Before<'a> {
    Nothing,
    /// The person had this open.
    Had(&'a Open),
    /// That, and a program connected meanwhile.
    Connected(&'a Open),
}

/// What of an [`Open`] is there.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Much {
    Screen,
    Work,
}

/// One of the moments of a case.
struct Moment<'a> {
    open: Option<&'a Open>,
    much: Much,
    has_program: bool,
    /// What comes after all of that.
    more: &'a [Ask],
    /// What has to be left in one piece in the end.
    needs: usize,
}

/// All of the cases, and what is there in each of them.
struct Arena {
    facts: Facts,
    always: Vec<Ask>,
    console: Ask,
    /// Each part with each set of its drivers.
    parts: Vec<Open>,
}

/// How a moment ends.
struct Ends {
    /// When nothing was there before.
    plain: Outcome,
    /// After what was the worst before it, when that is worse and the moment fits without.
    after: Option<(Outcome, String)>,
}

impl Ends {
    fn worst(&self) -> &Outcome {
        self.after.as_ref().map_or(&self.plain, |(outcome, _)| outcome)
    }
}

impl Arena {
    fn play(&self, before: Before<'_>, moment: &Moment<'_>, stage: &mut Stage) -> Result<(), NoRoom> {
        stage.take_all(&self.always)?;
        if let Before::Had(had) | Before::Connected(had) = before {
            let mut gone = stage.take_all(had.under.iter().chain(&had.room))?;
            let code = stage.take(&had.code)?;
            if let Before::Connected(_) = before {
                gone.extend(stage.take_all(&had.work)?);
                stage.take(&self.console)?;
            }
            gone.iter().for_each(|block| stage.give_back(block));
            stage.leave(code);
        }
        if moment.has_program && !matches!(before, Before::Connected(_)) {
            stage.take(&self.console)?;
        }
        if let Some(open) = moment.open {
            stage.take_all(open.under.iter().chain(&open.room))?;
            stage.take(&open.code)?;
            if moment.much == Much::Work {
                stage.take_all(&open.work)?;
            }
        }
        stage.take_all(moment.more)?;
        stage.forget();
        let lacks = stage.lacks("what has to be left", moment.needs, oxiflipper_modules::ALIGN);
        if lacks.lacks > 0 { Err(lacks) } else { Ok(()) }
    }

    fn ends(&self, moment: &Moment<'_>) -> Ends {
        let plain = Outcome::with_all(&self.facts.arena, |stage| self.play(Before::Nothing, moment, stage));
        let mut ends = Ends { plain, after: None };
        if ends.plain.left() < 0 {
            return ends;
        }
        let others = self.parts.iter().filter(|had| moment.open.is_none_or(|open| open.file != had.file));
        for had in others {
            let mut ways = vec![(Before::Had(had), "after")];
            if moment.has_program && !had.has_cable {
                ways.push((Before::Connected(had), "connected during"));
            }
            for (before, how) in ways {
                if !self.was_there(had, before) {
                    continue;
                }
                let outcome = Outcome::of(self.facts.arena.clone(), |stage| self.play(before, moment, stage));
                if outcome.left() < ends.worst().left() {
                    ends.after = Some((outcome, format!("{how} {}", had.file)));
                }
            }
        }
        ends
    }

    /// What does not fit itself was never there before something else.
    fn was_there(&self, had: &Open, before: Before<'_>) -> bool {
        let has_program = matches!(before, Before::Connected(_));
        let much = if has_program { Much::Work } else { Much::Screen };
        let was = Moment { open: Some(had), much, has_program, more: &[], needs: 0 };
        self.play(Before::Nothing, &was, &mut Stage::new(self.facts.arena.clone())).is_ok()
    }
}

/// A line of a table.
struct Case {
    name: String,
    moments: Vec<Ends>,
    /// What is there in the last moment.
    blocks: Vec<Ask>,
}

impl Case {
    fn left(&self) -> i64 {
        self.worst().map_or(0, Outcome::left)
    }

    fn worst(&self) -> Option<&Outcome> {
        self.moments.iter().map(Ends::worst).min_by_key(|outcome| outcome.left())
    }

    /// What was there before that is worse than nothing, and how it ends then.
    fn after(&self) -> Option<&(Outcome, String)> {
        self.moments.iter().filter_map(|ends| ends.after.as_ref()).min_by_key(|(outcome, _)| outcome.left())
    }

    /// Whether it does not even fit in an empty arena.
    fn is_too_much(&self) -> bool {
        self.moments.iter().any(|ends| ends.plain.left() < 0)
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
    let arena = Arena { always: recipes::always(&facts)?, console: recipes::console(&facts)?, parts, facts };

    let parts = arena.cases_of_parts()?;
    let scripts = arena.cases_of_scripts()?;
    let apps = arena.cases_of_apps()?;
    let choosers = arena.cases_of_choosers()?;
    let commands = arena.cases_of_commands()?;
    let beside = arena.beside(&parts)?;
    let unknown = recipes::unknown(&arena.facts);
    if let Some(name) = only {
        let all = [&parts, &scripts, &choosers, &apps, &commands];
        let case = all.into_iter().flatten().find(|case| stem(&case.name) == stem(name));
        println!("{}", arena.blocks(case.ok_or_else(|| format!("there is no case {name}"))?));
        return Ok(ExitCode::SUCCESS);
    }

    let free = arena.facts.arena.len() - arena.always.iter().map(|ask| ask.layout.size()).sum::<usize>();
    println!("## The arena\n");
    println!(
        "{} bytes, of which the first screen and the sessions leave {}. What is left is the largest single block that \
         could still come. **−** is what is missing: how much larger the arena would have to be, and after the worst that \
         the person had open before, what the largest place lacks for the first block that has none.\n",
        number(arena.facts.arena.len() as u64),
        number(free as u64)
    );
    print(&["A part", "Its screen", "Its largest work", "A program too", "And locked"], &parts);
    print(&["A script from its screen", "Over what it needs", "With a program"], &scripts);
    print(&["An app", "Left", "With a program"], &apps);
    print(
        &["An app that lets you choose a file", "With the list", "A program too", "Bluetooth too", "And locked"],
        &choosers,
    );
    print(&["Asked by a program, over the first screen", "Left"], &commands);
    println!("{beside}");

    let mut tightest: Vec<_> = [&parts, &scripts, &commands].into_iter().flatten().collect();
    tightest.sort_by_key(|case| case.left());
    println!("### The tightest, block by block\n");
    let fits = tightest.iter().filter(|case| case.left() >= 0).take(SHOWN);
    for case in tightest.iter().take(SHOWN).chain(fits) {
        println!("{}\n", arena.blocks(case));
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
    wrong.extend(recipes::gone(&arena.facts));
    wrong.extend(against_known(&[parts, scripts, commands], &[apps, choosers]));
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
fn against_known(groups: &[Vec<Case>], apps: &[Vec<Case>]) -> Vec<String> {
    let has = |all: &[Known], name: &str| all.iter().any(|known| known.cases.contains(&name));
    let mut wrong = Vec::new();
    for case in groups.iter().flatten() {
        let (name, left) = (stem(&case.name), case.left());
        let (is_alone, is_after) = (case.is_too_much(), left < 0 && !case.is_too_much());
        let missing = number(left.unsigned_abs());
        if is_alone && !has(known::ALONE, name) {
            wrong.push(format!("`{name}` has no room, whatever was there before: {missing} bytes are missing."));
        }
        if is_after && !has(known::AFTER, name) {
            let before = case.after().map(|(_, before)| before.as_str()).unwrap_or_default();
            wrong.push(format!("`{name}` has no room {before}: {missing} bytes are missing."));
        }
        if !is_alone && has(known::ALONE, name) {
            wrong.push(format!("`{name}` fits by itself now, so it goes out of ALONE in arena/known.rs."));
        }
        if !is_after && has(known::AFTER, name) {
            wrong.push(format!("`{name}` is no case of AFTER in arena/known.rs any more, so it goes out of there."));
        }
    }
    let known = known::ALONE.iter().chain(known::AFTER).flat_map(|known| known.cases);
    let gone = known.filter(|name| !groups.iter().flatten().any(|case| stem(&case.name) == **name));
    wrong.extend(gone.map(|name| format!("There is no `{name}` any more, so it goes out of arena/known.rs.")));
    let apps = || apps.iter().flatten();
    let closed = apps().filter(|app| app.left() < 0).count();
    if closed != known::APPS {
        let (all, known) = (apps().count(), known::APPS);
        wrong.push(format!("{closed} of {all} apps do not open, and arena/known.rs says {known}. {}", known::WHY_APPS));
    }
    wrong
}

/// The reasons, with how many cases each has.
fn why_missing() {
    println!("### Known\n");
    for (known, what) in [(known::ALONE, "by themselves"), (known::AFTER, "after something else")] {
        for Known { why, cases } in known {
            println!("- {} {what}. {why}", cases.len());
        }
    }
    println!("- {} apps. {}\n", known::APPS, known::WHY_APPS);
}

fn print(title: &[&str], cases: &[Case]) {
    println!("{}", list(title.iter().copied().chain(["After the worst", "What that is"])));
    println!("| ---{} | --- |", " | ---:".repeat(title.len()));
    for case in cases {
        let after = case.after();
        let cells = case.moments.iter().map(|ends| signed(ends.plain.left()));
        let cells = cells.chain([after.map(|(outcome, _)| signed(outcome.left())).unwrap_or_default()]);
        let note = [after.map(|(_, before)| before.clone()).unwrap_or_default(), case.note()];
        let note = note.into_iter().filter(|text| !text.is_empty()).collect::<Vec<_>>().join(", ");
        let cells: Vec<_> = std::iter::once(case.name.clone()).chain(cells).chain([note]).collect();
        println!("{}", list(cells.iter().map(String::as_str)));
    }
    let fit = cases.iter().filter(|case| case.left() >= 0).count();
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
    fn cases_of_parts(&self) -> Found<Vec<Case>> {
        let lock = recipes::lock(&self.facts)?;
        let mut cases: Vec<Case> = Vec::new();
        for open in &self.parts {
            let moment = |much, has_program: bool, more| {
                let has_program = has_program && !open.has_cable;
                self.ends(&Moment { open: Some(open), much, has_program, more, needs: 0 })
            };
            let moments = vec![
                moment(Much::Screen, false, &[]),
                moment(Much::Work, false, &[]),
                moment(Much::Work, true, &[]),
                moment(Much::Work, true, &lock),
            ];
            let program = (!open.has_cable).then_some(&self.console);
            let blocks = self.always.iter().chain(program).chain(blocks_of(open)).chain(&lock);
            let case = Case { name: open.file.clone(), moments, blocks: blocks.cloned().collect() };
            // Of the works with different drivers the tightest counts.
            match cases.iter_mut().find(|other| other.name == case.name) {
                Some(other) if other.left() <= case.left() => {}
                Some(other) => *other = case,
                None => cases.push(case),
            }
        }
        Ok(sorted(cases))
    }

    /// What is left is over what the script itself needs.
    fn cases_of_scripts(&self) -> Found<Vec<Case>> {
        let languages = [("JavaScript", Language::JavaScript), ("TypeScript", Language::TypeScript)];
        let cases = languages.into_iter().map(|(name, language)| {
            let (open, halves) = recipes::runs(&self.facts, language)?;
            let moments = [false, true].map(|has_program| {
                let needs = halves + recipes::script_needs(has_program);
                let moment = Moment { open: Some(&open), much: Much::Work, has_program, more: &[], needs };
                let mut ends = self.ends(&moment);
                for outcome in std::iter::once(&mut ends.plain).chain(ends.after.as_mut().map(|(outcome, _)| outcome)) {
                    if let Outcome::Left { widest, free, .. } = outcome {
                        *widest -= needs;
                        *free -= needs;
                    }
                }
                ends
            });
            let blocks = self.always.iter().chain([&self.console]).chain(blocks_of(&open)).cloned();
            Ok(Case { name: format!("a script in {name}"), moments: moments.into(), blocks: blocks.collect() })
        });
        Ok(sorted(cases.collect::<Found<_>>()?))
    }

    fn cases_of_apps(&self) -> Found<Vec<Case>> {
        let others = self.facts.apps.iter().filter(|(id, _)| !recipes::chooses(id));
        let cases = others.map(|(id, memory)| {
            let open = recipes::app(&self.facts, *memory)?;
            let moments = [false, true].map(|has_program| {
                self.ends(&Moment { open: Some(&open), much: Much::Work, has_program, more: &[], needs: 0 })
            });
            let blocks = self.always.iter().chain([&self.console]).chain(blocks_of(&open)).cloned();
            Ok(Case { name: id.clone(), moments: moments.into(), blocks: blocks.collect() })
        });
        Ok(sorted(cases.collect::<Found<_>>()?))
    }

    /// The same with the list of files, and then with all that goes on beside it.
    fn cases_of_choosers(&self) -> Found<Vec<Case>> {
        let folder = vec![recipes::folder(&self.facts)?];
        let bluetooth = [folder.clone(), recipes::bluetooth(&self.facts)?].concat();
        let locked = [bluetooth.clone(), recipes::lock(&self.facts)?].concat();
        let choosers = self.facts.apps.iter().filter(|(id, _)| recipes::chooses(id));
        let cases = choosers.map(|(id, memory)| {
            let open = recipes::app(&self.facts, *memory)?;
            let moments = [(false, &folder), (true, &folder), (true, &bluetooth), (true, &locked)];
            let moments = moments.map(|(has_program, more)| {
                self.ends(&Moment { open: Some(&open), much: Much::Work, has_program, more, needs: 0 })
            });
            let blocks = self.always.iter().chain([&self.console]).chain(blocks_of(&open)).chain(&locked).cloned();
            Ok(Case { name: id.clone(), moments: moments.into(), blocks: blocks.collect() })
        });
        Ok(sorted(cases.collect::<Found<_>>()?))
    }

    fn cases_of_commands(&self) -> Found<Vec<Case>> {
        let cases = recipes::commands(&self.facts)?.into_iter().map(|(name, asks)| {
            let moment = Moment { open: None, much: Much::Screen, has_program: true, more: &asks, needs: 0 };
            let blocks = self.always.iter().chain([&self.console]).chain(&asks).cloned().collect();
            Case { name: name.to_owned(), moments: vec![self.ends(&moment)], blocks }
        });
        Ok(sorted(cases.collect()))
    }

    /// For how many of the parts that fit there is still room for one more thing.
    fn beside(&self, cases: &[Case]) -> Found<String> {
        let fits = |open: &&Open| cases.iter().any(|case| case.name == open.file && case.left() >= 0);
        let parts: Vec<_> = self.parts.iter().filter(fits).collect();
        let title =
            format!("Beside one of the {} parts that fit", cases.iter().filter(|case| case.left() >= 0).count());
        let mut lines =
            vec![row([&title, "Bytes", "Its screen", "Its largest work"]), "| --- | ---: | ---: | ---: |".to_owned()];
        for (name, asks) in recipes::beside(&self.facts)? {
            let count = |much| {
                let has_room = |open: &&&Open| {
                    let has_program = !open.has_cable;
                    let moment = Moment { open: Some(**open), much, has_program, more: &asks, needs: 0 };
                    let mut stage = Stage::new(self.facts.arena.clone());
                    self.play(Before::Nothing, &moment, &mut stage).is_ok()
                };
                // One with two sets of drivers counts when there is room beside both.
                let mut without: Vec<_> = parts.iter().filter(|open| !has_room(open)).map(|open| &open.file).collect();
                without.dedup();
                let mut all: Vec<_> = parts.iter().map(|open| &open.file).collect();
                all.dedup();
                (all.len() - without.len()).to_string()
            };
            let size = number(asks.iter().map(|ask| ask.layout.size() as u64).sum());
            lines.push(row([name, &size, &count(Much::Screen), &count(Much::Work)]));
        }
        Ok(lines.join("\n") + "\n")
    }

    fn blocks(&self, case: &Case) -> String {
        let of = signed(case.left());
        let mut lines =
            vec![row([&format!("{}, {of} left", case.name), "Bytes", "From"]), "| --- | ---: | --- |".to_owned()];
        lines.extend(case.blocks.iter().map(|ask| {
            let end = if ask.end == place::End::Low { "the start" } else { "the end" };
            row([&ask.what, &number(ask.layout.size() as u64), end])
        }));
        let all: usize = case.blocks.iter().map(|ask| ask.layout.size()).sum();
        lines.push(row(["together", &number(all as u64), ""]));
        lines.join("\n")
    }
}

fn blocks_of(open: &Open) -> impl Iterator<Item = &Ask> {
    open.under.iter().chain(&open.room).chain([&open.code]).chain(&open.work)
}
