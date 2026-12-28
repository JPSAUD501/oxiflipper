// SPDX-License-Identifier: GPL-3.0-only

//! What the device says of a theme. It is the work of the device itself, with the files on a card in memory, so both say
//! the same.

use std::{
    cell::RefCell,
    collections::BTreeSet,
    task::{Context, Poll, Waker},
};

use oxiflipper_app::{Job, Needs, News, Runner};
use oxiflipper_area_look::{self as look, Bench, Found, Tools, Work};
use oxiflipper_design::{Text, Turn, theme::Theme};
use oxiflipper_packs::{Font, Letters};
use oxiflipper_ports::{Desk, Files, Slot, serve};
use oxiflipper_pretend::{Card, Device, Heap, Tasks, ThemeShop, run};
use oxiflipper_protocol::oxi::{Effect, LookUse, Request};
use oxiflipper_storage::{Error, Storage};
use oxiflipper_theme::{Shelf as _, Summary, ThemeName, Wardrobe, Worn};
use oxiflipper_ui::{Condition, Language, Order, Permit, SdCard, Settings, Shell, settings::OpensOn};

use crate::{
    Kind, Packed, Report,
    explain::explain,
    problem::Problems,
    system::{System, Work as AnyWork},
};

/// Where the themes are on a card.
pub const THEMES: &str = "asset_packs";
/// Of 4 GB, which is more than any theme has, in blocks. Only those that are written take memory.
const CARD: u32 = 8 << 20;

/// Our words of Portuguese need these, and the ones of a theme that was made for English most often has none of them.
const PORTUGUESE: &str = "ÀÁÂÃÇÉÊÍÓÔÕÚÜàáâãçéêíóôõúü";

/// A device with a theme on its card.
pub struct Room {
    pub device: Device,
    pub desks: [Desk; 3],
    pub theme: ThemeName,
}

impl Room {
    /// Says what of the theme no card takes.
    pub fn with(packed: &Packed, problems: &mut Problems) -> Self {
        let mut device = Device::new();
        device.card = Card::with_blocks(CARD);
        if let Err(error) = run(fill(&device.card, packed, problems)) {
            let says = match error {
                Error::Full => "it is larger than a card of 4 GB".to_owned(),
                error => format!("it cannot be put on a card ({error:?})"),
            };
            problems.add(Kind::Wrong, "", says);
        }
        // Its length was checked with the name.
        Self { device, desks: [const { Desk::new() }; 3], theme: Text::of(&packed.name) }
    }

    /// Whoever has the card, with the card in.
    pub fn tasks(&self) -> Tasks<'_> {
        let mut tasks = Tasks::new();
        tasks.add(async {
            let storage = RefCell::new(Storage::new(self.device.card.clone()));
            let sheet = Box::leak(Box::default());
            serve(async || storage.borrow_mut(), &self.desks.each_ref(), sheet, &self.device.clock).await
        });
        tasks.add(async { Slot::new(&self.desks[1]).mount().await });
        settle(&mut tasks);
        tasks
    }

    /// What the person sees, with this theme in use and the dolphin first.
    pub fn shell(&self, turn: Turn) -> Shell<System<Heap>> {
        let mut settings = Settings::new(Language::English, turn);
        settings.look.theme = self.theme.clone();
        settings.home.opens_on = OpensOn::Dolphin;
        settings.home.knows_arrows = true;
        let mut shell = Shell::of_scene(System::default(), settings);
        shell.condition = Some(Condition { time: Text::of("14:32"), battery: Some(78), ..Condition::default() });
        shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
        shell
    }

    /// Does one work with the theme, to its end.
    fn work(&self, work: Work, permit: Option<&Permit>, mut each: impl FnMut(Found)) {
        let jobs: Runner<(), Found, 8> = Runner::new();
        let effect = if permit.is_some() { Effect::Changes } else { Effect::Reads };
        // Nothing else runs here, so it always begins.
        let _ = jobs.start(Job { number: 1, effect, needs: Needs::NOTHING, work: () });
        let wardrobe = Wardrobe::new(self.device.theme_pages.clone(), ThemeName::default());
        let mut tasks = self.tasks();
        tasks.add(async {
            let shop = ThemeShop::new(&self.desks[2], self.device.theme_pages.clone());
            loop {
                wardrobe.choice().await;
                // The work says how it went.
                _ = wardrobe.fetch(&shop).await;
            }
        });
        tasks.add(async {
            let (running, ()) = jobs.next().await;
            let (tell, mut bench) = (running.tell(), Box::new(Bench::new()));
            let mut files = Files::new(&self.desks[0]);
            let backlight = &self.device.backlight;
            let tools = Tools { files: &mut files, bench: &mut bench, backlight, fitting: wardrobe.fitting() };
            _ = running.run(&self.device.clock, || look::work(&work, permit, tools, &tell)).await;
        });
        loop {
            let goes_on = tasks.step();
            while let Poll::Ready((_, news)) = jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
                if let News::Fact(found) = news {
                    if found == Found::Worn {
                        // As the settings say it on a device.
                        wardrobe.choose(&self.theme);
                    }
                    each(found);
                }
            }
            if !goes_on {
                break;
            }
        }
    }

    /// The letters and the icons as the device draws them once the person chose this theme, from what it keeps of it in its
    /// own memory. Without them it draws ours.
    pub fn worn(&self) -> Option<Theme<'static>> {
        // A program asks for it, as over the cable, so the shell gives what lets it be written.
        let mut shell = self.shell(Turn::Landscape);
        let asked = shell.ask(1, &Request::LookUse(LookUse { name: self.theme.as_str() }), None);
        let order = asked.ok().and_then(|order| shell.whole(order).ok());
        if let Some(Order { work: AnyWork::Look(work), permit, .. }) = order {
            self.work(work, permit.as_ref(), |_| {});
        }
        let pages = &self.device.theme_pages;
        Some(Worn::find(pages)?.theme(pages.bytes()))
    }
}

