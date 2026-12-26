// SPDX-License-Identifier: GPL-3.0-only

//! The mods from the first key to whoever has them, with keys and with a program. Only that one is a pretend one.

use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key as Button, Text, Turn};
use oxiflipper_ports::{
    Permit,
    mods::{
        About, Among, Answer, Ask, Installed, Key, Listed, Mods, Refusal, Right, Rights, Shelf, Trouble, Trust, Which,
        Wiring,
    },
};
use oxiflipper_protocol::oxi::{AppDelete, AppGet, AppInstall, JobFound, ProblemCode, Request};
use oxiflipper_ui::{App as _, Ending, Language, Order, SdCard, Target, Told};

mod device;

use device::{Device, System};

struct Item {
    folder: &'static str,
    about: About,
}

#[derive(Default)]
struct Pretend {
    items: RefCell<Vec<Item>>,
    has_card: Cell<bool>,
    /// What was opened, one after the other. Each one closes at once.
    opened: RefCell<Vec<String>>,
    trashed: RefCell<Vec<String>>,
}

fn item(folder: &'static str, name: &str) -> Item {
    let mut rights = Rights::default();
    rights.set(Right::Radio, true);
    let about = About {
        key: Key::Mod(Text::of(&name.to_lowercase())),
        name: Text::of(name),
        purpose: Text::of("Something to do"),
        version: Text::of("1.0"),
        maker: Text::of("Somebody"),
        trust: Trust::Checked,
        bytes: 2048,
        file_bytes: None,
        rights,
        wiring: Wiring::default(),
        transmits: false,
        made_for: Text::of("0.1"),
        here: Text::of("0.1"),
        license: Text::of("MIT"),
        path: Text::from_format(format_args!("/ext/apps/{folder}/{name}.oxi")),
        refused: None,
    };
    Item { folder, about }
}

impl Pretend {
    fn new() -> Self {
        let games = (0..40).map(|at| item("Games", &format!("Game {at:02}")));
        let items = games.chain([item("Da Ana", "Agenda")]).collect();
        Self { items: RefCell::new(items), has_card: Cell::new(true), ..Self::default() }
    }

    fn change<T>(&self, key: &Key, with: impl FnOnce(&mut About) -> T) -> Result<T, Trouble> {
        let mut items = self.items.borrow_mut();
        let found = items.iter_mut().find(|item| item.about.key == *key);
        found.map(|item| with(&mut item.about)).ok_or(Trouble::NotFound)
    }

    fn answer(&self, ask: &mut Ask<'_>) -> Result<Answer, Trouble> {
        self.has_card.get().then_some(()).ok_or(Trouble::NoCard)?;
        match ask {
            Ask::Folders(each) => {
                let items = self.items.borrow();
                let mut folders: Vec<_> = items.iter().map(|item| item.folder).collect();
                folders.dedup();
                folders.into_iter().for_each(&mut **each);
                Ok(Answer::Count(items.len() as u16))
            }
            Ask::List { of, from, each } => {
                let items = self.items.borrow();
                let is_in = |item: &&Item| match of {
                    Among::All => true,
                    Among::Folders(folders) => folders.contains(&item.folder),
                    Among::With(word) => item.about.name.as_str().to_lowercase().contains(&word.to_lowercase()),
                };
                let all: Vec<_> = items.iter().filter(is_in).collect();
                for Item { about, .. } in all.iter().skip((*from).into()) {
                    let (key, name) = (about.key.clone(), about.name.clone());
                    let listed = Listed { key, name, icon: None, bytes: about.bytes, refused: about.refused };
                    if let ControlFlow::Break(()) = each(listed) {
                        break;
                    }
                }
                Ok(Answer::Count(all.len() as u16))
            }
            Ask::About { which, show } => {
                let items = self.items.borrow();
                let is_it = |item: &&Item| match which {
                    Which::Key(key) => item.about.key == **key,
                    Which::Path(path) => item.about.path.as_str() == *path,
                };
                show(items.iter().find(is_it).ok_or(Trouble::NotFound)?.about.clone());
                Ok(Answer::Done)
            }
            Ask::Trust(key) => self.change(key, |about| about.trust = Trust::Accepted).map(|()| Answer::Done),
            Ask::Allow { key, right, is_allowed } => {
                self.change(key, |about| about.rights.set(*right, *is_allowed)).map(|()| Answer::Done)
            }
            Ask::Open(key) => {
                let name = self.change(key, |about| about.name.as_str().to_owned())?;
                self.opened.borrow_mut().push(name);
                Ok(Answer::Done)
            }
            Ask::Install { is_unsigned: false, .. } => Err(Trouble::Unsigned),
            Ask::Install { from, folder, progress, .. } => {
                assert_eq!((*from, *folder), ("/ext/Download/Snake.oxi", "Games"));
                progress(1, 2);
                let mut snake = item("Games", "Snake");
                snake.about.trust = Trust::Accepted;
                self.items.borrow_mut().push(snake);
                Ok(Answer::Installed(Installed { id: Text::of("snake"), version: Text::of("1.0"), replaced: None }))
            }
            Ask::Delete { key, how, progress, .. } => {
                let name = self.change(key, |about| about.name.as_str().to_owned())?;
                progress(1, 1);
                if !how.is_for_good {
                    self.trashed.borrow_mut().push(name);
                }
                self.items.borrow_mut().retain(|item| item.about.key != **key);
                Ok(Answer::Trashed((!how.is_for_good).then_some(7)))
            }
        }
    }
}

