// SPDX-License-Identifier: GPL-3.0-only

//! Makes the package of each app, for the folder `apps` of the SD card.
//!
//!     cargo apps                             only the packages, with what each takes
//!     cargo apps counter tetris              only these
//!     cargo apps --example app_test          also this, with the packages in it for a trial. What comes here is for
//!                                            `cargo build`
//!
//! They are in `target/apps`. An app goes wherever its license does, so the notice of one that follows somebody's source is
//! beside it.

use std::env;
use std::error::Error;
use std::fs;

use oxiflipper_pack::{Workspace, link_apps, pack, run};

fn main() -> Result<(), Box<dyn Error>> {
    let workspace = Workspace::find()?;
    let mut only: Vec<String> = env::args().skip(1).collect();
    let more = only.split_off(only.iter().position(|word| word.starts_with('-')).unwrap_or(only.len()));
    let folder = workspace.root.join("target/apps");
    // The apps, and those that are only for a trial.
    let these: Vec<&str> = match &only[..] {
        [] => vec!["--bins", "--examples"],
        only => only.iter().flat_map(|name| ["--bin", name]).collect(),
    };
    let programs = link_apps(&workspace, "oxiflipper-firmware-apps", &folder, &these)?;

    println!(
        "{:12} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7}",
        "", "code", "fixed", "data", "zeros", "stack", "file", "memory"
    );
    for (sources, among) in [("src/bin", ""), ("examples", "examples")] {
        let mut names = Vec::new();
        for file in fs::read_dir(workspace.root.join("firmware/apps").join(sources))? {
            let path = file?.path();
            names.push(path.file_stem().and_then(|name| name.to_str()).ok_or("an app has no name")?.to_owned());
        }
        names.retain(|name| only.is_empty() || only.contains(name));
        names.sort();
        for name in names {
            let files = programs.each_ref().map(|folder| folder.join(among).join(&name));
            let app = pack(&name, files.each_ref().map(|file| &**file)).map_err(|why| format!("{name}: {why}"))?;
            fs::write(folder.join(format!("{name}.oxi")), &app.package)?;
            if !app.notice.is_empty() {
                fs::write(folder.join(format!("{name}.txt")), &app.notice)?;
            }
            let ([runs, fixed], [starts_with, zeros]) = (app.code, app.data);
            println!(
                "{name:12} {runs:7} {fixed:7} {starts_with:7} {zeros:7} {:7} {:7} {:7}",
                app.stack,
                app.package.len(),
                app.memory
            );
        }
    }

    if !more.is_empty() {
        run(workspace.build("oxiflipper-firmware").env("OXIFLIPPER_APPS", &folder).args(more))?;
    }
    Ok(())
}
