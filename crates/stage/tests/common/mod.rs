// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Action, Content, Icon, Message, Picture, View};
use oxiflipper_kit::{About, Both, Group, Origin};

/// For what an app has to say, and no test here is about.
pub const ABOUT: About = About {
    id: "test",
    name: Both { english: "Test", portuguese: "Teste" },
    purpose: Both { english: "Tests the platform", portuguese: "Testa a plataforma" },
    group: Group::Tools,
    folder: "test",
    old_folder: None,
    origin: Origin::Behavior { source: "", authors: "" },
};

/// A screen on which OK does something.
pub fn screen(heading: &str) -> View<'_> {
    let message = Message { picture: Picture::Icon(Icon::Info), heading, body: "", progress: None };
    View { action: Some(Action::press("Go")), ..View::new("Test", Content::Message(message)) }
}