impl Shelf for Pretend {
    fn poll_ask(&self, _: &mut Context<'_>, ask: &mut Ask<'_>) -> Poll<Result<Answer, Trouble>> {
        Poll::Ready(self.answer(ask))
    }

    fn give_up(&self) {}
}

/// Whoever runs the work, and asks after every key.
struct Port {
    device: Device,
    shelf: Pretend,
    going: Option<Order<Work>>,
    jobs: u32,
    found: Option<String>,
}

impl Port {
    fn new() -> Self {
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        Self { device, shelf: Pretend::new(), going: None, jobs: 0, found: None }
    }

    /// In the list of the games, as a person gets there from the menu.
    fn in_games() -> Self {
        let mut port = Self::new();
        assert_eq!(port.device.shell.open("mods", None), Ok(()));
        port.wait();
        port.press(&[Button::Down, Button::Ok]);
        assert_eq!((port.screen().as_str(), port.device.selected().as_str()), ("mods.list", "Game 00"));
        port
    }

    fn run(&mut self) {
        loop {
            let Some(order) = self.going.take().filter(|order| self.device.shell.wants(order.number)).or_else(|| {
                self.device.order(|_| {
                    self.jobs += 1;
                    Some(self.jobs)
                })
            }) else {
                return;
            };
            let Work::Mods(work) = &order.work else { panic!("nothing else has any work") };
            let mut told = Vec::new();
            let ended = {
                let mut mods = Mods::new(&self.shelf);
                let permit = order.permit.as_ref().map(|permit| permit as &dyn Permit);
                let mut tell = |one: Told<_>| told.push(one);
                pin!(work.run(&mut mods, permit, &mut tell)).poll(&mut Context::from_waker(Waker::noop()))
            };
            let shell = &mut self.device.shell;
            for one in told {
                shell.tell(
                    order.number,
                    match one {
                        Told::Found(found) => Told::Found(Found::Mods(found)),
                        Told::Progress { done, total } => Told::Progress { done, total },
                        Told::Over(ending) => Told::Over(ending),
                    },
                );
            }
            let Poll::Ready(ending) = ended else {
                self.going = Some(order);
                return;
            };
            self.found = match (ending, self.device.shell.app().found()) {
                (Ending::Failed(code), _) => Some(format!("{code:?}")),
                (_, JobFound::Unknown) => None,
                (_, found) => Some(format!("{found:?}")),
            };
            self.device.shell.tell(order.number, Told::Over(ending));
        }
    }

    fn wait(&mut self) {
        self.run();
        self.device.wait_and(1500, &mut |_| {});
        self.run();
    }

