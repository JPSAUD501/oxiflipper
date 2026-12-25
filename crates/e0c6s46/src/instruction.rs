// SPDX-License-Identifier: GPL-3.0-only

/// What a word tells the chip to do. The names of the manual are beside those that say something else here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Instruction {
    /// PSET: the bank and the page of the jump that comes next.
    Page(u8),
    Jump(When, u8),
    /// JPBA
    JumpToBa,
    Call(u8),
    /// CALZ: the same, to page 0.
    CallZero(u8),
    Return,
    /// RETS
    ReturnAndSkip,
    /// RETD: it also stores a pair at X.
    ReturnWith(u8),
    Halt,
    /// NOP5 and NOP7.
    Nothing(u32),
    /// The two lower digits of an index.
    LoadIndex(Index, u8),
    /// LBPX: a pair at X, and X goes on by two.
    StorePair(u8),
    AddToPart(Part, u8),
    ComparePart(Part, u8),
    LoadPart(Part, Place),
    ReadPart(Place, Part),
    /// LD, and LDPX or LDPY when an index goes on by one.
    Load(Place, Value, Option<Index>),
    Combine(Operation, Place, Value),
    Compare(Place, Value),
    /// FAN
    Test(Place, Value),
    /// RLC
    RotateLeft(Place),
    /// RRC
    RotateRight(Place),
    /// ACPX and ACPY
    AddAndStep(Index, Place),
    /// SCPX and SCPY
    SubtractAndStep(Index, Place),
    /// SET F
    SetFlags(u8),
    /// RST F
    KeepFlags(u8),
    Increment(u8),
    Decrement(u8),
    /// LD Mn, A or B
    Store(u8, Place),
    /// LD A or B, Mn
    Fetch(Place, u8),
    Push(Kept),
    Pop(Kept),
    /// DEC SP
    StackDown,
    /// INC SP
    StackUp,
    LoadStack(Half, Place),
    ReadStack(Place, Half),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum When {
    Always,
    Carry,
    NoCarry,
    Zero,
    NotZero,
}

