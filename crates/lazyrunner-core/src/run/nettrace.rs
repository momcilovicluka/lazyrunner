//! The nettrace stream an EventPipe session sends (#119), as TraceEvent's `NetTraceFormat_v5.md` lays it out: the
//! magic `Nettrace`, the FastSerialization header, then objects - each `BeginPrivateObject`, its type (another
//! object: a null type, its version, its oldest reader's version and its name), its payload and `EndObject` - until a
//! `NullReference` ends the stream. The `Trace` object comes first; then blocks, each its size, padding to a 4-byte
//! offset and its bytes. A `MetadataBlock`'s events describe the kinds of events - their provider, name and fields -
//! and an `EventBlock`'s events refer to them by id, their headers compressed: a flags byte says which fields follow,
//! the rest carry over from the event before in the block. Stack and sequence point blocks are skipped.

use std::collections::HashMap;
use std::io::{self, Read};

const MAGIC: &[u8; 8] = b"Nettrace";
const SERIALIZATION: &[u8] = b"!FastSerialization.1";
const NULL_REFERENCE: u8 = 1;
const BEGIN_PRIVATE_OBJECT: u8 = 5;
const END_OBJECT: u8 = 6;
const TRACE: &str = "Trace";
const METADATA_BLOCK: &str = "MetadataBlock";
const EVENT_BLOCK: &str = "EventBlock";
/// The Trace object's fields: a SYSTEMTIME, the QPC at that time and its frequency, then four ints.
const TRACE_FIELDS: usize = 48;
/// An object's type name is short; a block isn't larger than this.
const LONGEST_NAME: usize = 64;
const LARGEST_BLOCK: usize = 64 << 20;
/// A block's header: its size, flags, the oldest and newest timestamps.
const BLOCK_HEADER: usize = 20;
const COMPRESSED: u16 = 1;
/// The compressed header's flags.
const HAS_METADATA_ID: u8 = 1;
const HAS_SEQUENCE: u8 = 2;
const HAS_THREAD: u8 = 4;
const HAS_STACK: u8 = 8;
const HAS_ACTIVITY: u8 = 16;
const HAS_RELATED_ACTIVITY: u8 = 32;
const HAS_PAYLOAD_SIZE: u8 = 128;
const GUID: usize = 16;
/// An uncompressed header's fields after its size: ids, threads, stack, timestamp, the two activities, payload size.
const UNCOMPRESSED_HEADER: usize = 4 + 4 + 8 + 8 + 4 + 4 + 8 + GUID + GUID + 4;
/// The metadata's optional tag (format V5) that describes the fields again, arrays allowed.
const V2_FIELDS: u8 = 2;
/// The deepest nested struct read.
const DEEPEST: usize = 8;

/// The type codes of a field.
const OBJECT: i32 = 1;
const BOOLEAN: i32 = 3;
const CHAR: i32 = 4;
const SBYTE: i32 = 5;
const BYTE: i32 = 6;
const INT16: i32 = 7;
const UINT16: i32 = 8;
const INT32: i32 = 9;
const UINT32: i32 = 10;
const INT64: i32 = 11;
const UINT64: i32 = 12;
const SINGLE: i32 = 13;
const DOUBLE: i32 = 14;
const DECIMAL: i32 = 15;
const DATE_TIME: i32 = 16;
const GUID_CODE: i32 = 17;
const STRING: i32 = 18;
const ARRAY: i32 = 19;

/// What a field holds, as its metadata says.
#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Number(i32),
    Opaque(usize),
    Text,
    Struct(Vec<(String, Kind)>),
    Array(Box<Kind>),
}

/// A kind of event: its provider, name and fields.
#[derive(Clone, Debug, PartialEq)]
struct Meta {
    provider: String,
    name: String,
    fields: Vec<(String, Kind)>,
}

/// A field's value: a number, a text, a struct's fields, or something not read (a GUID, a date, an array).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Text(String),
    Fields(Vec<Field>),
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub value: Value,
}

