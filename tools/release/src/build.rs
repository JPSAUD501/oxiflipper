// SPDX-License-Identifier: GPL-3.0-only

//! Builds all of a release in one place. What a build could take from there, such as the time or the name of a folder, is
//! kept from it here.

use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    process::{self, Command, ExitCode, Stdio},
};

use oxiflipper_bundle::{archive, gzip};
use oxiflipper_oxi::{app::Package, update};

use crate::{Files, Result, notes, origins, sizes};

/// Has the folders that the compiler keeps out of what it writes, and what stands there instead. A program has the names of
/// its sources in it, to say where it stopped, and with them would come the folders of whoever built it.
pub const FORGETS: &str = "OXIFLIPPER_RELEASE_FORGETS";

/// What is released: a commit, and nothing that is only in the folder of whoever does it.
pub struct Source {
    pub repository: PathBuf,
    pub commit: String,
    /// When it was committed, in seconds since 1970. All of a release has this date.
    time: String,
    pub version: String,
    /// It is not the tag of its version.
    pub is_trial: bool,
}

impl Source {
    pub fn of(repository: &Path, revision: &str) -> Result<Self> {
        let git = |arguments: &[&str]| said(Command::new("git").current_dir(repository).args(arguments));
        let commit = git(&["rev-parse", "--verify", "--end-of-options", &format!("{revision}^{{commit}}")])?;
        let time = git(&["show", "--no-patch", "--format=%ct", &commit])?;
        let version = version(&git(&["show", &format!("{commit}:Cargo.toml")])?)?;
        let is_tag = git(&["tag", "--list", revision])? == revision;
        if is_tag && revision != format!("v{version}") {
            return Err(format!("the tag is {revision}, and Cargo.toml says that this is {version}").into());
        }
        Ok(Self { repository: repository.to_owned(), commit, time, version, is_trial: !is_tag })
    }

    /// Of its files, and of the folder in its package.
    pub fn name(&self) -> String {
        let Self { version, commit, .. } = self;
        if self.is_trial { format!("oxiflipper-{version}-{}", &commit[..8]) } else { format!("oxiflipper-{version}") }
    }
}

/// The one that all crates share.
fn version(manifest: &str) -> Result<String> {
    let mut lines = manifest.lines().skip_while(|line| *line != "[workspace.package]");
    let line = lines.find_map(|line| line.strip_prefix("version = ")).ok_or("Cargo.toml has no version")?;
    Ok(line.trim_matches('"').to_owned())
}

/// A folder for one build, which is gone after it.
pub struct Place {
    all: PathBuf,
    /// The copy of the repository.
    pub root: PathBuf,
    /// Where cargo keeps the crates of others.
    cargo: PathBuf,
    is_elsewhere: bool,
}

impl Place {
    pub fn here(source: &Source) -> Result<Self> {
        let own = env::var_os("CARGO_HOME").map(PathBuf::from);
        let cargo = own.or_else(|| env::home_dir().map(|home| home.join(".cargo"))).ok_or("nobody has a home here")?;
        // The compiler follows a link to there, and what it writes only has the folder behind it.
        Self::new(source, "one", "oxiflipper", Some(cargo.canonicalize()?))
    }

    /// Everything that the build of a release could notice is another one here, but the computer itself. The crates of
    /// others are downloaded again.
    pub fn elsewhere(source: &Source) -> Result<Self> {
        Self::new(source, "other", "the same thing/under a longer name", None)
    }

    fn new(source: &Source, name: &str, root: &str, cargo: Option<PathBuf>) -> Result<Self> {
        // Not below the repository, whose settings for cargo would count twice there.
        let all = env::temp_dir().join(format!("oxiflipper-release-{}-{name}", process::id()));
        fs::create_dir(&all)?;
        let all = all.canonicalize()?;
        let is_elsewhere = cargo.is_none();
        let cargo = cargo.unwrap_or_else(|| all.join("crates of others"));
        let place = Self { root: all.join(root), cargo, all, is_elsewhere };
        let mut clone = Command::new("git");
        said(clone.args(["clone", "--quiet", "--no-checkout"]).args([&source.repository, &place.root]))?;
        let mut checkout = Command::new("git");
        said(checkout.current_dir(&place.root).args(["checkout", "--quiet", "--detach", &source.commit]))?;
        Ok(place)
    }

