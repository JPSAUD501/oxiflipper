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
//! 1 KB of the whole: a picture of triangles counts with it, and would be slower than with the one of Rust. What is loaded
//! into memory has it small. Its own `optimize_for_size` is on everywhere, which is 3 KB of the whole: it sorts and writes
//! numbers in fewer bytes, and no picture sorts with it. Cargo.toml cannot say any of that, as every other command would then
//! ask where `core` is.
//!
//! LLVM has switches that no option of rustc turns on. [`SMALLER`] are the ones that make the firmware smaller and nothing
//! slower. `-disable-machine-licm` and `-split-spill-mode=size` can: a loop with more to remember than there are registers
//! reads it from the stack again and again. So whoever changes how we draw looks at the times of `scripts/pictures-test`.
//! What was tried and is not there, measured in January 2027 with LLVM 23 and the whole firmware:
//!
//! - `-machine-outliner-reruns=1`, 2 KB: **it makes wrong code.** LLVM moves what several functions have in common to one of
//!   its own, and with this it does so again with those. One that ends by going on to another function still needs the
//!   address in LR, LLVM does not know that, and puts a call in the middle of it. So it never comes back to who called it.
//! - `-enable-global-merge-func`, 13 KB: functions that differ in whom they call become one that is told whom. The count of
//!   the stack cannot follow that, and a crash names another function.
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

/// What LLVM does besides.
const SMALLER: [&str; 3] = ["-apply-ext-tsp-for-size", "-disable-machine-licm", "-split-spill-mode=size"];

/// Has this cargo do a `command` that compiles, such as `build`, for the chip. `root` is where our repository is.
pub fn for_chip(cargo: &mut Command, root: &Path, command: &str) {
    cargo.env("RUSTC_BOOTSTRAP", "1").arg(command);
    cargo.args(["-Zjson-target-spec", "-Zbuild-std=core", "-Zbuild-std-features=optimize_for_size"]);
    for (profile, level) in [("release", "2"), ("parts", "'z'"), ("apps", "'z'"), ("rescue", "'z'")] {
        cargo.arg("--config").arg(format!("profile.{profile}.package.core.opt-level={level}"));
    }
    // Not in RUSTFLAGS, which whoever links a part has for the linker. All other profiles have those of this one.
    let switches = SMALLER.map(|switch| format!("'-Cllvm-args={switch}'")).join(",");
    cargo.arg("-Zprofile-rustflags").arg("--config").arg(format!("profile.release.rustflags=[{switches}]"));
    cargo.arg("--target").arg(root.join("firmware").join(TARGET).with_extension("json"));
}
