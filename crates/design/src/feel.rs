// SPDX-License-Identifier: GPL-3.0-only

/// Where the keys are on a picture. What is another between two of them is what a key did, and how that feels: see
/// [`Cue`](crate::Cue). A picture says it by itself as its pieces are drawn, so no screen has to.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Feel {
    pub at: Option<Place>,
    /// The switch that is selected, and whether it is on.
    pub switch: Option<bool>,
    /// How many letters or digits there are, where the keys type.
    pub typed: Option<usize>,
    /// The values that are selected, in short.
    pub values: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    pub at: usize,
    /// Of so many that go around at their ends, or 0 where they do not.
    pub of: usize,
}

impl Place {
    /// Whether this is an end that was reached, or gone past, from there. With two or three of them there is no way
    /// around that anybody would notice.
    pub const fn is_end_from(self, before: Self) -> bool {
        const FEW: usize = 4;
        self.of == before.of && self.of >= FEW && self.at.abs_diff(before.at) == self.of - 1
    }
}
