// SPDX-License-Identifier: GPL-3.0-only

//! The shell with a clock and with fingers.

use oxiflipper_area_home as home;
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Text, Turn};
use oxiflipper_pretend::Heap;
use oxiflipper_protocol::oxi::{ProblemCode, Request, ScreenContent, ScreenRow};
use oxiflipper_ui::{Beside, Condition, Date, Ending, Language, Memory, Order, Settings, Shell, Ticket, Told, Yes};

#[allow(dead_code, reason = "see `Held`")]
pub type System = oxiflipper_catalog::System<Heap>;
#[allow(
    dead_code,
    reason = "each file of tests is a program of its own, and not all of them do work that keeps things"
)]
pub type Held = oxiflipper_catalog::Held<Heap>;

pub struct Device<M: Memory = Heap> {
    pub shell: Shell<oxiflipper_catalog::System<M>>,
    /// In milliseconds.
    pub now: u32,
    /// The part of its area whose code does the last thing that was wanted.
    pub part: u8,
}

impl<M: Memory> Device<M> {
    pub fn new(system: oxiflipper_catalog::System<M>, turn: Turn, language: Language) -> Self {
        let settings = Settings::new(language, turn);
        let mut shell = Shell::of_scene(system, settings);
        shell.condition = Some(Condition {
            time: Text::of("14:32"),
            date: Some(Date { weekday: 5, day: 25, month: 12 }),
            battery: Some(78),
            name: Text::of("Tucano"),
            ..Condition::default()
        });
        Self { shell, now: 0, part: 0 }
    }

    /// Presses a key as the person sees it, and gives them the time to see what it did. `meanwhile` is done all the time.
    #[allow(dead_code, reason = "each file of tests is a program of its own, and not all of them press keys so")]
    pub fn press_for(&mut self, key: Key, milliseconds: u32, meanwhile: &mut dyn FnMut(&mut Self)) {
        // Even the end of the key is for the way the picture was as it went down.
        let key = self.shell.settings.turn.pressed(key);
        self.shell.down(key, self.now);
        meanwhile(self);
        self.wait_and(milliseconds, meanwhile);
        self.shell.up(key, self.now);
        meanwhile(self);
        self.wait_and(400, meanwhile);
    }

    #[allow(dead_code, reason = "see `press_for`")]
    pub fn wait_and(&mut self, milliseconds: u32, meanwhile: &mut dyn FnMut(&mut Self)) {
        for _ in 0..milliseconds / 10 {
            self.now += 10;
            self.shell.tick(self.now);
            meanwhile(self);
        }
    }

    /// What is to be done next. The first screen looks for its rows each time that it is on, and has none here.
    #[allow(dead_code, reason = "each file of tests is a program of its own, and not all of them do work")]
    pub fn order(&mut self, mut begin: impl FnMut(&Ticket) -> Option<u32>) -> Option<Order<Work>> {
        loop {
            let order = self.next(&mut begin)?;
            let Work::Home(work) = &order.work else { return Some(order) };
            let found = match work {
                home::Work::Things => home::Found::Things(false),
                home::Work::Waits => home::Found::Waits(home::Waits { is_read: true, ..Default::default() }),
                _ => home::Found::Count(0),
            };
            self.shell.tell(order.number, Told::Found(Found::Home(found)));
            self.shell.tell(order.number, Told::Over(Ending::Done));
        }
    }

    /// The same, also when it is for the first screen.
    pub fn next(&mut self, begin: impl FnOnce(&Ticket) -> Option<u32>) -> Option<Order<Work>> {
        let order = self.shell.order(begin)?;
        Some(self.whole(order))
    }

    fn whole(&mut self, order: Order<Ticket>) -> Order<Work> {
        self.part = order.work.part.part;
        self.shell.whole(order).expect("its screen is on")
    }

    /// What is to go on beside the screen.
    #[allow(dead_code, reason = "see `order`")]
    pub fn order_beside(&mut self, begin: impl FnMut(Beside, &Ticket) -> Option<u32>) -> Option<Order<Work>> {
        let order = self.shell.order_beside(begin)?;
        Some(self.whole(order))
    }

    /// Another value for a work that goes on.
    #[allow(dead_code, reason = "see `order`")]
    pub fn change(&mut self, number: u32) -> Option<Order<Work>> {
        let order = self.shell.change(number)?;
        Some(self.whole(order))
    }

    /// The link takes what a program asks for.
    #[allow(dead_code, reason = "see `order`")]
    pub fn ask(&mut self, number: u32, request: &Request<'_>, yes: Option<Yes>) -> Result<Order<Work>, ProblemCode> {
        let order = self.shell.ask(number, request, yes)?;
        Ok(self.whole(order))
    }

    /// The name of the screen that is on.
    pub fn screen(&mut self) -> String {
        self.shell.look(0).name().to_owned()
    }

    /// Every row of the screen that is on, and whether it is the selected one. A program reads a long list in parts.
    #[allow(dead_code, reason = "each file of tests is a program of its own, and not all of them read rows")]
    pub fn rows(&mut self) -> Vec<(String, bool)> {
        let text = |row: &ScreenRow<'_>| (row.text.map_or("", |text| text.text).to_owned(), row.is_selected);
        let mut all = Vec::new();
        loop {
            let count = self.shell.look(all.len()).lend(|screen| {
                let ScreenContent::Rows(rows) = screen.content else { panic!("{} has no rows", screen.name) };
                all.extend(rows.rows.iter().map(text));
                rows.count as usize
            });
            if all.len() >= count {
                return all;
            }
        }
    }

    #[allow(dead_code, reason = "see `rows`")]
    pub fn selected(&mut self) -> String {
        self.rows().into_iter().find(|(_, is_selected)| *is_selected).expect("one is selected").0
    }
}
