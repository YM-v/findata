use std::fmt;
use std::io;
use std::str::FromStr;

use byteorder::{BigEndian, ReadBytesExt};

use crate::Error;
use crate::TrStatus;
use crate::TrType;
use crate::Transaction;

pub(crate) enum Reader {
    BinReader(BinReader),
    CsvReader(CsvReader),
    TxtReader(TxtReader),
}

impl Reader {
    pub(crate) fn new(format: &str) -> Result<Self, Error> {
        if format.eq_ignore_ascii_case("bin") || format.eq_ignore_ascii_case("binary") {
            Ok(Reader::BinReader(BinReader(false)))
        } else if format.eq_ignore_ascii_case("csv") {
            Ok(Reader::CsvReader(CsvReader(false)))
        } else if format.eq_ignore_ascii_case("txt") || format.eq_ignore_ascii_case("text") {
            Ok(Reader::TxtReader(TxtReader))
        } else {
            Err(Error::UnsupportedFormat)
        }
    }

    pub(crate) fn read(&mut self, input: &mut impl io::BufRead) -> Result<Transaction, Error> {
        match self {
            Reader::BinReader(reader) => reader.read(input),
            Reader::CsvReader(reader) => reader.read(input),
            Reader::TxtReader(reader) => reader.read(input),
        }
    }
}

pub(crate) struct BinReader(bool);
pub(crate) struct CsvReader(bool);
pub(crate) struct TxtReader;

trait Read {
    fn read(&mut self, input: &mut impl io::BufRead) -> Result<Transaction, Error>;
}

pub(crate) const BIN_MAGIC: &[u8] = b"YPBN";
pub(crate) const BIN_MIN_RECORD_SIZE: u32 = 46;
pub(crate) const BIN_MAX_DESC_LEN: usize = 1 * 1024 * 1024;
pub(crate) const CSV_HEADER: &str =
    "TX_ID,TX_TYPE,FROM_USER_ID,TO_USER_ID,AMOUNT,TIMESTAMP,STATUS,DESCRIPTION";

impl Read for BinReader {
    fn read(&mut self, input: &mut impl io::BufRead) -> Result<Transaction, Error> {
        if !self.0 {
            let mut b = match input.read_u8() {
                Ok(v) => v,
                Err(e) => {
                    return Err(if e.kind() == io::ErrorKind::UnexpectedEof {
                        Error::Eof
                    } else {
                        Error::from(e)
                    });
                }
            };

            let mut i = 0usize;
            let mut bytes_read = 1usize;
            loop {
                if b == BIN_MAGIC[i] {
                    i += 1;
                    if i == BIN_MAGIC.len() {
                        break;
                    }
                } else {
                    i = 0;
                }
                b = input.read_u8()?;
                bytes_read += 1;
            }

            if bytes_read > 4 {
                self.0 = true;
                return Err(Error::UnexpectedData(bytes_read - 4));
            }
        } else {
            self.0 = false;
        }

        let record_size = input.read_u32::<BigEndian>()?;
        if record_size < BIN_MIN_RECORD_SIZE {
            return Err(Error::InvalidRecordSize);
        }

        let tx_id = input.read_u64::<BigEndian>()?;
        let tx_type = input.read_u8()?;
        let tx_type = match tx_type {
            0 => TrType::Deposit,
            1 => TrType::Transfer,
            2 => TrType::Withdrawal,
            _ => return Err(Error::InvalidData("TX_TYPE: Unknown value".to_string())),
        };
        let from_user_id = input.read_u64::<BigEndian>()?;
        let to_user_id = input.read_u64::<BigEndian>()?;
        let amount = input.read_u64::<BigEndian>()?;
        let timestamp = input.read_u64::<BigEndian>()?;
        let status = input.read_u8()?;
        let status = match status {
            0 => TrStatus::Success,
            1 => TrStatus::Failure,
            2 => TrStatus::Pending,
            _ => return Err(Error::InvalidData("STATUS: Unknown value".to_string())),
        };
        let desc_len = input.read_u32::<BigEndian>()?;
        if desc_len as usize > BIN_MAX_DESC_LEN {
            return Err(Error::DescriptionTooLong);
        }
        let mut buf = vec![0u8; desc_len as usize];
        input.read_exact(&mut buf)?;
        let description = match String::from_utf8(buf) {
            Ok(desc) => desc,
            Err(err) => return Err(Error::InvalidData(format!("DESCRIPTION: {}", err))),
        };

        if record_size > BIN_MIN_RECORD_SIZE + desc_len {
            input.consume((record_size - BIN_MIN_RECORD_SIZE - desc_len) as usize);
        }

        Ok(Transaction {
            tx_id,
            tx_type,
            from_user_id,
            to_user_id,
            amount,
            timestamp,
            status,
            description,
        })
    }
}

