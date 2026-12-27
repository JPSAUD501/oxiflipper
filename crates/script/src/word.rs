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

    SymbolType "symbol"
    This "this"
    Super "super"
    Default "default"
    // What `Object.prototype.toString` calls these two.
    TagUndefined "Undefined"
    TagNull "Null"

    // From here to `Value`, what a script finds without an object.
    Global "global"
    NaN "NaN"
    Infinity "Infinity"
    Object "Object"
    Array "Array"
    ToNumber "Number"
    ToText "String"
    ToBoolean "Boolean"
    FunctionType "Function"
    Symbol "Symbol"
    IsFinite "isFinite"
    ParseFloat "parseFloat"
    Chr "chr"
    Die "die"
    Gc "gc"
    IsNan "isNaN"
    ParseInt "parseInt"
    Math "Math"
    Date "Date"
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
    Promise "Promise"
    QueueMicrotask "queueMicrotask"

    Value "value"
    Writable "writable"
    Enumerable "enumerable"
    Configurable "configurable"
    Get "get"
    Set "set"
    Apply "apply"
    Call "call"
    Bind "bind"
    HasOwnProperty "hasOwnProperty"
    IsPrototypeOf "isPrototypeOf"
    PropertyIsEnumerable "propertyIsEnumerable"
    Iterator "iterator"
    AsyncIterator "asyncIterator"
    HasInstance "hasInstance"
    ToPrimitive "toPrimitive"
    ToStringTag "toStringTag"
    For "for"
    KeyFor "keyFor"
    Description "description"
    ToString "toString"
    // The ones of other prototypes. A script finds the first of these three by the name.
    ObjectToString "toString"
    ErrorToString "toString"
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
    Next "next"
    Return "return"
    Throw "throw"
    // Those of an `async` generator, which a script never finds by the name.
    AsyncNext "next"
    AsyncReturn "return"
    AsyncThrow "throw"
    Keys "keys"
    Values "values"
    Entries "entries"
    Raw "raw"
    Done "done"
    // What is above every iterator of the engine, above the generators, and above the `async` ones.
    IteratorType "Iterator"
    Generator "Generator"
    AsyncGenerator "AsyncGenerator"
    RegExp "RegExp"
    Pi "PI"
    Abs "abs"
    Ceil "ceil"
    Floor "floor"
    Max "max"
    Min "min"
    Random "random"
    Round "round"
    Sign "sign"
    Sqrt "sqrt"
    Trunc "trunc"

    // What only the files of the [library](crate::library) find, up to `Ffi`.
    Own "$own"
    Define "$define"
    Walk "$walk"
    Level "$level"
    Parent "$parent"
    Link "$link"
    // What no iterator gives, and is there when it has ended.
    End "$end"
    Job "$job"
    Last "$last"
    Resume "$resume"
    State "$state"
    Help "$help"
    Give "$give"
    // What a function of the host came to that had given a promise. Only the machine calls it.
    Settle "$settle"
    // The object with what texts need from the file of the expressions, and what that needs from its part of the engine.
    Expressions "$expressions"
    Pattern "$pattern"
    Match "$match"
    Read "$read"
    Clock "$clock"
    Curve "$curve"
    Written "$written"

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

    /// Whether it is in a file of the [library](crate::library) and has no object there that a script asks.
    pub fn is_of_promises(self) -> bool {
        matches!(self, Self::Promise | Self::QueueMicrotask)
    }

    /// Whether it makes values of a kind, and has a prototype for them.
    pub fn is_maker(self) -> bool {
        self >= Self::Object && self <= Self::Symbol || self >= Self::ArrayBuffer && self <= Self::AggregateError
    }

    /// Whether it names a symbol that the language gives a meaning.
    pub fn is_symbol(self) -> bool {
        self >= Self::Iterator && self <= Self::ToStringTag
    }

    /// What makes the typed arrays.
    pub const VIEWS: [Self; 6] =
        [Self::Uint8Array, Self::Int8Array, Self::Uint16Array, Self::Int16Array, Self::Uint32Array, Self::Int32Array];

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

    /// Whether [`Machine::do_math`](crate::machine::Machine::do_math) does it.
    pub fn is_of_math(self) -> bool {
        self >= Self::Abs && self <= Self::Trunc
    }

    pub fn is_of_the_library(self) -> bool {
        self >= Self::Own && self < Self::Ffi
    }

    pub fn is_of_the_firmware(self) -> bool {
        self >= Self::Ffi
    }
}
