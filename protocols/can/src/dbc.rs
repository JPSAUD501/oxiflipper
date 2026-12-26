// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Write};

use crate::{Order, Signal};

/// Who sends and who receives is not known. The format has this name for it.
const NOBODY: &str = "Vector__XXX";

/// A signal and its message as they are in a `.dbc` file, to be copied into one. Nobody said how long the message is, so
/// it has all of its 8 bytes.
#[derive(Clone, Copy, Debug)]
pub struct Dbc<'a>(pub &'a Signal);

impl fmt::Display for Dbc<'_> {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Signal { name, id, bits, is_signed, factor, offset, unit, least, most } = self.0;
        let name = Symbol(name.as_str());
        let (order, sign) = (u8::from(bits.order() == Order::Little), if *is_signed { '-' } else { '+' });
        writeln!(to, "BO_ {} {name}: 8 {NOBODY}", id.dbc())?;
        write!(to, " SG_ {name} : {}|{}@{order}{sign} ", bits.start(), bits.length())?;
        write!(to, "({factor},{offset}) [{least}|{most}] \"")?;
        // A text ends with this sign, and there is no way to have it inside.
        unit.as_str().chars().try_for_each(|letter| to.write_char(if letter == '"' { '\'' } else { letter }))?;
        write!(to, "\" {NOBODY}")
    }
}

/// A name with the letters that the format allows: `Pump_current`.
struct Symbol<'a>(&'a str);

impl fmt::Display for Symbol<'_> {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.starts_with(|first: char| first.is_ascii_digit()) {
            to.write_char('_')?;
        }
        self.0.chars().try_for_each(|letter| to.write_char(if letter.is_ascii_alphanumeric() { letter } else { '_' }))
    }
}