fn parse_field<T>(name: &str, value: &str) -> Result<T, Error>
where
    T: FromStr,
    <T as FromStr>::Err: fmt::Display,
{
    match value.parse::<T>() {
        Ok(val) => Ok(val),
        Err(err) => Err(Error::InvalidData(format!("{name}: {}", err))),
    }
}

fn build_transaction(parts: &[&str]) -> Result<Transaction, Error> {
    let tx_id = parse_field::<u64>("TX_ID", parts[0])?;

    let tx_type = match parts[1] {
        "DEPOSIT" => TrType::Deposit,
        "TRANSFER" => TrType::Transfer,
        "WITHDRAWAL" => TrType::Withdrawal,
        _ => return Err(Error::InvalidData("TX_TYPE: Unknown value".to_string())),
    };

    let from_user_id = parse_field::<u64>("FROM_USER_ID", parts[2])?;
    let to_user_id = parse_field::<u64>("TO_USER_ID", parts[3])?;
    let amount = parse_field::<u64>("AMOUNT", parts[4])?;
    let timestamp = parse_field::<u64>("TIMESTAMP", parts[5])?;

    let status = match parts[6] {
        "SUCCESS" => TrStatus::Success,
        "FAILURE" => TrStatus::Failure,
        "PENDING" => TrStatus::Pending,
        _ => return Err(Error::InvalidData("STATUS: Unknown value".to_string())),
    };

    let description = parts[7].trim_matches('"').to_string();

    Ok(Transaction {
        tx_id,
        tx_type,
        from_user_id,
        to_user_id,
        amount,
        timestamp,
        status,
        description,
    })
}

impl Read for CsvReader {
    fn read(&mut self, input: &mut impl io::BufRead) -> Result<Transaction, Error> {
        if !self.0 {
            let mut header = String::new();
            input.read_line(&mut header)?;
            if header.trim() != CSV_HEADER {
                return Err(Error::FileHeaderNotFound);
            }
            self.0 = true;
        }

        let mut line = String::new();
        while line.trim().is_empty() {
            line.clear();
            let num_bytes = input.read_line(&mut line)?;
            if num_bytes == 0 {
                return Err(Error::Eof);
            }
        }

        let mut parts: Vec<&str> = line.trim_start().splitn(8, ',').collect();
        if parts.len() != 8 {
            return Err(Error::InvalidData("Invalid CSV line".to_string()));
        }

        let mut description = parts[7].to_string();
        if parts[7].trim_start().starts_with('"') {
            // special processing for description in double quotes
            let mut extra_line = String::new();
            let mut double_quotes_count = description.chars().filter(|&c| c == '"').count();
            while double_quotes_count % 2 != 0 {
                extra_line.clear();
                let num_bytes = input.read_line(&mut extra_line)?;
                if num_bytes == 0 {
                    return Err(Error::InvalidData("Transaction data missing".to_string()));
                }
                double_quotes_count += extra_line.chars().filter(|&c| c == '"').count();
                description += &extra_line;
            }
            parts[7] = description.trim();
        } else {
            parts[7] = parts[7].trim_end();
        }

        build_transaction(&parts)
    }
}

