//! The .NET diagnostics channel (#119): every .NET process listens on `dotnet-diagnostic-<pid>` - a named pipe on
//! Windows, a socket in `TMPDIR` elsewhere (`dotnet-diagnostic-<pid>-<key>-socket`) - for the diagnostics IPC protocol
//! (dotnet/diagnostics, `documentation/design-docs/ipc-protocol.md`). A message is a 20-byte header - the magic
//! `DOTNET_IPC_V1\0`, the whole message's size, a command set and id, two reserved bytes - then its payload, numbers
//! little-endian. `CollectTracing2` starts an EventPipe session: the answer is its id, and the nettrace stream follows
//! on the same connection until `StopTracing`, sent on another connection, ends it.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAGIC: &[u8; 14] = b"DOTNET_IPC_V1\0";
pub const HEADER: usize = 20;
const EVENT_PIPE: u8 = 0x02;
const STOP_TRACING: u8 = 0x01;
const COLLECT_TRACING_2: u8 = 0x03;
const SERVER: u8 = 0xFF;
const OK: u8 = 0x00;
const ERROR: u8 = 0xFF;
/// The buffer the runtime keeps for the session, in MB: a few counters a second fit many times over.
const BUFFER_MB: u32 = 16;
/// The stream's format: 1 is nettrace (its V4 and V5 layouts), 0 the old netperf.
const NETTRACE: u32 = 1;
const PREFIX: &str = "dotnet-diagnostic-";
#[cfg(unix)]
const SOCKET_SUFFIX: &str = "-socket";
/// The provider of the runtime's counters, all its keywords, at the informational level.
pub const RUNTIME_PROVIDER: &str = "System.Runtime";
const ALL_KEYWORDS: u64 = 0xffff_ffff;
const INFORMATIONAL: u32 = 4;
/// How often the runtime sends its counters, in seconds.
pub const INTERVAL_SECONDS: u32 = 1;
/// A busy pipe (every instance taken) is tried again this many times, this far apart.
#[cfg(windows)]
const BUSY_TRIES: u32 = 20;
#[cfg(windows)]
const BUSY_WAIT: Duration = Duration::from_millis(50);
#[cfg(windows)]
const PIPE_BUSY: i32 = 231;
/// The runtime's errors as it names them (HRESULTs).
const ERRORS: [(u32, &str); 6] = [
    (0x8013_1384, "bad encoding"),
    (0x8013_1385, "unknown command"),
    (0x8013_1386, "unknown magic"),
    (0x8013_1515, "not supported"),
    (0x8013_135b, "not yet available"),
    (0x8013_1371, "runtime not initialized"),
];

/// A connection to a process's channel.
pub trait Channel: Read + Write + Send {}

impl<T: Read + Write + Send> Channel for T {}

/// What the runtime answered a command: OK with its payload, or an error (an HRESULT).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Ok(Vec<u8>),
    Error(u32),
}

/// A message: the header for command `id` of `set`, then `payload`.
fn message(set: u8, id: u8, payload: &[u8]) -> Vec<u8> {
    let size = u16::try_from(HEADER + payload.len()).unwrap_or(u16::MAX);
    let mut bytes = Vec::with_capacity(HEADER + payload.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&size.to_le_bytes());
    bytes.extend_from_slice(&[set, id, 0, 0]);
    bytes.extend_from_slice(payload);
    bytes
}

/// A protocol string: its UTF-16 code units with the closing zero, counted; an empty one is a zero count.
fn string(bytes: &mut Vec<u8>, text: &str) {
    if text.is_empty() {
        bytes.extend_from_slice(&0u32.to_le_bytes());
        return;
    }
    let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    bytes.extend_from_slice(&(units.len() as u32).to_le_bytes());
    bytes.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
}

/// `CollectTracing2` for the runtime's counters every `interval` seconds, without rundown.
pub fn collect_counters(interval: u32) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&BUFFER_MB.to_le_bytes());
    payload.extend_from_slice(&NETTRACE.to_le_bytes());
    payload.push(0);
    payload.extend_from_slice(&1u32.to_le_bytes());
    payload.extend_from_slice(&ALL_KEYWORDS.to_le_bytes());
    payload.extend_from_slice(&INFORMATIONAL.to_le_bytes());
    string(&mut payload, RUNTIME_PROVIDER);
    string(&mut payload, &format!("EventCounterIntervalSec={interval}"));
    message(EVENT_PIPE, COLLECT_TRACING_2, &payload)
}

/// `StopTracing` for session `id`.
pub fn stop_tracing(id: u64) -> Vec<u8> {
    message(EVENT_PIPE, STOP_TRACING, &id.to_le_bytes())
}

