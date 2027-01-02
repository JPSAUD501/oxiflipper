// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::{Address, Profile};
use oxiflipper_design::Text;
use oxiflipper_hid::{BluetoothIdentity, Buttons, Keyboard, Lamps, Mouse, Name, Report, Slots, UsbIdentity};
use oxiflipper_ports::{
    Me, NotReady,
    computer::{Asker, Down, Identity, LEAVES_AFTER, LETS_GO_AFTER, Link, Role, State, Way},
};

use crate::{Owner, Standing, Ways};

/// How long until a remote without a computer looks for another way, in milliseconds. Nobody says when there is one.
const LOOKS_AGAIN: u64 = 500;
/// How long the keyboard of a script stays after it, in milliseconds. See [`rest`](oxiflipper_ports::Keyboard::rest).
const SCRIPT_LEAVES_AFTER: u32 = 1000;
/// When what rests lets go of what is down, and when it leaves, for each [`Owner`].
const RESTS: [[u32; 2]; 2] = [[0, SCRIPT_LEAVES_AFTER], [LETS_GO_AFTER, LEAVES_AFTER]];

/// Who wants the keyboard, what it is, and what goes out. Nothing here waits, and all times are in milliseconds.
pub(crate) struct Desk {
    address: Address,
    name: Name<19>,
    badusb: UsbIdentity,
    /// One for each [`Owner`].
    guests: [Option<Guest>; 2],
    /// What each of them asked for last.
    script: Me,
    remote: Role,
    /// Who the computer sees on the cable since it was taken last.
    identity: UsbIdentity,
    /// For whom which way is taken.
    on: Option<(Owner, Way)>,
    /// What is on is not what its guest wants to be.
    is_another: bool,
    /// Another number with each change of what is on.
    turn: u32,
    standing: Standing,
    is_resting: bool,
    looks_again_at: u64,
    /// Since when a computer listens.
    here: Option<u64>,
    sleep: Sleep,
    /// When the last one came, because two never came at the same time.
    came: u64,
    lamps: Option<Lamps>,
    place: Option<Place>,
    /// The script waits until the report in the place is out.
    is_asked: bool,
    /// The computer went away, and the script did not hear it yet.
    is_loss_unheard: bool,
    /// What the computer knows, together with what is in the place.
    down: Down,
    lets_go: bool,
}

/// Of a computer that listened before.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sleep {
    Awake,
    Sleeps,
    /// Somebody wants it to wake up, and its wire does not know yet.
    HasToWake,
}

/// Somebody who wants the keyboard.
#[derive(Clone, Copy)]
struct Guest {
    /// Also from somebody else. A remote only tries that once, when the person opens it.
    takes_over: bool,
    /// Since when nobody uses it.
    rested: Option<u64>,
    /// Another took the way of this script. It does not get it back by itself.
    is_lost: bool,
}

/// The one report that is on its way to the wire. It is there until the wire took it, or until another computer came.
struct Place {
    turn: u32,
    report: Report,
    is_taken: bool,
}

impl Desk {
    pub fn new(address: Address, name: Name<19>) -> Self {
        Self {
            address,
            name,
            badusb: UsbIdentity::COMMON,
            guests: [None; 2],
            script: Me::Cable(UsbIdentity::COMMON),
            remote: Role { way: None, name: Name::EMPTY, identity: Identity::Common },
            identity: UsbIdentity::COMMON,
            on: None,
            is_another: false,
            turn: 0,
            standing: Standing::Waits,
            is_resting: false,
            looks_again_at: 0,
            here: None,
            sleep: Sleep::Awake,
            came: 0,
            lamps: None,
            place: None,
            is_asked: false,
            is_loss_unheard: false,
            down: Down::default(),
            lets_go: false,
        }
    }

    pub fn set_name(&mut self, name: Name<19>) {
        self.name = name;
    }

