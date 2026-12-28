// SPDX-License-Identifier: GPL-3.0-only

use core::mem;

use oxiflipper_bluetooth::Address;
use oxiflipper_design::Text;
use oxiflipper_hid::{BluetoothIdentity, Buttons, Keyboard, Lamps, Mouse, Name, Report, Slots, UsbIdentity};
use oxiflipper_ports::{
    Me, NotReady,
    computer::{Asker, Down, Identity, LEAVES_AFTER, LETS_GO_AFTER, Link, Role, State, Way},
};

use crate::{Owner, Standing, Ways, What};

/// How long a script's keyboard stays after it, in milliseconds. See [`rest`](oxiflipper_ports::Keyboard::rest).
const SCRIPT_LEAVES_AFTER: u64 = 1000;
/// How long until a remote without a computer looks for another way, in milliseconds. Nobody says when there is one.
const LOOKS_AGAIN: u64 = 500;

/// Who wants the keyboard, what it is, and what goes out. Nothing here waits, and all times are in milliseconds.
pub(crate) struct Desk {
    address: Address,
    name: Name<19>,
    badusb: UsbIdentity,
    script: Option<Script>,
    remote: Option<Remote>,
    /// For whom which way is taken.
    on: Option<(Owner, What)>,
    /// Another number with each change of that.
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

struct Script {
    me: Me,
    what: What,
    takes_over: bool,
    /// Since when nobody types.
    rested: Option<u64>,
    /// Another took its way. It does not get it back by itself.
    is_lost: bool,
}

struct Remote {
    role: Role,
    cable: What,
    bluetooth: What,
    /// The person opened it, and it did not try yet.
    takes_over: bool,
    rested: Option<u64>,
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
            badusb: UsbIdentity::default(),
            script: None,
            remote: None,
            on: None,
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

    pub fn begin(&mut self, ways: &mut impl Ways, me: &Me, takes_over: bool, now: u64) -> Result<(), NotReady> {
        self.settle(ways, now);
        let has_remote = self.owner() == Some(Owner::Remote) && self.remote.as_ref().is_some_and(Remote::is_used);
        if has_remote && !takes_over {
            return Err(NotReady::InUse(Text::of(Owner::Remote.name())));
        }
        (self.is_asked, self.is_loss_unheard) = (false, false);
        match &mut self.script {
            Some(script) if script.me == *me && !script.is_lost => script.rested = None,
            _ => {
                let what = self.script_is(me);
                self.script = Some(Script { me: *me, what, takes_over, rested: None, is_lost: false });
            }
        }
        let Some(refusal) = self.choose(ways, now) else { return Ok(()) };
        // The remote that it wanted to push aside goes on.
        self.looks_again_at = now;
        self.choose(ways, now);
        Err(refusal)
    }

    pub fn rest_script(&mut self, ways: &mut impl Ways, now: u64) {
        self.is_asked = false;
        if let Some(script) = &mut self.script {
            script.rested = Some(now);
        }
        self.settle(ways, now);
    }

    pub fn join(&mut self, ways: &mut impl Ways, role: &Role, by: Asker, now: u64) {
        self.settle(ways, now);
        let is_same = |remote: &Remote| {
            let way = role.way.or(remote.role.way);
            Role { way, ..*role } == remote.role
        };
        match &mut self.remote {
            Some(remote) if is_same(remote) => remote.rested = None,
            _ => {
                let cable = match role.identity {
                    Identity::Common => UsbIdentity::default(),
                    Identity::BadUsb => self.badusb,
                };
                let bluetooth = BluetoothIdentity::of_remote(self.address, self.name.as_str(), role.name).profile();
                self.remote = Some(Remote {
                    role: *role,
                    cable: What::Cable(cable),
                    bluetooth: What::Bluetooth(bluetooth),
                    takes_over: false,
                    rested: None,
                });
            }
        }
        let has_way = self.owner() == Some(Owner::Remote) && self.wish(ways) == self.on;
        if let Some(remote) = self.remote.as_mut().filter(|_| !has_way) {
            remote.takes_over = by == Asker::Person;
            self.looks_again_at = now;
        }
        self.settle(ways, now);
    }