    fn press(&mut self, buttons: &[Button]) {
        for button in buttons {
            self.device.press_for(*button, 50, &mut |_| {});
            self.wait();
        }
    }

    fn ask(&mut self, request: Request<'_>) -> Option<String> {
        self.jobs += 1;
        self.going = Some(self.device.ask(self.jobs, &request, None).expect("it opens"));
        self.found = None;
        self.run();
        let found = self.found.take();
        self.wait();
        found
    }

    fn screen(&mut self) -> String {
        self.device.screen()
    }
}

#[test]
fn a_long_list_has_every_mod_on_its_row() {
    let mut port = Port::in_games();
    for at in 1..40 {
        port.press(&[Button::Down]);
        assert_eq!(port.device.selected(), format!("Game {at:02}"));
    }
    port.press(&[Button::Down]);
    assert_eq!(port.device.selected(), "Manage");
    port.press(&[Button::Down, Button::Up, Button::Up]);
    assert_eq!(port.device.selected(), "Game 39");
    port.press(&[Button::Ok]);
    assert_eq!(*port.shelf.opened.borrow(), ["Game 39"]);
    // It closed, and the person is where they were.
    assert_eq!((port.screen().as_str(), port.device.selected().as_str()), ("mods.list", "Game 39"));
}

#[test]
fn what_nobody_signed_opens_after_one_yes_and_not_after_a_no() {
    let mut port = Port::in_games();
    port.shelf.items.borrow_mut()[0].about.trust = Trust::Unknown;
    port.press(&[Button::Ok]);
    assert_eq!(port.screen(), "mods.unknown");
    port.press(&[Button::Ok]);
    assert_eq!((port.screen().as_str(), port.shelf.opened.borrow().len()), ("mods.list", 0));
    port.press(&[Button::Ok, Button::Down, Button::Ok]);
    assert_eq!((port.screen().as_str(), port.shelf.opened.borrow().len()), ("mods.list", 1));
    port.press(&[Button::Ok]);
    assert_eq!((port.screen().as_str(), port.shelf.opened.borrow().len()), ("mods.list", 2));
}

#[test]
fn a_program_says_no_to_what_nobody_signed_and_never_yes() {
    let mut port = Port::in_games();
    port.shelf.items.borrow_mut()[0].about.trust = Trust::Unknown;
    port.press(&[Button::Ok]);
    let revision = port.device.shell.look(0).revision();
    for node in [1, 2] {
        assert_eq!(port.device.shell.choose(revision, node), Err(ProblemCode::Refused));
    }
    for key in [Button::Ok, Button::Down] {
        assert_eq!(port.device.shell.press_key(revision, key, false), Err(ProblemCode::Refused));
    }
    assert_eq!((port.screen().as_str(), port.device.selected().as_str()), ("mods.unknown", "No"));
    assert_eq!(port.device.shell.press_key(revision, Button::Back, false), Ok(()));
    port.wait();
    assert_eq!((port.screen().as_str(), port.shelf.opened.borrow().len()), ("mods.list", 0));
}

/// Its page is the yes, each time, and one that nobody signed says both things on one page.
#[test]
fn one_that_transmits_says_so_each_time_before_it_opens() {
    let mut port = Port::in_games();
    port.shelf.items.borrow_mut()[0].about.transmits = true;
    for opened in 0..2 {
        port.press(&[Button::Ok]);
        assert_eq!((port.screen().as_str(), port.shelf.opened.borrow().len()), ("mods.transmits", opened));
        port.press(&[Button::Back]);
        assert_eq!((port.screen().as_str(), port.shelf.opened.borrow().len()), ("mods.list", opened));
        port.press(&[Button::Ok, Button::Ok]);
        assert_eq!((port.screen().as_str(), port.shelf.opened.borrow().len()), ("mods.list", opened + 1));
    }
    port.shelf.items.borrow_mut()[0].about.trust = Trust::Unknown;
    port.press(&[Button::Ok, Button::Down, Button::Ok]);
    assert_eq!((port.screen().as_str(), port.shelf.opened.borrow().len()), ("mods.list", 3));
}

