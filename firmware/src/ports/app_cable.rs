// SPDX-License-Identifier: GPL-3.0-only

//! The cable for the app that is open. What the app may do is decided before this, in `crates/app-cable`.

use core::{
    alloc::Layout,
    cell::{Cell, RefCell},
    future::pending,
    ops::Deref,
    ptr::NonNull,
    task::{Context, Poll},
};

use embassy_futures::select::select;
use embassy_time::Timer;
use oxiflipper_app_cable::{
    Allowed, AppCable, AppSession, AppTerminal, Cable, LeadDesk, Place, Role as AppRole, SessionDesk, TerminalDesk,
};
use oxiflipper_design::Line;
use oxiflipper_hid::UsbIdentity;
use oxiflipper_kit::{By, Refusal, Trouble};
use oxiflipper_ports::{
    Path,
    disk::{self, Disk, Image},
};
use oxiflipper_sandbox::Home;
use oxiflipper_usb::{By as For, Cards, Desk, KNOWN_READER, LAST_WORDS, Lender, Shape, State, User};

use crate::{
    arena::{Arena, Block},
    placed::Placed,
    platform::cable::{Claim, Guest, Role, Stage, Users},
    ports::{
        card_reader::{self, CardRole},
        disk::DiskRole,
    },
    usb,
};

/// The command line, for a role that has it on the first of two ports.
pub trait CommandLine {
    /// Goes on for as long as a program has the port open, and may be dropped wherever it is.
    async fn session(&self, port: &mut usb::Serial<'_>, guest: &Guest<'_>);
}

/// What the device is at the cable for the app that is open. There is one, for as long as the device is on.
///
/// It takes nothing of the arena while no app is anything.
pub struct AppCableRole<C> {
    parts: Parts,
    /// For the first port of an app that has the second.
    command_line: C,
}

struct Parts {
    users: &'static Users,
    arena: &'static Arena,
    disk: &'static DiskRole,
    card: &'static CardRole,
    /// The Flipper's.
    name: Option<&'static str>,
    work: RefCell<Option<Shared<Work>>>,
}

/// What an app and its role have together, until both let go of it.
struct Work {
    kind: Kind,
    desk: Desk,
}

enum Kind {
    Controls(UsbIdentity),
    Ports { is_two: bool },
    Own(Shared<Shape>),
    Card(UsbIdentity),
}

pub struct CableOfApp<'a> {
    role: &'static dyn Role,
    parts: &'static Parts,
    /// As the person reads it.
    name: &'a str,
    /// What is chosen for the app has to be chosen here too.
    home: Home<'a>,
    claim: Option<Claim<'static>>,
    work: Option<Shared<Work>>,
    disk: Lender<'static, &'static dyn Role>,
}

/// What the app has with a command line and with the link, by whichever cable or radio those are reached. It takes nothing
/// of the arena while no app has anything there.
pub struct Desks {
    arena: &'static Arena,
    /// For the command line, as its `AppCommands`.
    pub terminal: Place<Shared<TerminalDesk>>,
    /// For the link, which opens a session by `ActorWay::App` for each that comes here.
    pub session: Place<Shared<SessionDesk>>,
}

impl Desks {
    pub const fn new(arena: &'static Arena) -> Self {
        Self { arena, terminal: Place::new(), session: Place::new() }
    }

    /// `is_known` is the `knows` of the shell of the firmware.
    pub const fn terminal(
        &'static self,
        is_known: fn(&str) -> bool,
        allowed: Allowed,
    ) -> AppTerminal<'static, Shared<TerminalDesk>, impl Fn() -> Option<Shared<TerminalDesk>>> {
        AppTerminal::new(&self.terminal, || Shared::new(self.arena, TerminalDesk::new), is_known, allowed)
    }

    pub const fn session(
        &'static self,
        allowed: Allowed,
    ) -> AppSession<'static, Shared<SessionDesk>, impl Fn() -> Option<Shared<SessionDesk>>> {
        AppSession::new(&self.session, || Shared::new(self.arena, SessionDesk::new), allowed)
    }

    /// For an app that a program opens to lead it. Both get one of it.
    pub fn leader(&self) -> Option<Shared<LeadDesk>> {
        Shared::new(self.arena, LeadDesk::new)
    }
}

