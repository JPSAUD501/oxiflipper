// SPDX-License-Identifier: GPL-3.0-only

use core::{fmt, str::FromStr};

use oxiflipper_kit::Random;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Suit {
    Spades,
    Hearts,
    Clubs,
    Diamonds,
}

impl Suit {
    pub const ALL: [Self; 4] = [Self::Spades, Self::Hearts, Self::Clubs, Self::Diamonds];

    pub const fn is_red(self) -> bool {
        matches!(self, Self::Hearts | Self::Diamonds)
    }

    const fn letter(self) -> char {
        match self {
            Self::Spades => 'S',
            Self::Hearts => 'H',
            Self::Clubs => 'C',
            Self::Diamonds => 'D',
        }
    }
}

/// From the ace, as it is counted, to the king. A game where the ace is over the king says so itself.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Rank {
    Ace = 1,
    Two,
    Three,
    Four,
    Five,
    Six,
    Seven,
    Eight,
    Nine,
    Ten,
    Jack,
    Queen,
    King,
}

impl Rank {
    pub const ALL: [Self; 13] = [
        Self::Ace,
        Self::Two,
        Self::Three,
        Self::Four,
        Self::Five,
        Self::Six,
        Self::Seven,
        Self::Eight,
        Self::Nine,
        Self::Ten,
        Self::Jack,
        Self::Queen,
        Self::King,
    ];

    /// From 1 for the ace to 13 for the king.
    pub const fn number(self) -> u8 {
        self as u8
    }

    /// The one that is one more. There is none after the king.
    pub fn next(self) -> Option<Self> {
        Self::ALL.get(self as usize).copied()
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Ace => "A",
            Self::Two => "2",
            Self::Three => "3",
            Self::Four => "4",
            Self::Five => "5",
            Self::Six => "6",
            Self::Seven => "7",
            Self::Eight => "8",
            Self::Nine => "9",
            Self::Ten => "10",
            Self::Jack => "J",
            Self::Queen => "Q",
            Self::King => "K",
        }
    }
}

/// It is written `10H` in a file, and read back from that.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Card {
    pub rank: Rank,
    pub suit: Suit,
}

impl Card {
    pub const fn new(rank: Rank, suit: Suit) -> Self {
        Self { rank, suit }
    }

    /// One of each, in order.
    pub const PACK: [Self; 52] = {
        let mut pack = [Self::new(Rank::Ace, Suit::Spades); 52];
        let mut at = 0;
        while at < pack.len() {
            pack[at] = Self::new(Rank::ALL[at % 13], Suit::ALL[at / 13]);
            at += 1;
        }
        pack
    };

    /// Its place in [`Card::PACK`].
    pub const fn place(self) -> usize {
        self.suit as usize * 13 + self.rank as usize - 1
    }
}

impl fmt::Display for Card {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.rank.name(), self.suit.letter())
    }
}

/// The text is not a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoCard;

impl FromStr for Card {
    type Err = NoCard;

    fn from_str(text: &str) -> Result<Self, NoCard> {
        let is_card = |suit: &Suit| text.strip_suffix(suit.letter());
        let (suit, name) = Suit::ALL.iter().find_map(|suit| Some((*suit, is_card(suit)?))).ok_or(NoCard)?;
        let rank = Rank::ALL.into_iter().find(|rank| rank.name() == name).ok_or(NoCard)?;
        Ok(Self { rank, suit })
    }
}

/// This many packs of 52 cards in one, shuffled.
#[derive(Clone, Debug)]
pub struct Deck<const PACKS: usize = 1> {
    packs: [[Card; 52]; PACKS],
    dealt: usize,
}

impl<const PACKS: usize> Deck<PACKS> {
    pub fn new(random: &mut Random) -> Self {
        let mut packs = [Card::PACK; PACKS];
        random.shuffle(packs.as_flattened_mut());
        Self::of(packs)
    }

    /// In the order in which they are here, for whoever knows what comes.
    pub const fn of(packs: [[Card; 52]; PACKS]) -> Self {
        Self { packs, dealt: 0 }
    }

    /// The next card, until there is none.
    pub fn deal(&mut self) -> Option<Card> {
        let card = self.packs.as_flattened().get(self.dealt).copied()?;
        self.dealt += 1;
        Some(card)
    }

    /// Takes this card out of what is still to come, for a game that goes on from a file: it is on the table already.
    /// Says whether there was one.
    pub fn take(&mut self, card: Card) -> bool {
        let rest = &mut self.packs.as_flattened_mut()[self.dealt..];
        let Some(at) = rest.iter().position(|other| *other == card) else { return false };
        rest.swap(0, at);
        self.dealt += 1;
        true
    }
}
