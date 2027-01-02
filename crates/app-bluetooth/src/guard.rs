// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};

use oxiflipper_hid::{BluetoothIdentity, Report};
use oxiflipper_kit::{
    Ban, Bluetooth, BluetoothProfile, BluetoothRole, By, Ending, Leaves, Missing, Nature, News, Part, Refusal, Right,
    Rights,
    bluetooth::{Beacon, Pairing, Profile, Size, serial},
};
use oxiflipper_ports::Silent;
use oxiflipper_second_core::{AppFolder, AppRole, AppUse, Joined, Joiner, Layout, Me};

use crate::{
    Link, PIECE, Radio,
    waiting::{Reports, Values},
};

/// The app that is open, and the device that it is on.
#[derive(Clone, Copy, Debug)]
pub struct Who<'a> {
    pub device: Me,
    /// Its folder in `apps_data`, by which its pairings are kept apart from those of others.
    pub folder: AppFolder,
    /// As the person reads it.
    pub name: &'a str,
    /// The rights that it says that it needs, and those that the person gave.
    pub named: Rights,
    pub given: Rights,
}

/// Bluetooth in the hands of the app that is open. There is one of it for each time that an app is.
pub struct AppBluetooth<'a, R: Radio> {
    radio: R,
    who: Who<'a>,
    has_key: bool,
    is_locked: bool,
    is: Option<AppRole>,
    /// The number of who is there, once the app heard of it.
    there: Option<u32>,
    beacon: Option<Beacon>,
    reports: Reports,
    is_reporting: bool,
    values: Values,
    written: Joiner,
    /// The channels where something was lost that the app did not hear of yet.
    lost: u16,
    /// That what it is ended, and that its beacon did.
    ended: [Option<Ended>; 2],
}

#[derive(Clone, Copy)]
enum Ended {
    How(Ending),
    /// There is nothing to do it with any more.
    Lost,
}

const ROLE: usize = 0;
const BEACON: usize = 1;

/// Something that the app hears. The bytes are in [`AppBluetooth::written`].
pub(crate) enum Told {
    News(News<'static>),
    Bytes(u8),
}

impl<'a, R: Radio> AppBluetooth<'a, R> {
    pub const fn new(radio: R, who: Who<'a>) -> Self {
        Self {
            radio,
            who,
            has_key: false,
            is_locked: false,
            is: None,
            there: None,
            beacon: None,
            reports: Reports::new(),
            is_reporting: false,
            values: Values::new(),
            written: Joiner::new(),
            lost: 0,
            ended: [None; 2],
        }
    }

    /// Before the app hears of anything: whether that is a key whose action `sends` on the picture.
    pub const fn set_key(&mut self, sends: bool) {
        self.has_key = sends;
    }

    pub fn set_locked(&mut self, is_locked: bool) {
        if is_locked && !self.is_locked {
            self.leave(Leaves::Lock);
        }
        self.is_locked = is_locked;
    }

    /// The person does something that ends what they have to watch. The news say that it ended.
    pub fn leave(&mut self, how: Leaves) {
        let ends = |nature: Nature| nature.ends_with(how);
        if self.is.is_some_and(|role| ends(nature_of(role))) {
            self.end_role();
            self.ended[ROLE] = Some(Ended::How(Ending::Stopped));
        }
        if self.beacon.is_some() && ends(Nature::Sends) {
            self.end_beacon();
            self.ended[BEACON] = Some(Ended::How(Ending::Stopped));
        }
    }

    /// Whether the device sends something that the person has to see and can end with Back.
    pub fn is_sending(&self) -> bool {
        self.beacon.is_some() || self.is == Some(AppRole::Controls)
    }

    /// [`Hardware::stop`](oxiflipper_kit::Hardware::stop) for [`Part::Bluetooth`] and [`Part::Beacon`]. No news comes of it.
    pub fn stop(&mut self, part: Part) {
        match part {
            Part::Bluetooth => {
                self.end_role();
                self.ended[ROLE] = None;
            }
            Part::Beacon => {
                self.end_beacon();
                self.ended[BEACON] = None;
            }
            _ => {}
        }
    }

    /// What the app hears next. While this is polled, what it sends goes out.
    pub fn poll_news(&mut self, cx: &mut Context<'_>) -> Poll<News<'_>> {
        self.next(cx).map(|told| self.news(told))
    }

    pub(crate) fn news(&self, told: Told) -> News<'_> {
        match told {
            Told::News(news) => news,
            Told::Bytes(channel) => News::Bytes(Part::Bluetooth, channel, self.written.whole()),
        }
    }