impl<C: CommandLine + 'static> AppCableRole<C> {
    pub const fn new(
        users: &'static Users,
        arena: &'static Arena,
        disk: &'static DiskRole,
        card: &'static CardRole,
        name: Option<&'static str>,
        command_line: C,
    ) -> Self {
        Self { parts: Parts { users, arena, disk, card, name, work: RefCell::new(None) }, command_line }
    }

    /// The cable for an app, from when it opens until this is dropped, which ends all that it did.
    pub const fn open<'a>(&'static self, name: &'a str, home: Home<'a>, allowed: Allowed) -> AppCable<CableOfApp<'a>> {
        let parts = &self.parts;
        let disk = parts.disk.port(parts.users);
        AppCable::new(CableOfApp { role: self, parts, name, home, claim: None, work: None, disk }, allowed)
    }
}

impl<C: CommandLine> Role for AppCableRole<C> {
    fn play<'s>(&'s self, mut stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        let Some(work) = self.parts.work.borrow().clone() else {
            // It was given back since the owner looked, and he hears of that next.
            return Placed::new(arena, pending);
        };
        // Each has a size of its own, and only one of them is there.
        match &work.kind {
            Kind::Controls(_) => Placed::new(arena, || async move {
                let Work { kind: Kind::Controls(identity), desk } = &*work else { return };
                let users = stage.users;
                usb::keyboard(&mut stage, identity, async |mut keys: usb::Keyboard<'_>| {
                    select(users.recalled(), desk.serve_keyboard(&mut keys)).await;
                    select(keys.let_go(), Timer::after(LAST_WORDS)).await;
                })
                .await;
            }),
            Kind::Ports { is_two: false } => Placed::new(arena, || async move {
                let users = stage.users;
                usb::serial(&mut stage, self.parts.name, async |[mut first, second]: [usb::Serial<'_>; 2]| {
                    let console = usb::beside(users, &mut first, async |port: &mut usb::Serial<'_>, guest: &_| {
                        self.command_line.session(port, guest).await;
                    });
                    select(console, work.desk.serve_ports(&mut [second])).await;
                })
                .await;
            }),
            Kind::Ports { is_two: true } => Placed::new(arena, || async move {
                let users = stage.users;
                usb::serial(&mut stage, self.parts.name, async |mut ports: [usb::Serial<'_>; 2]| {
                    select(users.recalled(), work.desk.serve_ports(&mut ports)).await;
                })
                .await;
            }),
            Kind::Own(_) => Placed::new(arena, || async move {
                let Work { kind: Kind::Own(shape), desk } = &*work else { return };
                let users = stage.users;
                usb::own(&mut stage, shape, desk, users.recalled()).await;
            }),
            Kind::Card(_) => Placed::new(arena, || async move {
                let Kind::Card(identity) = &work.kind else { return };
                card_reader::read(&mut stage, identity, self.parts.card.cards()).await;
            }),
        }
    }
}

impl CableOfApp<'_> {
    /// The person chose this file for the app.
    pub fn choose(&mut self, file: &Line) {
        self.home.choose(file);
    }

    /// Straight into the arena, because the stack has no room to spare for it. Whoever has all of that gives it back some
    /// day, as somebody at the cable does.
    fn work(&self, role: &AppRole<'_>) -> Result<Shared<Work>, Refusal> {
        const FULL: Refusal = Refusal::InUse(By::Other);
        let arena = self.parts.arena;
        let kind = match *role {
            AppRole::Controls(identity) => Kind::Controls(identity.unwrap_or_default()),
            AppRole::Ports { is_two } => Kind::Ports { is_two },
            AppRole::Card(identity, _) => Kind::Card(identity.unwrap_or(KNOWN_READER)),
            AppRole::Own(class) => {
                let mut shape = Shared::new(arena, Shape::new).ok_or(FULL)?;
                shape.alone().and_then(|shape| shape.take(class)).ok_or(Refusal::NotPossible)?;
                Kind::Own(shape)
            }
        };
        Shared::new(arena, || Work { kind, desk: Desk::new() }).ok_or(FULL)
    }
}