    pub fn rest_remote(&mut self, ways: &mut impl Ways, now: u64) {
        if let Some(remote) = &mut self.remote {
            remote.rested = Some(now);
        }
        self.settle(ways, now);
    }

    /// Does what is due. Says whether anything is different after it.
    pub fn settle(&mut self, ways: &mut impl Ways, now: u64) -> bool {
        let look = |desk: &Self| {
            let (script, remote) = (desk.script.is_some(), desk.remote.is_some());
            (desk.turn, desk.standing, desk.is_resting, desk.lets_go, script, remote)
        };
        let before = look(self);
        self.script.take_if(|script| script.leaves_at().is_some_and(|at| now >= at));
        self.remote.take_if(|remote| remote.leaves_at().is_some_and(|at| now >= at));
        if self.lets_go_at().is_some_and(|at| now >= at) {
            self.lets_go = self.next_up().is_some();
        }
        self.look_after(ways, now);
        self.choose(ways, now);
        look(self) != before
    }

    /// When to settle again although nobody asks for it.
    pub fn deadline(&self, now: u64) -> Option<u64> {
        let script = self.script.as_ref().and_then(Script::leaves_at);
        let remote = self.remote.as_ref().and_then(Remote::leaves_at);
        let ups = self.lets_go_at().filter(|_| !self.lets_go && self.next_up().is_some());
        let look = self.remote.as_ref().filter(|remote| remote.is_used()).and_then(|remote| match &self.on {
            None => Some(self.looks_again_at),
            Some((Owner::Remote, What::Bluetooth(_))) if remote.role.way.is_none() && self.here.is_none() => {
                Some(now + LOOKS_AGAIN)
            }
            Some(_) => None,
        });
        [script, remote, ups, look].into_iter().flatten().min()
    }

    fn look_after(&mut self, ways: &mut impl Ways, now: u64) {
        let Some(owner) = self.owner() else { return };
        self.standing = ways.standing();
        if self.standing != Standing::Lost {
            return;
        }
        if owner == Owner::Script
            && let Some(script) = &mut self.script
        {
            script.is_lost = true;
        }
        self.turn_to(None, ways);
        self.looks_again_at = now + LOOKS_AGAIN;
    }

    /// Takes the way of whoever comes first. Says why a script did not get it, and forgets that script.
    fn choose(&mut self, ways: &mut impl Ways, now: u64) -> Option<NotReady> {
        let mut refusal = None;
        let wish = self.wish(ways);
        let is_early = self.on.is_none() && matches!(wish, Some((Owner::Remote, _))) && now < self.looks_again_at;
        if wish != self.on && !is_early {
            refusal = self.turn_to(wish, ways);
            self.looks_again_at = now + LOOKS_AGAIN;
        }
        // What only rests goes when it has nothing to stay on.
        let owner = self.owner();
        self.script.take_if(|script| !script.is_used() && owner != Some(Owner::Script));
        self.remote.take_if(|remote| !remote.is_used() && owner != Some(Owner::Remote));

        let is_resting = match owner {
            None => false,
            Some(Owner::Script) => self.script.as_ref().is_some_and(|script| !script.is_used()),
            Some(Owner::Remote) => self.remote.as_ref().is_some_and(|remote| !remote.is_used()),
        };
        if is_resting != self.is_resting {
            self.is_resting = is_resting;
            ways.rests(is_resting);
        }
        refusal
    }

    fn turn_to(&mut self, wish: Option<(Owner, What)>, ways: &mut impl Ways) -> Option<NotReady> {
        if self.on.take().is_some() {
            ways.give_back();
        }
        self.turn = self.turn.wrapping_add(1);
        self.forget_the_computer();
        (self.standing, self.is_resting) = (Standing::Waits, false);
        let (owner, what) = wish?;
        let takes_over = match owner {
            Owner::Script => self.script.as_ref().is_some_and(|script| script.takes_over),
            Owner::Remote => self.remote.as_mut().is_some_and(|remote| mem::take(&mut remote.takes_over)),
        };
        let mut taken = ways.take(owner, &what, takes_over);
        if taken.is_ok() {
            self.standing = ways.standing();
            if owner == Owner::Script && self.standing == Standing::Broken {
                ways.give_back();
                self.standing = Standing::Waits;
                taken = Err(NotReady::Failed);
            }
        }
        match (taken, owner) {
            (Ok(()), _) => {
                self.on = wish;
                None
            }
            (Err(_), Owner::Remote) => None,
            (Err(why), Owner::Script) => {
                self.script = None;
                Some(why)
            }
        }
    }

