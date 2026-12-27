// SPDX-License-Identifier: GPL-3.0-only

//! The names that the engine knows by heart. A script finds a method, a global function or the answer of `typeof` here,
//! so none of them takes memory of the script.

use crate::table::{Table, table};

macro_rules! words {
    ($($name:ident $text:literal)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
        #[repr(u8)]
        pub(crate) enum Word {
            $($name),*
        }

        /// The number of each word.
        #[expect(non_upper_case_globals)]
        mod index {
            $(pub const $name: u32 = super::Word::$name as u32;)*
        }

        static TEXTS: Table = table!($($text)*);

        impl Word {
            pub fn from_index(index: u32) -> Self {
                match index {
                    $(index::$name => Self::$name,)*
                    _ => Self::Undefined,
                }
            }
        }
    };
}

words! {
    Undefined "undefined"
    Null "null"
    True "true"
    False "false"
    Empty ""

    Number "number"
    String "string"
    Boolean "boolean"
    ObjectType "object"
    Function "function"

    // What every object of a kind is as a text.
    ObjectText "[object Object]"
    BufferText "[object ArrayBuffer]"

    // From here to `Value`, what a script finds without an object.
    Global "global"
    NaN "NaN"
    Infinity "Infinity"
    Object "Object"
    Array "Array"
    ToNumber "Number"
    ToText "String"
    ToBoolean "Boolean"
    IsFinite "isFinite"
    ParseFloat "parseFloat"
    Chr "chr"
    Die "die"
    Gc "gc"
    IsNan "isNaN"
    ParseInt "parseInt"
    ArrayBuffer "ArrayBuffer"
    Uint8Array "Uint8Array"
    Int8Array "Int8Array"
    Uint16Array "Uint16Array"
    Int16Array "Int16Array"
    Uint32Array "Uint32Array"
    Int32Array "Int32Array"
    Error "Error"
    TypeError "TypeError"
    RangeError "RangeError"
    SyntaxError "SyntaxError"
    ReferenceError "ReferenceError"
    EvalError "EvalError"
    UriError "URIError"
    AggregateError "AggregateError"

    Value "value"
    Create "create"
    DefineProperty "defineProperty"
    Apply "apply"
    ToString "toString"
    ToLocaleString "toLocaleString"
    ToFixed "toFixed"
    ToPrecision "toPrecision"
    ToExponential "toExponential"
    IsArray "isArray"
    Length "length"
    At "at"
    CharCodeAt "charCodeAt"
    IndexOf "indexOf"
    Slice "slice"
    ToUpperCase "toUpperCase"
    ToLowerCase "toLowerCase"
    Push "push"
    Splice "splice"
    ByteLength "byteLength"
    Buffer "buffer"
    Name "name"
    Message "message"
    Constructor "constructor"
    Prototype "prototype"
    Cause "cause"
    Errors "errors"
    Stack "stack"
    ValueOf "valueOf"

    // From here on, what reaches into the firmware on Momentum, and is not here.
    Ffi "ffi"
    FfiAddress "ffi_address"
    FfiCbFree "ffi_cb_free"
    GetMjs "getMJS"
    GetPtr "getPtr"
    Mkstr "mkstr"
    S2o "s2o"
}

impl Word {
    pub fn text(self) -> &'static str {
        TEXTS.text(self as usize)
    }

    pub fn find(text: &[u8]) -> Option<Self> {
        TEXTS.find(text).map(|index| Self::from_index(index as u32))
    }

    /// Whether a script finds it without an object.
    pub fn is_global(self) -> bool {
        self >= Self::Global && self < Self::Value
    }

    /// Whether it makes errors of a kind.
    pub fn is_error(self) -> bool {
        self >= Self::Error && self <= Self::AggregateError
    }

    /// The bytes of an element, and whether it has a sign, if it makes typed arrays.
    pub fn view(self) -> Option<(u8, bool)> {
        Some(match self {
            Self::Uint8Array => (1, false),
            Self::Int8Array => (1, true),
            Self::Uint16Array => (2, false),
            Self::Int16Array => (2, true),
            Self::Uint32Array => (4, false),
            Self::Int32Array => (4, true),
            _ => return None,
        })
    }

    pub fn is_of_the_firmware(self) -> bool {
        self >= Self::Ffi
    }
}
