// SPDX-License-Identifier: GPL-3.0-only

//! Builds an app that is in a folder of somebody else. All that it takes is cargo: how an app is linked and packed is in
//! this program.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use oxiflipper_client::Error;
use oxiflipper_pack::{Workspace, link_apps, pack};
use serde_json::{Value, json};

use super::Package;
use crate::ask::here;

pub struct Built {
    pub package: Package,
    path: PathBuf,
    /// What has to go wherever the app goes.
    notice: Option<PathBuf>,
}

/// What cargo knows about the app.
struct Project {
    root: PathBuf,
    name: String,
    target: PathBuf,
}

pub fn build(folder: &Path) -> Result<Built, Error> {
    let project = Project::find(folder)?;
    let failed = |why: Box<dyn std::error::Error>| here(folder, why.to_string());
    let into = project.target.join("oxi");
    let programs = link_apps(&Workspace::of(&project.root), &project.name, &into, &["--bin", &project.name])
        .map_err(|why| here(folder, format!("it does not build, and cargo says why above ({why})")))?;
    let files = programs.map(|folder| folder.join(&project.name));
    let app = pack(&project.name, files.each_ref().map(|file| &**file)).map_err(failed)?;

    let write = |ending: &str, content: &[u8]| {
        let path = into.join(format!("{}.{ending}", project.name));
        fs::write(&path, content).map_err(|why| Error::Here { path: path.clone(), why }).map(|()| path)
    };
    let path = write("oxi", &app.package)?;
    let notice = if app.notice.is_empty() { None } else { Some(write("txt", &app.notice)?) };
    Ok(Built { package: Package::open(&path)?, path, notice })
}

impl Project {
    fn find(folder: &Path) -> Result<Self, Error> {
        let unread = |why| Error::Here { path: folder.into(), why };
        let root = folder.canonicalize().map_err(unread)?;
        let manifest = root.join("Cargo.toml");
        if !manifest.is_file() {
            return Err(here(folder, "there is no app in this folder. `oxi app new NAME` makes one"));
        }
        let asked = Workspace::of(&root).cargo().args(["metadata", "--no-deps", "--format-version", "1"]).output();
        let said = asked.map_err(|why| match why.kind() {
            io::ErrorKind::NotFound => {
                here(folder, "building an app takes cargo, which is not here. https://rustup.rs has it")
            }
            _ => unread(why),
        })?;
        if !said.status.success() {
            return Err(here(folder, String::from_utf8_lossy(&said.stderr).trim().to_owned()));
        }
        let said: Value = serde_json::from_slice(&said.stdout).map_err(|why| here(folder, why))?;
        let packages = said["packages"].as_array().into_iter().flatten();
        let package =
            packages.into_iter().find(|package| package["manifest_path"].as_str().map(Path::new) == Some(&manifest));
        let name = package.and_then(|package| {
            let name = package["name"].as_str()?;
            let mut targets = package["targets"].as_array()?.iter();
            targets.any(|target| target["name"] == name && target["kind"] == json!(["bin"])).then_some(name)
        });
        let name = name.ok_or_else(|| {
            here(
                folder,
                "it has no program with the name of its package. That name is the id of the app, in its Cargo.toml",
            )
        })?;
        let target = said["target_directory"].as_str().unwrap_or("target").into();
        Ok(Self { root, name: name.into(), target })
    }
}

impl Built {
    /// For a program, and for a person.
    pub fn told(&self) -> (Value, String) {
        let Package { id, name, version, memory, content, .. } = &self.package;
        let json = json!({
            "package": self.path, "notice": self.notice, "id": id, "version": version, "bytes": content.len(),
            "memory": memory,
        });
        let kilobytes = |bytes: usize| bytes.div_ceil(1024);
        let text = format!(
            "{name} {version} is in {}. It has {} KB, and takes {} KB of memory while it is open.",
            self.path.display(),
            kilobytes(content.len()),
            kilobytes(*memory)
        );
        (json, text)
    }
}
