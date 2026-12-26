// SPDX-License-Identifier: GPL-3.0-only

//! Each screen with made-up things in it.

use oxiflipper_design::{Scroll, Text};
use oxiflipper_packages::{Against, Agreed, Asked, Last, Outcome, Package, Packages, RadioStack};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Language;
use oxiflipper_update::{Part, Problem, Reason, Repaired, Step};
use oxiflipper_updating::Reader;

use crate::{Backups, Before, BeforeNews, Names, Recovery, Screen, Slide, Update};

const HERE: &str = "1.3.0";

fn package(name: &str, folder: &str) -> Package {
    Package {
        place: Text::from_format(format_args!("update/{folder}/update.fuf")),
        name: Text::of(name),
        news: Some(Language::English),
        radio: RadioStack::AsItIs,
        has_other_options: false,
        wrong: None,
    }
}

fn newer() -> Package {
    package("Oxiflipper 1.4.0", "oxiflipper-1.4.0")
}

fn on(screen: Screen) -> Update {
    Update { here: HERE, has_looked: true, ..Update::new(screen, true) }
}

fn with(package: Package, screen: Screen) -> Update {
    Update { chosen: Some(package), ..on(screen) }
}

fn last(result: Outcome, problem: Option<Problem>) -> Last {
    Last {
        result: Some(result),
        problem,
        name: Text::of("Oxiflipper 1.3.0"),
        folder: Text::of("update/oxiflipper-1.3.0"),
        thrown: 0,
        news: Some(Text::of("update/oxiflipper-1.3.0/update.fuf")),
        has_pictures: false,
        asked: Some(Asked {
            from: Text::of("1.2.0"),
            date: Text::of("2026-12-25 14:30"),
            by_program: false,
            wants: None,
        }),
    }
}

fn against(problem: Option<Problem>) -> Against {
    Against {
        battery: Some(12),
        problem,
        has_other_options: false,
        has_no_updater: problem.is_none(),
        is_unsigned: true,
    }
}

fn after(last: Last, screen: Screen) -> Update {
    Update { last: Some(last), has_last: true, is_whole: false, ..on(screen) }
}

