// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program can ask for of what the person has at home. What is on the card is read by [`read`], and all else is
//! known by the shell, so [`answer`] has it at once.

use oxiflipper_design::{Key, Text};
use oxiflipper_ports::{Files, Path};
use oxiflipper_protocol::oxi::{
    self, ArrowKey, ArrowsListResult, Crash, CrashDeleteResult, CrashListResult, CrashReadResult, CrashReadResultFact,
    DolphinMood, DolphinSetWhat, DolphinToday, HomeOpenResult, LockState, MenuResetResult, NoticeListResult,
    NoticeListResultWaiting, ProblemCode, Reply, Request, Shortcut, ShortcutChanged, ShortcutKind, ShortcutList,
};
use oxiflipper_shortcuts::{Action as Does, Kind, List, OLD_MENU, Reading, find, first_menu, has_target, words};
use oxiflipper_storage::Stamp;
use oxiflipper_trash::{Put, Who, put};
use oxiflipper_ui::{App, Arrow, AtHome, Dolphin, Favorites, Language, Mood, Shell, Spot, Target, card_code};

use crate::{
    crashes::{self, Fact},
    leads::page_of,
    mine::PASSPORT_PAGE,
    work::{CARD, is_shown},
};

/// What the shell and the device know, for what the card has the rest of.
pub struct Known<'a> {
    pub lists: Lists,
    /// Of the names, which are what the person reads.
    pub language: Language,
    /// Whether this device has a screen.
    pub has: &'a dyn Fn(&str) -> bool,
    /// The name of the program that asks.
    pub who: &'a str,
    pub when: Stamp,
    /// How much the trash of this card holds: [`oxiflipper_trash::room`].
    pub room: u64,
}

/// Which lists the shell has, so that a program never gets rows with the number of others.
#[derive(Clone, Copy)]
pub struct Lists {
    favorites: Result<u32, ProblemCode>,
    menu: Result<u32, ProblemCode>,
}

impl Lists {
    pub fn of<A: App>(shell: &Shell<A>) -> Self {
        let known = |list: &Favorites| match list.next() {
            _ if !list.is_there() => Err(ProblemCode::NoCard),
            Some(_) => Err(ProblemCode::Busy),
            None => Ok(list.revision()),
        };
        Self { favorites: known(&shell.favorites), menu: known(&shell.home.menu) }
    }
}

/// How many are in one answer. Their paths are long.
const SHORTCUTS: usize = 3;
const CRASHES: usize = 6;
const FACTS: usize = 10;
/// The longest value in one answer.
const VALUE: usize = 64;
const ARROW: usize = 112;
const WAITING: usize = 4;

const NOTHING: Shortcut<'_> =
    Shortcut { id: 0, kind: ShortcutKind::Nothing, to: "", name: "", is_gone: false, can_send: false };