    /// The cargo that the commit asks for, with nothing of the one that built this program.
    fn cargo(&self, source: &Source) -> Command {
        let mut cargo = Command::new("cargo");
        let is_of_cargo = |name: &OsString| {
            name.to_string_lossy().starts_with("CARGO")
                || ["RUSTFLAGS", "RUSTUP_TOOLCHAIN"].iter().any(|own| name == own)
        };
        for (name, _) in env::vars_os().filter(|(name, _)| is_of_cargo(name)) {
            cargo.env_remove(name);
        }
        cargo.current_dir(&self.root).env("CARGO_HOME", &self.cargo).env("SOURCE_DATE_EPOCH", &source.time);
        if self.is_elsewhere {
            cargo.envs([("TZ", "Asia/Kathmandu"), ("LC_ALL", "C"), ("USER", "somebody"), ("HOSTNAME", "somewhere")]);
        }
        cargo
    }

    /// What the compiler says that the commit asks for.
    pub fn rustc(&self, arguments: &[&str]) -> Result<String> {
        said(Command::new("rustc").current_dir(&self.root).env_remove("RUSTUP_TOOLCHAIN").args(arguments))
    }

    /// What a command of cargo in this place says. What it builds knows no folder of this computer.
    pub fn run<S: AsRef<OsStr>>(&self, source: &Source, arguments: impl IntoIterator<Item = S>) -> Result<String> {
        let mut forgets = self.root.clone().into_os_string();
        forgets.push("=\n");
        forgets.push(&self.cargo);
        // `cargo budget` tells the crates of others from ours by this name.
        forgets.push("=/.cargo\n");
        // `core` is compiled from there.
        forgets.push(self.rustc(&["--print", "sysroot"])?);
        forgets.push("=/rust");
        let mut cargo = self.cargo(source);
        said(cargo.env("RUSTC_WRAPPER", env::current_exe()?).env(FORGETS, forgets).args(arguments))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if let Err(why) = fs::remove_dir_all(&self.all) {
            eprintln!("{} is still there: {why}", self.all.display());
        }
    }
}

/// Is the compiler, with what it has to leave out.
pub fn compile(forgets: &OsStr) -> Result<ExitCode> {
    let mut arguments = env::args_os().skip(1);
    let mut compiler = Command::new(arguments.next().ok_or("there is no compiler to call")?);
    compiler.args(arguments);
    for folder in forgets.to_str().ok_or("the name of a folder is not a text")?.lines() {
        compiler.arg(format!("--remap-path-prefix={folder}"));
    }
    let code = compiler.status()?.code().and_then(|code| u8::try_from(code).ok());
    Ok(ExitCode::from(code.unwrap_or(1)))
}