/// The person is asked first, and is then at the one that took its place.
#[test]
fn a_mod_goes_to_the_trash_with_its_files() {
    let mut port = Port::in_games();
    port.press(&[Button::Up, Button::Ok, Button::Down, Button::Ok, Button::Up, Button::Ok]);
    assert_eq!((port.screen().as_str(), port.device.selected().as_str()), ("mods.delete", "Keep"));
    port.press(&[Button::Ok]);
    assert_eq!((port.screen().as_str(), port.device.selected().as_str()), ("mods.item", "Delete"));
    port.press(&[Button::Ok, Button::Down, Button::Ok]);
    port.wait();
    assert_eq!((port.screen().as_str(), port.device.selected().as_str()), ("mods.manage", "Game 02"));
    assert_eq!(*port.shelf.trashed.borrow(), ["Game 01"]);
}

#[test]
fn one_that_does_not_run_says_why() {
    let mut port = Port::in_games();
    port.shelf.items.borrow_mut()[0].about.refused = Some(Refusal::OtherFirmware);
    port.press(&[Button::Ok]);
    assert_eq!(port.screen(), "mods.problem");
    port.press(&[Button::Down]);
    assert_eq!(port.screen(), "mods.problem.details");
    port.press(&[Button::Back, Button::Back]);
    assert_eq!((port.screen().as_str(), port.shelf.opened.borrow().len()), ("mods.list", 0));
}

#[test]
fn a_card_that_goes_in_again_brings_the_list_back() {
    let mut port = Port::new();
    port.shelf.has_card.set(false);
    assert_eq!(port.device.shell.open("mods", None), Ok(()));
    port.device.shell.sd_card(SdCard::Missing);
    port.wait();
    assert_eq!(port.screen(), "sdcard.missing");
    port.shelf.has_card.set(true);
    port.device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
    port.wait();
    assert_eq!((port.screen().as_str(), port.device.selected().as_str()), ("mods", "All"));
}

#[test]
fn only_a_key_of_the_device_changes_what_a_mod_may_do() {
    let mut port = Port::in_games();
    // Manage, the first one, and what it may do.
    port.press(&[Button::Up, Button::Ok, Button::Ok, Button::Down, Button::Ok]);
    assert_eq!((port.screen().as_str(), port.device.selected().as_str()), ("mods.rights", "Radio"));
    let may = |port: &Port| port.shelf.items.borrow()[0].about.rights.get(Right::Radio);
    let look = port.device.shell.look(0);
    assert_eq!(port.device.shell.choose(look.revision(), 1), Err(ProblemCode::Refused));
    port.wait();
    assert_eq!(may(&port), Some(true));
    port.press(&[Button::Ok]);
    assert_eq!(may(&port), Some(false));
    port.press(&[Button::Left]);
    assert_eq!(may(&port), Some(true));
}

#[test]
fn a_program_reads_installs_and_deletes_a_mod() {
    let mut port = Port::new();
    let install = |may_be_unsigned| {
        Request::AppInstall(AppInstall { path: "/ext/Download/Snake.oxi", group: "Games", may_be_unsigned })
    };
    assert_eq!(port.ask(install(false)).as_deref(), Some("Unsupported"));
    assert!(port.ask(install(true)).is_some_and(|found| found.contains("snake")));
    let get = || Request::AppGet(AppGet { id: "snake" });
    assert!(port.ask(get()).is_some_and(|found| found.contains("/ext/apps/Games/Snake.oxi")));
    let mark = Target::Mod(Text::of("snake"));
    port.device.shell.favorites.fill([mark.clone()].into_iter());
    let delete = Request::AppDelete(AppDelete { id: "snake", for_good: false, keep_files: false });
    assert!(port.ask(delete).is_some_and(|found| found.contains('7')));
    assert_eq!(port.device.shell.favorites.row(&mark), None);
    assert_eq!(port.ask(get()).as_deref(), Some("NotFound"));
}