/// Answers what has to be read from the card, and looks whether what the others are about is there. It gives no answer to
/// those, and says false: the next one to ask is [`answer`].
pub async fn read(
    files: &mut Files<'_>,
    request: &Request<'_>,
    known: &Known<'_>,
    give: &mut dyn FnMut(Reply<'_>),
) -> Result<bool, ProblemCode> {
    match request {
        Request::FavoritesList(asked) => {
            let give = &mut |list: ShortcutList<'_>| give(Reply::FavoritesList(list));
            shortcuts(files, List::Favorites, asked.after, known, give).await?;
        }
        Request::MenuList(asked) => {
            let give = &mut |list: ShortcutList<'_>| give(Reply::MenuList(list));
            shortcuts(files, List::Menu, asked.after, known, give).await?;
        }
        Request::CrashList(asked) => crash_list(files, asked.after, give).await?,
        Request::CrashRead(asked) => crash_read(files, asked.number, give).await?,
        Request::CrashDelete(asked) => {
            let name = crash_name(files, asked.number).await?;
            let path = crashes::path_of(name.as_str());
            let who = Who::Program(Text::of(known.who));
            let bytes = files.stat(Path::named(path.as_str()).map_err(card_code)?).await;
            let bytes = bytes.map_err(card_code)?.size;
            let thing =
                Put { path: path.as_str(), parts: &[], with: None, who: &who, when: known.when, bytes, favorite: None };
            let trash = put(files, thing, known.room).await.map_err(card_code)?;
            give(Reply::CrashDelete(CrashDeleteResult { trash }));
        }
        Request::FavoritesAdd(asked) => return exists(files, asked.kind, asked.to).await,
        Request::MenuAdd(asked) => return exists(files, asked.kind, asked.to).await,
        Request::ArrowsSet(asked) => return exists(files, asked.kind, asked.to).await,
        Request::HomeOpen(asked) => return exists(files, asked.kind, asked.to).await,
        _ => return Ok(false),
    }
    Ok(true)
}

/// What is not on the card is for the shell to know.
async fn exists(files: &mut Files<'_>, kind: ShortcutKind, to: &str) -> Result<bool, ProblemCode> {
    if matches!(kind, ShortcutKind::Thing | ShortcutKind::File | ShortcutKind::Folder) {
        let target = target(kind, to)?;
        if !has_target(files, &target).await.map_err(card_code)? {
            return Err(ProblemCode::NotFound);
        }
    }
    Ok(false)
}

fn target(kind: ShortcutKind, to: &str) -> Result<Target, ProblemCode> {
    let is_path = matches!(kind, ShortcutKind::Thing | ShortcutKind::File | ShortcutKind::Folder);
    // The end of a line would be a line of its own in the file.
    if to.contains(char::is_control) || is_path && !to.starts_with(CARD) {
        return Err(ProblemCode::Invalid);
    }
    let kind = match kind {
        ShortcutKind::Nothing => return Err(ProblemCode::Invalid),
        ShortcutKind::Thing => "thing",
        ShortcutKind::Mod => "mod",
        ShortcutKind::File => "file",
        ShortcutKind::Folder => "folder",
        ShortcutKind::Place => "place",
        ShortcutKind::Action => "action",
    };
    Target::read(kind, to).ok_or(ProblemCode::Invalid)
}

/// One that this device can open.
fn target_here(kind: ShortcutKind, to: &str, has: &dyn Fn(&str) -> bool) -> Result<Target, ProblemCode> {
    let target = target(kind, to)?;
    let is_here = match &target {
        Target::Action(name) => Does::find(name.as_str()).is_some_and(|does| page_of(does).is_none_or(has)),
        other => is_shown(other, has),
    };
    if is_here { Ok(target) } else { Err(ProblemCode::NotFound) }
}

const fn kind_of(target: &Target) -> ShortcutKind {
    match target {
        Target::Thing(_) => ShortcutKind::Thing,
        Target::Mod(_) => ShortcutKind::Mod,
        Target::File(_) => ShortcutKind::File,
        Target::Folder(_) => ShortcutKind::Folder,
        Target::Place(_) => ShortcutKind::Place,
        Target::Action(_) => ShortcutKind::Action,
    }
}

fn shortcut<'a>(id: usize, target: &'a Target, is_gone: bool, language: Language) -> Shortcut<'a> {
    let to = target.parts().1;
    let can_send = matches!(target, Target::Thing(_)) && Kind::of(to).is_some_and(|kind| kind.at_once.is_some());
    Shortcut { id: id as u32, kind: kind_of(target), to, name: words(target, language), is_gone, can_send }
}

