// SPDX-License-Identifier: GPL-3.0-only

//! The names that the engine knows by heart. A script finds a method, a global function or the answer of `typeof` here,
//! so none of them takes memory of the script.

macro_rules! words {
    ($($name:ident $text:literal)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
        #[repr(u8)]
        pub(crate) enum Word {
            $($name),*
        }

        const WORDS: &[(&str, Word)] = &[$(($text, Word::$name)),*];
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
    Array "array"
    Function "function"
    ForeignPtr "foreign_ptr"
    ArrayBuf "array_buf"
    DataView "data_view"

    // From here to `Parent`, what a script finds without an object.
    Global "global"
    NaN "NaN"
    Object "Object"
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

    Parent "__p"
    Value "value"
    Create "create"
    DefineProperty "defineProperty"
    Apply "apply"
    ToString "toString"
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
    pub fn from_index(index: u32) -> Self {
        WORDS.get(index as usize).map_or(Self::Undefined, |word| word.1)
    }

    pub fn text(self) -> &'static str {
        WORDS.get(self as usize).map_or("", |word| word.0)
    }

    pub fn find(text: &[u8]) -> Option<Self> {
        WORDS.iter().find(|word| word.0.as_bytes() == text).map(|word| word.1)
    }

    /// Whether a script finds it without an object.
    pub fn is_global(self) -> bool {
        self >= Self::Global && self < Self::Parent
    }

    pub fn is_of_the_firmware(self) -> bool {
        self >= Self::Ffi
    }
}