pub fn scenes(give: &mut dyn FnMut(&'static str, Update)) {
    let details =
        |problem: Problem, before| Screen::Problem { trouble: problem.into(), scroll: Scroll::default(), before };
    give("", on(Screen::Look { for_versions: false }));
    give("opening", with(newer(), Screen::Describe));
    give("", with(newer(), Screen::Ready));
    give("same", with(package("Oxiflipper 1.3.0", "oxiflipper-1.3.0"), Screen::Ready));
    give("older", with(package("Oxiflipper 1.2.0", "oxiflipper-1.2.0"), Screen::Ready));
    give("another", with(package("Momentum 12", "mntm-012"), Screen::Ready));
    give("opened", Update { is_whole: false, ..with(newer(), Screen::Ready) });
    give("", on(Screen::Nothing));
    give("up-to-date", Update { newest: Some([1, 3, 0]), ..on(Screen::Nothing) });
    give("no-card", on(Screen::NoCard { is_there: false }));
    give("not-read", on(Screen::NoCard { is_there: true }));

    let brings = [1, 20, 0, 0, 0, 3];
    let radio = RadioStack::Stays { there: Some([1, 19, 0, 0, 0, 3]), brings };
    let unknown = RadioStack::Stays { there: None, brings };
    let agreed = Agreed { unsigned: true, other_options: false };
    give("", with(newer(), Screen::Unknown { selected: 0 }));
    let long = package("Momentum 12", "flipper-z-f7-update-mntm-012");
    give("another", with(long, Screen::Unknown { selected: 0 }));
    give("", with(Package { radio, ..newer() }, Screen::Bluetooth));
    give("unknown", with(Package { radio: unknown, ..newer() }, Screen::Bluetooth));
    give("", with(Package { has_other_options: true, ..newer() }, Screen::Options));
    give("", with(newer(), Screen::Battery));
    let another = || package("Momentum 12", "mntm-012");
    give("", with(another(), Screen::NoUpdater));
    give("battery", Update { against: Some(against(None)), ..with(another(), Screen::NoUpdater) });
    give("", with(newer(), Screen::Check { percent: 40 }));
    give("", with(newer(), Screen::Copy { percent: 30, agreed, reader: Reader::default() }));
    give("", with(newer(), Screen::Stopped(None)));
    let not_read = Step::Check.problem(Reason::CardRead).with(Part::Resources);
    give("failed", with(newer(), Screen::Stopped(Some(not_read.into()))));
    give("", with(newer(), Screen::Install { agreed, reader: Reader::default() }));

    let description = |reason| Step::Package.problem(reason).with(Part::Description);
    for (words, problem) in [
        ("not-whole", Step::Check.problem(Reason::NotWhole).with(Part::Firmware)),
        ("damaged", Step::Check.problem(Reason::Damaged).with(Part::Firmware)),
        ("other-model", description(Reason::OtherModel(18))),
        ("too-old", description(Reason::TooOld(1))),
        ("full", Step::Files.problem(Reason::NoRoom(40 * 1024)).with(Part::Resources)),
        ("not-read", not_read),
    ] {
        give(words, with(newer(), Screen::Refused(problem.into())));
        give(words, with(Package { radio, ..newer() }, details(problem, Before::Refused)));
    }
    let full = Step::Files.problem(Reason::NoRoom(40 * 1024)).with(Part::Resources);
    let all = Package { radio, has_other_options: true, ..another() };
    let with_all = |screen| Update { against: Some(against(Some(full))), ..with(all.clone(), screen) };
    give("all", with_all(Screen::Refused(full.into())));
    give("all", with_all(details(full, Before::Refused)));

    let not_equal = Step::Compare.problem(Reason::NotEqual).with(Part::Firmware).at(52);
    let no_files = Step::Files.problem(Reason::CardWrite).with(Part::Resources).at(12);
    let opening = Screen::Ending { is_new: true };
    give("opening", after(last(Outcome::Done, None), opening));
    give("", after(last(Outcome::Done, None), Screen::Done));
    give("trash", after(Last { thrown: 3, ..last(Outcome::Done, None) }, Screen::Done));
    let no_settings = Step::Restore.problem(Reason::Damaged);
    give("no-settings", after(last(Outcome::Done, Some(no_settings)), Screen::Done));
    give("no-files", after(last(Outcome::WithoutFiles, Some(no_files)), Screen::Done));
    give("", after(last(Outcome::Failed, Some(not_equal)), Screen::Failed(not_equal.into())));
    give("after", after(last(Outcome::Failed, Some(not_equal)), details(not_equal, Before::Failed)));

    // A dolphin, and dots at the edges, so that nobody turns or cuts it without being seen.
    let mut slide = Slide { width: 128, height: 64, count: 3, ..Slide::at(1) };
    let mark = oxiflipper_design::brand::MARK;
    let at_center = mark.dots().map(|(x, y)| (x + (128 - mark.width()) / 2, y + (64 - mark.height()) / 2));
    let edges = (0..128).step_by(4).map(|x| (x, 0)).chain((0..8).map(|y| (0, y)));
    for (x, y) in at_center.chain(edges) {
        slide.rows[(y * 16 + x / 8) as usize] |= 1 << (x % 8);
    }
    give("opening", on(Screen::Pictures(Slide::at(0))));
    give("", on(Screen::Pictures(slide)));

    let news = |text: &str, is_there| Screen::News {
        text: Text::of(text),
        is_there,
        scroll: Scroll::default(),
        language: Language::English,
        before: BeforeNews::More,
    };
    give("opening", with(newer(), news("", false)));
    give(
        "",
        with(
            newer(),
            news("A remote learns a whole panel in one go.\nThe list of versions says which one is in use.\n", true),
        ),
    );

    let mut packages = Packages::default();
    let broken = Package { wrong: Some(Reason::NotWhole), ..package("my-build", "my-build") };
    [
        package("Momentum 12", "mntm-012"),
        package("Oxiflipper 1.2.0", "oxiflipper-1.2.0"),
        broken,
        package("Oxiflipper 1.3.0", "oxiflipper-1.3.0"),
        newer(),
    ]
    .into_iter()
    .for_each(|package| packages.push(package));
    let more = Screen::More { selected: 0 };
    give("", Update { packages: packages.clone(), has_last: true, chosen: Some(newer()), ..on(more) });
    give("first", on(Screen::More { selected: 1 }));
    give("", Update { packages: packages.clone(), ..on(Screen::Versions { selected: 0 }) });
    let mut many = packages;
    (0..Packages::MOST).for_each(|_| many.push(newer()));
    give("too-many", Update { packages: many, ..on(Screen::Versions { selected: Packages::MOST }) });
    give("empty", on(Screen::Versions { selected: 0 }));

    let mut backups = Backups::default();
    ["settings-2026-11-02", "before the trip", "settings-2026-12-25", "settings-2026-12-25 (2)"]
        .into_iter()
        .for_each(|name| backups.push(Text::of(name)));
    give("opening", on(Screen::backups()));
    give("", on(Screen::Backups { backups, is_there: true, selected: 0 }));
    give("empty", on(Screen::Backups { backups: Backups::default(), is_there: true, selected: 0 }));
    let mut backups = Backups::default();
    (0..=Backups::MOST).for_each(|_| backups.push(Text::of("settings-2026-12-25")));
    give("too-many", on(Screen::Backups { backups, is_there: true, selected: Backups::MOST + 1 }));
    give("", on(Screen::Save { to: None }));
    give("", on(Screen::Saved));
    give("", on(Screen::Unsaved));
    give("", on(Screen::AskRestore { name: Text::of("settings-2026-12-25"), selected: 0 }));
    give("", on(Screen::Restore { from: Text::of("backup/settings-2026-12-25.tar") }));
    give("", on(Screen::Restored));
    give("damaged", on(Screen::NotRestored(ProblemCode::Invalid)));
    give("", on(Screen::NotRestored(ProblemCode::Failed)));

    let mut names = Names::default();
    names[0] = Some(Text::of("infrared/assets/tv.ir"));
    names[1] = Some(Text::of("subghz/assets/setting_user"));
    names[2] = Some(Text::of("dolphin/manifest.txt"));
    let done = Repaired { back: 12, changed: 3, ..Repaired::default() };
    let going = |replaces| Screen::Repairing { replaces, percent: Some(45), names: Names::default() };
    give("", on(Screen::Repair));
    give("", on(going(false)));
    give("replaces", on(going(true)));
    give("", on(Screen::AskChanged { names: names.clone(), done, selected: 0 }));
    give("", on(Screen::Changed { names, done, selected: 0 }));
    give("", on(Screen::Repaired { done, left: 0 }));
    give("nothing", on(Screen::Repaired { done: Repaired::default(), left: 0 }));
    give("kept", on(Screen::Repaired { done, left: 3 }));
    give("parts", on(Screen::Repaired { done: Repaired { parts: 3, ..done }, left: 0 }));
    give("", on(Screen::PartsMissing));
    give("", Update { not_opened: Some(ProblemCode::TooManyOpen), ..on(Screen::Repair) });
    give("", on(Screen::RepairStopped));
    give("no-package", on(Screen::NotRepaired(ProblemCode::NotFound)));
    give("damaged", on(Screen::NotRepaired(ProblemCode::Invalid)));
    give("", on(Screen::NotRepaired(ProblemCode::Failed)));

    let sheet = || Screen::Last { scroll: Scroll::default() };
    give("", after(last(Outcome::Done, None), sheet()));
    give("trash", after(Last { thrown: 3, ..last(Outcome::Done, None) }, sheet()));
    give("failed", after(last(Outcome::Failed, Some(not_equal)), sheet()));
    give("empty", on(sheet()));
    give("", on(Screen::Help { scroll: Scroll::default() }));
    for which in [Recovery::Chip, Recovery::Ours] {
        give("", on(Screen::Recovery(which)));
        give("", on(Screen::NotRestarted(which)));
    }
}