impl Read for TxtReader {
    fn read(&mut self, input: &mut impl io::BufRead) -> Result<Transaction, Error> {
        let mut line = String::new();

        // Skip comments and blank lines between transaction blocks
        while line.starts_with('#') || line.trim().is_empty() {
            line.clear();
            let num_bytes = input.read_line(&mut line)?;
            if num_bytes == 0 {
                return Err(Error::Eof);
            }
        }

        let mut parts = vec![String::new(); 8];
        let mut num_filled_parts = 0;
        'main: loop {
            let (key, value) = match line.split_once(':') {
                Some(v) => v,
                None => {
                    return Err(Error::InvalidData(format!("Invalid line: '{}'", line)));
                }
            };

            let i = match key.trim_end() {
                "TX_ID" => 0,
                "TX_TYPE" => 1,
                "FROM_USER_ID" => 2,
                "TO_USER_ID" => 3,
                "AMOUNT" => 4,
                "TIMESTAMP" => 5,
                "STATUS" => 6,
                "DESCRIPTION" => 7,
                _ => return Err(Error::InvalidData(format!("Unknown key: {}", key))),
            };

            if !parts[i].is_empty() {
                return Err(Error::InvalidData(format!("Duplicate key: {}", key)));
            }

            if i < 7 || !value.trim_start().starts_with('"') {
                let value = value.trim();
                if value.is_empty() {
                    return Err(Error::InvalidData(format!(
                        "There is no value for the key: {}",
                        key
                    )));
                }

                parts[i] = value.to_string();
            } else {
                // special processing for description in double quotes
                let mut description = value.to_string();
                let mut double_quotes_count = description.chars().filter(|&c| c == '"').count();
                while double_quotes_count % 2 != 0 {
                    line.clear();
                    let num_bytes = input.read_line(&mut line)?;
                    if num_bytes == 0 {
                        return Err(Error::InvalidData("Transaction data missing".to_string()));
                    }
                    double_quotes_count += line.chars().filter(|&c| c == '"').count();
                    description += &line;
                }
                parts[i] = description.trim().to_string();
            }

            num_filled_parts += 1;

            // Reading the next line.
            // Ignoring comments, we stop reading when a blank line is encountered.
            loop {
                line.clear();
                let num_bytes = input.read_line(&mut line)?;
                if num_bytes == 0 {
                    // Since the transaction is already in the process of being read
                    // (or has already been read), we ignore EOF in this read call.
                    if num_filled_parts == 8 {
                        break 'main;
                    } else {
                        return Err(Error::InvalidData("Transaction data missing".to_string()));
                    }
                }
                if line.trim().is_empty() {
                    break 'main;
                }
                if !line.starts_with('#') {
                    break;
                }
            }
        }

        if num_filled_parts != 8 {
            return Err(Error::InvalidData("Transaction data missing".to_string()));
        }

