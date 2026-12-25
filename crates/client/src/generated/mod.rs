// SPDX-License-Identifier: GPL-3.0-only

// Made by `cargo protocol` from `crates/protocol/proto`. Change those files, and not this one.

pub mod oxi;
pub mod pb;
pub mod pb_app;
pub mod pb_desktop;
pub mod pb_gpio;
pub mod pb_gui;
pub mod pb_property;
pub mod pb_storage;
pub mod pb_system;

/// The name of each operation, and the JSON of what an agent reads about it: `name`, `description`, `effect`,
/// `longestMs` for a job, `inputSchema` and `outputSchema`.
pub const OPERATIONS: [(&str, &str); 14] = [
    ("hello", include_str!("schemas/hello.json")),
    ("pair", include_str!("schemas/pair.json")),
    ("status", include_str!("schemas/status.json")),
    ("job.get", include_str!("schemas/job.get.json")),
    ("job.stop", include_str!("schemas/job.stop.json")),
    ("events.follow", include_str!("schemas/events.follow.json")),
    ("events.leave", include_str!("schemas/events.leave.json")),
    ("history.read", include_str!("schemas/history.read.json")),
    ("screen.look", include_str!("schemas/screen.look.json")),
    ("screen.image", include_str!("schemas/screen.image.json")),
    ("screen.choose", include_str!("schemas/screen.choose.json")),
    ("screen.press", include_str!("schemas/screen.press.json")),
    ("tag.read", include_str!("schemas/tag.read.json")),
    ("signal.send", include_str!("schemas/signal.send.json")),
];