/// An event: who sent it, its name and its fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub provider: String,
    pub name: String,
    pub fields: Vec<Field>,
}

impl Event {
    /// A field by its name, in the event or in a struct it holds.
    pub fn field(&self, name: &str) -> Option<&Value> {
        find(&self.fields, name)
    }
}

fn find<'a>(fields: &'a [Field], name: &str) -> Option<&'a Value> {
    fields.iter().find(|field| field.name == name).map(|field| &field.value).or_else(|| {
        fields.iter().find_map(|field| match &field.value {
            Value::Fields(inner) => find(inner, name),
            _ => None,
        })
    })
}

fn invalid(why: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.into())
}

/// A nettrace stream being read: where it is (block padding counts from its start) and the kinds of events so far.
pub struct Trace<R> {
    inner: R,
    at: u64,
    kinds: HashMap<u32, Meta>,
}

impl<R: Read> Trace<R> {
    /// The stream from its first byte: its magic and header checked.
    pub fn open(inner: R) -> io::Result<Self> {
        let mut trace = Self { inner, at: 0, kinds: HashMap::new() };
        if trace.bytes(MAGIC.len())? != MAGIC {
            return Err(invalid("not a nettrace stream"));
        }
        let length = trace.int()?;
        if usize::try_from(length).ok() != Some(SERIALIZATION.len())
            || trace.bytes(SERIALIZATION.len())? != SERIALIZATION
        {
            return Err(invalid("not the FastSerialization header"));
        }
        Ok(trace)
    }

    fn bytes(&mut self, count: usize) -> io::Result<Vec<u8>> {
        let mut bytes = vec![0u8; count];
        self.inner.read_exact(&mut bytes)?;
        self.at += count as u64;
        Ok(bytes)
    }

    /// What it reads from.
    pub fn into_inner(self) -> R {
        self.inner
    }

    fn byte(&mut self) -> io::Result<u8> {
        Ok(self.bytes(1)?[0])
    }

    fn int(&mut self) -> io::Result<i32> {
        let bytes = self.bytes(4)?;
        Ok(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn expect(&mut self, tag: u8) -> io::Result<()> {
        match self.byte()? {
            found if found == tag => Ok(()),
            found => Err(invalid(format!("tag {found} where {tag} was due"))),
        }
    }

    /// The next object's events - none for the Trace object or a block that holds none; `None` once the stream ends.
    pub fn next_events(&mut self) -> io::Result<Option<Vec<Event>>> {
        match self.byte()? {
            NULL_REFERENCE => return Ok(None),
            BEGIN_PRIVATE_OBJECT => {}
            tag => return Err(invalid(format!("tag {tag} where an object was due"))),
        }
        self.expect(BEGIN_PRIVATE_OBJECT)?;
        self.expect(NULL_REFERENCE)?;
        let (_version, _oldest_reader) = (self.int()?, self.int()?);
        let length = usize::try_from(self.int()?).ok().filter(|length| *length <= LONGEST_NAME);
        let name =
            String::from_utf8_lossy(&self.bytes(length.ok_or_else(|| invalid("an object's name"))?)?).into_owned();
        self.expect(END_OBJECT)?;
        if name == TRACE {
            self.bytes(TRACE_FIELDS)?;
            self.expect(END_OBJECT)?;
            return Ok(Some(Vec::new()));
        }
        let size = usize::try_from(self.int()?).ok().filter(|size| *size <= LARGEST_BLOCK);
        let size = size.ok_or_else(|| invalid("a block's size"))?;
        let padding = (4 - self.at % 4) % 4;
        self.bytes(padding as usize)?;
        let start = self.at;
        let block = self.bytes(size)?;
        self.expect(END_OBJECT)?;
        let events = match name.as_str() {
            METADATA_BLOCK => {
                for (_, payload) in blobs(&block, start)? {
                    if let Some((id, meta)) = metadata(&payload) {
                        self.kinds.insert(id, meta);
                    }
                }
                Vec::new()
            }
            EVENT_BLOCK => blobs(&block, start)?
                .into_iter()
                .filter_map(|(id, payload)| {
                    let meta = self.kinds.get(&id)?;
                    let fields = decode(&meta.fields, &mut Bytes::new(&payload), 0);
                    Some(Event { provider: meta.provider.clone(), name: meta.name.clone(), fields })
                })
                .collect(),
            _ => Vec::new(),
        };
        Ok(Some(events))
    }
}

/// A slice read from the front.
struct Bytes<'a> {
    rest: &'a [u8],
}

impl<'a> Bytes<'a> {
    fn new(rest: &'a [u8]) -> Self {
        Self { rest }
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.rest.split_at_checked(count)?;
        self.rest = rest;
        Some(taken)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.array()?))
    }

    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.array()?))
    }

    /// A variable-length number: 7 bits a byte, the lowest first, the top bit set while more follow.
    fn var(&mut self) -> Option<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = self.u8()?;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    /// A UTF-16 text up to its closing zero.
    fn text(&mut self) -> Option<String> {
        let mut units = Vec::new();
        loop {
            match self.u16()? {
                0 => return Some(String::from_utf16_lossy(&units)),
                unit => units.push(unit),
            }
        }
    }
}