/// The runtime's answer to a command: its header checked, its payload read.
pub fn read_answer(reader: &mut impl Read) -> io::Result<Answer> {
    let mut header = [0u8; HEADER];
    reader.read_exact(&mut header)?;
    if &header[..MAGIC.len()] != MAGIC {
        return Err(invalid("the answer isn't a diagnostics message"));
    }
    let size = usize::from(u16::from_le_bytes([header[14], header[15]]));
    let mut payload = vec![0u8; size.checked_sub(HEADER).ok_or_else(|| invalid("an answer shorter than its header"))?];
    reader.read_exact(&mut payload)?;
    match (header[16], header[17]) {
        (SERVER, OK) => Ok(Answer::Ok(payload)),
        (SERVER, ERROR) => {
            let code = payload.get(..4).map_or(0, |code| u32::from_le_bytes([code[0], code[1], code[2], code[3]]));
            Ok(Answer::Error(code))
        }
        (set, id) => Err(invalid(&format!("an answer of command {set:#04x}{id:02x}"))),
    }
}

/// The session id an OK answer carries, or why there's none.
pub fn session_id(answer: Answer) -> io::Result<u64> {
    match answer {
        Answer::Ok(payload) if payload.len() >= 8 => {
            Ok(u64::from_le_bytes(payload[..8].try_into().unwrap_or_default()))
        }
        Answer::Ok(_) => Err(invalid("an answer without a session id")),
        Answer::Error(code) => Err(io::Error::other(said(code))),
    }
}

/// An error the runtime answered, in words.
pub fn said(code: u32) -> String {
    let name = ERRORS.iter().find(|(known, _)| *known == code).map_or("an error", |(_, name)| *name);
    format!("the runtime answered {name} ({code:#010x})")
}

fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_string())
}

