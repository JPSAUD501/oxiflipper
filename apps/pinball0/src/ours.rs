// SPDX-License-Identifier: GPL-3.0-only

//! The tables that come with the app. Those of Momentum's app have no license, so these are made for ours.

use oxiflipper_kit::Both;

pub struct Ours {
    /// The file of its best has this name.
    pub id: &'static str,
    pub name: Both<&'static str>,
    pub text: &'static str,
}

/// The first [`GAMES`] are to play. Those after them try one kind of thing each, and are only in the list in test mode.
pub const OURS: [Ours; 10] = [
    Ours {
        id: "reef",
        name: Both { english: "Reef", portuguese: "Recife" },
        text: include_str!("../tables/reef.json"),
    },
    Ours {
        id: "lighthouse",
        name: Both { english: "Lighthouse", portuguese: "Farol" },
        text: include_str!("../tables/lighthouse.json"),
    },
    Ours {
        id: "whirlpool",
        name: Both { english: "Whirlpool", portuguese: "Redemoinho" },
        text: include_str!("../tables/whirlpool.json"),
    },
    Ours {
        id: "caves",
        name: Both { english: "Caves", portuguese: "Grutas" },
        text: include_str!("../tables/caves.json"),
    },
    Ours { id: "tide", name: Both { english: "Tide", portuguese: "Maré" }, text: include_str!("../tables/tide.json") },
    Ours {
        id: "test-arcs",
        name: Both { english: "Test: arcs", portuguese: "Teste: arcos" },
        text: include_str!("../tables/tests/arcs.json"),
    },
    Ours {
        id: "test-turbos",
        name: Both { english: "Test: turbos", portuguese: "Teste: turbos" },
        text: include_str!("../tables/tests/turbos.json"),
    },
    Ours {
        id: "test-bumpers",
        name: Both { english: "Test: bumps", portuguese: "Teste: rebate" },
        text: include_str!("../tables/tests/bumpers.json"),
    },
    Ours {
        id: "test-stairs",
        name: Both { english: "Test: stairs", portuguese: "Teste: queda" },
        text: include_str!("../tables/tests/stairs.json"),
    },
    Ours {
        id: "test-mistake",
        name: Both { english: "Test: mistake", portuguese: "Teste: erro" },
        text: include_str!("../tables/tests/mistake.json"),
    },
];
pub const GAMES: usize = 5;