/// The header fields an event's compressed header can leave out: they carry over from the event before.
#[derive(Default)]
struct Carried {
    metadata_id: u32,
    payload_size: usize,
}

/// A block's events: each one's metadata id and payload. `start` is the block's offset in the stream, which an
/// uncompressed event's padding counts from.
fn blobs(block: &[u8], start: u64) -> io::Result<Vec<(u32, Vec<u8>)>> {
    let mut bytes = Bytes::new(block);
    let header_size = usize::from(bytes.u16().ok_or_else(|| invalid("a block's header"))?);
    let flags = bytes.u16().ok_or_else(|| invalid("a block's flags"))?;
    if header_size < BLOCK_HEADER || bytes.take(header_size - 4).is_none() {
        return Err(invalid("a block's header size"));
    }
    let mut carried = Carried::default();
    let mut events = Vec::new();
    while !bytes.rest.is_empty() {
        let event = if flags & COMPRESSED != 0 {
            compressed(&mut bytes, &mut carried)
        } else {
            uncompressed(&mut bytes, block.len(), start)
        };
        events.push(event.ok_or_else(|| invalid("an event cut short"))?);
    }
    Ok(events)
}

/// An event with a compressed header.
fn compressed(bytes: &mut Bytes, carried: &mut Carried) -> Option<(u32, Vec<u8>)> {
    let flags = bytes.u8()?;
    if flags & HAS_METADATA_ID != 0 {
        carried.metadata_id = u32::try_from(bytes.var()?).ok()?;
    }
    if flags & HAS_SEQUENCE != 0 {
        bytes.var()?;
        bytes.var()?;
        bytes.var()?;
    }
    if flags & HAS_THREAD != 0 {
        bytes.var()?;
    }
    if flags & HAS_STACK != 0 {
        bytes.var()?;
    }
    bytes.var()?;
    if flags & HAS_ACTIVITY != 0 {
        bytes.take(GUID)?;
    }
    if flags & HAS_RELATED_ACTIVITY != 0 {
        bytes.take(GUID)?;
    }
    if flags & HAS_PAYLOAD_SIZE != 0 {
        carried.payload_size = usize::try_from(bytes.var()?).ok()?;
    }
    Some((carried.metadata_id, bytes.take(carried.payload_size)?.to_vec()))
}

