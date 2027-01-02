// SPDX-License-Identifier: GPL-3.0-only

//! The module `flipper`: what a script can know of the device that it is on.

use oxiflipper_script::{Fault, Member, Value, Values};
use oxiflipper_ui::Language;

use super::Ports;
use super::asks::VERSION;
use super::devices::{Called, Device, Job, State, Which};
use super::life::Reply;
use super::things::things;

#[derive(Clone, Copy)]
enum Call {
    Model,
    Name,
    Language,
    Charge,
}

things! {
    Call, Which::Flipper.first();
    Flipper {
        "getModel": Call::Model,
        "getName": Call::Name,
        "getLanguage": Call::Language,
        "getBatteryCharge": Call::Charge,
        ;
        // Scripts ask for it to know what they can use, and that is what Momentum has.
        "firmwareVendor" = Member::Text("momentum"),
        "firmwareName" = Member::Text("Oxiflipper"),
    }
}

#[derive(Default)]
pub struct Flipper;

impl State for Flipper {}

impl Device for Flipper {
    fn module(&mut self, _: &str, values: &mut dyn Values) -> Result<Value, Fault> {
        let flipper = values.new_handle(Thing::Flipper.id(), 0)?;
        let version = values.new_list()?;
        for number in [VERSION.0, VERSION.1] {
            let number = values.new_number(number.into())?;
            values.append(version, number)?;
        }
        values.set(flipper, "jsSdkVersion", version.into())?;
        Ok(flipper.into())
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        called: &Called<'_>,
        _: &mut Option<Job>,
        ports: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        let text = match called.does(find)? {
            Call::Model => "Flipper Zero",
            Call::Name => ports.name,
            // Momentum has no such function, so a script asks whether it is there.
            Call::Language => match ports.language {
                Language::English => "en",
                Language::Portuguese => "pt",
            },
            Call::Charge => {
                let percent = ports.battery.charge().percent.unwrap_or(0);
                return Ok(values.new_number(percent.into())?.into());
            }
        };
        Ok(values.new_text(text.as_bytes())?.into())
    }
}
