//! The IPC wire format's frames and primitives: length-prefixed, versioned, size-capped.
//!
//! A frame is a little-endian `u32` length, then that many bytes: the protocol version, a tag
//! naming the message, and the message's body. Integers are little-endian, text is a `u8`
//! length then UTF-8, a list is a little-endian `u32` count then its items. Every length and
//! count is checked against its cap before anything is read or allocated, a decoder reads only
//! from its own frame, and a frame once begun must arrive whole within its deadline.

use std::io::{self, Read, Write};
use std::time::Duration;

use crate::ProtoError;

/// The protocol version both ends speak; any change to the format moves it.
pub const VERSION: u8 = 2;
/// The longest request frame the service takes, in bytes after the length.
pub const MAX_REQUEST: usize = 4 * 1024;
/// The longest reply frame a client takes, in bytes after the length.
pub const MAX_REPLY: usize = 1024 * 1024;
/// The longest name, in bytes: past any device, vendor, zone or controller name.
pub const MAX_TEXT: usize = 64;
/// The longest note, in bytes: a fault's cause or a caveat, cut there when longer.
pub const MAX_NOTE: usize = 255;
/// The bytes of a frame's length prefix.
const LENGTH_BYTES: usize = 4;
/// The bytes of a frame after its length that come before the body: version and tag.
const HEAD_BYTES: usize = 2;

/// Why bytes on the wire were not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WireError {
    /// The peer was quiet past the wait before a frame began; nothing was lost.
    #[error("no frame arrived in time")]
    Idle,
    /// The peer closed the connection between frames.
    #[error("the connection was closed")]
    Closed,
    /// The stream failed, or ended or went quiet inside a frame.
    #[error("the connection failed: {0:?}")]
    Stream(io::ErrorKind),
    /// A frame's length is above the cap for its direction.
    #[error("frame of {len} bytes, at most {max} taken")]
    TooLong {
        /// The length the frame gave.
        len: usize,
        /// The cap.
        max: usize,
    },
    /// A frame began but did not arrive whole within its deadline.
    #[error("a frame did not arrive whole in time")]
    Late,
    /// A frame or a value ended before all its bytes.
    #[error("needed {need} more bytes, {left} left")]
    Truncated {
        /// Bytes the next value needs.
        need: usize,
        /// Bytes left in the frame.
        left: usize,
    },
    /// The frame speaks another protocol version.
    #[error("protocol version {got}, this side speaks {VERSION}")]
    BadVersion {
        /// The version the frame carries.
        got: u8,
    },
    /// A tag names nothing this side knows.
    #[error("unknown {what} tag {tag}")]
    UnknownTag {
        /// What the tag picks.
        what: &'static str,
        /// The tag read.
        tag: u8,
    },
    /// A value is outside the range its type allows.
    #[error("{what} {value} is out of range")]
    OutOfRange {
        /// What the value is.
        what: &'static str,
        /// The value read, widened.
        value: u32,
    },
    /// A text is not UTF-8.
    #[error("text is not UTF-8")]
    BadText,
    /// A frame holds bytes after its message.
    #[error("{extra} bytes after the message")]
    Trailing {
        /// The bytes left over.
        extra: usize,
    },
    /// The device list decoded but its own checks refused it.
    #[error(transparent)]
    Model(ProtoError),
}

/// How long a frame may take once its first byte has come, by a clock the caller reads.
#[derive(Clone, Copy)]
pub struct Deadline<'a> {
    /// The longest a whole frame may take from its first byte.
    pub within: Duration,
    /// Returns the time on the caller's clock.
    pub clock: &'a dyn Fn() -> Duration,
}

impl std::fmt::Debug for Deadline<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Deadline")
            .field("within", &self.within)
            .finish_non_exhaustive()
    }
}