        let parts: Vec<&str> = parts.iter().map(String::as_ref).collect();
        build_transaction(&parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_bin_reader() {
        let reader = Reader::new("bin");
        assert!(reader.is_ok());
        assert!(matches!(reader.unwrap(), Reader::BinReader(r) if r.0 == false));
    }

    #[test]
    fn create_csv_reader() {
        let reader = Reader::new("csv");
        assert!(reader.is_ok());
        assert!(matches!(reader.unwrap(), Reader::CsvReader(r) if r.0 == false));
    }

    #[test]
    fn create_txt_reader() {
        let reader = Reader::new("txt");
        assert!(reader.is_ok());
        assert!(matches!(reader.unwrap(), Reader::TxtReader(_)));
    }

    #[test]
    fn read_from_bin_reader_1() {
        #[rustfmt::skip]
        let mut buf = io::Cursor::new(vec![
            /* MAGIC        */ 0x59, 0x50, 0x42, 0x4e,
            /* RECORD_SIZE  */ 0, 0, 0, 46,
            /* TX_ID        */ 0, 0, 0, 0, 0, 0, 0, 18,
            /* TX_TYPE      */ 1,
            /* FROM_USER_ID */ 0, 0, 0, 0, 0, 0, 0, 1,
            /* TO_USER_ID   */ 0, 0, 0, 0, 0, 0, 0, 2,
            /* AMOUNT       */ 0, 0, 0, 0, 0, 0, 0, 53,
            /* TIMESTAMP    */ 0, 0, 0, 0, 0, 0, 0, 19,
            /* STATUS       */ 2,
            /* DESC_LEN     */ 0, 0, 0, 0,
        ]);

        let mut reader = Reader::new("bin").unwrap();

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 18);
        assert_eq!(tr.tx_type, TrType::Transfer);
        assert_eq!(tr.from_user_id, 1);
        assert_eq!(tr.to_user_id, 2);
        assert_eq!(tr.amount, 53);
        assert_eq!(tr.timestamp, 19);
        assert_eq!(tr.status, TrStatus::Pending);
        assert!(tr.description.is_empty());

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::Eof));
    }

    #[test]
    fn read_from_bin_reader_2() {
        #[rustfmt::skip]
        let mut buf = io::Cursor::new(vec![
                               0x59, 0x50, 0x42, 0x4f,  // <- UnexpectedData(4 bytes)
            /* MAGIC        */ 0x59, 0x50, 0x42, 0x4e,
            /* RECORD_SIZE  */ 0, 0, 0, 46,
            /* TX_ID        */ 0, 0, 0, 0, 0, 0, 0, 18,
            /* TX_TYPE      */ 1,
            /* FROM_USER_ID */ 0, 0, 0, 0, 0, 0, 0, 1,
            /* TO_USER_ID   */ 0, 0, 0, 0, 0, 0, 0, 2,
            /* AMOUNT       */ 0, 0, 0, 0, 0, 0, 0, 53,
            /* TIMESTAMP    */ 0, 0, 0, 0, 0, 0, 0, 19,
            /* STATUS       */ 2,
            /* DESC_LEN     */ 0, 0, 0, 0,
        ]);

        let mut reader = Reader::new("bin").unwrap();

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::UnexpectedData(sz) if sz == 4));

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 18);
        assert_eq!(tr.tx_type, TrType::Transfer);
        assert_eq!(tr.from_user_id, 1);
        assert_eq!(tr.to_user_id, 2);
        assert_eq!(tr.amount, 53);
        assert_eq!(tr.timestamp, 19);
        assert_eq!(tr.status, TrStatus::Pending);
        assert!(tr.description.is_empty());

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::Eof));
    }

    #[test]
    fn read_from_bin_reader_3() {
        #[rustfmt::skip]
        let mut buf = io::Cursor::new(vec![
            /* MAGIC        */ 0x59, 0x50, 0x42, 0x4e,
            /* RECORD_SIZE  */ 0, 0, 0, 46,
            /* TX_ID        */ 0, 0, 0, 0, 0, 0, 0, 18,
            /* TX_TYPE      */ 1,
            /* FROM_USER_ID */ 0, 0, 0, 0, 0, 0, 0, 1,
            /* TO_USER_ID   */ 0, 0, 0, 0, 0, 0, 0, 2,
            /* AMOUNT       */ 0, 0, 0, 0, 0, 0, 0, 53,
            /* TIMESTAMP    */ 0, 0, 0, 0, 0, 0, 0, 19,
            /* STATUS       */ 2,
            /* DESC_LEN     */ 0, 0, 0, 0,
            /* MAGIC        */ 0x59, 0x50, 0x42, 0x4e,
            /* RECORD_SIZE  */ 0, 0, 0, 58,
            /* TX_ID        */ 0, 0, 0, 0, 0, 1, 1, 1,
            /* TX_TYPE      */ 2,
            /* FROM_USER_ID */ 0, 0, 0, 0, 0, 0, 2, 1,
            /* TO_USER_ID   */ 0, 0, 0, 0, 0, 5, 0, 2,
            /* AMOUNT       */ 1, 2, 3, 4, 5, 6, 7, 8,
            /* TIMESTAMP    */ 8, 7, 6, 5, 4, 3, 2, 1,
            /* STATUS       */ 0,
            /* DESC_LEN     */ 0, 0, 0, 12,
            /* DESCRIPTION  */ b'H', b'e', b'l', b'l', b'o', b' ', b'W', b'o', b'r', b'l', b'd', b'!',
        ]);

        let mut reader = Reader::new("bin").unwrap();

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 18);
        assert_eq!(tr.tx_type, TrType::Transfer);
        assert_eq!(tr.from_user_id, 1);
        assert_eq!(tr.to_user_id, 2);
        assert_eq!(tr.amount, 53);
        assert_eq!(tr.timestamp, 19);
        assert_eq!(tr.status, TrStatus::Pending);
        assert!(tr.description.is_empty());

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 65793);
        assert_eq!(tr.tx_type, TrType::Withdrawal);
        assert_eq!(tr.from_user_id, 513);
        assert_eq!(tr.to_user_id, 327682);
        assert_eq!(tr.amount, 72623859790382856);
        assert_eq!(tr.timestamp, 578437695752307201);
        assert_eq!(tr.status, TrStatus::Success);
        assert!(tr.description == "Hello World!");

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::Eof));
    }

    #[test]
    fn read_from_bin_reader_4() {
        #[rustfmt::skip]
        let mut buf = io::Cursor::new(vec![
            /* MAGIC        */ 0x59, 0x50, 0x42, 0x4e,
            /* RECORD_SIZE  */ 0, 0, 0, 1,               // <- InvalidRecordSize
            /* TX_ID        */ 0, 0, 0, 0, 0, 0, 0, 18,  // \
            /* TX_TYPE      */ 1,                        // |
            /* FROM_USER_ID */ 0, 0, 0, 0, 0, 0, 0, 1,   // | UnexpectedData(46 bytes)
            /* TO_USER_ID   */ 0, 0, 0, 0, 0, 0, 0, 2,   // |
            /* AMOUNT       */ 0, 0, 0, 0, 0, 0, 0, 53,  // |
            /* TIMESTAMP    */ 0, 0, 0, 0, 0, 0, 0, 19,  // |
            /* STATUS       */ 2,                        // |
            /* DESC_LEN     */ 0, 0, 0, 0,               // /
            /* MAGIC        */ 0x59, 0x50, 0x42, 0x4e,
            /* RECORD_SIZE  */ 0, 0, 0, 58,
            /* TX_ID        */ 0, 0, 0, 0, 0, 1, 1, 1,
            /* TX_TYPE      */ 3,                        // <- InvalidData
            /* FROM_USER_ID */ 0, 0, 0, 0, 0, 0, 2, 1,   // \
            /* TO_USER_ID   */ 0, 0, 0, 0, 0, 5, 0, 2,   // |
            /* AMOUNT       */ 1, 2, 3, 4, 5, 6, 7, 8,   // | UnexpectedData(49 bytes)
            /* TIMESTAMP    */ 8, 7, 6, 5, 4, 3, 2, 1,   // |
            /* STATUS       */ 0,                        // |
            /* DESC_LEN     */ 0, 0, 0, 12,              // |
            /* DESCRIPTION  */ b'H', b'e', b'l', b'l', b'o', b' ', b'W', b'o', b'r', b'l', b'd', b'!',
            /* MAGIC        */ 0x59, 0x50, 0x42, 0x4e,
            /* RECORD_SIZE  */ 0, 0, 0, 58,
            /* TX_ID        */ 0, 0, 0, 0, 0, 1, 1, 1,
            /* TX_TYPE      */ 0,
            /* FROM_USER_ID */ 0, 0, 0, 0, 0, 0, 2, 1,
            /* TO_USER_ID   */ 0, 0, 0, 0, 0, 5, 0, 2,
            /* AMOUNT       */ 1, 2, 3, 4, 5, 6, 7, 8,
            /* TIMESTAMP    */ 8, 7, 6, 5, 4, 3, 2, 1,
            /* STATUS       */ 3,                        // <- InvalidData
            /* DESC_LEN     */ 0, 0, 0, 12,
            /* DESCRIPTION  */ b'H', b'e', b'l', b'l', b'o', b' ', b'W', b'o', b'r', b'l', b'd', b'!',
        ]);

        let mut reader = Reader::new("bin").unwrap();

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::InvalidRecordSize));

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::UnexpectedData(sz) if sz == 46));

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(
            matches!(result.err().unwrap(), Error::InvalidData(s) if s == "TX_TYPE: Unknown value")
        );

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::UnexpectedData(sz) if sz == 49));

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(
            matches!(result.err().unwrap(), Error::InvalidData(s) if s == "STATUS: Unknown value")
        );

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(
            matches!(result.err().unwrap(), Error::Io(e) if e.kind() == io::ErrorKind::UnexpectedEof)
        );
    }

    #[test]
    fn read_from_csv_reader_1() {
        #[rustfmt::skip]
        let mut buf = io::Cursor::new(concat!(
            "TX_ID,TX_TYPE,FROM_USER_ID,TO_USER_ID,AMOUNT,TIMESTAMP,STATUS,DESCRIPTION\n",
            "254245,DEPOSIT,156,923424,1241,1341841431,SUCCESS,\"\"\n",
        ).as_bytes());

        let mut reader = Reader::new("csv").unwrap();

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 254245);
        assert_eq!(tr.tx_type, TrType::Deposit);
        assert_eq!(tr.from_user_id, 156);
        assert_eq!(tr.to_user_id, 923424);
        assert_eq!(tr.amount, 1241);
        assert_eq!(tr.timestamp, 1341841431);
        assert_eq!(tr.status, TrStatus::Success);
        assert!(tr.description.is_empty());

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::Eof));
    }

    #[test]
    fn read_from_csv_reader_2() {
        #[rustfmt::skip]
        let mut buf = io::Cursor::new(concat!(
            // without header
            "254245,DEPOSIT,156,923424,1241,1341841431,SUCCESS,\"\"\n",
        ).as_bytes());

        let mut reader = Reader::new("csv").unwrap();

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::FileHeaderNotFound));
    }

    #[test]
    fn read_from_csv_reader_3() {
        #[rustfmt::skip]
        let mut buf = io::Cursor::new(concat!(
            "TX_ID,TX_TYPE,FROM_USER_ID,TO_USER_ID,AMOUNT,TIMESTAMP,STATUS,DESCRIPTION\n",
            "254245,DEPOSIT,156,923424,1241,1341841431,SUCCESS,\"\"\n",
            "4236,TRANSFER,26456,90835,8741,989784,FAILURE,\"Another mortgage payment\"\n",
            "134,WITHDRAWAL,315,2,55,373,PENDING,\"Car loan repayment\"\n",
        ).as_bytes());

        let mut reader = Reader::new("csv").unwrap();

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 254245);
        assert_eq!(tr.tx_type, TrType::Deposit);
        assert_eq!(tr.from_user_id, 156);
        assert_eq!(tr.to_user_id, 923424);
        assert_eq!(tr.amount, 1241);
        assert_eq!(tr.timestamp, 1341841431);
        assert_eq!(tr.status, TrStatus::Success);
        assert!(tr.description.is_empty());

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 4236);
        assert_eq!(tr.tx_type, TrType::Transfer);
        assert_eq!(tr.from_user_id, 26456);
        assert_eq!(tr.to_user_id, 90835);
        assert_eq!(tr.amount, 8741);
        assert_eq!(tr.timestamp, 989784);
        assert_eq!(tr.status, TrStatus::Failure);
        assert!(tr.description == "Another mortgage payment");

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 134);
        assert_eq!(tr.tx_type, TrType::Withdrawal);
        assert_eq!(tr.from_user_id, 315);
        assert_eq!(tr.to_user_id, 2);
        assert_eq!(tr.amount, 55);
        assert_eq!(tr.timestamp, 373);
        assert_eq!(tr.status, TrStatus::Pending);
        assert!(tr.description == "Car loan repayment");

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::Eof));
    }

    #[test]
    fn read_from_csv_reader_4() {
        #[rustfmt::skip]
        let mut buf = io::Cursor::new(concat!(
            "TX_ID,TX_TYPE,FROM_USER_ID,TO_USER_ID,AMOUNT,TIMESTAMP,STATUS,DESCRIPTION\n",
            "254245,DEPOSIT,user,923424,1241,1341841431,SUCCESS,\"\"\n",
        ).as_bytes());

        let mut reader = Reader::new("csv").unwrap();

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::InvalidData(_)));

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::Eof));
    }

    #[test]
    fn read_from_csv_reader_5() {
        #[rustfmt::skip]
        let mut buf = io::Cursor::new(concat!(
            "TX_ID,TX_TYPE,FROM_USER_ID,TO_USER_ID,AMOUNT,TIMESTAMP,STATUS,DESCRIPTION\n",
            "4236,TRANSFER,26456,90835,8741,989784,FAILURE,\"Another, mortgage payment\"\n",
            "134,WITHDRAWAL,315,2,55,373,PENDING,\"Car, loan,, repayment,\"\n",
        ).as_bytes());

        let mut reader = Reader::new("csv").unwrap();

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 4236);
        assert_eq!(tr.tx_type, TrType::Transfer);
        assert_eq!(tr.from_user_id, 26456);
        assert_eq!(tr.to_user_id, 90835);
        assert_eq!(tr.amount, 8741);
        assert_eq!(tr.timestamp, 989784);
        assert_eq!(tr.status, TrStatus::Failure);
        assert!(tr.description == "Another, mortgage payment");

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 134);
        assert_eq!(tr.tx_type, TrType::Withdrawal);
        assert_eq!(tr.from_user_id, 315);
        assert_eq!(tr.to_user_id, 2);
        assert_eq!(tr.amount, 55);
        assert_eq!(tr.timestamp, 373);
        assert_eq!(tr.status, TrStatus::Pending);
        assert!(tr.description == "Car, loan,, repayment,");

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::Eof));
    }

    #[test]
    fn read_from_csv_reader_6() {
        #[rustfmt::skip]
        let mut buf = io::Cursor::new(concat!(
            "TX_ID,TX_TYPE,FROM_USER_ID,TO_USER_ID,AMOUNT,TIMESTAMP,STATUS,DESCRIPTION\n",
            "4236,TRANSFER,26456,90835,8741,989784,FAILURE,\"This, is, \"multiline\"\n description \"with\" commas\n,double quotes and new lines\"\n",
            "134,WITHDRAWAL,315,2,55,373,PENDING,\"This,\"\" is,\n the\n \"@@@\" description\"\n",
        ).as_bytes());

        let mut reader = Reader::new("csv").unwrap();

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 4236);
        assert_eq!(tr.tx_type, TrType::Transfer);
        assert_eq!(tr.from_user_id, 26456);
        assert_eq!(tr.to_user_id, 90835);
        assert_eq!(tr.amount, 8741);
        assert_eq!(tr.timestamp, 989784);
        assert_eq!(tr.status, TrStatus::Failure);
        assert!(
            tr.description
                == "This, is, \"multiline\"\n description \"with\" commas\n,double quotes and new lines"
        );

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 134);
        assert_eq!(tr.tx_type, TrType::Withdrawal);
        assert_eq!(tr.from_user_id, 315);
        assert_eq!(tr.to_user_id, 2);
        assert_eq!(tr.amount, 55);
        assert_eq!(tr.timestamp, 373);
        assert_eq!(tr.status, TrStatus::Pending);
        assert!(tr.description == "This,\"\" is,\n the\n \"@@@\" description");

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::Eof));
    }

    #[test]
    fn read_from_txt_reader_1() {
        #[rustfmt::skip]
        let mut buf = io::Cursor::new(concat!(
            "TX_ID: 254245\n",
            "TX_TYPE: DEPOSIT\n",
            "FROM_USER_ID: 156\n",
            "TO_USER_ID: 923424\n",
            "AMOUNT: 1241\n",
            "TIMESTAMP: 1341841431\n",
            "STATUS: SUCCESS\n",
            "DESCRIPTION: \"\"\n",
        ).as_bytes());

        let mut reader = Reader::new("txt").unwrap();

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 254245);
        assert_eq!(tr.tx_type, TrType::Deposit);
        assert_eq!(tr.from_user_id, 156);
        assert_eq!(tr.to_user_id, 923424);
        assert_eq!(tr.amount, 1241);
        assert_eq!(tr.timestamp, 1341841431);
        assert_eq!(tr.status, TrStatus::Success);
        assert!(tr.description.is_empty());

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::Eof));
    }

    #[test]
    fn read_from_txt_reader_2() {
        #[rustfmt::skip]
        let mut buf = io::Cursor::new(concat!(
            "# This is comment\n",
            "TX_ID: 254245\n",
            "TX_TYPE: DEPOSIT\n",
            "FROM_USER_ID: 156\n",
            "TO_USER_ID: 923424\n",
            "AMOUNT: 1241\n",
            "TIMESTAMP: 1341841431\n",
            "STATUS: SUCCESS\n",
            "DESCRIPTION: \"\"",
            "\n",
            "# This is comment too\n",
            "\n",
            "\n",
            "DESCRIPTION: \"This is the description\"\n",
            "FROM_USER_ID: 23\n",
            "TIMESTAMP: 89242424\n",
            "TO_USER_ID: 0\n",
            "# Comment !!!\n",
            "TX_ID: 1\n",
            "AMOUNT: 1000000\n",
            "STATUS: PENDING\n",
            "TX_TYPE: WITHDRAWAL\n",
        ).as_bytes());

        let mut reader = Reader::new("txt").unwrap();

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 254245);
        assert_eq!(tr.tx_type, TrType::Deposit);
        assert_eq!(tr.from_user_id, 156);
        assert_eq!(tr.to_user_id, 923424);
        assert_eq!(tr.amount, 1241);
        assert_eq!(tr.timestamp, 1341841431);
        assert_eq!(tr.status, TrStatus::Success);
        assert!(tr.description.is_empty());

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 1);
        assert_eq!(tr.tx_type, TrType::Withdrawal);
        assert_eq!(tr.from_user_id, 23);
        assert_eq!(tr.to_user_id, 0);
        assert_eq!(tr.amount, 1000000);
        assert_eq!(tr.timestamp, 89242424);
        assert_eq!(tr.status, TrStatus::Pending);
        assert!(tr.description == "This is the description");

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::Eof));
    }

    #[test]
    fn read_from_txt_reader_3() {
        #[rustfmt::skip]
        let mut buf = io::Cursor::new(concat!(
            "TX_ID: 254245\n",
            "TX_TYPE: DEPOSOT\n",
            "FROM_USER_ID: 156\n",
            "TO_USER_ID: user\n",
            "AMOUNT: 1241\n",
            "TIMESTAMP: 1341841431\n",
            "STATUS: SUCCESS\n",
            "DESCRIPTION: \"\"\n",
        ).as_bytes());

        let mut reader = Reader::new("txt").unwrap();

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::InvalidData(_)));

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::Eof));
    }

    #[test]
    fn read_from_txt_reader_4() {
        #[rustfmt::skip]
        let mut buf = io::Cursor::new(concat!(
            "# This is comment\n",
            "TX_ID: 254245\n",
            "TX_TYPE: DEPOSIT\n",
            "FROM_USER_ID: 156\n",
            "TO_USER_ID: 923424\n",
            "AMOUNT: 1241\n",
            "TIMESTAMP: 1341841431\n",
            "STATUS: SUCCESS\n",
            "DESCRIPTION: \"This, is, \"multiline\"\n description \"with\" commas\n,double quotes and new lines\"",
            "\n",
            "# This is comment too\n",
            "\n",
            "\n",
            "DESCRIPTION: \"This,\"\" is,\n the\n \"@@@\" description\"\n",
            "FROM_USER_ID: 23\n",
            "TIMESTAMP: 89242424\n",
            "TO_USER_ID: 0\n",
            "# Comment !!!\n",
            "TX_ID: 1\n",
            "AMOUNT: 1000000\n",
            "STATUS: PENDING\n",
            "TX_TYPE: WITHDRAWAL\n",
        ).as_bytes());

        let mut reader = Reader::new("txt").unwrap();

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 254245);
        assert_eq!(tr.tx_type, TrType::Deposit);
        assert_eq!(tr.from_user_id, 156);
        assert_eq!(tr.to_user_id, 923424);
        assert_eq!(tr.amount, 1241);
        assert_eq!(tr.timestamp, 1341841431);
        assert_eq!(tr.status, TrStatus::Success);
        assert!(
            tr.description
                == "This, is, \"multiline\"\n description \"with\" commas\n,double quotes and new lines"
        );

        let result = reader.read(&mut buf);
        assert!(result.is_ok());
        let tr = result.unwrap();
        assert_eq!(tr.tx_id, 1);
        assert_eq!(tr.tx_type, TrType::Withdrawal);
        assert_eq!(tr.from_user_id, 23);
        assert_eq!(tr.to_user_id, 0);
        assert_eq!(tr.amount, 1000000);
        assert_eq!(tr.timestamp, 89242424);
        assert_eq!(tr.status, TrStatus::Pending);
        assert!(tr.description == "This,\"\" is,\n the\n \"@@@\" description");

        let result = reader.read(&mut buf);
        assert!(result.is_err());
        assert!(matches!(result.err().unwrap(), Error::Eof));
    }
}