    pub fn set_badusb(&mut self, identity: UsbIdentity) {
        self.badusb = identity;
    }

    pub fn begin(&mut self, ways: &mut dyn Ways, me: &Me, takes_over: bool, now: u64) -> Result<(), NotReady> {
        self.settle(ways, now);
        if self.owner() == Some(Owner::Remote) && self.is_used(Owner::Remote) && !takes_over {
            return Err(NotReady::InUse(Text::of(Owner::Remote.name())));
        }
        (self.is_asked, self.is_loss_unheard) = (false, false);
        match &mut self.guests[Owner::Script as usize] {
            Some(script) if !script.is_lost && self.script == *me => script.rested = None,
            script => {
                *script = Some(Guest { takes_over, rested: None, is_lost: false });
                self.script = *me;
                self.is_another |= self.owner() == Some(Owner::Script);
            }
        }
        let Some(refusal) = self.choose(ways, now) else { return Ok(()) };
        // The remote that it wanted to push aside goes on.
        self.looks_again_at = now;
        self.choose(ways, now);
        Err(refusal)
    }

    pub fn join(&mut self, ways: &mut dyn Ways, role: &Role, by: Asker, now: u64) {
        self.settle(ways, now);
        let way = role.way.or(self.remote.way);
        match &mut self.guests[Owner::Remote as usize] {
            Some(remote) if self.remote == (Role { way, ..*role }) => remote.rested = None,
            remote => {
                *remote = Some(Guest { takes_over: false, rested: None, is_lost: false });
                let has_another_name = self.remote.name != role.name;
                self.remote = *role;
                self.is_another |= match self.on {
                    Some((Owner::Remote, Way::Cable)) => self.identity != self.identity_of_remote(),
                    Some((Owner::Remote, Way::Bluetooth)) => has_another_name,
                    _ => false,
                };
            }
        }
        let has_way = self.owner() == Some(Owner::Remote) && self.wish(ways) == self.on && !self.is_another;
        if let Some(remote) = self.guests[Owner::Remote as usize].as_mut().filter(|_| !has_way) {
            remote.takes_over = by == Asker::Person;
            self.looks_again_at = now;
        }
        self.settle(ways, now);
    }

    const fn identity_of_remote(&self) -> UsbIdentity {
        match self.remote.identity {
            Identity::Common => UsbIdentity::COMMON,
            Identity::BadUsb => self.badusb,
        }
    }

    pub fn rest(&mut self, ways: &mut dyn Ways, owner: Owner, now: u64) {
        if owner == Owner::Script {
            self.is_asked = false;
        }
        if let Some(guest) = &mut self.guests[owner as usize] {
            guest.rested = Some(now);
        }
        self.settle(ways, now);
    }

    /// Does what is due. Says whether anything is different after it.
    pub fn settle(&mut self, ways: &mut dyn Ways, now: u64) -> bool {
        let before = self.looks();
        for owner in Owner::ALL {
            if self.rests_until(owner, 1).is_some_and(|at| now >= at) {
                self.guests[owner as usize] = None;
            }
        }
        if self.lets_go_at().is_some_and(|at| now >= at) {
            self.lets_go = self.next_up().is_some();
        }
        self.look_after(ways, now);
        self.choose(ways, now);
        self.looks() != before
    }

    fn looks(&self) -> (u32, Standing, [bool; 4]) {
        let [script, remote] = self.guests.each_ref().map(Option::is_some);
        (self.turn, self.standing, [self.is_resting, self.lets_go, script, remote])
    }

    /// When to settle again although nobody asks for it.
    pub fn deadline(&self, now: u64) -> Option<u64> {
        let ups = self.lets_go_at().filter(|_| !self.lets_go && self.next_up().is_some());
        let look = match self.on {
            _ if !self.is_used(Owner::Remote) => None,
            None => Some(self.looks_again_at),
            Some((Owner::Remote, Way::Bluetooth)) if self.remote.way.is_none() && self.here.is_none() => {
                Some(now + LOOKS_AGAIN)
            }
            Some(_) => None,
        };
        let [script, remote] = Owner::ALL.map(|owner| self.rests_until(owner, 1));
        [script, remote, ups, look].into_iter().flatten().min()
    }