/// Goes on until all of them sleep. A large theme takes more steps than those of [`Tasks::settle`].
pub fn settle(tasks: &mut Tasks<'_>) {
    while tasks.step() {}
}

async fn fill(card: &Card, packed: &Packed, problems: &mut Problems) -> Result<(), Error> {
    let mut storage = Storage::new(card.clone());
    storage.mount().await?;
    let mut made = BTreeSet::new();
    for (path, file) in &packed.files {
        let path = format!("{THEMES}/{}/{path}", packed.name);
        let put = async {
            for (at, _) in path.match_indices('/') {
                if made.insert(path[..at].to_owned()) {
                    match storage.make_folder(&path[..at]).await {
                        Ok(()) | Err(Error::Exists) => {}
                        Err(error) => return Err(error),
                    }
                }
            }
            let mut saving = storage.save(&path).await?;
            saving.write(&file.bytes).await?;
            saving.finish().await
        };
        match put.await {
            Ok(()) => {}
            Err(Error::BadName | Error::IsAFolder | Error::NotAFolder | Error::NotFound) => {
                if !problems.knows(&file.from) {
                    problems.add(
                        Kind::Wrong,
                        &file.from,
                        "a card cannot have a file with this name. Give it another one",
                    );
                }
            }
            Err(error) => return Err(error),
        }
    }
    storage.unmount().await
}

impl Packed {
    /// Has the device look at all of it.
    pub fn look(&self) -> Report {
        let mut problems = self.problems.clone();
        let room = Room::with(self, &mut problems);
        let mut summary = None;
        room.work(Work::Check { theme: room.theme.clone() }, None, |found| match found {
            Found::LeftOut { file, why } => {
                let (file, says) = explain(self, file.as_str(), why);
                if !problems.knows(&file) {
                    problems.add(Kind::Wrong, &file, says);
                }
            }
            Found::Ready(all) => summary = Some(all),
            Found::Theme { .. } | Found::Worn => {}
        });
        if summary.is_none() {
            problems.add(Kind::Wrong, "", "the device cannot read it to its end");
        }
        self.look_at_letters(&mut problems);
        let Summary { letters, icons, animations, unused, .. } = summary.unwrap_or_default();
        Report {
            letters,
            icons,
            animations,
            unused_icons: unused,
            files: self.files.len(),
            bytes: self.bytes(),
            problems: problems.into_sorted(),
        }
    }

    fn look_at_letters(&self, problems: &mut Problems) {
        for letters in Letters::ALL {
            let Some(file) = self.files.get(&format!("Fonts/{}.u8f", letters.file())) else { continue };
            // What is no font was said already.
            let Ok(font) = Font::new(&file.bytes) else { continue };
            let (words, is_text) = match letters {
                Letters::Numerals => ("0123456789", false),
                Letters::Percent => ("0123456789%", false),
                Letters::Bold | Letters::Regular | Letters::Keyboard => (WORDS, true),
            };
            let missing =
                |wanted: &str| wanted.chars().filter(|letter| font.glyph(*letter).is_none()).collect::<String>();
            let without = missing(words);
            if !without.is_empty() {
                problems.add(Kind::Note, &file.from, format!("it does not have: {without}"));
            }
            let without = missing(PORTUGUESE);
            if is_text && !without.is_empty() {
                let says = format!("it does not have what Portuguese needs: {without}");
                problems.add(Kind::Note, &file.from, says);
            }
        }
    }
}

/// What a text in English can have.
const WORDS: &str = "!\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~";
