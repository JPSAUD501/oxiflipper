// SPDX-License-Identifier: GPL-3.0-only

//! How everything for the chip is compiled: the firmware, its parts and pieces, the apps and the recovery. Whoever builds
//! one of them asks here, so that they are all made in the same way.
//!
//! The target that comes with Rust keeps a frame pointer in every function, and no stable flag takes it away. It costs one
//! of the few registers and two instructions, and nothing of ours reads it. So we have a target of our own,
//! `firmware/thumbv7em-none-eabihf.json`, which is that one but for two lines:
//!
//! - `frame-pointer` is `may-omit`.
//! - `default-uwtable` is there. Without it a function that never returns does not save who called it, and a crash finds
//!   its callers in the stack. The tables themselves are not linked.
//!
//! `core` comes compiled only for the targets of Rust, so it is compiled here too. In the firmware it is made to be quick, for
//! 1 KB of the whole: a picture of triangles sorts and compares with it, and would be slower than with the one of Rust. Its
//! own `optimize_for_size` is off for the same reason. What is loaded into memory has it small. Cargo.toml cannot say that, as
//! every other command would then ask where `core` is.
//!
//! All of this is unstable in cargo and in rustc, and `RUSTC_BOOTSTRAP` is what lets a stable release take it. That holds
//! because `rust-toolchain.toml` names one release. Whoever changes it compares our target with what the new one says of its
//! own, and nothing but those two may differ:
//!
//! ```sh
//! RUSTC_BOOTSTRAP=1 rustc -Zunstable-options --print target-spec-json --target thumbv7em-none-eabihf
//! ```
//!
//! It also lets every crate see more of the chip in its `cfg`, such as `target_feature = "v7"`, and some of them choose their
//! code by that. `SMALL` in tools/modules says it for those that chose wrong.
//!
//! When cargo does not know one of its flags any more, its page on unstable features says what became of it. Without
//! [`for_chip`] everything still builds with `--target thumbv7em-none-eabihf`, and is only larger. Clippy does it so.

use std::path::Path;
use std::process::Command;

/// Also the name of the folder that cargo has for it.
pub const TARGET: &str = "thumbv7em-none-eabihf";

/// Has this cargo do a `command` that compiles, such as `build`, for the chip. `root` is where our repository is.
pub fn for_chip(cargo: &mut Command, root: &Path, command: &str) {
    cargo.env("RUSTC_BOOTSTRAP", "1").arg(command);
    cargo.args(["-Zjson-target-spec", "-Zbuild-std=core"]);
    for (profile, level) in [("release", "2"), ("parts", "'z'"), ("apps", "'z'"), ("rescue", "'z'")] {
        cargo.arg("--config").arg(format!("profile.{profile}.package.core.opt-level={level}"));
    }
    cargo.arg("--target").arg(root.join("firmware").join(TARGET).with_extension("json"));
}
