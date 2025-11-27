use std::fmt;
use std::io;

/// Transaction read/write errors
#[derive(Debug)]
pub enum Error {
    /// Unsupported format for reading or writing
    UnsupportedFormat,

    /// I/O errors received from the I/O library.
    Io(io::Error),

    /// End of file.
    Eof,

    /// The CSV file header is missing. The file contents are ignored.
    FileHeaderNotFound,

    /// Unexpected data for binary format.
    /// Indicates that garbage data was received instead of the "magic" sequence.
    UnexpectedData(usize),

    /// Invalid record size value in binary format.
    InvalidRecordSize,

    /// The description length exceeds the allowed limit.
    DescriptionTooLong,

    /// The transaction data is invalid.
    /// Details are in the internal string.
    InvalidData(String),
}

impl Error {
    /// A method for quickly checking when the end of a file has been reached.
    pub fn is_eof(&self) -> bool {
        if let Self::Eof = self { true } else { false }
    }

    /// Checking if further reading is possible after receiving an error.
    pub fn is_recoverable(&self) -> bool {
        match self {
            Error::UnexpectedData(_) | Error::InvalidRecordSize | Error::InvalidData(_) => true,
            _ => false,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnsupportedFormat => write!(f, "Unsupported format"),
            Error::Io(e) => write!(f, "I/O error: {}", e),
            Error::Eof => write!(f, "End of file"),
            Error::FileHeaderNotFound => write!(f, "File header not found"),
            Error::UnexpectedData(sz) => write!(f, "Unexpected data ({} byte(s))", sz),
            Error::InvalidRecordSize => write!(f, "Invalid record size"),
            Error::DescriptionTooLong => write!(f, "Description too long"),
            Error::InvalidData(s) => write!(f, "Invalid data: {}", s),
        }
    }
}

impl From<io::Error> for Error {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}
