//! A serde data format reduced to what the numeric types use, for the tests,
//! the proof harnesses and the panic-freedom check of the `serde` feature.
//!
//! A serialized value is one [`Wire`]: an `i32`, an `i64`, or a text of at
//! most [`TEXT_MAX`] bytes. The format is human-readable or not, as its user
//! says, and it never allocates: it shows that the implementations need
//! neither `alloc` nor a format of their own.
//!
//! An error keeps the message serde built ([`to_wire`], [`from_wire`]) or
//! drops it unformatted ([`to_wire_quiet`], [`from_wire_quiet`]). The quiet
//! form is for the proofs and for the panic-freedom check: the messages of
//! serde can print a float, and the float formatting of `core` holds panic
//! paths that have nothing to do with this crate.

#![allow(
    clippy::result_large_err,
    reason = "the error keeps its message in a fixed buffer: the format does not allocate"
)]

use core::fmt::{self, Write};
use core::marker::PhantomData;

use serde::de::{Deserializer, Visitor};
use serde::ser::{Impossible, Serialize, Serializer};

/// The longest text a [`Wire`] holds, and the longest error message kept.
pub const TEXT_MAX: usize = 128;

/// A text in a fixed buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Text {
    bytes: [u8; TEXT_MAX],
    len: usize,
}

impl Text {
    pub const fn new() -> Self {
        Self {
            bytes: [0; TEXT_MAX],
            len: 0,
        }
    }

    pub fn as_str(&self) -> &str {
        self.bytes
            .get(..self.len)
            .and_then(|bytes| core::str::from_utf8(bytes).ok())
            .unwrap_or("")
    }
}

/// Appends, and fails when the buffer is full.
impl Write for Text {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let end = self.len.checked_add(text.len()).ok_or(fmt::Error)?;
        let dst = self.bytes.get_mut(self.len..end).ok_or(fmt::Error)?;
        for (to, from) in dst.iter_mut().zip(text.bytes()) {
            *to = from;
        }
        self.len = end;
        Ok(())
    }
}

/// One serialized value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wire {
    I32(i32),
    I64(i64),
    Text(Text),
}

impl Wire {
    /// The wire form of a text; `None` if it is longer than [`TEXT_MAX`].
    pub fn text(text: &str) -> Option<Self> {
        let mut out = Text::new();
        out.write_str(text).ok()?;
        Some(Self::Text(out))
    }

    /// The text, if the value is one.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text.as_str()),
            _ => None,
        }
    }
}

/// What an error keeps of the message serde built.
pub trait Message: Copy + fmt::Debug + PartialEq {
    fn new(message: &dyn fmt::Display) -> Self;
    fn as_str(&self) -> &str;
}

/// The message, cut to [`TEXT_MAX`] bytes.
impl Message for Text {
    fn new(message: &dyn fmt::Display) -> Self {
        let mut text = Text::new();
        // A message longer than the buffer is cut: the write fails, and
        // what was written before stays.
        let _ = write!(text, "{message}");
        text
    }

    fn as_str(&self) -> &str {
        Text::as_str(self)
    }
}

/// No message: nothing is formatted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quiet;

impl Message for Quiet {
    fn new(_: &dyn fmt::Display) -> Self {
        Quiet
    }

    fn as_str(&self) -> &str {
        ""
    }
}

/// Why a value was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WireError<M = Text>(M);

impl<M: Message> WireError<M> {
    pub fn message(&self) -> &str {
        self.0.as_str()
    }
}

impl<M: Message> fmt::Display for WireError<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl<M: Message> core::error::Error for WireError<M> {}

impl<M: Message> serde::ser::Error for WireError<M> {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self(M::new(&message))
    }
}

impl<M: Message> serde::de::Error for WireError<M> {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self(M::new(&message))
    }
}

/// Serializes one value into a [`Wire`].
pub struct WireSerializer<M = Text> {
    pub human_readable: bool,
    message: PhantomData<M>,
}

/// `value` in the wire format, human-readable or not.
pub fn to_wire<T: Serialize>(value: &T, human_readable: bool) -> Result<Wire, WireError> {
    value.serialize(WireSerializer {
        human_readable,
        message: PhantomData,
    })
}

