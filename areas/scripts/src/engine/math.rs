// SPDX-License-Identifier: GPL-3.0-only

//! The module `math`.

use oxiflipper_ports::Random;
use oxiflipper_script::{Code, Fault, Member, Value, Values};

use super::Ports;
use super::devices::{Called, Device, Job, State, Which};
use super::life::Reply;
use super::machine::Extra;
use super::things::things;

#[derive(Clone, Copy)]
enum Call {
    Of(fn(f64) -> f64),
    OfTwo(fn(f64, f64) -> f64),
    /// The one with this number of the engine's own [curves](oxiflipper_script::Curves), and how many values it takes.
    Curve(u8, u8),
    IsEqual,
    Random,
}

things! {
    Call, Which::Math.first();
    Math {
        "isEqual": Call::IsEqual,
        "abs": Call::Of(libm::fabs),
        "acos": Call::Curve(5, 1),
        "acosh": Call::Curve(18, 1),
        "asin": Call::Curve(4, 1),
        "asinh": Call::Curve(17, 1),
        "atan": Call::Curve(6, 1),
        "atan2": Call::Curve(7, 2),
        "atanh": Call::Curve(19, 1),
        "cbrt": Call::Curve(16, 1),
        "ceil": Call::Of(libm::ceil),
        "clz32": Call::Of(|number| f64::from((number as i64 as u32).leading_zeros())),
        "cos": Call::Curve(2, 1),
        "exp": Call::Curve(8, 1),
        "floor": Call::Of(libm::floor),
        "log": Call::Curve(9, 1),
        "max": Call::OfTwo(f64::max),
        "min": Call::OfTwo(f64::min),
        "pow": Call::Curve(0, 2),
        "random": Call::Random,
        "sign": Call::Of(|number| if number == 0.0 || number.is_nan() { number } else { number.signum() }),
        "sin": Call::Curve(1, 1),
        "sqrt": Call::Curve(15, 1),
        "trunc": Call::Of(libm::trunc),
        ;
        "PI" = Member::Number(core::f64::consts::PI),
        "E" = Member::Number(core::f64::consts::E),
        "EPSILON" = Member::Number(f64::EPSILON),
    }
}

/// Numbers by chance, which a script can want very many of. They begin with one that nobody can guess, and are no secret.
#[derive(Default)]
pub struct Math(u32);

impl Math {
    fn next(&mut self, random: &dyn Random, time: u64) -> u32 {
        if self.0 == 0 {
            let mut bytes = [0; 4];
            let first = random.fill(&mut bytes).map_or(time as u32, |()| u32::from_le_bytes(bytes));
            self.0 = first.max(1);
        }
        // Marsaglia's xorshift, which gives every number but 0 before one comes again.
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

impl State for Math {}

impl Device for Math {
    fn module(&mut self, _: &str, _: &mut dyn Values) -> Result<Value, Fault> {
        Ok(Thing::Math.id().into())
    }

    /// The engine has room for so little at every call.
    fn room(&self, _: &dyn Values, _: &Called<'_>) -> (usize, usize) {
        (0, 0)
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        called: &Called<'_>,
        _: &mut Option<Job>,
        ports: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        let given = |at| values.argument::<f64>(at);
        let number = match called.does(find)? {
            Call::Of(does) => does(given(0)?),
            Call::OfTwo(does) => does(given(0)?, given(1)?),
            Call::Curve(which, count) => {
                let (number, other) = (given(0)?, if count > 1 { given(1)? } else { 0.0 });
                let Some(curves) = called.kit.loaded.curves else { return Ok(Reply::Needs(Extra::Code(Code::Curves))) };
                curves(which, number, other)
            }
            Call::IsEqual => return Ok(Value::bool(libm::fabs(given(0)? - given(1)?) <= given(2)?).into()),
            Call::Random => f64::from(self.next(ports.random, called.now)) / 4_294_967_296.0,
        };
        Ok(values.new_number(number)?.into())
    }
}