/// The pid in a channel's name (`dotnet-diagnostic-1234`, `dotnet-diagnostic-1234-5678-socket`).
fn pid_of(name: &str) -> Option<u32> {
    let rest = name.strip_prefix(PREFIX)?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The processes with a diagnostics channel, by pid: where each listens.
#[cfg(windows)]
pub fn endpoints() -> HashMap<u32, PathBuf> {
    let Ok(pipes) = std::fs::read_dir(r"\\.\pipe\") else { return HashMap::new() };
    pipes
        .flatten()
        .filter_map(|pipe| {
            let name = pipe.file_name().to_string_lossy().into_owned();
            let pid = pid_of(&name).filter(|pid| name == format!("{PREFIX}{pid}"))?;
            Some((pid, PathBuf::from(format!(r"\\.\pipe\{name}"))))
        })
        .collect()
}

/// The processes with a diagnostics channel, by pid: where each listens (the newest socket of a pid).
#[cfg(unix)]
pub fn endpoints() -> HashMap<u32, PathBuf> {
    let folder = std::env::var_os("TMPDIR").filter(|dir| !dir.is_empty()).map_or("/tmp".into(), PathBuf::from);
    let Ok(sockets) = std::fs::read_dir(&folder) else { return HashMap::new() };
    let mut found: HashMap<u32, (String, PathBuf)> = HashMap::new();
    for socket in sockets.flatten() {
        let name = socket.file_name().to_string_lossy().into_owned();
        let Some(pid) = pid_of(&name).filter(|_| name.ends_with(SOCKET_SUFFIX)) else { continue };
        let newer = found.get(&pid).is_none_or(|(kept, _)| kept.len() < name.len() || *kept < name);
        if newer {
            found.insert(pid, (name, socket.path()));
        }
    }
    found.into_iter().map(|(pid, (_, path))| (pid, path)).collect()
}

/// A connection to the channel at `path`; a busy pipe is tried again a moment later.
#[cfg(windows)]
pub fn connect(path: &Path) -> io::Result<Box<dyn Channel>> {
    let mut tries = 0;
    loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(path) {
            Ok(pipe) => return Ok(Box::new(pipe)),
            Err(error) if error.raw_os_error() == Some(PIPE_BUSY) && tries < BUSY_TRIES => {
                tries += 1;
                std::thread::sleep(BUSY_WAIT);
            }
            Err(error) => return Err(error),
        }
    }
}

/// A connection to the channel at `path`.
#[cfg(unix)]
pub fn connect(path: &Path) -> io::Result<Box<dyn Channel>> {
    Ok(Box::new(std::os::unix::net::UnixStream::connect(path)?))
}

/// Ends session `id` of the process listening at `path`, from a connection of its own; gives up after `wait`.
pub fn stop(path: &Path, id: u64, wait: Duration) -> io::Result<()> {
    let path = path.to_path_buf();
    let (sent, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let stopped = connect(&path).and_then(|mut channel| {
            channel.write_all(&stop_tracing(id))?;
            channel.flush()?;
            session_id(read_answer(&mut channel)?).map(|_| ())
        });
        let _ = sent.send(stopped);
    });
    answered.recv_timeout(wait).unwrap_or_else(|_| Err(io::Error::new(io::ErrorKind::TimedOut, "no answer")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_tracing_2_asks_for_the_runtime_counters_as_the_protocol_lays_it_out() {
        let bytes = collect_counters(1);
        assert_eq!(&bytes[..14], b"DOTNET_IPC_V1\0");
        assert_eq!(
            usize::from(u16::from_le_bytes([bytes[14], bytes[15]])),
            bytes.len(),
            "the size is the whole message"
        );
        assert_eq!(&bytes[16..20], &[0x02, 0x03, 0, 0], "EventPipe, CollectTracing2, reserved");
        let payload = &bytes[HEADER..];
        assert_eq!(u32::from_le_bytes(payload[0..4].try_into().unwrap()), 16, "the buffer in MB");
        assert_eq!(u32::from_le_bytes(payload[4..8].try_into().unwrap()), 1, "nettrace");
        assert_eq!(payload[8], 0, "no rundown");
        assert_eq!(u32::from_le_bytes(payload[9..13].try_into().unwrap()), 1, "one provider");
        assert_eq!(u64::from_le_bytes(payload[13..21].try_into().unwrap()), 0xffff_ffff, "keywords");
        assert_eq!(u32::from_le_bytes(payload[21..25].try_into().unwrap()), 4, "level");
        let name_units = u32::from_le_bytes(payload[25..29].try_into().unwrap()) as usize;
        assert_eq!(name_units, "System.Runtime".len() + 1, "counted with its closing zero");
        let name: Vec<u16> =
            payload[29..29 + name_units * 2].chunks(2).map(|unit| u16::from_le_bytes([unit[0], unit[1]])).collect();
        assert_eq!(String::from_utf16_lossy(&name[..name.len() - 1]), "System.Runtime");
        assert_eq!(name.last(), Some(&0));
        let at = 29 + name_units * 2;
        let argument_units = u32::from_le_bytes(payload[at..at + 4].try_into().unwrap()) as usize;
        let argument: Vec<u16> = payload[at + 4..at + 4 + argument_units * 2]
            .chunks(2)
            .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
            .collect();
        assert_eq!(String::from_utf16_lossy(&argument[..argument.len() - 1]), "EventCounterIntervalSec=1");
        assert_eq!(at + 4 + argument_units * 2, payload.len(), "nothing after the provider");
    }

    #[test]
    fn stop_tracing_carries_the_session_id() {
        let bytes = stop_tracing(0x0102_0304_0506_0708);
        assert_eq!(bytes.len(), 28);
        assert_eq!(&bytes[14..20], &[28, 0, 0x02, 0x01, 0, 0]);
        assert_eq!(u64::from_le_bytes(bytes[20..28].try_into().unwrap()), 0x0102_0304_0506_0708);
    }

    #[test]
    fn an_answer_is_ok_with_its_session_or_an_error_in_words() {
        let mut ok = message(SERVER, OK, &42u64.to_le_bytes());
        ok.extend_from_slice(b"Nettrace");
        let mut reader = ok.as_slice();
        assert_eq!(session_id(read_answer(&mut reader).unwrap()).unwrap(), 42);
        assert_eq!(reader, b"Nettrace", "the stream follows the answer");
        let error = message(SERVER, ERROR, &0x8013_1385u32.to_le_bytes());
        let answer = read_answer(&mut error.as_slice()).unwrap();
        assert_eq!(answer, Answer::Error(0x8013_1385));
        let why = session_id(answer).unwrap_err().to_string();
        assert!(why.contains("unknown command"), "{why}");
        let mut bad = message(SERVER, OK, &[]);
        bad[0] = b'X';
        assert!(read_answer(&mut bad.as_slice()).is_err(), "not the magic");
        assert!(read_answer(&mut &message(SERVER, OK, &[1, 2])[..10]).is_err(), "cut short");
    }

    #[test]
    fn a_channels_name_says_its_pid() {
        assert_eq!(pid_of("dotnet-diagnostic-1234"), Some(1234));
        assert_eq!(pid_of("dotnet-diagnostic-1234-99887766-socket"), Some(1234));
        assert_eq!(pid_of("dotnet-diagnostic-"), None);
        assert_eq!(pid_of("mojo.1234"), None);
    }

    #[test]
    fn an_empty_string_is_a_zero_count() {
        let mut bytes = Vec::new();
        string(&mut bytes, "");
        assert_eq!(bytes, [0, 0, 0, 0]);
    }
}
