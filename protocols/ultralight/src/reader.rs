// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Ask, Dialog, Frame, Told, Trouble, a};

use crate::link::{Find, Link, Said};
use crate::{Card, Counters, Limit, Login, Model, Place, Secret, command};

/// Most tags leave the maker with this one.
const FACTORY: [u8; 4] = [0xFF; 4];
/// How many pages come at once. An answer that is lost in bad air should not be a long one.
const AT_ONCE: u16 = 32;

/// Reads all of a tag that it gives away, into a [`Card`].
///
/// One that already has something in it is gone on with: only what is missing is asked for, and another tag is refused. So a
/// reading that was cut goes on where it was, and a tag that was locked gives the rest with its password.
///
/// A reading that ends well can still have holes, where the tag said no.
#[derive(Debug)]
pub struct Reading<'a> {
    card: &'a mut Card,
    link: Link,
    stage: Stage,
    secret: Option<Secret>,
    /// Whether the password that is tried is one that nobody gave.
    is_factory: bool,
    goes_fast: bool,
    was_everywhere: bool,
    trouble: Option<Trouble>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Find(Find),
    Signature,
    Login,
    Pages(u16),
    Counter(u8),
    Tearing(u8),
    Factory,
    Over,
}

impl<'a> Reading<'a> {
    pub fn new(card: &'a mut Card) -> Self {
        Self {
            card,
            link: Link::new(),
            stage: Stage::Find(Find::Version),
            secret: None,
            is_factory: false,
            goes_fast: true,
            was_everywhere: false,
            trouble: None,
        }
    }

    /// Opens the tag with this before the rest. After a [`Login::Wrong`], the next one of a list can be tried right away, with
    /// [`Session::then`](oxiflipper_nfc::Session::then).
    ///
    /// Three tries at most, and only when the settings are known and have no [`Limit`]. Any other gets one, and what nobody
    /// heard is tried again at the end if the settings came in the meantime.
    pub fn open_with(mut self, secret: Secret) -> Self {
        (self.secret, self.is_factory) = (Some(secret), false);
        if !matches!(self.stage, Stage::Find(_) | Stage::Signature) {
            self.stage = Stage::Login;
        }
        self
    }

    pub fn card(&self) -> &Card {
        self.card
    }

    /// How it went with the password or key that it got. The one from the factory only counts when it was right.
    pub fn login(&self) -> Login {
        self.link.login()
    }

    /// Whether the tag still has the password from the factory, which was tried because it could do no harm.
    pub fn has_factory_password(&self) -> bool {
        self.is_factory && self.login() == Login::Right
    }

    /// Goes to the next thing that there is to ask.
    fn settle(&mut self) {
        loop {
            self.stage = match self.stage {
                Stage::Signature if self.card.model().has_signature() && self.card.signature == [0; 32] => return,
                Stage::Signature => Stage::Login,
                Stage::Login => {
                    if let Some(secret) = self.secret.take() {
                        let may_repeat = self.card.settings().is_some_and(|settings| settings.limit == Limit::None);
                        self.link.log_in(secret, may_repeat);
                    }
                    if self.link.is_logging_in() {
                        return;
                    }
                    self.after_login()
                }
                Stage::Pages(at) => match self.card.next_missing(at) {
                    Some(next) if next == at => return,
                    Some(next) => Stage::Pages(next),
                    None => {
                        self.was_everywhere = true;
                        Stage::Counter(0)
                    }
                },
                Stage::Counter(3) => Stage::Tearing(0),
                Stage::Counter(at) if self.wants_counter(at) => return,
                Stage::Counter(at) => Stage::Counter(at + 1),
                Stage::Tearing(3) => Stage::Factory,
                Stage::Tearing(at)
                    if self.card.model().counters() == Counters::Three
                        && self.card.tearing[usize::from(at)].is_none() =>
                {
                    return;
                }
                Stage::Tearing(at) => Stage::Tearing(at + 1),
                Stage::Factory => {
                    let has_no_limit = self.card.settings().is_some_and(|settings| settings.limit == Limit::None);
                    if has_no_limit && let Some(secret) = self.link.unheard() {
                        self.secret = Some(secret);
                        Stage::Login
                    } else if has_no_limit && self.login() == Login::NotTried && self.card.password().is_none() {
                        (self.secret, self.is_factory) = (Some(Secret::Password(FACTORY)), true);
                        Stage::Login
                    } else {
                        self.card.guess_guards();
                        Stage::Over
                    }
                }
                Stage::Find(_) | Stage::Over => return,
            }
        }
    }

    fn after_login(&mut self) -> Stage {
        if let Some((secret, answer)) = self.link.opened_with() {
            self.card.keep(secret, answer);
            self.goes_fast = true;
            return Stage::Pages(0);
        }
        if self.is_factory {
            self.link.forget_login();
            self.is_factory = false;
        }
        if self.was_everywhere {
            self.card.guess_guards();
            return Stage::Over;
        }
        Stage::Pages(0)
    }

    fn wants_counter(&self, at: u8) -> bool {
        self.card.counters[usize::from(at)].is_none()
            && match self.card.model().counters() {
                Counters::None => false,
                Counters::Three => true,
                Counters::Readings => {
                    let is_open = self.login() == Login::Right;
                    let settings = self.card.settings();
                    at == 2 && settings.is_none_or(|it| it.counts_readings && (is_open || !it.guards_counter))
                }
            }
    }

