// SPDX-License-Identifier: GPL-3.0-only

//! What more than one screen of this area says.

use oxiflipper_ui::{Both, Language};

pub const CONNECTION: Both = Both("Connection", "Conexão");
pub const BLUETOOTH: Both = Both("Bluetooth", "Bluetooth");
pub const BY_CABLE: Both = Both("By cable", "Pelo cabo");
/// For whatever is on the cable and cannot say who it is.
pub const COMPUTER: Both = Both("Computer", "Computador");
pub const NONE_YET: Both = Both("None yet", "Nenhum ainda");
pub const THEY_DID: Both = Both("What they did", "O que fizeram");
pub const FORGET: Both = Both("Forget", "Esquecer");
pub const FORGET_IT: Both = Both("Forget it?", "Esquecer?");
pub const FORGET_THEM: Both = Both("Forget all?", "Esquecer tudo?");
pub const KEEP: Both = Both("Keep", "Manter");
pub const STOPPED: Both = Both("Stopped", "Parado");
pub const GOT_IT: Both = Both("Got it", "Entendi");
pub const OPENING: Both = Both("Opening", "Abrindo");
pub const FORGETTING: Both = Both("Forgetting", "Esquecendo");

/// What it calls itself, or our word for one that did not say it.
pub fn name_or(name: &str, ours: Both, language: Language) -> &str {
    if name.is_empty() { ours.of(language) } else { name }
}

/// How many "Forget all" is about, in the place of a name.
pub fn paired(count: usize, language: Language) -> oxiflipper_design::Text<24> {
    let words = if count == 1 { Both("paired", "pareado") } else { Both("paired", "pareados") };
    oxiflipper_design::Text::from_format(format_args!("{count} {}", words.of(language)))
}