    fn look_after(&mut self, ways: &mut dyn Ways, now: u64) {
        let Some(owner) = self.owner() else { return };
        self.standing = ways.standing();
        if self.standing != Standing::Lost {
            return;
        }
        if owner == Owner::Script
            && let Some(script) = &mut self.guests[owner as usize]
        {
            script.is_lost = true;
        }
        self.turn_to(None, ways);
        self.looks_again_at = now + LOOKS_AGAIN;
    }

    /// Takes the way of whoever comes first. Says why a script did not get it, and forgets that script.
    fn choose(&mut self, ways: &mut dyn Ways, now: u64) -> Option<NotReady> {
        let mut refusal = None;
        let wish = self.wish(ways);
        let is_early = self.on.is_none() && matches!(wish, Some((Owner::Remote, _))) && now < self.looks_again_at;
        if (wish != self.on || self.is_another) && !is_early {
            refusal = self.turn_to(wish, ways);
            self.looks_again_at = now + LOOKS_AGAIN;
        }
        // What only rests goes when it has nothing to stay on.
        let on = self.owner();
        for owner in Owner::ALL {
            if on != Some(owner) && !self.is_used(owner) {
                self.guests[owner as usize] = None;
            }
        }
        let is_resting = on.is_some_and(|owner| self.guest(owner).is_some() && !self.is_used(owner));
        if is_resting != self.is_resting {
            self.is_resting = is_resting;
            ways.rests(is_resting);
        }
        refusal
    }

    fn turn_to(&mut self, wish: Option<(Owner, Way)>, ways: &mut dyn Ways) -> Option<NotReady> {
        if self.on.take().is_some() {
            ways.give_back();
        }
        self.turn = self.turn.wrapping_add(1);
        self.forget_the_computer();
        (self.standing, self.is_resting, self.is_another) = (Standing::Waits, false, false);
        let (owner, way) = wish?;
        let guest = self.guests[owner as usize].as_mut()?;
        let takes_over = guest.takes_over;
        guest.takes_over &= owner == Owner::Script;
        let (flipper, name) = (self.address, self.name.as_str());
        let mut profile = BluetoothIdentity::of_remote(flipper, name, self.remote.name).profile();
        match self.script {
            _ if owner == Owner::Remote => self.identity = self.identity_of_remote(),
            Me::Cable(identity) => self.identity = identity,
            Me::Bluetooth { address, name: chosen, pairing, remembers } => {
                let BluetoothIdentity { address, name } = BluetoothIdentity::of(flipper, name, address, chosen);
                profile = Profile { address, name, pairing, keeps_devices: remembers, ..profile };
            }
        }
        let profile = Some(&profile).filter(|_| way == Way::Bluetooth);
        let mut taken = ways.take(owner, profile, takes_over);
        if taken.is_ok() {
            self.standing = ways.standing();
            if owner == Owner::Script && self.standing == Standing::Broken {
                ways.give_back();
                self.standing = Standing::Waits;
                taken = Err(NotReady::Failed);
            }
        }
        match taken {
            Ok(()) => {
                self.on = wish;
                None
            }
            Err(_) if owner == Owner::Remote => None,
            Err(why) => {
                self.guests[owner as usize] = None;
                Some(why)
            }
        }
    }

    fn wish(&self, ways: &dyn Ways) -> Option<(Owner, Way)> {
        if let Some(Guest { rested: None, is_lost: false, .. }) = self.guest(Owner::Script) {
            let way = if let Me::Cable(_) = self.script { Way::Cable } else { Way::Bluetooth };
            return Some((Owner::Script, way));
        }
        if self.is_used(Owner::Remote) {
            return Some((Owner::Remote, self.remote.way.unwrap_or_else(|| self.open_way(ways))));
        }
        self.on.filter(|(owner, _)| self.guest(*owner).is_some())
    }