    pub(crate) fn next(&mut self, cx: &mut Context<'_>) -> Poll<Told> {
        if let Some(news) = self.what_ended() {
            return Poll::Ready(Told::News(news));
        }
        while self.is.is_some() {
            let link = self.radio.link();
            if let Some(told) = self.hear(cx, link) {
                return Poll::Ready(told);
            }
            if link != Link::Waits {
                self.send_what_waits(cx);
            }
            if self.radio.poll_link(cx, link).is_pending() {
                break;
            }
        }
        if self.beacon.is_some()
            && let Poll::Ready(Some(why)) = self.radio.poll_silent(cx, None)
        {
            self.end_beacon();
            self.ended[BEACON] = Some(match why {
                Silent::NoStack => Ended::Lost,
                Silent::CannotDoIt => Ended::How(Ending::Refused(Refusal::NotPossible)),
                Silent::InUse => Ended::How(Ending::Refused(Refusal::InUse(By::Other))),
            });
        }
        self.what_ended().map_or(Poll::Pending, |news| Poll::Ready(Told::News(news)))
    }

    fn what_ended(&mut self) -> Option<News<'static>> {
        let parts = [Part::Bluetooth, Part::Beacon];
        parts.into_iter().zip(&mut self.ended).find_map(|(part, ended)| {
            Some(match ended.take()? {
                Ended::How(how) => News::Ended(part, how),
                Ended::Lost => News::Lost(part, Refusal::NotPossible),
            })
        })
    }

    /// What came of the role. All that somebody wrote comes before that they left.
    fn hear(&mut self, cx: &mut Context<'_>, link: Link) -> Option<Told> {
        let over = match link {
            Link::Waits | Link::Nobody | Link::There(_) => None,
            Link::Taken => Some(Ended::How(Ending::Refused(Refusal::InUse(By::Other)))),
            Link::Impossible => Some(Ended::How(Ending::Refused(Refusal::NotPossible))),
            Link::NoStack => Some(Ended::Lost),
        };
        if over.is_some() {
            self.end_role();
            self.ended[ROLE] = over;
            return self.what_ended().map(Told::News);
        }
        let connected = |is_there| Told::News(News::Connected(Part::Bluetooth, is_there));
        let Some(there) = self.there else {
            let Link::There(number) = link else { return None };
            self.there = Some(number);
            return Some(connected(true));
        };
        let gone = |guard: &mut Self| {
            guard.there = None;
            guard.reports.clear();
            guard.is_reporting = false;
            Some(connected(false))
        };
        if matches!(link, Link::There(number) if number != there) {
            // What can be read by now is of the next one.
            return gone(self);
        }
        let mut piece = [0; PIECE];
        while let Poll::Ready(head) = self.radio.poll_written(cx, &mut piece) {
            match self.written.add(head, piece.get(..head.length.into()).unwrap_or_default()) {
                Joined::Whole(channel) => return Some(Told::Bytes(channel)),
                Joined::Piece => {}
                Joined::Broken(channel) => self.lost |= 1 << channel,
            }
        }
        while let Poll::Ready(lost) = self.radio.poll_lost(cx) {
            self.lost |= lost;
        }
        if self.lost != 0 {
            let channel = self.lost.trailing_zeros() as u8;
            self.lost &= self.lost - 1;
            return Some(Told::News(News::Broken(Part::Bluetooth, channel)));
        }
        if self.is == Some(AppRole::Controls)
            && let Poll::Ready(lamps) = self.radio.poll_lamps(cx)
        {
            return Some(Told::News(News::Lamps(lamps)));
        }
        if link == Link::There(there) { None } else { gone(self) }
    }

    fn send_what_waits(&mut self, cx: &mut Context<'_>) {
        loop {
            // Also when it did not get there, because then nobody is there any more.
            if self.is_reporting && self.radio.poll_reported(cx).is_pending() {
                break;
            }
            self.is_reporting = false;
            let Some(report) = self.reports.first() else { break };
            if !self.radio.report(report) {
                break;
            }
            self.reports.drop_first();
            self.is_reporting = true;
        }
        while let Some((channel, value)) = self.values.first() {
            if self.radio.set(channel, value) {
                self.values.drop_first();
            } else if self.radio.poll_room(cx).is_pending() {
                break;
            }
        }
    }

    fn end_role(&mut self) {
        if self.is.take().is_some() {
            self.radio.end();
        }
        self.there = None;
        self.reports.clear();
        self.is_reporting = false;
        self.values.clear();
        self.lost = 0;
    }

    fn end_beacon(&mut self) {
        if self.beacon.take().is_some() {
            self.radio.set_beacon(None);
        }
    }

    /// To type takes both, the right and a key. For the rest that sends, the key is what counts.
    fn check(&self, right: Right, nature: Nature) -> Result<(), Refusal> {
        let is_let = self.who.given.has(right) || nature == Nature::Sends && right != Right::Keyboard;
        let ban = if !(self.who.named.has(right) && is_let) {
            Ban::Right(right)
        } else if self.is_locked {
            Ban::Locked
        } else if nature.needs_key() && !self.has_key {
            Ban::Key
        } else {
            return Ok(());
        };
        Err(Refusal::NotAllowed(ban))
    }

