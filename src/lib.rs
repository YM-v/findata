#![warn(missing_docs)]

//! Financial Data Reading and Writing Library
//!
//! The library contains two structures:
//! - `TrReader` - reads data from any input implementing the std::io::Read trait.
//! - `TrWriter` - writes data to any output implementing the std::io::Write trait.
//!
//! The library supports three data formats:
//! - `YPBankBinFormat` (`bin`, `binary`)
//! - `YPBankCsvFormat` (`csv`)
//! - `YPBankTextFormat` (`txt`, `text`)

use std::io;
use std::io::Write;

mod error;
mod reader;
mod writer;

pub use error::Error;

use reader::Reader;
use writer::Writer;

/// Transaction details
#[derive(Debug, PartialEq)]
pub struct Transaction {
    tx_id: u64,
    tx_type: TrType,
    from_user_id: u64,
    to_user_id: u64,
    amount: u64,
    timestamp: u64,
    status: TrStatus,
    description: String,
}

#[derive(Debug, PartialEq, Copy, Clone)]
#[repr(u8)]
pub(crate) enum TrType {
    Deposit = 0,
    Transfer = 1,
    Withdrawal = 2,
}

#[derive(Debug, PartialEq, Copy, Clone)]
#[repr(u8)]
pub(crate) enum TrStatus {
    Success = 0,
    Failure = 1,
    Pending = 2,
}

/// Financial data reader.
pub struct TrReader<R: io::Read> {
    reader: Reader,
    input: io::BufReader<R>,
}

impl<R: io::Read> TrReader<R> {
    /// Creates a new financial data reader for the specified format and input.
    /// If the specified format is not supported, Error::UnsupportedFormat will be returned.
    pub fn new(format: &str, input: R) -> Result<Self, Error> {
        let reader = Reader::new(format)?;
        let input = io::BufReader::new(input);
        Ok(Self { reader, input })
    }

    /// Reads a transaction from the input.
    pub fn read(&mut self) -> Result<Transaction, Error> {
        self.reader.read(&mut self.input)
    }

    /// Returns an iterator over the transactions of this reader.
    pub fn transactions(self) -> TrIterator<Self> {
        TrIterator {
            reader: self,
            has_next: true,
        }
    }
}

/// Iterator over the transactions of an instance TrReader.
pub struct TrIterator<R> {
    reader: R,
    has_next: bool,
}

impl<R: io::Read> Iterator for TrIterator<TrReader<R>> {
    type Item = Result<Transaction, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if !self.has_next {
            return None;
        }
        match self.reader.read() {
            Ok(tr) => Some(Ok(tr)),
            Err(e) => {
                self.has_next = e.is_recoverable();
                match e {
                    Error::Eof => None,
                    _ => Some(Err(e)),
                }
            }
        }
    }
}

/// Financial data writer.
pub struct TrWriter<W: io::Write> {
    writer: Writer,
    output: io::BufWriter<W>,
}

impl<W: io::Write> TrWriter<W> {
    /// Creates a new financial data writer for the specified format and output.
    /// If the specified format is not supported, Error::UnsupportedFormat will be returned.
    pub fn new(format: &str, output: W) -> Result<Self, Error> {
        let writer = Writer::new(format)?;
        let output = io::BufWriter::new(output);
        Ok(Self { writer, output })
    }

    /// Write a transaction to the output.
    pub fn write(&mut self, tr: &Transaction) -> Result<(), Error> {
        self.writer.write(tr, &mut self.output)
    }

    /// Flushes output
    pub fn flush(&mut self) -> Result<(), Error> {
        self.output.flush()?;
        Ok(())
    }
}
