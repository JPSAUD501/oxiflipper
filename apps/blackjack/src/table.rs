// SPDX-License-Identifier: GPL-3.0-only

//! The picture of the table: the dealer over the player, each with what their cards count, and then what OK does.

use oxiflipper_cards::{Card, Face, Look, draw};
use oxiflipper_design::{Align, Area, Canvas, LINE, Line, Weight, wrap};

use crate::{
    Blackjack, Notice, Step,
    round::total,
    words::{Words, dollars},
};

const CARD: i32 = 25;
/// How far one large card can be over another and still show its rank.
const NARROWEST: i32 = 15;

/// The cards of one of them that are there, and the one that is on its way.
struct Cards<'a> {
    cards: &'a [Card],
    /// The first one is face down.
    is_hidden: bool,
    /// How far the last one is, from 0 to 255, when it is not there yet.
    way: Option<i32>,
}

struct Places {
    dealer: Area,
    player: Area,
    /// Where the name and the count go, from their top.
    dealer_says: Area,
    player_says: Area,
    /// Money, choices and messages.
    rest: Area,
}

impl Places {
    fn new(canvas: &Canvas<'_>) -> Self {
        if canvas.is_portrait() {
            Self {
                dealer_says: Area::new(0, 1, 64, LINE),
                dealer: Area::new(0, 12, 64, CARD),
                player_says: Area::new(0, 40, 64, LINE),
                player: Area::new(0, 51, 64, CARD),
                rest: Area::new(0, 80, 64, 48),
            }
        } else {
            Self {
                dealer: Area::new(0, 0, 96, CARD),
                dealer_says: Area::new(98, 2, 30, 2 * LINE),
                player: Area::new(0, CARD + 1, 96, CARD),
                player_says: Area::new(98, 28, 30, 2 * LINE),
                rest: Area::new(0, 53, 128, 11),
            }
        }
    }
}

impl Blackjack {
    pub(crate) fn draw(&self, words: &Words, canvas: &mut Canvas<'_>) {
        let places = Places::new(canvas);
        let (dealer, player) = self.cards();
        for (cards, area, says, name) in [
            (&dealer, places.dealer, places.dealer_says, words.dealer),
            (&player, places.player, places.player_says, words.you),
        ] {
            cards.draw(&mut canvas.part(area));
            cards.draw_count(says, name, canvas);
        }
        let rest = &mut canvas.part(places.rest);
        match self.step {
            Step::Choose => self.draw_choices(words, rest),
            Step::Say(notice) => self.draw_notice(notice, words, rest),
            Step::Deal(_) | Step::Draw { .. } => self.draw_money(words, rest),
        }
    }

    /// What the cards of the dealer and of the player count, as far as they can be seen.
    pub(crate) fn counts(&self) -> (u8, u8) {
        let (dealer, player) = self.cards();
        (total(dealer.seen()), total(player.seen()))
    }

    fn cards(&self) -> (Cards<'_>, Cards<'_>) {
        let Some(round) = &self.play.round else {
            let none = || Cards { cards: &[], is_hidden: false, way: None };
            return (none(), none());
        };
        let time = self.lasts().unwrap_or(0).max(1);
        let way = Some((self.moved.wrapping_sub(self.since).min(time - 1) * 256 / time) as i32);
        let (dealer, player) = (&round.dealer[..], &round.player[..]);
        let is_hidden = !round.is_dealers || matches!(self.step, Step::Draw { is_dealers: false });
        let (dealers, players) = match self.step {
            Step::Deal(dealt) => {
                // One for the dealer, one for the player, and once more.
                let (dealers, players) = (dealt / 2 + 1, dealt.div_ceil(2));
                let is_dealers = dealt % 2 == 0;
                let way_of = |is_next: bool| way.filter(|_| is_next);
                ((&dealer[..dealers], way_of(is_dealers)), (&player[..players], way_of(!is_dealers)))
            }
            Step::Draw { is_dealers } => ((dealer, way.filter(|_| is_dealers)), (player, way.filter(|_| !is_dealers))),
            Step::Choose | Step::Say(_) => ((dealer, None), (player, None)),
        };
        (
            Cards { cards: dealers.0, is_hidden, way: dealers.1 },
            Cards { cards: players.0, is_hidden: false, way: players.1 },
        )
    }

