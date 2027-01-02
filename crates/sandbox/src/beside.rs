// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;

use oxiflipper_design::{DELAY, Key, REPEAT, Touch};
use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Reply, Request};
use oxiflipper_ui::{
    App, Arrival, Backdrop, Beside as Lasting, Change, Device, Favorites, Groups, Guest as Card, Loading, Memory,
    MemoryIs, Nature, Place, Registry, SdCard, Settings, Shell, Shown, Spot, System, Told, WithSystem, Written,
    options::Words,
};

use crate::{
    Passage,
    passage::Step,
    visit::{News, Visit},
};

/// The way to the app that is open. The firmware has the app, and the shell only comes to it through this.
pub trait Door {
    /// None is that no app is open.
    fn with<T>(&self, act: impl FnOnce(&Visit<'_>) -> T) -> Option<T>;

    /// Where the memory of the screens goes to the app. None is that there is enough for both.
    fn passage(&self) -> Option<&Passage> {
        None
    }
}

/// The system, with the app that is open over it. The app is over the screen that opened it, and nothing else: a person who
/// goes on to another area from the quick panel finds it when they come back.
pub struct Beside<A, D> {
    system: A,
    door: D,
    /// Where it opened. None is that there is none, or that it has no screen yet.
    at: Cell<Option<Place>>,
}

impl<A: App, D: Door> Beside<A, D> {
    pub const fn new(system: A, door: D) -> Self {
        Self { system, door, at: Cell::new(None) }
    }

    pub const fn system(&self) -> &A {
        &self.system
    }

    /// Does something in the app, if its screen is the one that is there.
    fn front<T>(&self, act: impl FnOnce(&Visit<'_>) -> T) -> Option<T> {
        let is_there = self.at.get().is_some_and(|at| at == self.system.place());
        is_there.then(|| self.door.with(act)).flatten()
    }

    fn goes_to(&self, step: Step) -> Change {
        if let Some(passage) = self.door.passage() {
            passage.goes_to(step);
        }
        Change::Stay
    }

    /// What happened on the screen of the system, which the person does not see while the app is over it.
    fn unless_under(&self, change: Change) -> Change {
        if self.front(|_| ()).is_some() { Change::Stay } else { change }
    }

    /// The memory may be there again with this, or something that opens needs it. Then the app closes.
    fn look_at_memory(&self, now: u32) {
        match self.system.memory_is() {
            MemoryIs::Here
                if let Some(passage) = self.door.passage()
                    && passage.step() == Step::OnItsWay =>
            {
                passage.goes_to(Step::Screens);
            }
            MemoryIs::Wanted => _ = self.door.with(|visit| visit.close(now)),
            _ => {}
        }
    }

    /// Whether each key goes to a game as it is pressed.
    pub fn is_playing(&self) -> bool {
        self.front(|visit| visit.is_playing()) == Some(true)
    }

    /// The clock was set. That the person writes the time in another way now the app hears from the settings.
    pub fn clock_set(&self) {
        self.door.with(|visit| visit.clock_set());
    }
}

/// Takes to the shell what the app did since the last time. Whoever has the shell calls it when the app woke them.
pub fn catch_up<A: App, D: Door>(shell: &mut Shell<Beside<A, D>>) {
    let is_locked = shell.is_locked();
    let beside = shell.app();
    beside.door.with(|visit| visit.window().lock(is_locked));
    pass_memory(shell);
    let beside = shell.app();
    let Some(News { change, is_answer, is_first, said }) = beside.door.with(|visit| visit.take_news()) else {
        if beside.at.take().is_some() {
            shell.went_on(|_| Change::Returned);
        }
        return;
    };
    if is_first && beside.has_mod() {
        beside.at.set(Some(beside.system.place()));
    }
    if beside.at.get() != Some(beside.system.place()) {
        return;
    }
    if let Some(change) = change {
        if is_answer { shell.answered(|_| change) } else { shell.went_on(|_| change) }
    }
    if let Some(signal) = said {
        shell.went_on(|_| Change::Heard(signal));
    }
}

fn pass_memory<A: App, D: Door>(shell: &mut Shell<Beside<A, D>>) {
    let step = shell.app().door.passage().map(Passage::step);
    let now = shell.now();
    match step {
        Some(Step::Wanted) => shell.went_on(|beside| {
            beside.system.gives_memory();
            beside.goes_to(Step::Given)
        }),
        Some(Step::Back) => {
            shell.went_on(|beside| {
                beside.system.gets_memory_back(now);
                beside.goes_to(Step::OnItsWay)
            });
            shell.arrived(Ok(()));
        }
        _ => {}
    }
    shell.app().look_at_memory(now);
}

impl<A: App, D: Door> App for Beside<A, D> {
    type Work = A::Work;
    type Found = A::Found;
    type Picture = A::Picture;
    type Home = A::Home;

    fn at_home(&mut self) -> A::Home {
        self.system.at_home()
    }

    fn nature(&self) -> Nature {
        self.front(|visit| visit.nature()).unwrap_or_else(|| self.system.nature())
    }

    fn show(&self, to: &mut Shown<'_>, settings: &Settings, favorites: &Favorites) {
        if self.front(|visit| visit.show(to, settings)).is_none() {
            self.system.show(to, settings, favorites);
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, device: &mut Device<'_>) -> Change {
        if let Some(change) = self.front(|visit| visit.touch(touch, is_ok, device)) {
            return change;
        }
        let change = self.system.touch(touch, is_ok, device);
        self.look_at_memory(device.now);
        change
    }

    fn end(&mut self, device: &mut Device<'_>) -> Change {
        match self.front(|visit| visit.cover()) {
            Some(()) => Change::Stay,
            None => self.system.end(device),
        }
    }

    /// An app never says that it is at work, so this is about the work that opened it.
    fn stop(&mut self, device: &mut Device<'_>) -> Change {
        self.system.stop(device)
    }

    fn home(&mut self, device: &mut Device<'_>) {
        self.door.with(|visit| visit.close(device.now));
        self.at.set(None);
        self.system.home(device);
    }

    fn has_mod(&self) -> bool {
        self.door.with(|visit| visit.is_open() && !visit.is_closing()) == Some(true) || self.system.has_mod()
    }

    fn close_mod(&mut self, device: &mut Device<'_>) {
        if self.door.with(|visit| visit.close(device.now)).is_none() {
            self.system.close_mod(device);
        }
    }

    fn work(&self) -> Option<A::Work> {
        self.system.work()
    }

    fn has_unsaved(&self, area: &str) -> bool {
        self.system.has_unsaved(area)
    }

    fn place(&self) -> Place {
        self.system.place()
    }

    fn begins(&mut self, work: &A::Work) {
        self.system.begins(work);
    }

    fn heard(&mut self, work: &A::Work, told: Told<A::Found>, device: &mut Device<'_>) -> Change {
        let change = self.system.heard(work, told, device);
        self.unless_under(change)
    }

    fn keeps(&mut self) {
        self.system.keeps();
    }

    fn changes(&mut self, work: &A::Work) {
        self.system.changes(work);
    }

    fn stopped(&mut self, work: &A::Work, done: u32, device: &mut Device<'_>) -> Change {
        let change = self.system.stopped(work, done, device);
        self.unless_under(change)
    }

    fn beside(&self, beside: Lasting) -> Option<(A::Work, Place)> {
        self.system.beside(beside)
    }

    fn backdrop(&self) -> Option<&dyn Backdrop> {
        if self.front(|_| ()).is_some() { None } else { self.system.backdrop() }
    }

    fn lasting(&self, beside: Lasting) -> Option<A::Work> {
        self.system.lasting(beside)
    }

    fn begins_beside(&mut self, beside: Lasting, place: Place, is_new: bool) {
        self.system.begins_beside(beside, place, is_new);
    }

    fn lasted(&mut self, beside: Lasting, told: &Told<A::Found>, device: &mut Device<'_>) -> Option<Arrival> {
        self.system.lasted(beside, told, device)
    }

    fn heard_beside(
        &mut self,
        beside: Lasting,
        work: &A::Work,
        place: Option<Place>,
        told: Told<A::Found>,
        device: &mut Device<'_>,
    ) -> Change {
        let change = self.system.heard_beside(beside, work, place, told, device);
        self.unless_under(change)
    }

    fn sd_card(&mut self, card: SdCard, device: &mut Device<'_>) -> Change {
        self.door.with(|visit| visit.card_changed());
        let change = self.system.sd_card(card, device);
        self.look_at_memory(device.now);
        self.unless_under(change)
    }

    fn lists_changed(&mut self, device: &mut Device<'_>) -> Change {
        let change = self.system.lists_changed(device);
        self.unless_under(change)
    }

    fn lacks(&mut self, bytes: u64) {
        self.system.lacks(bytes);
    }

    fn does(&mut self, request: &Request<'_>, device: &mut Device<'_>) -> Option<Result<A::Work, ProblemCode>> {
        self.system.does(request, device)
    }

    fn takes(&mut self, request: &Request<'_>) -> Option<Result<(), ProblemCode>> {
        self.system.takes(request)
    }

    fn is_done(&mut self) {
        self.system.is_done();
    }

    fn gave<'a>(&self, found: &'a A::Found) -> Written<JobFound<'a>> {
        self.system.gave(found)
    }

    fn place_for_picture(&mut self) -> Option<A::Picture> {
        self.system.place_for_picture()
    }

    fn ask(&mut self, request: &Request<'_>, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        let change = self.system.ask(request, device);
        self.look_at_memory(device.now);
        change
    }

    fn open(&mut self, screen: &str, file: Option<&str>, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        let change = self.system.open(screen, file, device);
        self.look_at_memory(device.now);
        change
    }

    fn open_spot(&mut self, spot: &Spot, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        let change = self.system.open_spot(spot, device);
        self.look_at_memory(device.now);
        change
    }

    fn keep(&mut self) {
        self.system.keep();
    }

    fn is_open(&self, place: Place) -> bool {
        self.system.is_open(place)
    }

    fn close_for_program(&mut self, place: Place, device: &mut Device<'_>) -> Change {
        self.system.close_for_program(place, device)
    }

    fn loading(&self) -> Option<&Loading> {
        self.system.loading()
    }

    fn arrived(&mut self, how: Result<(), ProblemCode>, is_let: bool, device: &mut Device<'_>) -> Change {
        let change = self.system.arrived(how, is_let, device);
        self.look_at_memory(device.now);
        change
    }

    fn go(&mut self, spot: &Spot, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        let change = self.system.go(spot, device);
        self.look_at_memory(device.now);
        change
    }

    fn has(&self, area: &str) -> bool {
        self.system.has(area)
    }

    fn question(&self, operation: Operation) -> Option<&'static dyn Card> {
        self.system.question(operation)
    }

    fn options(&self) -> &dyn Groups {
        self.system.options()
    }

    fn options_mut(&mut self) -> Option<&mut dyn Groups> {
        self.system.options_mut()
    }

    fn words_of(name: &str) -> Option<&'static Words> {
        A::words_of(name)
    }