    /// An open way does not become another one while there is somebody on it.
    fn open_way(&self, ways: &dyn Ways) -> Way {
        match self.on {
            Some((Owner::Remote, Way::Bluetooth)) if self.here.is_some() => Way::Bluetooth,
            Some((Owner::Remote, Way::Cable)) if self.standing != Standing::NoCable => Way::Cable,
            _ if ways.has_free_computer() => Way::Cable,
            _ => Way::Bluetooth,
        }
    }

    fn guest(&self, owner: Owner) -> Option<&Guest> {
        self.guests[owner as usize].as_ref()
    }

    /// Somebody is there, and does not rest.
    fn is_used(&self, owner: Owner) -> bool {
        self.guest(owner).is_some_and(|guest| guest.rested.is_none())
    }

    fn owner(&self) -> Option<Owner> {
        self.on.map(|(owner, _)| owner)
    }

    fn rests_until(&self, owner: Owner, which: usize) -> Option<u64> {
        Some(self.guest(owner)?.rested? + u64::from(RESTS[owner as usize][which]))
    }

    fn lets_go_at(&self) -> Option<u64> {
        self.rests_until(self.owner()?, 0)
    }

    pub const fn turn(&self) -> u32 {
        self.turn
    }

    pub const fn standing(&self) -> Standing {
        self.standing
    }

    pub fn way(&self) -> Option<Way> {
        self.on.map(|(_, way)| way)
    }

    /// Who the computer sees on the cable, while the keyboard is there.
    pub fn identity(&self) -> Option<&UsbIdentity> {
        Some(&self.identity).filter(|_| self.way() == Some(Way::Cable))
    }

    pub fn script_is_called(&self) -> Name<19> {
        let name = match self.script {
            Me::Bluetooth { name, .. } if self.guest(Owner::Script).is_some() => name,
            _ => Name::EMPTY,
        };
        BluetoothIdentity::of(self.address, self.name.as_str(), None, name).name
    }

    pub fn remote_is_called(&self, name: &str) -> Name<19> {
        BluetoothIdentity::of_remote(self.address, self.name.as_str(), Name::new(name)).name
    }

    pub fn state(&self, ways: &dyn Ways) -> Option<State> {
        let link = match self.on {
            Some((Owner::Script, _)) => Link::InUse,
            Some((Owner::Remote, _)) if self.standing == Standing::Broken => Link::NoRadio,
            Some((Owner::Remote, way)) if self.here.is_some() => Link::Here(way),
            Some((Owner::Remote, _)) if self.sleep != Sleep::Awake && self.standing != Standing::NoCable => {
                Link::Asleep
            }
            Some((Owner::Remote, way)) => Link::Waits(way),
            None if self.guest(Owner::Remote).is_some() => Link::InUse,
            // Whoever joined now with an open way would hear the same.
            None if !ways.has_free_computer() && ways.is_radio_taken() => Link::InUse,
            None => return None,
        };
        let lamps = self.lamps.filter(|_| matches!(link, Link::Here(_))).unwrap_or_default();
        Some(State { link, lamps })
    }

    /// Since when the script has a computer, if that is not `known`.
    pub fn new_computer(&mut self, known: Option<u64>) -> Option<Option<u64>> {
        let here = self.here_for(Owner::Script);
        if here == known {
            return None;
        }
        self.is_loss_unheard = false;
        Some(here)
    }

    pub fn script_lamps(&self) -> Option<Lamps> {
        self.lamps.filter(|_| self.owner() == Some(Owner::Script))
    }

    pub fn here_for(&self, owner: Owner) -> Option<u64> {
        self.here.filter(|_| self.owner() == Some(owner))
    }