    fn draw_money(&self, words: &Words, canvas: &mut Canvas<'_>) {
        let money = dollars(self.play.money);
        let bet = self.play.round.as_ref().filter(|_| !self.is_settled()).map(|round| dollars(round.bet));
        let right = canvas.width() - 1;
        canvas.write(money.as_str(), right, 1, Align::Right, Weight::Bold);
        if let Some(bet) = bet {
            let y = if canvas.is_portrait() { 1 + LINE } else { 1 };
            canvas.write(words.bet, 1, y, Align::Left, Weight::Regular);
            if canvas.is_portrait() {
                canvas.write(words.money, 1, 1, Align::Left, Weight::Regular);
                canvas.write(bet.as_str(), right, y, Align::Right, Weight::Regular);
            } else {
                canvas.write(bet.as_str(), 6 + Weight::Regular.width(words.bet), y, Align::Left, Weight::Regular);
            }
        }
    }

    fn draw_choices(&self, words: &Words, canvas: &mut Canvas<'_>) {
        let money = dollars(self.play.money);
        let is_tall = canvas.is_portrait();
        if is_tall {
            canvas.write(words.money, 1, 1, Align::Left, Weight::Regular);
        }
        canvas.write(money.as_str(), canvas.width() - 1, 1, Align::Right, Weight::Bold);
        let (mut x, mut y) = (0, if is_tall { LINE + 4 } else { 0 });
        for choice in self.choices() {
            let word = choice.word(words);
            let width = if is_tall { canvas.width() } else { Weight::Regular.width(word) + 6 };
            canvas.write(word, x + 3, y + 1, Align::Left, Weight::Regular);
            if choice == self.choice {
                canvas.select(Area::new(x, y, width, LINE + 1));
            }
            (x, y) = if is_tall { (x, y + LINE + 1) } else { (x + width, y) };
        }
    }

    fn draw_notice(&self, notice: Notice, words: &Words, canvas: &mut Canvas<'_>) {
        let text = words.says(notice);
        let money = dollars(self.play.money);
        let mut room = canvas.area();
        let is_tall = canvas.is_portrait();
        if is_tall {
            canvas.write(words.money, 1, 1, Align::Left, Weight::Regular);
            room.take_top(LINE + 4);
        } else {
            room.take_right(Weight::Bold.width(money.as_str()) + 4);
        }
        canvas.write(money.as_str(), canvas.width() - 1, 1, Align::Right, Weight::Bold);
        let lines = || wrap(text, room.width - 6, Weight::Regular);
        let height = lines().count() as i32 * LINE + 1;
        for (at, line) in lines().enumerate() {
            let y = room.y + 1 + at as i32 * LINE;
            canvas.write(line, room.x + room.width / 2, y, Align::Center, Weight::Regular);
        }
        canvas.select(Area { height, ..room });
    }
}

impl Cards<'_> {
    /// In the middle of its way a card turns. It comes in from the side, so that no word is under it.
    fn draw(&self, canvas: &mut Canvas<'_>) {
        let area = canvas.area();
        let count = self.cards.len() as i32;
        let covered = (count - 1).max(1);
        let large = (area.width - Look::Large.width()) / covered;
        let look = if large >= NARROWEST { Look::Large } else { Look::Tall };
        let step = if look == Look::Large { large.min(Look::Large.width() - 1) } else { look.width() - 1 };
        // More than anyone has with luck: then the last ones are there, and the count is of all of them.
        let shown = ((area.width - look.width()) / step + 1).min(count);
        for at in 0..shown {
            let card = count - shown + at;
            let is_down = self.is_hidden && card == 0;
            // A large card that the next one covers is narrower, so that its suit stays whole.
            let width = if look == Look::Large && at < shown - 1 { step + 1 } else { look.width() };
            let place = Area::new(at * step, 0, width, CARD);
            let is_last = card == count - 1;
            let (place, is_down) = match self.way.filter(|_| is_last) {
                Some(way) => {
                    (Area { x: area.width + (place.x - area.width) * way / 256, ..place }, is_down || way < 128)
                }
                None => (place, is_down),
            };
            let face = if is_down { Face::Down } else { Face::Up(self.cards[card as usize]) };
            draw(canvas, place, face, look);
        }
    }

    /// Those that are there and face up.
    fn seen(&self) -> &[Card] {
        let there = self.cards.len() - usize::from(self.way.is_some());
        self.cards[..there].get(usize::from(self.is_hidden)..).unwrap_or_default()
    }

    /// Only what can be seen counts.
    fn draw_count(&self, area: Area, name: &str, canvas: &mut Canvas<'_>) {
        let seen = self.seen();
        let count = Line::from_format(format_args!("{}", total(seen)));
        canvas.write(name, area.x + 1, area.y, Align::Left, Weight::Regular);
        if !seen.is_empty() {
            if canvas.is_portrait() {
                canvas.write(count.as_str(), area.right() - 1, area.y, Align::Right, Weight::Bold);
            } else {
                canvas.write(count.as_str(), area.x + 1, area.y + LINE, Align::Left, Weight::Bold);
            }
        }
    }
}