/// An event with a full header, padded to a 4-byte offset in the stream after its payload.
fn uncompressed(bytes: &mut Bytes, block: usize, start: u64) -> Option<(u32, Vec<u8>)> {
    bytes.i32()?;
    let header = bytes.take(UNCOMPRESSED_HEADER)?;
    let metadata_id = u32::from_le_bytes(header[..4].try_into().ok()?) & 0x7fff_ffff;
    let size = i32::from_le_bytes(header[UNCOMPRESSED_HEADER - 4..].try_into().ok()?);
    let payload = bytes.take(usize::try_from(size).ok()?)?.to_vec();
    let at = start + (block - bytes.rest.len()) as u64;
    bytes.take(((4 - at % 4) % 4) as usize)?;
    Some((metadata_id, payload))
}

/// A metadata event's payload: the id it gives, the provider, the event's name and its fields (none when they can't
/// be read, as TraceEvent does).
fn metadata(payload: &[u8]) -> Option<(u32, Meta)> {
    let mut bytes = Bytes::new(payload);
    let id = u32::try_from(bytes.i32()?).ok()?;
    let provider = bytes.text()?;
    bytes.i32()?;
    let name = bytes.text()?;
    bytes.take(8 + 4 + 4)?;
    let mut fields = if bytes.rest.is_empty() { Vec::new() } else { fields(&mut bytes, false, 0).unwrap_or_default() };
    while let Some(length) = bytes.i32() {
        let Some(tag) = bytes.u8() else { break };
        let Some(tagged) = usize::try_from(length).ok().and_then(|length| bytes.take(length)) else { break };
        let mut tagged = Bytes::new(tagged);
        if tag == V2_FIELDS {
            fields = self::fields(&mut tagged, true, 0).unwrap_or_default();
        }
    }
    Some((id, Meta { provider, name, fields }))
}

/// A list of field descriptions: their count, then each one - V1: its type then its name; V2 (the V5 tag): its size,
/// name, then type, in that size.
fn fields(bytes: &mut Bytes, v2: bool, depth: usize) -> Option<Vec<(String, Kind)>> {
    if depth > DEEPEST {
        return None;
    }
    let count = usize::try_from(bytes.i32()?).ok()?;
    let mut fields = Vec::new();
    for _ in 0..count {
        if v2 {
            let size = usize::try_from(bytes.i32()?).ok()?.checked_sub(4)?;
            let mut field = Bytes::new(bytes.take(size)?);
            let name = field.text()?;
            fields.push((name, kind(&mut field, v2, depth)?));
        } else {
            let kind = kind(bytes, v2, depth)?;
            fields.push((bytes.text()?, kind));
        }
    }
    Some(fields)
}

/// A field's type code and what describes it further: a struct's fields, an array's element.
fn kind(bytes: &mut Bytes, v2: bool, depth: usize) -> Option<Kind> {
    Some(match bytes.i32()? {
        OBJECT => Kind::Struct(fields(bytes, v2, depth + 1)?),
        ARRAY if v2 => Kind::Array(Box::new(kind(bytes, v2, depth + 1)?)),
        STRING => Kind::Text,
        CHAR => Kind::Opaque(2),
        DECIMAL | DATE_TIME | GUID_CODE => Kind::Opaque(16),
        code @ (BOOLEAN | SBYTE | BYTE | INT16 | UINT16 | INT32 | UINT32 | INT64 | UINT64 | SINGLE | DOUBLE) => {
            Kind::Number(code)
        }
        _ => return None,
    })
}

/// A number of type `code`.
fn number(bytes: &mut Bytes, code: i32) -> Option<f64> {
    Some(match code {
        SBYTE => f64::from(i8::from_le_bytes(bytes.array()?)),
        BYTE => f64::from(bytes.u8()?),
        INT16 => f64::from(i16::from_le_bytes(bytes.array()?)),
        UINT16 => f64::from(bytes.u16()?),
        BOOLEAN | UINT32 => f64::from(u32::from_le_bytes(bytes.array()?)),
        INT32 => f64::from(bytes.i32()?),
        INT64 => i64::from_le_bytes(bytes.array()?) as f64,
        UINT64 => u64::from_le_bytes(bytes.array()?) as f64,
        SINGLE => f64::from(f32::from_le_bytes(bytes.array()?)),
        DOUBLE => f64::from_le_bytes(bytes.array()?),
        _ => return None,
    })
}