async fn shortcuts(
    files: &mut Files<'_>,
    list: List,
    after: u32,
    known: &Known<'_>,
    give: &mut dyn FnMut(ShortcutList<'_>),
) -> Result<(), ProblemCode> {
    let wanted = match (list, known.lists.favorites, known.lists.menu) {
        // It is there as it came, though nobody can change it without a card.
        (List::Menu, _, Err(ProblemCode::NoCard)) => None,
        (List::Favorites, wanted, _) | (List::Menu, _, wanted) => Some(wanted?),
    };
    let after = after as usize;
    let mut rows = [const { None }; SHORTCUTS];
    let mut read = Favorites::default();
    let mut reading = Reading::new(files, list).await.map_err(card_code)?;
    while let Some((_, target)) = reading.next(files).await.map_err(card_code)? {
        let at = read.count();
        read.bring(&target);
        // More than the shell has room for is in the file, and nothing can be done with it.
        if read.count() == at {
            break;
        }
        if let Some(row) = at.checked_sub(after).and_then(|row| rows.get_mut(row)) {
            let is_gone = !is_shown(&target, known.has) || !has_target(files, &target).await.map_err(card_code)?;
            *row = Some((target, is_gone));
        }
    }
    let revision = read.revision();
    if wanted.is_some_and(|wanted| wanted != revision) {
        return Err(ProblemCode::Busy);
    }
    let mut entries = [NOTHING; SHORTCUTS];
    let mut count = 0;
    for (target, is_gone) in rows.iter().flatten() {
        entries[count] = shortcut(after + count, target, *is_gone, known.language);
        count += 1;
    }
    let next = after + count;
    let next = if count > 0 && next < read.count() { next as u32 } else { 0 };
    give(ShortcutList { revision, entries: &entries[..count], next });
    Ok(())
}

/// Their names, from the one with this number on. The first one is the last that there was.
async fn crash_names(files: &mut Files<'_>, after: u32, into: &mut [crashes::Name]) -> Result<usize, ProblemCode> {
    let mut last: Option<crashes::Name> = None;
    let mut left = after as usize;
    while left > 0 {
        let mut skipped = <[crashes::Name; CRASHES]>::default();
        let most = left.min(CRASHES);
        let before = last.as_ref().map(crashes::Name::as_str);
        let count = crashes::before(files, before, &mut skipped[..most]).await.map_err(card_code)?;
        if count < most {
            return Ok(0);
        }
        last = skipped.into_iter().nth(count - 1);
        left -= count;
    }
    crashes::before(files, last.as_ref().map(crashes::Name::as_str), into).await.map_err(card_code)
}

async fn crash_name(files: &mut Files<'_>, number: u32) -> Result<crashes::Name, ProblemCode> {
    let after = number.checked_sub(1).ok_or(ProblemCode::NotFound)?;
    let mut names = [crashes::Name::default()];
    let count = crash_names(files, after, &mut names).await?;
    let [name] = names;
    if count == 0 { Err(ProblemCode::NotFound) } else { Ok(name) }
}

async fn crash_list(files: &mut Files<'_>, after: u32, give: &mut dyn FnMut(Reply<'_>)) -> Result<(), ProblemCode> {
    // One more than there is room for says whether there are more.
    let mut names = <[crashes::Name; CRASHES + 1]>::default();
    let count = crash_names(files, after, &mut names).await?;
    let dates = names.each_ref().map(|name| crashes::date_of(name.as_str()));
    let paths = names.each_ref().map(|name| crashes::path_of(name.as_str()));
    let mut crashes = [Crash::default(); CRASHES];
    for ((number, crash), (date, path)) in (after + 1..).zip(&mut crashes).zip(dates.iter().zip(&paths)) {
        *crash = Crash { number, date: date.as_str(), path: path.as_str() };
    }
    let next = if count > CRASHES { after + CRASHES as u32 } else { 0 };
    give(Reply::CrashList(CrashListResult { crashes: &crashes[..count.min(CRASHES)], next }));
    Ok(())
}

