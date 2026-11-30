//! Device protocols for Aurion: pure packet encoders and reply parsers.
//!
//! Nothing here does I/O. Each module owns one device family: its id table,
//! its limits as consts, and functions from typed values to the exact bytes the
//! device takes. `aurion-hal` moves those bytes. Every protocol fact cites its
//! source in `docs/protocols/`.

pub mod gigabyte_it57xx;
pub mod lianli_ene6k77;
pub mod sapphire_nitro_glow_v3;
