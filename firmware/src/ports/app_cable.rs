// SPDX-License-Identifier: GPL-3.0-only

//! The cable for the app that is open. What the app may do is decided before this, by the sandbox.

use core::{
    alloc::Layout,
    cell::{Cell, RefCell},
    future::pending,
    ops::Deref,
    ptr::NonNull,
    task::{Context, Poll},
};

use oxiflipper_app_cable::{
    AppCable, AppSession, AppTerminal, Cable, LeadDesk, Place, Role as AppRole, SessionDesk, TerminalDesk,
};
use oxiflipper_hid::UsbIdentity;
use oxiflipper_kit::{By, Refusal};
use oxiflipper_ports::disk::{self, Disk, Image};
use oxiflipper_usb::{By as For, Cards, Desk, KNOWN_READER, Lender, Shape, State, User};

use crate::{
    arena::{Arena, Block},
    placed::Placed,
    platform::cable::{Claim, CommandLine, Role, Stage, Users},
    ports::{
        card_reader::CardRole,
        disk::{DiskRole, Lends},
    },
};

mod part;

pub use part::Part;

/// What the device is at the cable for the app that is open. There is one, for as long as the device is on.
///
/// It takes nothing of the arena while no app is anything.
pub struct AppCableRole<P> {
    parts: Parts,
    player: P,
}

struct Parts {
    users: &'static Users,
    arena: &'static Arena,
    disk: Lends,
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
    ) -> AppTerminal<'static, Shared<TerminalDesk>, impl Fn() -> Option<Shared<TerminalDesk>>> {
        AppTerminal::new(&self.terminal, || Shared::new(self.arena, TerminalDesk::new), is_known)
    }

    pub const fn session(
        &'static self,
    ) -> AppSession<'static, Shared<SessionDesk>, impl Fn() -> Option<Shared<SessionDesk>>> {
        AppSession::new(&self.session, || Shared::new(self.arena, SessionDesk::new))
    }

    /// For an app that a program opens to lead it. Both get one of it.
    pub fn leader(&self) -> Option<Shared<LeadDesk>> {
        Shared::new(self.arena, LeadDesk::new)
    }
}

impl<P: Player + 'static> AppCableRole<P> {
    pub const fn new(
        users: &'static Users,
        arena: &'static Arena,
        disk: &'static DiskRole,
        card: &'static CardRole,
        name: Option<&'static str>,
        player: P,
    ) -> Self {
        Self { parts: Parts { users, arena, disk: disk.lends(), card, name, work: RefCell::new(None) }, player }
    }

    pub const fn for_apps(&'static self) -> ForApps {
        ForApps { role: self, parts: &self.parts }
    }
}

/// The cable for one app after the other. The role is made a `dyn` where it stays, as in [`Lends`].
#[derive(Clone, Copy)]
pub struct ForApps {
    role: &'static dyn Role,
    parts: &'static Parts,
}

impl ForApps {
    /// For an app from when it opens until this is dropped, which ends all that it did.
    pub const fn open(self, name: &str) -> AppCable<CableOfApp<'_>> {
        let Self { role, parts } = self;
        let disk = parts.disk.port(parts.users);
        AppCable::new(CableOfApp { role, parts, name, claim: None, work: None, disk })
    }
}

impl<P: Player> Role for AppCableRole<P> {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        match self.parts.work.borrow().clone() {
            Some(work) => Placed::new(arena, || self.player.play(Part { parts: &self.parts, work, stage })),
            // It was given back since the owner looked, and he hears of that next.
            None => Placed::new(arena, pending),
        }
    }
}

/// Whoever has the code for what an app is at the cable, and the command line for the first port of an app that has the
/// second.
pub trait Player: CommandLine + Sized {
    /// Is over when the part is, or when there is no code for it.
    async fn play(&self, part: Part<'_>) {
        part.play(self).await;
    }
}

impl CableOfApp<'_> {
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