async fn crash_read(files: &mut Files<'_>, number: u32, give: &mut dyn FnMut(Reply<'_>)) -> Result<(), ProblemCode> {
    let name = crash_name(files, number).await?;
    let mut values = [(); FACTS].map(|()| (Fact::Doing, Text::<VALUE>::default()));
    let mut count = 0;
    let put = &mut |fact: Fact, value: &str| {
        let mut rest = value.trim();
        while !rest.is_empty()
            && let Some(place) = values.get_mut(count)
        {
            let part;
            (part, rest) = first_part(rest);
            *place = (fact, Text::of(part));
            count += 1;
        }
    };
    crashes::read(files, name.as_str(), put).await.map_err(card_code)?;
    let mut facts = [CrashReadResultFact::default(); FACTS];
    for (fact, (name, value)) in facts.iter_mut().zip(&values) {
        *fact = CrashReadResultFact { name: name.key(), value: value.as_str() };
    }
    let (date, path) = (crashes::date_of(name.as_str()), crashes::path_of(name.as_str()));
    let crash = Some(Crash { number, date: date.as_str(), path: path.as_str() });
    give(Reply::CrashRead(CrashReadResult { crash, facts: &facts[..count] }));
    Ok(())
}

/// As much as one answer has room for, up to a space where there is one.
fn first_part(value: &str) -> (&str, &str) {
    if value.len() <= VALUE {
        return (value, "");
    }
    let most = value.floor_char_boundary(VALUE);
    let at = value[..most].rfind(' ').filter(|at| *at > 0).unwrap_or(most);
    (&value[..at], value[at..].trim_start())
}

