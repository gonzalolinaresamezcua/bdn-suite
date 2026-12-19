use std::fmt;
use std::io;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Corrupt(&'static str),
    Cobs,
    Crypto,
    InvalidArgument(&'static str),
    CollectionExists(u32),
    CollectionMissing(u32),
    RecordExists { col: u32, rec: u32 },
    RecordMissing { col: u32, rec: u32 },
    DimMismatch { expected: u16, got: usize },
    Dsl(&'static str),
    KeyMissing,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "io: {e}"),
            Error::Corrupt(m) => write!(f, "corrupt: {m}"),
            Error::Cobs => write!(f, "cobs decode failed"),
            Error::Crypto => write!(f, "payload decrypt failed"),
            Error::InvalidArgument(m) => write!(f, "invalid argument: {m}"),
            Error::CollectionExists(c) => write!(f, "collection {c} already exists"),
            Error::CollectionMissing(c) => write!(f, "collection {c} missing"),
            Error::RecordExists { col, rec } => {
                write!(f, "record {rec} already exists in collection {col}")
            }
            Error::RecordMissing { col, rec } => {
                write!(f, "record {rec} missing in collection {col}")
            }
            Error::DimMismatch { expected, got } => {
                write!(f, "dimension mismatch: expected {expected}, got {got}")
            }
            Error::Dsl(m) => write!(f, "dsl: {m}"),
            Error::KeyMissing => write!(f, "engine key file missing"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(value: io::Error) -> Self {
        Error::Io(value)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn code(&self) -> u32 {
        match self {
            Error::Io(_) => 1,
            Error::Corrupt(_) | Error::Cobs => 2,
            Error::Crypto => 3,
            Error::InvalidArgument(_) | Error::Dsl(_) | Error::DimMismatch { .. } => 4,
            Error::CollectionExists(_) => 5,
            Error::CollectionMissing(_) => 6,
            Error::RecordExists { .. } => 7,
            Error::RecordMissing { .. } => 8,
            Error::KeyMissing => 9,
        }
    }
}