/// [`to_wire`] with an error that keeps no message.
pub fn to_wire_quiet<T: Serialize>(
    value: &T,
    human_readable: bool,
) -> Result<Wire, WireError<Quiet>> {
    value.serialize(WireSerializer {
        human_readable,
        message: PhantomData,
    })
}

/// A value read back from the wire format.
pub fn from_wire<'de, T: serde::Deserialize<'de>>(
    wire: &'de Wire,
    human_readable: bool,
) -> Result<T, WireError> {
    T::deserialize(WireDeserializer {
        wire,
        human_readable,
        message: PhantomData,
    })
}

/// [`from_wire`] with an error that keeps no message.
pub fn from_wire_quiet<'de, T: serde::Deserialize<'de>>(
    wire: &'de Wire,
    human_readable: bool,
) -> Result<T, WireError<Quiet>> {
    T::deserialize(WireDeserializer {
        wire,
        human_readable,
        message: PhantomData,
    })
}

fn unsupported<T, M: Message>() -> Result<T, WireError<M>> {
    Err(WireError(M::new(
        &"the wire format holds an i32, an i64 or a text",
    )))
}

fn too_long<T, M: Message>() -> Result<T, WireError<M>> {
    Err(WireError(M::new(&"text too long for the wire format")))
}

type No<M> = Impossible<Wire, WireError<M>>;

impl<M: Message> Serializer for WireSerializer<M> {
    type Ok = Wire;
    type Error = WireError<M>;
    type SerializeSeq = No<M>;
    type SerializeTuple = No<M>;
    type SerializeTupleStruct = No<M>;
    type SerializeTupleVariant = No<M>;
    type SerializeMap = No<M>;
    type SerializeStruct = No<M>;
    type SerializeStructVariant = No<M>;

    fn is_human_readable(&self) -> bool {
        self.human_readable
    }

    fn serialize_i32(self, v: i32) -> Result<Wire, WireError<M>> {
        Ok(Wire::I32(v))
    }

    fn serialize_i64(self, v: i64) -> Result<Wire, WireError<M>> {
        Ok(Wire::I64(v))
    }

    fn serialize_str(self, v: &str) -> Result<Wire, WireError<M>> {
        match Wire::text(v) {
            Some(wire) => Ok(wire),
            None => too_long(),
        }
    }

    fn collect_str<T: ?Sized + fmt::Display>(self, value: &T) -> Result<Wire, WireError<M>> {
        let mut text = Text::new();
        match write!(text, "{value}") {
            Ok(()) => Ok(Wire::Text(text)),
            Err(_) => too_long(),
        }
    }

    fn serialize_bool(self, _: bool) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_i8(self, _: i8) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_i16(self, _: i16) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_u8(self, _: u8) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_u16(self, _: u16) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_u32(self, _: u32) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_u64(self, _: u64) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_f32(self, _: f32) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_f64(self, _: f64) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_char(self, _: char) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_bytes(self, _: &[u8]) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_none(self) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_some<T: ?Sized + Serialize>(self, _: &T) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_unit(self) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: &T,
    ) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<Wire, WireError<M>> {
        unsupported()
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<No<M>, WireError<M>> {
        unsupported()
    }
    fn serialize_tuple(self, _: usize) -> Result<No<M>, WireError<M>> {
        unsupported()
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<No<M>, WireError<M>> {
        unsupported()
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<No<M>, WireError<M>> {
        unsupported()
    }
    fn serialize_map(self, _: Option<usize>) -> Result<No<M>, WireError<M>> {
        unsupported()
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<No<M>, WireError<M>> {
        unsupported()
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<No<M>, WireError<M>> {
        unsupported()
    }
}

/// Reads one value back from a [`Wire`].
pub struct WireDeserializer<'de, M = Text> {
    pub wire: &'de Wire,
    pub human_readable: bool,
    message: PhantomData<M>,
}

impl<'de, M: Message> Deserializer<'de> for WireDeserializer<'de, M> {
    type Error = WireError<M>;

    fn is_human_readable(&self) -> bool {
        self.human_readable
    }

    /// Whatever the type asks for, it is shown what the wire holds: a type
    /// that expects something else refuses it.
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, WireError<M>> {
        match self.wire {
            Wire::I32(v) => visitor.visit_i32(*v),
            Wire::I64(v) => visitor.visit_i64(*v),
            Wire::Text(text) => visitor.visit_str(text.as_str()),
        }
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct map struct enum identifier ignored_any
    }
}