/// Answers what the shell knows and does what it can, whatever screen is on. `has` is whether this device has a screen.
/// `give` gets the answer once, or nobody gets one and the reason comes back.
pub fn answer<A: App>(
    shell: &mut Shell<A>,
    request: &Request<'_>,
    has: &dyn Fn(&str) -> bool,
    give: &mut dyn FnMut(Reply<'_>),
) -> Result<(), ProblemCode> {
    let list = match request {
        Request::MenuAdd(_) | Request::MenuMove(_) | Request::MenuRemove(_) | Request::MenuReset(_) => List::Menu,
        _ => List::Favorites,
    };
    match *request {
        Request::FavoritesAdd(oxi::FavoritesAdd { kind, to, at }) | Request::MenuAdd(oxi::MenuAdd { kind, to, at }) => {
            let target = target_here(kind, to, has)?;
            // It is the place from 1 on, and 0 is the last one.
            let at = at.checked_sub(1).map(|at| at as usize);
            let id = change(shell, &mut |favorites, home| {
                list_of(list, favorites, home).add(target.clone(), at).map(|id| id as u32)
            })?;
            let row = shortcut(id as usize, &target, false, shell.settings.language);
            give(if list == List::Menu { Reply::MenuAdd(row) } else { Reply::FavoritesAdd(row) });
        }
        Request::FavoritesMove(oxi::FavoritesMove { id, to_id, revision })
        | Request::MenuMove(oxi::MenuMove { id, to_id, revision }) => {
            let revision = change_list(shell, list, revision, &mut |list| list.shift(id as usize, to_id as usize))?;
            let row = ShortcutChanged { revision, id };
            give(if list == List::Menu { Reply::MenuMove(row) } else { Reply::FavoritesMove(row) });
        }
        Request::FavoritesRemove(oxi::FavoritesRemove { id, revision })
        | Request::MenuRemove(oxi::MenuRemove { id, revision }) => {
            let revision = change_list(shell, list, revision, &mut |list| list.remove_row(id as usize))?;
            let row = ShortcutChanged { revision, id };
            give(if list == List::Menu { Reply::MenuRemove(row) } else { Reply::FavoritesRemove(row) });
        }
        Request::MenuReset(oxi::MenuReset { revision }) => {
            let revision = change_list(shell, list, revision, &mut |menu| menu.reset(first_menu()))?;
            let path = Text::<64>::from_format(format_args!("{CARD}{OLD_MENU}"));
            give(Reply::MenuReset(MenuResetResult { revision, path: path.as_str() }));
        }
        Request::ArrowsList => give(Reply::ArrowsList(ArrowsListResult { arrows: &arrows(&shell.home) })),
        Request::ArrowsSet(oxi::ArrowsSet { key, is_held, kind, to }) => {
            let mut target = match kind {
                ShortcutKind::Nothing => None,
                kind => Some(target_here(kind, to, has)?),
            };
            let arrow = Arrow { key: key_of(key), is_held };
            change(shell, &mut |_, home| {
                home.arrows.set(arrow, target.take());
                Ok(0)
            })?;
            give(Reply::ArrowsSet(say_arrow(&shell.home, arrow)));
        }
        Request::ArrowsReset => {
            change(shell, &mut |_, home| {
                home.arrows.reset();
                Ok(0)
            })?;
            give(Reply::ArrowsReset(ArrowsListResult { arrows: &arrows(&shell.home) }));
        }
        Request::HomeOpen(oxi::HomeOpen { kind, to }) => {
            open(shell, &target_here(kind, to, has)?)?;
            give(Reply::HomeOpen(HomeOpenResult { screen: shell.look(0).name() }));
        }
        Request::LockRead => give(Reply::LockRead(lock(shell))),
        Request::LockNow(oxi::LockNow { keys_only, turn_off }) => {
            shell.lock_for_program(keys_only, turn_off)?;
            give(Reply::LockNow(lock(shell)));
        }
        Request::LockOpen => {
            shell.unlock_for_program()?;
            give(Reply::LockOpen(lock(shell)));
        }
        Request::DolphinRead => give(Reply::DolphinRead(dolphin(&shell.home.dolphin))),
        Request::DolphinSet(oxi::DolphinSet { what, number }) => {
            set_dolphin(shell, what, number)?;
            give(Reply::DolphinSet(dolphin(&shell.home.dolphin)));
        }
        Request::DolphinGoUp => {
            let go_up =
                &mut |_: &mut _, home: &mut AtHome| home.dolphin.go_up().then_some(0).ok_or(ProblemCode::Invalid);
            change(shell, go_up)?;
            give(Reply::DolphinGoUp(dolphin(&shell.home.dolphin)));
        }
        Request::NoticeList => {
            let mut names = <[(Text<32>, u32); WAITING]>::default();
            let mut count = 0;
            shell.each_unanswered(&mut |name, since_ms| {
                if let Some(place) = names.get_mut(count) {
                    *place = (Text::of(name), since_ms);
                    count += 1;
                }
            });
            let mut notices = [NoticeListResultWaiting::default(); WAITING];
            for (notice, (name, since_ms)) in notices.iter_mut().zip(&names) {
                *notice = NoticeListResultWaiting { name: name.as_str(), since_ms: *since_ms };
            }
            give(Reply::NoticeList(NoticeListResult { notices: &notices[..count] }));
        }
        _ => return Err(ProblemCode::Unsupported),
    }
    Ok(())
}

const fn list_of<'a>(list: List, favorites: &'a mut Favorites, home: &'a mut AtHome) -> &'a mut Favorites {
    match list {
        List::Favorites => favorites,
        List::Menu => &mut home.menu,
    }
}

/// What a program does to what the person has here. It gives a number: of a row, or of what a list is now.
type Changes<'c> = &'c mut dyn FnMut(&mut Favorites, &mut AtHome) -> Result<u32, ProblemCode>;

fn change<A: App>(shell: &mut Shell<A>, change: Changes<'_>) -> Result<u32, ProblemCode> {
    shell.change_home_for_program(change)
}

/// Changes a list that the program read, and gives its new number. The number of one that it did not read is another one.
fn change_list<A: App>(
    shell: &mut Shell<A>,
    list: List,
    revision: u32,
    does: &mut dyn FnMut(&mut Favorites) -> Result<(), ProblemCode>,
) -> Result<u32, ProblemCode> {
    change(shell, &mut |favorites, home| {
        let list = list_of(list, favorites, home);
        if !list.is_there() {
            return Err(ProblemCode::NoCard);
        }
        if list.revision() != revision {
            return Err(ProblemCode::Changed);
        }
        does(list)?;
        Ok(list.revision())
    })
}

const fn key_of(key: ArrowKey) -> Key {
    match key {
        ArrowKey::Up => Key::Up,
        ArrowKey::Down => Key::Down,
        ArrowKey::Right => Key::Right,
        ArrowKey::Left => Key::Left,
    }
}

fn say_arrow(home: &AtHome, arrow: Arrow) -> oxi::Arrow<'_> {
    let target = home.arrows.get(arrow);
    let to = target.map_or("", |target| target.parts().1);
    let key = match arrow.key {
        Key::Down => ArrowKey::Down,
        Key::Right => ArrowKey::Right,
        Key::Left => ArrowKey::Left,
        Key::Up | Key::Ok | Key::Back => ArrowKey::Up,
    };
    let kind = target.map_or(ShortcutKind::Nothing, kind_of);
    oxi::Arrow { key, is_held: arrow.is_held, kind, to, is_cut: to.len() > ARROW }
}