    /// Who the device is then. A code always proves who pairs, because everything else talks to an app that the person
    /// only thinks is theirs.
    fn profile(&self, role: &BluetoothRole<'_>) -> Profile {
        let Who { device, folder, name, .. } = &self.who;
        let who = role.who();
        let identity = BluetoothIdentity::of_app(
            device.address,
            device.name.as_str(),
            folder.as_str(),
            name,
            who.address,
            who.name,
        );
        let usual = match role {
            BluetoothRole::Controls(_) => identity.profile(),
            BluetoothRole::Serial(_) => serial::profile(identity.address, identity.name.as_str(), device.case),
            BluetoothRole::Profile(profile) => {
                Profile { service: profile.service, appearance: profile.appearance, ..identity.profile() }
            }
        };
        let pairing = if who.pairing == Pairing::Open { Pairing::CompareCodes } else { who.pairing };
        Profile { pairing, keeps_devices: who.remembers, ..usual }
    }
}

const fn nature_of(role: AppRole) -> Nature {
    match role {
        AppRole::Controls => Nature::Sends,
        AppRole::Serial | AppRole::Own => Nature::Serves,
    }
}

impl<R: Radio> Bluetooth for AppBluetooth<'_, R> {
    fn be(&mut self, role: BluetoothRole<'_>) -> Result<(), Refusal> {
        if !role.is_possible() {
            return Err(Refusal::NotPossible);
        }
        let (what, services) = match role {
            BluetoothRole::Controls(_) => (AppRole::Controls, &[][..]),
            BluetoothRole::Serial(_) => (AppRole::Serial, &[][..]),
            BluetoothRole::Profile(profile) => (AppRole::Own, profile.services),
        };
        self.check(role.right(), nature_of(what))?;
        let layout = Layout::new(services.iter().map(|service| (service.uuid, service.parts)));
        let layout = layout.ok_or(Refusal::NotPossible)?;
        let app = AppUse::new(self.who.folder, what, self.profile(&role));
        self.stop(Part::Bluetooth);
        self.radio.begin(app, &layout)?;
        self.is = Some(what);
        Ok(())
    }

    fn press(&mut self, report: Report) -> Result<(), Refusal> {
        if self.is != Some(AppRole::Controls) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        if self.there.is_none() {
            return Err(Refusal::Missing(Missing::Computer));
        }
        self.reports.push(report);
        Ok(())
    }

    fn send(&mut self, channel: u8, bytes: &[u8]) -> Result<usize, Refusal> {
        match self.is {
            Some(AppRole::Own) => {
                let part = self.radio.part(channel).ok_or(Refusal::NotPossible)?;
                let fits = match part.size {
                    Size::Always(length) => bytes.len() == usize::from(length),
                    Size::UpTo(length) => bytes.len() <= usize::from(length),
                };
                if !fits {
                    return Err(Refusal::NotPossible);
                }
                Ok(if self.values.push(channel, bytes) { bytes.len() } else { 0 })
            }
            Some(AppRole::Serial) if channel != 0 => Err(Refusal::NotPossible),
            Some(AppRole::Serial) if self.there.is_none() => Err(Refusal::Missing(Missing::Computer)),
            // Who left just now cannot get it, and whoever has the radio next may not.
            Some(AppRole::Serial) if !matches!(self.radio.link(), Link::There(_)) => Ok(0),
            Some(AppRole::Serial) => Ok(self.radio.write(bytes)),
            Some(AppRole::Controls) | None => Err(Refusal::NotAllowed(Ban::Key)),
        }
    }

    fn forget(&mut self) -> Result<(), Refusal> {
        let right = if self.who.named.has(Right::Keyboard) { Right::Keyboard } else { Right::Accessory };
        self.check(right, Nature::Listens)?;
        self.stop(Part::Bluetooth);
        if self.radio.forget(self.who.folder) { Ok(()) } else { Err(Refusal::InUse(By::Other)) }
    }

    fn beacon(&mut self, beacon: &Beacon) -> Result<(), Refusal> {
        if !beacon.pace.is_possible() {
            return Err(Refusal::NotPossible);
        }
        let is_same = self.beacon.is_some_and(|on| (on.address, on.kind) == (beacon.address, beacon.kind));
        match self.check(Right::Accessory, Nature::Sends) {
            Err(Refusal::NotAllowed(Ban::Key)) if is_same => {}
            checked => checked?,
        }
        match self.radio.silent() {
            Some(Silent::NoStack) => return Err(Refusal::NotPossible),
            Some(Silent::InUse) => return Err(Refusal::InUse(By::Other)),
            // That was the one before.
            Some(Silent::CannotDoIt) | None => {}
        }
        self.ended[BEACON] = None;
        self.beacon = Some(*beacon);
        self.radio.set_beacon(self.beacon);
        Ok(())
    }
}

impl<R: Radio> Drop for AppBluetooth<'_, R> {
    fn drop(&mut self) {
        self.stop(Part::Bluetooth);
        self.stop(Part::Beacon);
    }
}

const _: () = assert!(
    BluetoothProfile::SERVICES == Layout::MOST_SERVICES
        && BluetoothProfile::PARTS == Layout::MOST_PARTS
        && BluetoothProfile::LONGEST as usize == Layout::LONGEST_VALUE
);