    fn wish(&self, ways: &impl Ways) -> Option<(Owner, What)> {
        if let Some(script) = self.script.as_ref().filter(|script| script.is_used() && !script.is_lost) {
            return Some((Owner::Script, script.what));
        }
        if let Some(remote) = self.remote.as_ref().filter(|remote| remote.is_used()) {
            let what = match self.way_of(remote, ways) {
                Way::Cable => remote.cable,
                Way::Bluetooth => remote.bluetooth,
            };
            return Some((Owner::Remote, what));
        }
        self.on.filter(|(owner, _)| match owner {
            Owner::Script => self.script.is_some(),
            Owner::Remote => self.remote.is_some(),
        })
    }

    /// An open way does not become another one while there is somebody on it.
    fn way_of(&self, remote: &Remote, ways: &impl Ways) -> Way {
        let has = match self.on {
            Some((Owner::Remote, what)) => Some(what.way()),
            _ => None,
        };
        remote.role.way.unwrap_or(match has {
            Some(Way::Bluetooth) if self.here.is_some() => Way::Bluetooth,
            Some(Way::Cable) if self.standing != Standing::NoCable => Way::Cable,
            _ if ways.has_free_computer() => Way::Cable,
            _ => Way::Bluetooth,
        })
    }

    fn script_is(&self, me: &Me) -> What {
        match *me {
            Me::Cable(identity) => What::Cable(identity),
            Me::Bluetooth { address, name, pairing, remembers } => {
                let mut profile = BluetoothIdentity::of(self.address, self.name.as_str(), address, name).profile();
                (profile.pairing, profile.keeps_devices) = (pairing, remembers);
                What::Bluetooth(profile)
            }
        }
    }

    fn owner(&self) -> Option<Owner> {
        self.on.as_ref().map(|(owner, _)| *owner)
    }

    fn lets_go_at(&self) -> Option<u64> {
        match self.owner()? {
            Owner::Script => self.script.as_ref()?.rested,
            Owner::Remote => Some(self.remote.as_ref()?.rested? + u64::from(LETS_GO_AFTER)),
        }
    }

    pub const fn turn(&self) -> u32 {
        self.turn
    }

    pub const fn standing(&self) -> Standing {
        self.standing
    }

    pub fn what(&self) -> Option<What> {
        self.on.as_ref().map(|(_, what)| *what)
    }

    pub fn script_is_called(&self) -> Name<19> {
        match self.script {
            Some(Script { what: What::Bluetooth(profile), .. }) => profile.name,
            _ => BluetoothIdentity::of(self.address, self.name.as_str(), None, Name::EMPTY).name,
        }
    }

    pub fn remote_is_called(&self, name: &str) -> Name<19> {
        BluetoothIdentity::of_remote(self.address, self.name.as_str(), Name::new(name)).name
    }

    pub fn state(&self, ways: &impl Ways) -> Option<State> {
        let link = match &self.on {
            Some((Owner::Script, _)) => Link::InUse,
            Some((Owner::Remote, _)) if self.standing == Standing::Broken => Link::NoRadio,
            Some((Owner::Remote, what)) if self.here.is_some() => Link::Here(what.way()),
            Some((Owner::Remote, _)) if self.sleep != Sleep::Awake && self.standing != Standing::NoCable => {
                Link::Asleep
            }
            Some((Owner::Remote, what)) => Link::Waits(what.way()),
            None if self.remote.is_some() => Link::InUse,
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

impl Script {
    const fn is_used(&self) -> bool {
        self.rested.is_none()
    }

    fn leaves_at(&self) -> Option<u64> {
        Some(self.rested? + SCRIPT_LEAVES_AFTER)
    }
}

impl Remote {
    const fn is_used(&self) -> bool {
        self.rested.is_none()
    }

    fn leaves_at(&self) -> Option<u64> {
        Some(self.rested? + u64::from(LEAVES_AFTER))
    }
}