/// A payload's fields as `kinds` lay them out, packed; as many as it holds.
fn decode(kinds: &[(String, Kind)], bytes: &mut Bytes, depth: usize) -> Vec<Field> {
    let mut fields = Vec::new();
    for (name, kind) in kinds {
        let Some(value) = value(kind, bytes, depth) else { break };
        fields.push(Field { name: name.clone(), value });
    }
    fields
}

fn value(kind: &Kind, bytes: &mut Bytes, depth: usize) -> Option<Value> {
    Some(match kind {
        Kind::Number(code) => Value::Number(number(bytes, *code)?),
        Kind::Text => Value::Text(bytes.text()?),
        Kind::Opaque(size) => {
            bytes.take(*size)?;
            Value::Other
        }
        Kind::Struct(inner) if depth < DEEPEST => Value::Fields(decode(inner, bytes, depth + 1)),
        Kind::Array(element) if depth < DEEPEST => {
            for _ in 0..bytes.u16()? {
                value(element, bytes, depth + 1)?;
            }
            Value::Other
        }
        _ => return None,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Writes nettrace streams for the tests: the header, the Trace object, metadata and event blocks.
    pub struct Writer {
        pub bytes: Vec<u8>,
    }

    pub fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect()
    }

    pub fn var(mut value: u64) -> Vec<u8> {
        let mut bytes = Vec::new();
        loop {
            let low = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                bytes.push(low);
                return bytes;
            }
            bytes.push(low | 0x80);
        }
    }

    impl Writer {
        pub fn new() -> Self {
            let mut bytes = MAGIC.to_vec();
            bytes.extend_from_slice(&(SERIALIZATION.len() as i32).to_le_bytes());
            bytes.extend_from_slice(SERIALIZATION);
            let mut writer = Self { bytes };
            writer.begin(TRACE, 4);
            writer.bytes.extend_from_slice(&[0; TRACE_FIELDS]);
            writer.bytes.push(END_OBJECT);
            writer
        }

        fn begin(&mut self, name: &str, version: i32) {
            self.bytes.extend_from_slice(&[BEGIN_PRIVATE_OBJECT, BEGIN_PRIVATE_OBJECT, NULL_REFERENCE]);
            self.bytes.extend_from_slice(&version.to_le_bytes());
            self.bytes.extend_from_slice(&version.to_le_bytes());
            self.bytes.extend_from_slice(&(name.len() as i32).to_le_bytes());
            self.bytes.extend_from_slice(name.as_bytes());
            self.bytes.push(END_OBJECT);
        }

        /// A block named `name` holding `events` (each a metadata id and payload), headers compressed or not.
        pub fn block(&mut self, name: &str, events: &[(u32, Vec<u8>)], compress: bool) {
            self.begin(name, 2);
            let size_at = self.bytes.len();
            self.bytes.extend_from_slice(&0i32.to_le_bytes());
            while !self.bytes.len().is_multiple_of(4) {
                self.bytes.push(0);
            }
            let start = self.bytes.len();
            self.bytes.extend_from_slice(&(BLOCK_HEADER as u16).to_le_bytes());
            self.bytes.extend_from_slice(&u16::from(compress).to_le_bytes());
            self.bytes.extend_from_slice(&[0; 16]);
            let mut last_size = None;
            for (id, payload) in events {
                if compress {
                    let mut flags = HAS_METADATA_ID | HAS_THREAD;
                    let new_size = last_size != Some(payload.len());
                    if new_size {
                        flags |= HAS_PAYLOAD_SIZE;
                    }
                    self.bytes.push(flags);
                    self.bytes.extend(var(u64::from(*id)));
                    self.bytes.extend(var(4242));
                    self.bytes.extend(var(1000));
                    if new_size {
                        self.bytes.extend(var(payload.len() as u64));
                    }
                    last_size = Some(payload.len());
                    self.bytes.extend_from_slice(payload);
                } else {
                    let size = 4 + UNCOMPRESSED_HEADER + payload.len();
                    self.bytes.extend_from_slice(&(size as i32).to_le_bytes());
                    self.bytes.extend_from_slice(&id.to_le_bytes());
                    self.bytes.extend_from_slice(&[0; UNCOMPRESSED_HEADER - 8]);
                    self.bytes.extend_from_slice(&(payload.len() as i32).to_le_bytes());
                    self.bytes.extend_from_slice(payload);
                    while !self.bytes.len().is_multiple_of(4) {
                        self.bytes.push(0);
                    }
                }
            }
            let size = (self.bytes.len() - start) as i32;
            self.bytes[size_at..size_at + 4].copy_from_slice(&size.to_le_bytes());
            self.bytes.push(END_OBJECT);
        }

        pub fn end(mut self) -> Vec<u8> {
            self.bytes.push(NULL_REFERENCE);
            self.bytes
        }
    }

    /// The metadata of the runtime's `EventCounters` event, id `id`: one `Payload` struct of `fields` (V1 layout).
    pub fn counters_metadata(id: u32, fields: &[(&str, i32)]) -> Vec<u8> {
        let mut bytes = (id as i32).to_le_bytes().to_vec();
        bytes.extend(utf16("System.Runtime"));
        bytes.extend_from_slice(&0i32.to_le_bytes());
        bytes.extend(utf16("EventCounters"));
        bytes.extend_from_slice(&[0; 16]);
        bytes.extend_from_slice(&1i32.to_le_bytes());
        bytes.extend_from_slice(&OBJECT.to_le_bytes());
        bytes.extend_from_slice(&(fields.len() as i32).to_le_bytes());
        for (name, code) in fields {
            bytes.extend_from_slice(&code.to_le_bytes());
            bytes.extend(utf16(name));
        }
        bytes.extend(utf16("Payload"));
        bytes
    }

    /// The fields of a polling counter's payload, in the runtime's order.
    pub const MEAN_FIELDS: [(&str, i32); 7] = [
        ("Name", STRING),
        ("DisplayName", STRING),
        ("Mean", DOUBLE),
        ("Count", INT32),
        ("IntervalSec", SINGLE),
        ("CounterType", STRING),
        ("DisplayUnits", STRING),
    ];

    /// A polling counter's payload as [`MEAN_FIELDS`] lay it out.
    pub fn mean_payload(name: &str, mean: f64) -> Vec<u8> {
        let mut bytes = utf16(name);
        bytes.extend(utf16(name));
        bytes.extend_from_slice(&mean.to_le_bytes());
        bytes.extend_from_slice(&1i32.to_le_bytes());
        bytes.extend_from_slice(&1.0f32.to_le_bytes());
        bytes.extend(utf16("Mean"));
        bytes.extend(utf16(""));
        bytes
    }

    fn read_all(bytes: &[u8]) -> Vec<Event> {
        let mut trace = Trace::open(bytes).unwrap();
        let mut events = Vec::new();
        while let Some(more) = trace.next_events().unwrap() {
            events.extend(more);
        }
        events
    }

    #[test]
    fn a_compressed_event_block_is_read_through_its_metadata() {
        let mut writer = Writer::new();
        writer.block(METADATA_BLOCK, &[(0, counters_metadata(7, &MEAN_FIELDS))], true);
        let events = [(7, mean_payload("time-in-gc", 12.5)), (7, mean_payload("gc-heap-size", 180.0))];
        writer.block(EVENT_BLOCK, &events, true);
        let read = read_all(&writer.end());
        assert_eq!(read.len(), 2);
        assert_eq!((read[0].provider.as_str(), read[0].name.as_str()), ("System.Runtime", "EventCounters"));
        assert_eq!(read[0].field("Name"), Some(&Value::Text("time-in-gc".into())));
        assert_eq!(read[0].field("Mean"), Some(&Value::Number(12.5)));
        assert_eq!(read[1].field("Mean"), Some(&Value::Number(180.0)), "the payload size carried over");
        assert_eq!(read[1].field("IntervalSec"), Some(&Value::Number(1.0)));
    }

    #[test]
    fn an_uncompressed_block_pads_each_event_to_four_bytes() {
        let mut writer = Writer::new();
        writer.block(METADATA_BLOCK, &[(0, counters_metadata(3, &MEAN_FIELDS))], false);
        writer.block(EVENT_BLOCK, &[(3, mean_payload("cpu", 1.0)), (3, mean_payload("x", 2.0))], false);
        let read = read_all(&writer.end());
        assert_eq!(
            read.iter().map(|event| event.field("Mean").cloned()).collect::<Vec<_>>(),
            [Some(Value::Number(1.0)), Some(Value::Number(2.0))]
        );
    }

    #[test]
    fn an_event_of_an_unknown_kind_and_other_blocks_are_skipped() {
        let mut writer = Writer::new();
        writer.block("SPBlock", &[], true);
        writer.block(EVENT_BLOCK, &[(9, vec![1, 2, 3])], true);
        assert!(read_all(&writer.end()).is_empty());
    }

    #[test]
    fn v2_fields_in_a_v5_tag_replace_the_v1_ones() {
        let mut meta = (5i32).to_le_bytes().to_vec();
        meta.extend(utf16("Provider"));
        meta.extend_from_slice(&1i32.to_le_bytes());
        meta.extend(utf16("Listed"));
        meta.extend_from_slice(&[0; 16]);
        meta.extend_from_slice(&0i32.to_le_bytes());
        let mut field = utf16("Items");
        field.extend_from_slice(&ARRAY.to_le_bytes());
        field.extend_from_slice(&INT32.to_le_bytes());
        let mut count = utf16("Count");
        count.extend_from_slice(&INT64.to_le_bytes());
        let mut tag = 2i32.to_le_bytes().to_vec();
        for described in [&field, &count] {
            tag.extend_from_slice(&((described.len() + 4) as i32).to_le_bytes());
            tag.extend_from_slice(described);
        }
        meta.extend_from_slice(&(tag.len() as i32).to_le_bytes());
        meta.push(V2_FIELDS);
        meta.extend(tag);
        meta.extend_from_slice(&1i32.to_le_bytes());
        meta.push(1);
        meta.push(10);
        let (id, kind) = metadata(&meta).unwrap();
        assert_eq!(id, 5);
        assert_eq!(
            kind.fields,
            [
                ("Items".to_string(), Kind::Array(Box::new(Kind::Number(INT32)))),
                ("Count".to_string(), Kind::Number(INT64))
            ]
        );
        let mut payload = 2u16.to_le_bytes().to_vec();
        payload.extend_from_slice(&[1, 0, 0, 0, 2, 0, 0, 0]);
        payload.extend_from_slice(&9i64.to_le_bytes());
        let fields = decode(&kind.fields, &mut Bytes::new(&payload), 0);
        assert_eq!(fields[1].value, Value::Number(9.0), "the array skipped by its count");
    }

    #[test]
    fn a_varint_takes_seven_bits_a_byte() {
        for value in [0, 1, 127, 128, 300, u64::from(u32::MAX), u64::MAX] {
            assert_eq!(Bytes::new(&var(value)).var(), Some(value));
        }
        assert_eq!(Bytes::new(&[0x80]).var(), None, "cut short");
    }

    #[test]
    fn a_broken_stream_says_so() {
        assert!(Trace::open(&b"Netperf!"[..]).is_err());
        let mut bytes = Writer::new().end();
        let last = bytes.len() - 1;
        bytes[last] = 9;
        let mut trace = Trace::open(bytes.as_slice()).unwrap();
        assert!(trace.next_events().unwrap().is_some(), "the Trace object");
        assert!(trace.next_events().is_err(), "a tag that is no object");
    }
}
