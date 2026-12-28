// SPDX-License-Identifier: GPL-3.0-only

//! Everybody that the person let in, in one list: the programs, who paired by Bluetooth, and the computer at the cable.

use core::task::{Context, Poll};

use oxiflipper_bluetooth::Address;
use oxiflipper_design::Text;
use oxiflipper_ports::{
    Deed, Holder, LinkTrouble, LinkWay, Links, Peer, PeerKind, Permit, Stack, StackKind, StackVersion, Which as Whom,
};
use oxiflipper_second_core::{Book, Kind, Known, Stack as Found, Version};

use crate::{
    bluetooth::{Fault, State},
    platform::roles::{Roles, Which},
};

/// The programs that said who they are, and what they did. Who has their sessions keeps this.
///
/// The functions are those of [`Links`], for the programs alone. A [`Peer::id`] has at most 31 bits here.
pub trait Programs {
    fn program(&self, at: usize) -> Option<Peer>;

    /// A computer that was allowed until its cable comes out.
    fn at_the_cable(&self) -> Option<Peer>;

    /// How many times something here changed. Whoever asks is woken at the next one.
    fn changes(&self, cx: &Context<'_>) -> u32;

    fn ask_again(&self);

    fn poll_deed(&self, cx: &mut Context<'_>, of: Option<&str>, at: usize, show: &mut dyn FnMut(Deed)) -> Poll<usize>;

    fn poll_forget(&self, cx: &mut Context<'_>, which: Whom) -> Poll<Result<(), LinkTrouble>>;

    /// [`LinkTrouble::NotFound`] when no program has this name.
    fn poll_free(&self, cx: &mut Context<'_>, who: &str) -> Poll<Result<(), LinkTrouble>>;
}

pub struct Everybody<'a> {
    roles: &'a Roles,
    programs: &'a dyn Programs,
}

impl<'a> Everybody<'a> {
    pub const fn new(roles: &'a Roles, programs: &'a dyn Programs) -> Self {
        Self { roles, programs }
    }
}

/// Both give their own numbers, so the last bit says whose it is.
const fn id_of_program(id: u32) -> u32 {
    id << 1
}

const fn id_of_paired(number: u32) -> u32 {
    number << 1 | 1
}

impl Links for Everybody<'_> {
    fn stack(&self) -> Stack {
        let found = self.roles.bluetooth().found().and_then(|found| found.stack);
        let is_the_installer = matches!(self.roles.bluetooth().now(), State::Broken(Fault::InTheInstaller));
        Stack {
            found: found.map(|stack| version(stack.version, stack.kind)),
            needed: version(Found::OLDEST, Kind::Light),
            is_fit: !is_the_installer && found.is_some_and(|stack| stack.check().is_ok()),
        }
    }

    fn peer(&self, at: usize) -> Option<Peer> {
        let programs = (0..).map_while(|at| self.programs.program(at));
        let paired = (0..).map_while(|at| self.roles.paired(at)).map(|(known, is_here)| peer(&known, is_here));
        let cable = self.programs.at_the_cable();
        let of_program = |peer: Peer| Peer { id: id_of_program(peer.id), ..peer };
        programs.map(of_program).chain(paired).chain(cable.map(of_program)).nth(at)
    }

    fn poll_changed(&self, cx: &mut Context<'_>, seen: u32) -> Poll<u32> {
        // Both only go up, so the sum is another one when either is.
        let now = self.roles.changes(cx).wrapping_add(self.programs.changes(cx));
        if now == seen { Poll::Pending } else { Poll::Ready(now) }
    }

    fn ask_again(&self) {
        self.programs.ask_again();
    }

    fn poll_deed(&self, cx: &mut Context<'_>, of: Option<&str>, at: usize, show: &mut dyn FnMut(Deed)) -> Poll<usize> {
        self.programs.poll_deed(cx, of, at, show)
    }

    fn poll_forget(&self, cx: &mut Context<'_>, which: Whom, _: &dyn Permit) -> Poll<Result<(), LinkTrouble>> {
        match which {
            Whom::One(id) if id & 1 == 1 => self.roles.poll_forget(cx, Which::One(id >> 1)),
            Whom::One(id) => self.programs.poll_forget(cx, Whom::One(id >> 1)),
            Whom::All => {
                // The programs go first, because to forget them again does nothing.
                let programs = self.programs.poll_forget(cx, Whom::All);
                let Poll::Ready(programs) = programs else { return Poll::Pending };
                self.roles.poll_forget(cx, Which::All).map(|paired| programs.and(paired))
            }
        }
    }

    fn poll_free(&self, cx: &mut Context<'_>, who: &str, _: &dyn Permit) -> Poll<Result<(), LinkTrouble>> {
        if self.roles.free(who) { Poll::Ready(Ok(())) } else { self.programs.poll_free(cx, who) }
    }
}

fn peer(known: &Known, is_here: bool) -> Peer {
    let (kind, name) = name(known);
    Peer { id: id_of_paired(known.number), name, kind, way: LinkWay::Bluetooth, is_here, seen: known.seen }
}

/// What a person calls it, which has said no name.
pub fn name(known: &Known) -> (PeerKind, Holder) {
    let Address([.., high, low]) = known.device.address;
    match known.book {
        Book::Phones => (PeerKind::Phone, Text::from_format(format_args!("Phone {high:02X}{low:02X}"))),
        // Whatever takes a keyboard.
        Book::Remote | Book::Scripts => {
            (PeerKind::Unknown, Text::from_format(format_args!("Bluetooth {high:02X}{low:02X}")))
        }
    }
}

const fn version(Version { major, minor, patch }: Version, kind: Kind) -> StackVersion {
    let kind = match kind {
        Kind::Full => StackKind::Full,
        Kind::Hci => StackKind::Hci,
        Kind::Light => StackKind::Light,
        Kind::Beacon => StackKind::Beacon,
        Kind::Basic => StackKind::Basic,
        Kind::FullExtended => StackKind::FullExtended,
        Kind::HciExtended => StackKind::HciExtended,
        Kind::Other(_) => StackKind::Other,
    };
    StackVersion { major, minor, patch, kind }
}
