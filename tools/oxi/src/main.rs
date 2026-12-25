// SPDX-License-Identifier: GPL-3.0-only

use std::process::ExitCode;

fn main() -> ExitCode {
    oxiflipper_oxi::cli::run(std::env::args_os())
}