/// Where a digit is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    A,
    B,
    /// In the memory, where X points to.
    AtX,
    AtY,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Value {
    Of(Place),
    Is(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Operation {
    Add,
    AddWithCarry,
    Subtract,
    SubtractWithCarry,
    And,
    Or,
    Xor,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Index {
    X,
    Y,
}

/// One digit of an index, by how many bits are under it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    pub index: Index,
    pub shift: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Half {
    High,
    Low,
}

/// What goes on the stack.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kept {
    Of(Place),
    Part(Part),
    Flags,
}

const fn part(index: Index, shift: u8) -> Part {
    Part { index, shift }
}

const XP: Part = part(Index::X, 8);
const XH: Part = part(Index::X, 4);
const XL: Part = part(Index::X, 0);
const YP: Part = part(Index::Y, 8);
const YH: Part = part(Index::Y, 4);
const YL: Part = part(Index::Y, 0);

impl Place {
    const fn of(bits: u8) -> Self {
        match bits & 3 {
            0 => Self::A,
            1 => Self::B,
            2 => Self::AtX,
            _ => Self::AtY,
        }
    }
}

impl Kept {
    const fn of(number: u8) -> Option<Self> {
        Some(match number {
            0..=3 => Self::Of(Place::of(number)),
            4 => Self::Part(XP),
            5 => Self::Part(XH),
            6 => Self::Part(XL),
            7 => Self::Part(YP),
            8 => Self::Part(YH),
            9 => Self::Part(YL),
            10 => Self::Flags,
            _ => return None,
        })
    }
}

impl Instruction {
    /// None is a word that the manual does not know, or SLP, which this chip does not have.
    pub fn decode(word: u16) -> Option<Self> {
        use Operation::{Add, AddWithCarry, And, Or, Subtract, SubtractWithCarry, Xor};
        let (step, middle, low) = (word as u8, (word >> 4) as u8 & 0xF, word as u8 & 0xF);
        // Two places in one digit, and a place with a number after it.
        let (to, other) = (Place::of(low >> 2), Value::Of(Place::of(low)));
        let (wide, number) = (Place::of(middle), Value::Is(low));
        let place = Place::of(low);
        Some(match word >> 8 {
            0x0 => Self::Jump(When::Always, step),
            0x1 => Self::ReturnWith(step),
            0x2 => Self::Jump(When::Carry, step),
            0x3 => Self::Jump(When::NoCarry, step),
            0x4 => Self::Call(step),
            0x5 => Self::CallZero(step),
            0x6 => Self::Jump(When::Zero, step),
            0x7 => Self::Jump(When::NotZero, step),
            0x8 => Self::LoadIndex(Index::Y, step),
            0x9 => Self::StorePair(step),
            0xA => match middle {
                0x0 => Self::AddToPart(XH, low),
                0x1 => Self::AddToPart(XL, low),
                0x2 => Self::AddToPart(YH, low),
                0x3 => Self::AddToPart(YL, low),
                0x4 => Self::ComparePart(XH, low),
                0x5 => Self::ComparePart(XL, low),
                0x6 => Self::ComparePart(YH, low),
                0x7 => Self::ComparePart(YL, low),
                0x8 => Self::Combine(Add, to, other),
                0x9 => Self::Combine(AddWithCarry, to, other),
                0xA => Self::Combine(Subtract, to, other),
                0xB => Self::Combine(SubtractWithCarry, to, other),
                0xC => Self::Combine(And, to, other),
                0xD => Self::Combine(Or, to, other),
                0xE => Self::Combine(Xor, to, other),
                // The manual writes the same place twice, and does not say what two that differ do.
                _ => Self::RotateLeft(to),
            },
            0xB => Self::LoadIndex(Index::X, step),
            0xC => match middle >> 2 {
                0 => Self::Combine(Add, wide, number),
                1 => Self::Combine(AddWithCarry, wide, number),
                2 => Self::Combine(And, wide, number),
                _ => Self::Combine(Or, wide, number),
            },
            0xD => match middle >> 2 {
                0 => Self::Combine(Xor, wide, number),
                1 => Self::Combine(SubtractWithCarry, wide, number),
                2 => Self::Test(wide, number),
                _ => Self::Compare(wide, number),
            },
            0xE => match (middle, low >> 2) {
                (0x0..=0x3, _) => Self::Load(wide, number, None),
                (0x4 | 0x5, _) => Self::Page(step & 0x1F),
                (0x6, _) => Self::Load(Place::AtX, number, Some(Index::X)),
                (0x7, _) => Self::Load(Place::AtY, number, Some(Index::Y)),
                (0x8, 0) => Self::LoadPart(XP, place),
                (0x8, 1) => Self::LoadPart(XH, place),
                (0x8, 2) => Self::LoadPart(XL, place),
                (0x8, _) => Self::RotateRight(place),
                (0x9, 0) => Self::LoadPart(YP, place),
                (0x9, 1) => Self::LoadPart(YH, place),
                (0x9, 2) => Self::LoadPart(YL, place),
                (0xA, 0) => Self::ReadPart(place, XP),
                (0xA, 1) => Self::ReadPart(place, XH),
                (0xA, 2) => Self::ReadPart(place, XL),
                (0xB, 0) => Self::ReadPart(place, YP),
                (0xB, 1) => Self::ReadPart(place, YH),
                (0xB, 2) => Self::ReadPart(place, YL),
                (0xC, _) => Self::Load(to, other, None),
                (0xE, _) => Self::Load(to, other, Some(Index::X)),
                (0xF, _) => Self::Load(to, other, Some(Index::Y)),
                _ => return None,
            },
            _ => match (middle, low) {
                (0x0, _) => Self::Compare(to, other),
                (0x1, _) => Self::Test(to, other),
                (0x2, 0x8..=0xB) => Self::AddAndStep(Index::X, place),
                (0x2, 0xC..=0xF) => Self::AddAndStep(Index::Y, place),
                (0x3, 0x8..=0xB) => Self::SubtractAndStep(Index::X, place),
                (0x3, 0xC..=0xF) => Self::SubtractAndStep(Index::Y, place),
                (0x4, _) => Self::SetFlags(low),
                (0x5, _) => Self::KeepFlags(low),
                (0x6, _) => Self::Increment(low),
                (0x7, _) => Self::Decrement(low),
                (0x8, _) => Self::Store(low, Place::A),
                (0x9, _) => Self::Store(low, Place::B),
                (0xA, _) => Self::Fetch(Place::A, low),
                (0xB, _) => Self::Fetch(Place::B, low),
                (0xC, 0xB) => Self::StackDown,
                (0xC, _) => Self::Push(Kept::of(low)?),
                (0xD, 0xB) => Self::StackUp,
                (0xD, 0xE) => Self::ReturnAndSkip,
                (0xD, 0xF) => Self::Return,
                (0xD, _) => Self::Pop(Kept::of(low)?),
                (0xE, 0x0..=0x3) => Self::LoadStack(Half::High, place),
                (0xE, 0x4..=0x7) => Self::ReadStack(place, Half::High),
                (0xE, 0x8) => Self::JumpToBa,
                (0xF, 0x0..=0x3) => Self::LoadStack(Half::Low, place),
                (0xF, 0x4..=0x7) => Self::ReadStack(place, Half::Low),
                (0xF, 0x8) => Self::Halt,
                (0xF, 0xB) => Self::Nothing(5),
                (0xF, 0xF) => Self::Nothing(7),
                _ => return None,
            },
        })
    }

    pub const fn cycles(self) -> u32 {
        match self {
            Self::Nothing(cycles) => cycles,
            Self::ReturnWith(_) | Self::ReturnAndSkip => 12,
            Self::Call(_)
            | Self::CallZero(_)
            | Self::Return
            | Self::AddToPart(..)
            | Self::ComparePart(..)
            | Self::Combine(..)
            | Self::Compare(..)
            | Self::Test(..)
            | Self::RotateLeft(_)
            | Self::AddAndStep(..)
            | Self::SubtractAndStep(..)
            | Self::SetFlags(_)
            | Self::KeepFlags(_)
            | Self::Increment(_)
            | Self::Decrement(_) => 7,
            Self::Page(_)
            | Self::Jump(..)
            | Self::JumpToBa
            | Self::Halt
            | Self::LoadIndex(..)
            | Self::StorePair(_)
            | Self::LoadPart(..)
            | Self::ReadPart(..)
            | Self::Load(..)
            | Self::RotateRight(_)
            | Self::Store(..)
            | Self::Fetch(..)
            | Self::Push(_)
            | Self::Pop(_)
            | Self::StackDown
            | Self::StackUp
            | Self::LoadStack(..)
            | Self::ReadStack(..) => 5,
        }
    }
}