    /// How many pages are asked for from this one on, and if that is more than what one READ gives.
    fn span(&self, at: u16) -> (u16, bool) {
        let end = self.card.model().place(at).map_or(at, |(_, end)| end);
        let is_fast = self.goes_fast && self.card.model().has_version() && end - at > 4;
        ((end - at).min(if is_fast { AT_ONCE } else { 4 }), is_fast)
    }

    fn keep_pages(&mut self, at: u16, bytes: &[u8]) {
        let (count, is_fast) = self.span(at);
        let hidden = self.card.model().hidden();
        let sector = self.card.model().place(at).map_or(0, |(place, _)| place.sector);
        let first = self.card.model().page_at(Place { sector, page: 0 });
        for (page, bytes) in (at..at + count).zip(bytes.as_chunks::<4>().0) {
            // After the last page that it shows, a tag starts again with the first one, and Momentum's does so in every sector
            // with the first of all. When the two look the same, the page is asked for by itself: only then is it surely not
            // that one.
            let is_first = |first: Option<u16>| first.and_then(|first| self.card.page(first)) == Some(*bytes);
            if page != at && !is_fast && (is_first(first) || is_first(Some(0))) {
                break;
            }
            if !hidden.contains(&page) {
                self.card.set(page, *bytes);
            }
        }
    }
}

/// How much of a model the tag said itself. The silence of bad air makes an older one of any tag, so what was found with more
/// of an answer goes before it, whichever reading that was.
fn proof(model: Model, version: [u8; 8]) -> u8 {
    match model {
        Model::Ultralight if version == [0; 8] => 0,
        Model::Ntag203 => 1,
        _ => 2,
    }
}

impl Dialog<a::Identity> for Reading<'_> {
    fn chosen(&mut self, card: &a::Identity) {
        self.link.woke();
        if self.card.is_empty() {
            self.card.identity = *card;
        } else if self.card.identity.uid != card.uid {
            self.trouble = Some(Trouble::OtherCard);
        }
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        if let Some(trouble) = self.trouble.take() {
            return Ask::Fail(trouble);
        }
        self.settle();
        let place = match self.stage {
            Stage::Over => return Ask::Over,
            Stage::Pages(at) => self.card.model().place(at).map(|(place, _)| place),
            _ => None,
        };
        if let Some(ask) = self.link.prepare(place.map(|place| place.sector), question) {
            return ask;
        }
        match self.stage {
            Stage::Find(find) => find.ask(question),
            Stage::Signature => question.extend(&[command::SIGNATURE, 0]),
            Stage::Pages(at) => {
                let page = place.map_or(0, |place| place.page);
                match self.span(at) {
                    (count, true) => question.extend(&[command::FAST_READ, page, page + (count - 1) as u8]),
                    (_, false) => question.extend(&[command::READ, page]),
                }
            }
            Stage::Counter(at) => question.extend(&[command::COUNTER, at]),
            Stage::Tearing(at) => question.extend(&[command::TEARING, at]),
            Stage::Login | Stage::Factory | Stage::Over => {}
        }
        Link::ask()
    }

    fn told(&mut self, told: Told<'_>) {
        let can_be_silent =
            matches!(self.stage, Stage::Find(_) | Stage::Signature | Stage::Counter(_) | Stage::Tearing(_));
        let said = self.link.told(told, can_be_silent);
        if let Said::NotYet = said {
            return;
        }
        self.stage = match self.stage {
            // It is not a no. Silence can be one: some tags say nothing to what they do not know.
            _ if can_be_silent && matches!(said, Said::Lost(Trouble::Damaged)) => {
                self.trouble = Some(Trouble::Damaged);
                self.stage
            }
            Stage::Find(find) => match find.told(&said, &mut self.link) {
                Err(next) => Stage::Find(next),
                Ok((model, version)) => {
                    let (found, known) = (proof(model, version), proof(self.card.model(), self.card.version));
                    if self.card.is_empty() || model != self.card.model() && found > known {
                        self.card.become_a(model);
                        self.card.version = version;
                    } else if model != self.card.model() && found == known {
                        self.trouble = Some(Trouble::OtherKind);
                    }
                    Stage::Signature
                }
            },
            Stage::Signature => {
                if let Said::Bytes(bytes) = said {
                    self.card.signature = bytes.try_into().unwrap_or_default();
                }
                Stage::Login
            }
            Stage::Pages(at) => {
                let (count, is_fast) = self.span(at);
                let length = if is_fast { usize::from(count) * 4 } else { 16 };
                match said {
                    Said::Bytes(bytes) if bytes.len() == length => self.keep_pages(at, bytes),
                    _ if is_fast => self.goes_fast = false,
                    Said::Lost(trouble) => self.trouble = Some(trouble),
                    // It gave something, so it is not a no either.
                    Said::Bytes(_) => self.trouble = Some(Trouble::Unexpected),
                    // The rest of these pages is behind the password too.
                    _ => {
                        self.goes_fast = true;
                        self.stage = Stage::Pages(self.card.model().place(at).map_or(at + 1, |(_, end)| end));
                        return;
                    }
                }
                Stage::Pages(at)
            }
            Stage::Counter(at) => {
                if let Said::Bytes(&[low, middle, high]) = said {
                    self.card.counters[usize::from(at)] = Some(u32::from_le_bytes([low, middle, high, 0]));
                }
                Stage::Counter(at + 1)
            }
            Stage::Tearing(at) => {
                if let Said::Bytes(&[flag]) = said {
                    self.card.tearing[usize::from(at)] = Some(flag);
                }
                Stage::Tearing(at + 1)
            }
            stage => stage,
        };
    }
}