/// Fills `buf` from `stream`; `begun` is when the frame's first byte came, set here when it
/// comes.
///
/// # Errors
///
/// [`WireError::Idle`] or [`WireError::Closed`] before any byte of the frame,
/// [`WireError::Late`] past the deadline, [`WireError::Stream`] when the stream fails or ends
/// inside the frame.
fn fill<R: Read>(
    stream: &mut R,
    buf: &mut [u8],
    begun: &mut Option<Duration>,
    deadline: Deadline<'_>,
) -> Result<(), WireError> {
    let mut got = 0;
    while let Some(rest) = buf.get_mut(got..).filter(|rest| !rest.is_empty()) {
        let read = stream.read(rest);
        let now = (deadline.clock)();
        match read {
            Ok(0) if begun.is_none() => return Err(WireError::Closed),
            Ok(0) => return Err(WireError::Stream(io::ErrorKind::UnexpectedEof)),
            Ok(read) => {
                got = got.saturating_add(read);
                begun.get_or_insert(now);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if is_timeout(error.kind()) && begun.is_none() => {
                return Err(WireError::Idle);
            }
            Err(error) if is_timeout(error.kind()) => {}
            Err(error) => return Err(WireError::Stream(error.kind())),
        }
        if begun.is_some_and(|start| now.saturating_sub(start) > deadline.within) {
            return Err(WireError::Late);
        }
    }
    Ok(())
}

/// Reads one frame from `stream`, at most `max` bytes after the length; returns those bytes.
///
/// # Errors
///
/// [`WireError::Idle`] when the stream timed out before the frame's first byte,
/// [`WireError::Closed`] when it ended there, [`WireError::Late`] when the frame did not come
/// whole within `deadline` of its first byte, [`WireError::Stream`] when the stream failed or
/// ended inside the frame, [`WireError::TooLong`] past `max`, [`WireError::Truncated`] for a
/// frame too short to hold a version and a tag.
pub fn read_frame<R: Read>(
    stream: &mut R,
    max: usize,
    deadline: Deadline<'_>,
) -> Result<Vec<u8>, WireError> {
    let mut begun = None;
    let mut length = [0; LENGTH_BYTES];
    fill(stream, &mut length, &mut begun, deadline)?;
    let len = usize::try_from(u32::from_le_bytes(length)).unwrap_or(usize::MAX);
    if len > max {
        return Err(WireError::TooLong { len, max });
    }
    if len < HEAD_BYTES {
        return Err(WireError::Truncated {
            need: HEAD_BYTES,
            left: len,
        });
    }
    let mut frame = vec![0; len];
    fill(stream, &mut frame, &mut begun, deadline)?;
    Ok(frame)
}

/// Returns whether `kind` is a wait that ran out.
fn is_timeout(kind: io::ErrorKind) -> bool {
    matches!(kind, io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock)
}

/// Writes `frame` (version, tag and body) to `stream` with its length in front.
///
/// # Errors
///
/// [`WireError::TooLong`] when `frame` is longer than `max`, [`WireError::Stream`] when the
/// write fails.
pub fn write_frame<W: Write>(stream: &mut W, frame: &[u8], max: usize) -> Result<(), WireError> {
    let too_long = WireError::TooLong {
        len: frame.len(),
        max,
    };
    if frame.len() > max {
        return Err(too_long);
    }
    let length = u32::try_from(frame.len()).map_err(|_| too_long)?;
    stream
        .write_all(&length.to_le_bytes())
        .and_then(|()| stream.write_all(frame))
        .and_then(|()| stream.flush())
        .map_err(|error| WireError::Stream(error.kind()))
}

/// Builds one frame: version and tag, then the body.
#[derive(Debug)]
pub(crate) struct Writer(Vec<u8>);

impl Writer {
    /// Returns a frame for the message `tag`.
    pub(crate) fn new(tag: u8) -> Self {
        Self(vec![VERSION, tag])
    }

    /// Returns the frame's bytes.
    pub(crate) fn finish(self) -> Vec<u8> {
        self.0
    }

    /// Writes one byte.
    pub(crate) fn u8(&mut self, value: u8) {
        self.0.push(value);
    }

    /// Writes a `u16`.
    pub(crate) fn u16(&mut self, value: u16) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    /// Writes a `u32`.
    pub(crate) fn u32(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    /// Writes a `u64`.
    pub(crate) fn u64(&mut self, value: u64) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    /// Writes an `i32`.
    pub(crate) fn i32(&mut self, value: i32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    /// Writes a count, held at `u32::MAX`.
    pub(crate) fn count(&mut self, value: usize) {
        self.u32(u32::try_from(value).unwrap_or(u32::MAX));
    }

    /// Writes `text`, cut at a character boundary to at most [`MAX_TEXT`] bytes.
    pub(crate) fn text(&mut self, text: &str) {
        self.text_up_to(text, MAX_TEXT);
    }

    /// Writes `text`, cut at a character boundary to at most `max` bytes, at most 255.
    pub(crate) fn text_up_to(&mut self, text: &str, max: usize) {
        let mut end = text.len().min(max).min(usize::from(u8::MAX));
        while !text.is_char_boundary(end) {
            end = end.saturating_sub(1);
        }
        let kept = text.get(..end).unwrap_or_default();
        self.u8(u8::try_from(kept.len()).unwrap_or(0));
        self.0.extend_from_slice(kept.as_bytes());
    }
}

/// Reads one frame's body, never past its end.
#[derive(Debug)]
pub(crate) struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    /// Returns a reader over `frame` and the frame's tag, after checking its version.
    ///
    /// # Errors
    ///
    /// [`WireError::Truncated`] without a version and a tag, [`WireError::BadVersion`] for
    /// another version.
    pub(crate) fn open(frame: &'a [u8]) -> Result<(Self, u8), WireError> {
        let mut reader = Self(frame);
        let version = reader.u8()?;
        if version != VERSION {
            return Err(WireError::BadVersion { got: version });
        }
        let tag = reader.u8()?;
        Ok((reader, tag))
    }

    /// Checks that the whole frame was read.
    ///
    /// # Errors
    ///
    /// [`WireError::Trailing`] when bytes are left.
    pub(crate) const fn finish(self) -> Result<(), WireError> {
        match self.0.len() {
            0 => Ok(()),
            extra => Err(WireError::Trailing { extra }),
        }
    }

    /// Returns the next `N` bytes.
    ///
    /// # Errors
    ///
    /// [`WireError::Truncated`] when fewer are left.
    fn take<const N: usize>(&mut self) -> Result<[u8; N], WireError> {
        let (head, rest) = self
            .0
            .split_first_chunk::<N>()
            .ok_or(WireError::Truncated {
                need: N,
                left: self.0.len(),
            })?;
        self.0 = rest;
        Ok(*head)
    }

    /// Reads one byte.
    ///
    /// # Errors
    ///
    /// [`WireError::Truncated`] at the end.
    pub(crate) fn u8(&mut self) -> Result<u8, WireError> {
        let [byte] = self.take()?;
        Ok(byte)
    }

    /// Reads a `u16`.
    ///
    /// # Errors
    ///
    /// [`WireError::Truncated`] when fewer bytes are left.
    pub(crate) fn u16(&mut self) -> Result<u16, WireError> {
        self.take().map(u16::from_le_bytes)
    }

    /// Reads a `u32`.
    ///
    /// # Errors
    ///
    /// [`WireError::Truncated`] when fewer bytes are left.
    pub(crate) fn u32(&mut self) -> Result<u32, WireError> {
        self.take().map(u32::from_le_bytes)
    }

    /// Reads a `u64`.
    ///
    /// # Errors
    ///
    /// [`WireError::Truncated`] when fewer bytes are left.
    pub(crate) fn u64(&mut self) -> Result<u64, WireError> {
        self.take().map(u64::from_le_bytes)
    }

    /// Reads an `i32`.
    ///
    /// # Errors
    ///
    /// [`WireError::Truncated`] when fewer bytes are left.
    pub(crate) fn i32(&mut self) -> Result<i32, WireError> {
        self.take().map(i32::from_le_bytes)
    }

    /// Reads a count of `what`, at most `max`.
    ///
    /// # Errors
    ///
    /// [`WireError::Truncated`] at the end, [`WireError::OutOfRange`] above `max`.
    pub(crate) fn count(&mut self, what: &'static str, max: usize) -> Result<usize, WireError> {
        let value = self.u32()?;
        usize::try_from(value)
            .ok()
            .filter(|count| *count <= max)
            .ok_or(WireError::OutOfRange { what, value })
    }

    /// Reads a text of at most [`MAX_TEXT`] bytes.
    ///
    /// # Errors
    ///
    /// [`WireError::Truncated`] when it runs past the frame, [`WireError::OutOfRange`] when
    /// longer than [`MAX_TEXT`], [`WireError::BadText`] when not UTF-8.
    pub(crate) fn text(&mut self) -> Result<String, WireError> {
        self.text_up_to(MAX_TEXT)
    }

    /// Reads a text of at most `max` bytes.
    ///
    /// # Errors
    ///
    /// [`WireError::Truncated`] when it runs past the frame, [`WireError::OutOfRange`] when
    /// longer than `max`, [`WireError::BadText`] when not UTF-8.
    pub(crate) fn text_up_to(&mut self, max: usize) -> Result<String, WireError> {
        let len = self.u8()?;
        if usize::from(len) > max {
            return Err(WireError::OutOfRange {
                what: "text length",
                value: u32::from(len),
            });
        }
        let bytes = self
            .0
            .get(..usize::from(len))
            .ok_or_else(|| WireError::Truncated {
                need: usize::from(len),
                left: self.0.len(),
            })?;
        self.0 = self.0.get(usize::from(len)..).unwrap_or_default();
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| WireError::BadText)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// A clock that stands still, so no frame is ever late.
    const STILL: Deadline<'static> = Deadline {
        within: Duration::from_secs(1),
        clock: &|| Duration::ZERO,
    };

    /// Returns `frame` with its length in front.
    ///
    /// # Panics
    ///
    /// When `frame` is longer than a request.
    fn framed(frame: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        write_frame(&mut out, frame, MAX_REQUEST).unwrap();
        out
    }

    /// Checks that a frame goes out with its length in front and comes back whole.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn frames_round_trip() {
        let out = framed(&[VERSION, 7, 0xAA]);
        assert_eq!(out, [3, 0, 0, 0, VERSION, 7, 0xAA]);
        assert_eq!(
            read_frame(&mut out.as_slice(), MAX_REQUEST, STILL),
            Ok(vec![VERSION, 7, 0xAA])
        );
    }

    /// Checks one refusal per way a frame can be wrong: closed, cut short in its length or
    /// body, too long, and too short for a head.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn bad_frames_are_refused() {
        assert_eq!(
            read_frame(&mut [].as_slice(), 9, STILL),
            Err(WireError::Closed)
        );
        assert_eq!(
            read_frame(&mut [3, 0].as_slice(), 9, STILL),
            Err(WireError::Stream(io::ErrorKind::UnexpectedEof))
        );
        assert_eq!(
            read_frame(&mut [3, 0, 0, 0, VERSION].as_slice(), 9, STILL),
            Err(WireError::Stream(io::ErrorKind::UnexpectedEof))
        );
        assert_eq!(
            read_frame(&mut [10, 0, 0, 0].as_slice(), 9, STILL),
            Err(WireError::TooLong { len: 10, max: 9 })
        );
        assert_eq!(
            read_frame(&mut [0xFF, 0xFF, 0xFF, 0xFF].as_slice(), MAX_REPLY, STILL),
            Err(WireError::TooLong {
                len: 0xFFFF_FFFF,
                max: MAX_REPLY
            })
        );
        assert_eq!(
            read_frame(&mut [1, 0, 0, 0, VERSION].as_slice(), 9, STILL),
            Err(WireError::Truncated { need: 2, left: 1 })
        );
        assert_eq!(
            write_frame(&mut Vec::new(), &[0; 10], 9),
            Err(WireError::TooLong { len: 10, max: 9 })
        );
    }

    /// A stream that times out before its first byte.
    struct Quiet;

    impl Read for Quiet {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::TimedOut.into())
        }
    }

    /// A stream that gives one byte, then only time-outs, each read a second later.
    struct Trickle<'a> {
        /// The bytes left to give, one per read.
        left: &'a [u8],
        /// The clock each read moves on.
        now: &'a Cell<Duration>,
    }

    impl Read for Trickle<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.now.set(self.now.get() + Duration::from_secs(1));
            match (self.left.split_first(), buf.first_mut()) {
                (Some((byte, rest)), Some(slot)) => {
                    *slot = *byte;
                    self.left = rest;
                    Ok(1)
                }
                _ => Err(io::ErrorKind::TimedOut.into()),
            }
        }
    }

    /// Checks that a frame that begins and then stalls is late once its deadline passes,
    /// while a stall inside its deadline is waited out.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_stalled_frame_is_late() {
        let now = Cell::new(Duration::ZERO);
        let clock = || now.get();
        let deadline = Deadline {
            within: Duration::from_secs(3),
            clock: &clock,
        };
        let mut stalled = Trickle {
            left: &[5],
            now: &now,
        };
        assert_eq!(read_frame(&mut stalled, 9, deadline), Err(WireError::Late));
        let mut slow = Trickle {
            left: &[2, 0, 0, 0, VERSION, 9],
            now: &now,
        };
        let generous = Deadline {
            within: Duration::from_secs(10),
            ..deadline
        };
        assert_eq!(read_frame(&mut slow, 9, generous), Ok(vec![VERSION, 9]));
    }

    /// Checks that a quiet peer between frames is idle, not an error that drops the link.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_quiet_peer_is_idle() {
        assert_eq!(read_frame(&mut Quiet, 9, STILL), Err(WireError::Idle));
    }

    /// Checks the reader: version first, values little-endian, text checked, nothing read past
    /// the end, and leftovers refused.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_reader_stays_in_its_frame() {
        assert_eq!(
            Reader::open(&[1, 0]).err(),
            Some(WireError::BadVersion { got: 1 })
        );
        assert_eq!(
            Reader::open(&[VERSION]).err(),
            Some(WireError::Truncated { need: 1, left: 0 })
        );
        let (mut reader, tag) = Reader::open(&[VERSION, 5, 0x34, 0x12, 2, b'h', b'i', 9]).unwrap();
        assert_eq!(tag, 5);
        assert_eq!(reader.u16(), Ok(0x1234));
        assert_eq!(reader.text(), Ok("hi".to_owned()));
        assert_eq!(reader.u32(), Err(WireError::Truncated { need: 4, left: 1 }));
        assert_eq!(reader.finish(), Err(WireError::Trailing { extra: 1 }));
        let (mut long, _) = Reader::open(&[VERSION, 0, 65]).unwrap();
        assert_eq!(
            long.text(),
            Err(WireError::OutOfRange {
                what: "text length",
                value: 65
            })
        );
        let (mut short, _) = Reader::open(&[VERSION, 0, 3, b'a']).unwrap();
        assert_eq!(short.text(), Err(WireError::Truncated { need: 3, left: 1 }));
        let (mut bad, _) = Reader::open(&[VERSION, 0, 1, 0xFF]).unwrap();
        assert_eq!(bad.text(), Err(WireError::BadText));
        let (mut many, _) = Reader::open(&[VERSION, 0, 65, 0, 0, 0]).unwrap();
        assert_eq!(
            many.count("devices", 64),
            Err(WireError::OutOfRange {
                what: "devices",
                value: 65
            })
        );
    }

    /// Checks that a text too long is cut at a character boundary.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn long_text_is_cut_whole() {
        let mut writer = Writer::new(0);
        writer.text(&format!("{}\u{e9}", "a".repeat(63)));
        let frame = writer.finish();
        assert_eq!(frame[2], 63);
        assert_eq!(frame.len(), 2 + 1 + 63);
    }
}