    pub fn remote_has_down(&self) -> Down {
        if self.owner() == Some(Owner::Remote) { self.down } else { Down::default() }
    }

    pub const fn is_asked(&self) -> bool {
        self.is_asked
    }

    /// None until the wire took the report. False when the computer went away before that.
    pub fn send_for_script(&mut self, report: &Report) -> Option<bool> {
        if self.is_loss_unheard || self.here_for(Owner::Script).is_none() {
            (self.is_asked, self.is_loss_unheard) = (false, false);
            return Some(false);
        }
        if self.is_asked && self.place.is_none() {
            self.is_asked = false;
            return Some(true);
        }
        self.is_asked = self.is_asked || self.put(*report);
        None
    }

    /// False when there is no room yet.
    pub fn put(&mut self, report: Report) -> bool {
        let has_room = self.place.is_none() && !self.lets_go;
        if has_room {
            self.place = Some(Place { turn: self.turn, report, is_taken: false });
            self.tell(report);
        }
        has_room
    }

    fn tell(&mut self, report: Report) {
        match report {
            Report::Keyboard(keyboard) => self.down.keyboard = keyboard,
            Report::Media(media) => self.down.media = media,
            Report::Mouse(mouse) => self.down.buttons = mouse.buttons,
        }
    }

    fn next_up(&self) -> Option<Report> {
        if self.down.keyboard != Keyboard::default() {
            Some(Report::Keyboard(Keyboard::default()))
        } else if !self.down.media.is_empty() {
            Some(Report::Media(Slots::default()))
        } else if self.down.buttons != Buttons::NONE {
            Some(Report::Mouse(Mouse::default()))
        } else {
            None
        }
    }

    /// What the wire of this turn has to send now. After its turn it still gets what was asked for before that.
    pub fn next(&mut self, turn: u32) -> Option<Report> {
        if self.lets_go
            && turn == self.turn
            && self.place.is_none()
            && let Some(report) = self.next_up()
        {
            self.tell(report);
            self.lets_go = self.next_up().is_some();
            self.place = Some(Place { turn, report, is_taken: true });
            return Some(report);
        }
        let place = self.place.as_mut().filter(|place| place.turn == turn && !place.is_taken)?;
        place.is_taken = true;
        Some(place.report)
    }

    pub fn sent(&mut self, turn: u32) {
        self.place.take_if(|place| place.turn == turn);
    }

    /// A computer listens, and nothing is down there.
    pub fn arrived(&mut self, turn: u32, now: u64) {
        if turn == self.turn {
            self.place = None;
            self.came = now.max(self.came + 1);
            (self.here, self.sleep) = (Some(self.came), Sleep::Awake);
        }
    }

    /// The computer does not listen any more. It may only sleep.
    pub fn sleeps(&mut self, turn: u32, is_asleep: bool) {
        if turn == self.turn {
            self.sleep = if is_asleep { Sleep::Sleeps } else { Sleep::Awake };
        }
    }

    pub fn wake(&mut self) {
        if self.sleep == Sleep::Sleeps {
            self.sleep = Sleep::HasToWake;
        }
    }

    /// Says it once each time that somebody asked.
    pub fn has_to_wake(&mut self, turn: u32) -> bool {
        let has_to = turn == self.turn && self.sleep == Sleep::HasToWake;
        if has_to {
            self.sleep = Sleep::Sleeps;
        }
        has_to
    }

    pub fn departed(&mut self, turn: u32) {
        if turn == self.turn {
            self.forget_the_computer();
        }
    }

    pub fn lit(&mut self, turn: u32, lamps: Lamps) {
        if turn == self.turn {
            self.lamps = Some(lamps);
        }
    }

    fn forget_the_computer(&mut self) {
        self.is_loss_unheard |= self.here.take().is_some();
        (self.lamps, self.down, self.lets_go) = (None, Down::default(), false);
        self.sleep = Sleep::Awake;
    }
}
