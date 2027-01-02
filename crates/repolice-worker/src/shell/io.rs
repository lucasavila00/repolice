//! The pipes: bytes in memory.

use std::io::{Cursor, Read as _};
use std::sync::{Arc, Mutex};

/// The most bytes of one output or pipe. `yes | head` never ends here, so it is an error.
pub const MOST: usize = 256 << 20;

/// Where an output goes.
#[derive(Clone)]
pub enum Sink {
    Null,
    Buf(Arc<Mutex<Vec<u8>>>),
}

impl Sink {
    pub fn buf() -> Self {
        Self::Buf(Arc::default())
    }

    /// `false`: it has too many bytes, and these are not in it.
    pub fn write(&self, bytes: &[u8]) -> bool {
        let Self::Buf(buf) = self else { return true };
        let mut buf = buf.lock().unwrap();
        let fits = buf.len() + bytes.len() <= MOST;
        if fits {
            buf.extend_from_slice(bytes);
        }
        fits
    }

    pub fn take(&self) -> Vec<u8> {
        match self {
            Self::Null => vec![],
            Self::Buf(buf) => std::mem::take(&mut buf.lock().unwrap()),
        }
    }
}

/// Where a program reads from. The commands of one list share the position, as they do in bash.
#[derive(Clone)]
pub enum Input {
    Null,
    Buf(Arc<Mutex<Cursor<Vec<u8>>>>),
}

impl Input {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self::Buf(Arc::new(Mutex::new(Cursor::new(bytes))))
    }

    pub fn read(&self, into: &mut [u8]) -> usize {
        let Self::Buf(bytes) = self else { return 0 };
        bytes.lock().unwrap().read(into).unwrap_or(0)
    }
}

/// The three streams of a command.
#[derive(Clone)]
pub struct Io {
    pub stdin: Input,
    pub out: Sink,
    pub err: Sink,
}