/// The files of a release, and also those of its package. The names of these have a `/`.
pub fn release(source: &Source, place: &Place) -> Result<Files> {
    let name = source.name();
    let card = place.root.join("target/card");
    place.run(source, ["libraries"])?;
    let apps = apps(source, place, &card)?;
    let licenses = origins::write(source, place)?;
    fs::create_dir_all(card.join("oxiflipper"))?;
    fs::write(card.join("oxiflipper/licenses.txt"), &licenses)?;

    place.run(source, ["bundle", "--files", "target/card"])?;
    let mut package = Files::new();
    for file in fs::read_dir(place.root.join(format!("target/bundle/oxiflipper-{}", source.version)))? {
        let file = file?;
        package.insert(file.file_name().into_string().map_err(|_| "a name is not a text")?, fs::read(file.path())?);
    }
    // As `oxi update send` and the Flipper do it.
    update::check(&package).map_err(|problem| format!("nobody could install the package: {problem:?}"))?;

    // It fails when a part is too large.
    let budget = place.run(source, ["budget"])?;
    let sizes = sizes::write(&package, &apps, &budget)?;
    let notes = notes::write(source, &fs::read_to_string(place.root.join("docs/install.md"))?)?;

    // The name of a folder ends like this, and qFlipper takes the last letter away without a look at it.
    let folder = (format!("{name}/"), None);
    let inside = package.iter().map(|(file, bytes)| (format!("{name}/{file}"), Some(bytes.clone())));
    let archive = archive(&[folder].into_iter().chain(inside).collect::<Vec<_>>());
    let elf = fs::read(place.root.join("target/bundle/build/thumbv7em-none-eabihf/release/oxiflipper"))?;
    let dfu = package.get("firmware.dfu").ok_or("the package has no firmware")?.clone();
    let mut files = Files::from([
        (format!("{name}.tgz"), gzip(&archive)),
        (format!("{name}.tar"), archive),
        (format!("{name}.dfu"), dfu),
        (format!("{name}.elf"), elf),
        (format!("{name}-theme.tgz"), gzip(&theme(place)?)),
        ("LICENSES.txt".to_owned(), licenses.into_bytes()),
        ("NOTES.md".to_owned(), notes.into_bytes()),
        ("SIZES.md".to_owned(), sizes.into_bytes()),
    ]);
    files.extend(package.into_iter().map(|(file, bytes)| (format!("{name}/{file}"), bytes)));
    Ok(files)
}

/// Our theme for the card of another firmware. The one in the package has its pictures together, which only ours reads.
fn theme(place: &Place) -> Result<Vec<u8>> {
    let mut entries = Vec::new();
    for theme in oxiflipper_themes::find(&place.root.join("themes"))? {
        let files = theme.pack()?.files.into_iter();
        entries.extend(files.map(|(path, file)| (format!("asset_packs/{}/{path}", theme.name), Some(file.bytes))));
    }
    Ok(archive(&entries))
}

/// Makes every app, and puts it where the Flipper looks for it, with its notice beside it.
fn apps(source: &Source, place: &Place, card: &Path) -> Result<Vec<Package>> {
    let into = place.root.join("target/apps");
    // One that is not there any more would stay from the last time.
    if into.exists() {
        packages_in(&into)?.into_iter().try_for_each(fs::remove_file)?;
    }
    place.run(source, ["apps"])?;
    let mut apps = Vec::new();
    for made in packages_in(&into)? {
        let app = Package::open(&made).map_err(|why| format!("{why:?}"))?;
        let folder = card.join("apps").join(app.group);
        fs::create_dir_all(&folder)?;
        fs::write(folder.join(format!("{}.oxi", app.id)), &app.content)?;
        let notice = made.with_extension("txt");
        if notice.exists() {
            fs::copy(notice, folder.join(format!("{}.txt", app.id)))?;
        }
        apps.push(app);
    }
    Ok(apps)
}

fn packages_in(folder: &Path) -> Result<Vec<PathBuf>> {
    let files: std::io::Result<Vec<_>> = fs::read_dir(folder)?.map(|file| Ok(file?.path())).collect();
    let mut packages = files?;
    packages.retain(|file| file.extension().is_some_and(|ending| ending == "oxi"));
    packages.sort();
    Ok(packages)
}

/// What a program wrote, without the end of its last line.
pub fn said(command: &mut Command) -> Result<String> {
    let output = command.stderr(Stdio::inherit()).output()?;
    if !output.status.success() {
        eprint!("{}", String::from_utf8_lossy(&output.stdout));
        return Err(format!("{command:?}: {}", output.status).into());
    }
    Ok(String::from_utf8(output.stdout)?.trim_end().to_owned())
}
