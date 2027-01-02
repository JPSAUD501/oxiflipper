// SPDX-License-Identifier: GPL-3.0-only

//! What every script asks for a few times and no more: what it finds as it starts, its modules, its other files, and whether
//! it fits here. So the code for that is a file of its own, which makes room for something else when all of it is there.

use oxiflipper_script::{CallId, Fault, List, Object, Part, ScriptDoor, Text, Value, Values};

use super::devices::Which;
use super::host::{Call, Fits as Asked, Thing};
use super::life::{Life, Reach, Reply, Wait, Wants, is_said, path, refuse, unsaid};
use super::texts::{apart, cut, parts};
use crate::names::plain;
use crate::work::{Fits, Refusal, Short, Use};

/// Does a call, and gives what the script gets for it.
type Does = fn(&mut Life, &mut dyn Values, Call, CallId, &mut Reach<'_, '_>) -> Result<Reply, Fault>;

/// The code for what is asked here.
#[derive(Clone, Copy)]
pub struct Asks {
    /// Puts what every script finds in its memory, before its first line runs.
    pub furnishes: fn(&mut Life, &mut dyn ScriptDoor) -> Result<(), Fault>,
    /// Does this call, which is one of these.
    pub does: Does,
}

pub const ASKS: Asks = Asks { furnishes, does };

/// The version of Momentum's interface for scripts that this is like.
pub const VERSION: (u32, u32) = (1, 0);

/// What a script can ask for by a name of its own. Whoever brings one of the modules brings all that is told of it here, and
/// adds its name. Momentum also knows `spi` and `vgm`, which nothing here does yet, and `ffi`, which nothing here will: a
/// script reaches nothing but what it is given.
const FEATURES: &str = "baseline gpio-pwm gui-widget serial-framing gui-widget-extras blebeacon i2c subghz usbdisk \
    gui-textinput-illegalsymbols storage-virtual usbdisk-createimage badusb-mouse notification-custom";

fn furnishes(life: &mut Life, script: &mut dyn ScriptDoor) -> Result<(), Fault> {
    Part::ALL.into_iter().for_each(|part| script.offer(part, true));
    let values = script.values().ok_or(Fault::Busy)?;
    let loaded = values.new_object()?;
    life.now.loaded = Some(values.keep(loaded.into())?);
    let global = values.global();
    values.set(global, "console", Thing::Console.id().into())?;
    let path = life.path.as_str();
    let folder = apart(path).map_or("", |apart| apart.0);
    for (name, text) in [("__filename", path), ("__dirname", folder)] {
        let text = values.new_text(text.as_bytes())?;
        values.set(global, name, text)?;
    }
    Ok(())
}

fn does(
    life: &mut Life,
    values: &mut dyn Values,
    call: Call,
    id: CallId,
    reach: &mut Reach<'_, '_>,
) -> Result<Reply, Fault> {
    let asked = match call {
        Call::Require => return require(life, values),
        Call::Load => return load(life, values, id),
        Call::SaidLine => {
            if let Some(value) = values.given(0).filter(|value| !value.is_nothing()) {
                reach.printed.new_line("");
                // What has no text is not worth an error here.
                _ = values.show(value, &mut |bytes| reach.printed.write(bytes));
            }
            return Ok(Value::UNDEFINED.into());
        }
        Call::Fits(asked) => asked,
        _ => return Err(Refusal::Later.fault()),
    };
    let fits = match asked {
        Asked::CheckFeatures | Asked::HasFeatures => lacks(values)?.map(Fits::Lacks),
        Asked::CheckVersion | Asked::IsVersion | Asked::HowVersion => version(values)?,
    };
    Ok(match asked {
        Asked::CheckVersion | Asked::CheckFeatures if fits.is_some() && !life.now.is_sure => {
            life.fits = fits;
            Reply::Waits(Wait::Fits)
        }
        Asked::CheckVersion | Asked::CheckFeatures => Value::UNDEFINED.into(),
        Asked::IsVersion | Asked::HasFeatures => Value::bool(fits.is_none()).into(),
        Asked::HowVersion => {
            let words = match fits {
                None => "compatible",
                Some(Fits::Older(..)) => "firmwareTooNew",
                Some(_) => "firmwareTooOld",
            };
            values.new_text(words.as_bytes())?.into()
        }
    })
}

