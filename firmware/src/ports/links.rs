// SPDX-License-Identifier: GPL-3.0-only

//! Everybody that the person let in, in one list: the programs, who paired by Bluetooth, and the computer at the cable.

use core::task::{Context, Poll};

use oxiflipper_bluetooth::Address;
use oxiflipper_design::Text;
use oxiflipper_ports::{Deed, LinkTrouble, LinkWay, Links, Peer, PeerKind, Permit, Stack, StackVersion, Which as Whom};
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

    /// Wakes once somebody is let in, comes, goes or is called something else.
    fn wait(&self, cx: &Context<'_>);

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

    /// Another number for another list, so nobody has to count what changes in it. FNV-1a, never 0.
    fn number(&self) -> u32 {
        let mut sum: u32 = 0x811c_9dc5;
        let mut add = |bytes: &[u8]| {
            for byte in bytes {
                sum = (sum ^ u32::from(*byte)).wrapping_mul(0x0100_0193);
            }
        };
        let stack = self.stack();
        add(&stack.found.map_or([0; 3], |found| [found.major, found.minor, found.patch]));
        add(&[stack.is_fit.into(), stack.found.is_some().into()]);
        for peer in (0..).map_while(|at| self.peer(at)) {
            add(&peer.id.to_le_bytes());
            add(&[peer.is_here.into()]);
            add(peer.name.as_str().as_bytes());
        }
        sum.max(1)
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
        self.roles.wait(cx);
        self.programs.wait(cx);
        let now = self.number();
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
    let Address([.., high, low]) = known.device.address;
    let (kind, name) = match known.book {
        Book::Phones => (PeerKind::Phone, Text::from_format(format_args!("Phone {high:02X}{low:02X}"))),
        // Whatever takes a keyboard.
        Book::Remote | Book::Scripts => {
            (PeerKind::Unknown, Text::from_format(format_args!("Bluetooth {high:02X}{low:02X}")))
        }
    };
    Peer { id: id_of_paired(known.number), name, kind, way: LinkWay::Bluetooth, is_here, seen: known.seen }
}

const fn version(Version { major, minor, patch }: Version, kind: Kind) -> StackVersion {
    let kind = match kind {
        Kind::Full => "full",
        Kind::Hci => "HCI",
        Kind::Light => "light",
        Kind::Beacon => "beacon",
        Kind::Basic => "basic",
        Kind::FullExtended => "full extended",
        Kind::HciExtended => "HCI extended",
        Kind::Other(_) => "other",
    };
    StackVersion { major, minor, patch, kind }
}
