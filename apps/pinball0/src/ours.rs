// SPDX-License-Identifier: GPL-3.0-only

//! The tables that come with the app. Those of Momentum's app have no license, so these are made for ours.

use oxiflipper_kit::{Both, Shipped};

pub struct Ours {
    /// Its file and that of its best have this name.
    pub id: &'static str,
    pub name: Both<&'static str>,
}

/// The first [`GAMES`] are to play. Those after them try one kind of thing each, and are only in the list in test mode.
pub const OURS: [Ours; 10] = [
    Ours {
        id: "reef",
        name: Both { english: "Reef", portuguese: "Recife" },
    },
    Ours {
        id: "lighthouse",
        name: Both { english: "Lighthouse", portuguese: "Farol" },
    },
    Ours {
        id: "whirlpool",
        name: Both { english: "Whirlpool", portuguese: "Redemoinho" },
    },
    Ours {
        id: "caves",
        name: Both { english: "Caves", portuguese: "Grutas" },
    },
    Ours { id: "tide", name: Both { english: "Tide", portuguese: "Maré" } },
    Ours {
        id: "test-arcs",
        name: Both { english: "Test: arcs", portuguese: "Teste: arcos" },
    },
    Ours {
        id: "test-turbos",
        name: Both { english: "Test: turbos", portuguese: "Teste: turbos" },
    },
    Ours {
        id: "test-bumpers",
        name: Both { english: "Test: bumps", portuguese: "Teste: rebate" },
    },
    Ours {
        id: "test-stairs",
        name: Both { english: "Test: stairs", portuguese: "Teste: queda" },
    },
    Ours {
        id: "test-mistake",
        name: Both { english: "Test: mistake", portuguese: "Teste: erro" },
    },
];
pub const GAMES: usize = 5;

/// The files of [`OURS`].
pub const TABLES: [Shipped; OURS.len()] = [
    Shipped::new("reef.json", include_bytes!("../tables/reef.json")),
    Shipped::new("lighthouse.json", include_bytes!("../tables/lighthouse.json")),
    Shipped::new("whirlpool.json", include_bytes!("../tables/whirlpool.json")),
    Shipped::new("caves.json", include_bytes!("../tables/caves.json")),
    Shipped::new("tide.json", include_bytes!("../tables/tide.json")),
    Shipped::new("test-arcs.json", include_bytes!("../tables/tests/arcs.json")),
    Shipped::new("test-turbos.json", include_bytes!("../tables/tests/turbos.json")),
    Shipped::new("test-bumpers.json", include_bytes!("../tables/tests/bumpers.json")),
    Shipped::new("test-stairs.json", include_bytes!("../tables/tests/stairs.json")),
    Shipped::new("test-mistake.json", include_bytes!("../tables/tests/mistake.json")),
];