    fn is_unsaved(&self) -> bool {
        self.system.is_unsaved()
    }

    fn found(&self) -> Written<JobFound<'_>> {
        self.system.found()
    }

    fn answer(&self, request: &Request<'_>, now: u32, give: &mut dyn FnMut(Written<Reply<'_>>)) -> bool {
        self.system.answer(request, now, give)
    }
}

impl<R: Registry, M: Memory, A: WithSystem<R, M>, D: Door> WithSystem<R, M> for Beside<A, D> {
    fn system_mut(&mut self) -> &mut System<R, M> {
        self.system.system_mut()
    }
}

/// The keys of a game, which go to it as they are pressed. Whoever has the keys gives them to this, in the place of the
/// shell.
#[derive(Default)]
pub struct Game {
    /// When each key that is down says so again, by the key that the person means.
    held: [Option<u32>; Key::ALL.len()],
}

impl Game {
    /// A key goes down. It is named as it is on the device, in landscape.
    pub fn down<A: App, D: Door>(&mut self, shell: &mut Shell<Beside<A, D>>, key: Key, now: u32) {
        // Who only lights the display does not play yet, and Back is never a key of the game.
        let meant = shell.settings.turn.key(key);
        let is_for_game = shell.app().is_playing() && shell.is_lit() && meant != Key::Back;
        shell.down(key, now);
        if is_for_game && play(shell, Touch::Press(meant)) {
            self.held[meant as usize] = Some(now.wrapping_add(DELAY));
        }
    }

    pub fn up<A: App, D: Door>(&mut self, shell: &mut Shell<Beside<A, D>>, key: Key, now: u32) {
        shell.up(key, now);
        let meant = shell.settings.turn.key(key);
        if self.held[meant as usize].take().is_some() {
            play(shell, Touch::Release(meant));
        }
    }

    /// Call it as often as [`Shell::tick`], which it calls.
    pub fn tick<A: App, D: Door>(&mut self, shell: &mut Shell<Beside<A, D>>, now: u32) {
        shell.tick(now);
        if !shell.app().is_playing() {
            // The keys that were down as the game stopped are for nothing that comes after it.
            self.held = [None; _];
        }
        for key in Key::ALL {
            let next = &mut self.held[key as usize];
            if next.is_some_and(|next| now.wrapping_sub(next) as i32 >= 0) {
                *next = Some(now.wrapping_add(REPEAT));
                play(shell, Touch::Repeat(key));
            }
        }
    }
}

fn play<A: App, D: Door>(shell: &Shell<Beside<A, D>>, touch: Touch) -> bool {
    shell.app().front(|visit| visit.play(touch)) == Some(true)
}
