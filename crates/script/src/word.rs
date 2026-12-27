// SPDX-License-Identifier: GPL-3.0-only

//! The names that the engine knows by heart. A script finds a method, a global function or the answer of `typeof` here,
//! so none of them takes memory of the script.

use crate::device::Code;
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
    GlobalThis "globalThis"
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
    Uint8ClampedArray "Uint8ClampedArray"
    Uint16Array "Uint16Array"
    Int16Array "Int16Array"
    Uint32Array "Uint32Array"
    Int32Array "Int32Array"
    Float32Array "Float32Array"
    Float64Array "Float64Array"
    DataView "DataView"
    MapType "Map"
    SetType "Set"
    WeakMap "WeakMap"
    WeakSet "WeakSet"
    Error "Error"
    TypeError "TypeError"
    RangeError "RangeError"
    SyntaxError "SyntaxError"
    ReferenceError "ReferenceError"
    EvalError "EvalError"
    UriError "URIError"
    AggregateError "AggregateError"
    // From here to `TypedArray`, what a part of the library has: see `Part::of_global`.
    RegExp "RegExp"
    Promise "Promise"
    QueueMicrotask "queueMicrotask"
    Json "JSON"
    TextEncoder "TextEncoder"
    TextDecoder "TextDecoder"
    Btoa "btoa"
    Atob "atob"
    EncodeUriComponent "encodeURIComponent"
    EncodeUri "encodeURI"
    DecodeUriComponent "decodeURIComponent"
    DecodeUri "decodeURI"
    StructuredClone "structuredClone"

    // What all typed arrays have in common. No script finds it by its name.
    TypedArray "TypedArray"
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
    ByteOffset "byteOffset"
    BytesPerElement "BYTES_PER_ELEMENT"
    IsView "isView"
    Add "add"
    Clear "clear"
    Delete "delete"
    Has "has"
    Size "size"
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
    With "with"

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
    Fill "$fill"
    LibraryWith "$with"
    Change "$change"
    Kin "$kin"
    Step "$step"
    Seat "$seat"
    Copy "$copy"
    Peek "$peek"
    Poke "$poke"
    Parse "$parse"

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
        self >= Self::Global && self < Self::TypedArray
    }

    /// Whether it makes errors of a kind.
    pub fn is_error(self) -> bool {
        self >= Self::Error && self <= Self::AggregateError
    }

    /// Whether it makes values of a kind, and has a prototype for them.
    pub fn is_maker(self) -> bool {
        self >= Self::Object && self <= Self::Symbol
            || self >= Self::ArrayBuffer && self <= Self::AggregateError
            || self == Self::TypedArray
    }

    /// Whether it names a symbol that the language gives a meaning.
    pub fn is_symbol(self) -> bool {
        self >= Self::Iterator && self <= Self::ToStringTag
    }

    /// The kind of a view, if it makes one: see [`View`](crate::view::View).
    pub fn view(self) -> Option<u8> {
        (self >= Self::Uint8Array && self <= Self::DataView).then(|| self as u8 - Self::Uint8Array as u8)
    }

    /// Whether it makes typed arrays.
    pub fn is_typed(self) -> bool {
        self.view().is_some() && self != Self::DataView
    }

    /// The kind of a table, if it makes one: see [`Machine::new_table`](crate::machine::Machine::new_table).
    pub fn table(self) -> Option<u8> {
        (self >= Self::MapType && self <= Self::WeakSet).then(|| self as u8 - Self::MapType as u8)
    }

    /// Whether what it makes says its name to `Object.prototype.toString`.
    pub fn is_tagged(self) -> bool {
        matches!(self, Self::Symbol | Self::ArrayBuffer | Self::TypedArray)
            || self >= Self::DataView && self <= Self::WeakSet
    }

    /// Whether [`Machine::do_math`](crate::machine::Machine::do_math) does it.
    pub fn is_of_math(self) -> bool {
        self >= Self::Abs && self <= Self::Trunc
    }

    /// The code that does it, if that is a file of its own.
    pub fn code(self) -> Option<Code> {
        Some(match self {
            Self::Pattern | Self::Match | Self::Read => Code::Expressions,
            Self::Add | Self::Clear | Self::Delete | Self::Get | Self::Has | Self::Set | Self::Step => Code::Tables,
            Self::Change | Self::Seat | Self::Peek | Self::Poke | Self::Parse => Code::Seldom,
            Self::ToFixed | Self::ToPrecision | Self::ToExponential | Self::For | Self::KeyFor => Code::Seldom,
            _ => return None,
        })
    }

    pub fn is_of_the_library(self) -> bool {
        self >= Self::Own && self < Self::Ffi
    }

    pub fn is_of_the_firmware(self) -> bool {
        self >= Self::Ffi
    }
}