fn arrows(home: &AtHome) -> [oxi::Arrow<'_>; Arrow::ALL.len()] {
    Arrow::ALL.map(|arrow| say_arrow(home, arrow))
}

/// Shows it, and nothing else: a thing that is sent or used is only on the display after this.
fn open<A: App>(shell: &mut Shell<A>, target: &Target) -> Result<(), ProblemCode> {
    match target {
        Target::Thing(path) | Target::File(path) => shell.open("", Some(path.as_str())),
        Target::Folder(path) => shell.open_spot(&Spot::new("files").about(path.clone())),
        // Its page. "app.start" runs it.
        Target::Mod(name) => shell.open_spot(&Spot::new("mods.item").about(Text::of(name.as_str()))),
        Target::Place(name) => match find(name.as_str()) {
            Some(place) => shell.open(place.screen, None),
            None => Err(ProblemCode::NotFound),
        },
        Target::Action(name) => match Does::find(name.as_str()) {
            Some(Does::Clock) => shell.open("home.clock", None),
            Some(Does::Dolphin) => shell.open(PASSPORT_PAGE, None),
            Some(does) => shell.open(page_of(does).ok_or(ProblemCode::Invalid)?, None),
            None => Err(ProblemCode::NotFound),
        },
    }
}

fn lock<A: App>(shell: &Shell<A>) -> LockState {
    LockState {
        is_locked: shell.is_locked(),
        has_passcode: shell.settings.code.is_some(),
        wait_seconds: shell.settings.tries.wait().div_ceil(1000),
    }
}

fn dolphin(dolphin: &Dolphin) -> oxi::Dolphin {
    let (points_of_level, level_takes) = dolphin.progress().unwrap_or_default();
    let [radio, rfid, nfc, infrared, contact_key, script, other] = dolphin.today().map(u32::from);
    oxi::Dolphin {
        level: dolphin.level().into(),
        points: dolphin.points(),
        points_of_level,
        level_takes,
        anger: dolphin.anger().into(),
        mood: match dolphin.mood() {
            Mood::Happy => DolphinMood::Happy,
            Mood::Calm => DolphinMood::Calm,
            Mood::Angry => DolphinMood::Angry,
        },
        is_ready: dolphin.is_ready(),
        today: Some(DolphinToday { radio, rfid, nfc, infrared, contact_key, script, other }),
    }
}

fn set_dolphin<A: App>(shell: &mut Shell<A>, what: DolphinSetWhat, number: u32) -> Result<(), ProblemCode> {
    let is_always_happy = shell.settings.dolphin.always_happy;
    let small = u8::try_from(number).unwrap_or(u8::MAX);
    let set = &mut |_: &mut _, AtHome { dolphin, .. }: &mut AtHome| {
        match what {
            DolphinSetWhat::Level if (1..=Dolphin::LEVELS).contains(&small) => dolphin.set_level(small),
            DolphinSetWhat::Points if number <= Dolphin::MOST => dolphin.set_points(number),
            // The person wants it to have none.
            DolphinSetWhat::Anger if small <= Dolphin::ANGRIEST && !is_always_happy => dolphin.set_anger(small),
            _ => return Err(ProblemCode::Invalid),
        }
        Ok(0)
    };
    change(shell, set).map(|_| ())
}