/// How many calls are open at most when a file is loaded, so that there is room for what that calls.
const LOADS: usize = 8;

fn load(life: &mut Life, values: &mut dyn Values, call: CallId) -> Result<Reply, Fault> {
    life.file = path(values, life.path.as_str())?;
    let names: Option<Object> = values.argument(1)?;
    if life.calls.count >= LOADS {
        return Err(Refusal::TooMany.fault());
    }
    let mut path = None;
    if names.is_none() {
        // With names of its own it runs again each time.
        if let Some(value) = kept(life, values, life.file.as_str())? {
            return Ok(value.into());
        }
        let text = values.new_text(life.file.as_str().as_bytes())?;
        path = Some(values.keep(text)?);
    }
    life.now.wants = Some(Wants::File { call, names, path });
    Ok(Reply::Later)
}

/// What was kept under this name.
fn kept(life: &Life, values: &mut dyn Values, name: &str) -> Result<Option<Value>, Fault> {
    let loaded = life.now.loaded.as_ref().and_then(|kept| values.read_as::<Object>(values.kept(kept)));
    let value = loaded.map(|loaded| values.get(loaded, name)).transpose()?;
    Ok(value.filter(|value| *value != Value::UNDEFINED))
}

/// Says which module the script gets, or gives the one that it has. A new one may need the place of this code, so what
/// [`Life`] does with it comes after.
fn require(life: &mut Life, values: &mut dyn Values) -> Result<Reply, Fault> {
    let name: Text = values.argument(0)?;
    let name: Short = cut(values.text(name));
    let name = plain(name.as_str());
    let Some(which) = Which::find(name) else { return Err(refuse(values, Refusal::NoModule, name)) };
    if !which.is_here() {
        return Err(refuse(values, Refusal::Later, name));
    }
    let does = Use::of(name);
    is_said(&mut life.now, values, does, name)?;
    if let Some(one) = does.filter(|one| !life.now.has.have(*one)) {
        return Err(unsaid(&mut life.now, values, one, name));
    }
    if let Some(value) = kept(life, values, name)? {
        return Ok(value.into());
    }
    life.now.required = Some(which);
    Ok(Reply::More)
}

/// How the version that the script wants is to ours, when they do not fit.
fn version(values: &dyn Values) -> Result<Option<Fits>, Fault> {
    // Below 0 is older than anything, and no error.
    let number = |at| values.argument(at).map(|number: f64| number as u32);
    let wanted = (number(0)?, number(1)?);
    let (major, minor) = wanted;
    Ok(match wanted {
        _ if major == VERSION.0 && minor <= VERSION.1 => None,
        _ if wanted > VERSION => Some(Fits::Newer(major, minor)),
        _ => Some(Fits::Older(major, minor)),
    })
}

/// The first feature that the script wants and that is not here.
fn lacks(values: &dyn Values) -> Result<Option<Short>, Fault> {
    let wanted: Value = values.argument(0)?;
    let (count, all) = match values.read_as::<Text>(wanted) {
        Some(_) => (1, None),
        None => {
            let all: List = values.argument(0)?;
            (values.length(all), Some(all))
        }
    };
    for at in 0..count {
        let name = all.map_or(wanted, |all| values.element(all, at));
        let name = values.read_as::<Text>(name).ok_or(Fault::BadArgument(0))?;
        let name = values.text(name);
        if !parts(FEATURES, b' ').any(|one| one.as_bytes() == name) {
            return Ok(Some(cut(name)));
        }
    }
    Ok(None)
}