impl Cable for CableOfApp<'_> {
    fn image<'n>(&self, name: &str, is_read_only: bool, whole: &'n mut Line) -> Result<Path<'n>, Trouble> {
        self.home.image(name, is_read_only, whole)
    }

    fn begin(&mut self, role: AppRole<'_>, takes_over: bool) -> Result<(), Refusal> {
        let work = self.work(&role)?;
        let by = if takes_over { For::Person } else { For::Program };
        let claim = self.parts.users.claim(self.name, by, self.role).map_err(|_| Refusal::InUse(By::Other))?;
        self.claim = Some(claim);
        *self.parts.work.borrow_mut() = Some(work.clone());
        self.work = Some(work);
        Ok(())
    }

    fn lend(&mut self, image: &Image<'_>, takes_over: bool) -> Result<(), Refusal> {
        self.disk.begin(image, takes_over).map_err(|_| Refusal::InUse(By::Other))
    }

    fn end(&mut self) {
        self.disk.rest();
        if self.claim.take().is_some() {
            *self.parts.work.borrow_mut() = None;
        }
        self.work = None;
    }

    fn user(&self) -> Option<User> {
        self.parts.users.look().user
    }

    fn state(&self) -> State {
        self.claim.as_ref().map_or(State::Lost, Claim::state)
    }

    fn poll_state(&mut self, cx: &mut Context<'_>, known: State) -> Poll<State> {
        self.claim.as_ref().map_or(Poll::Pending, |claim| claim.poll_state(cx, Some(known)))
    }

    fn desk(&self) -> Option<&Desk> {
        self.work.as_ref().map(|work| &work.desk)
    }

    fn poll_disk(&mut self, cx: &mut Context<'_>, known: Option<disk::State>) -> Poll<disk::State> {
        self.disk.poll_state(cx, known)
    }

    fn cards(&self) -> &Cards {
        self.parts.card.cards()
    }
}

/// Something in the arena that several have, until the last of them lets go. All of them are on one executor.
pub struct Shared<T>(NonNull<Counted<T>>);

struct Counted<T> {
    count: Cell<usize>,
    value: T,
    block: Block<'static>,
}

impl<T> Shared<T> {
    /// None when there is no room for it. It is inline so that the value is made where it stays, and not on the stack.
    #[inline(always)]
    fn new(arena: &'static Arena, make: impl FnOnce() -> T) -> Option<Self> {
        let block = arena.block(Layout::new::<Counted<T>>())?;
        let place = block.start().cast::<Counted<T>>();
        // SAFETY: the block is as large as this and lies as it has to, and is nobody else's.
        unsafe { place.write(Counted { count: Cell::new(1), value: make(), block }) };
        Some(Self(place))
    }

    fn counted(&self) -> &Counted<T> {
        // SAFETY: `new` wrote it there, and it stays until the last of these is dropped. Only `alone` gives it to change.
        unsafe { self.0.as_ref() }
    }

    /// To change, for as long as nobody else has it.
    fn alone(&mut self) -> Option<&mut T> {
        let is_alone = self.counted().count.get() == 1;
        // SAFETY: this is the only one, and it is borrowed for as long as the value is.
        if is_alone { Some(unsafe { &mut self.0.as_mut().value }) } else { None }
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        let count = &self.counted().count;
        count.set(count.get() + 1);
        Self(self.0)
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.counted().value
    }
}

impl<T> Drop for Shared<T> {
    fn drop(&mut self) {
        let left = self.counted().count.get() - 1;
        self.counted().count.set(left);
        if left == 0 {
            // SAFETY: this was the last one, so nobody looks at any of it again. Its memory is given back after the value is
            // dropped, by the block, which is out of it by then.
            unsafe {
                (&raw mut (*self.0.as_ptr()).value).drop_in_place();
                drop((&raw const (*self.0.as_ptr()).block).read());
            }
        }
    }
}
