use std::io;

use byteorder::{BigEndian, WriteBytesExt};

use crate::Error;
use crate::TrStatus;
use crate::TrType;
use crate::Transaction;

pub(crate) enum Writer {
    BinWriter(BinWriter),
    CsvWriter(CsvWriter),
    TxtWriter(TxtWriter),
}

impl Writer {
    pub(crate) fn new(format: &str) -> Result<Self, Error> {
        if format.eq_ignore_ascii_case("bin") || format.eq_ignore_ascii_case("binary") {
            Ok(Writer::BinWriter(BinWriter))
        } else if format.eq_ignore_ascii_case("csv") {
            Ok(Writer::CsvWriter(CsvWriter(false)))
        } else if format.eq_ignore_ascii_case("txt") || format.eq_ignore_ascii_case("text") {
            Ok(Writer::TxtWriter(TxtWriter))
        } else {
            Err(Error::UnsupportedFormat)
        }
    }

    pub(crate) fn write(
        &mut self,
        tr: &Transaction,
        output: &mut impl io::Write,
    ) -> Result<(), Error> {
        match self {
            Writer::BinWriter(writer) => writer.write(tr, output),
            Writer::CsvWriter(writer) => writer.write(tr, output),
            Writer::TxtWriter(writer) => writer.write(tr, output),
        }
    }
}

pub(crate) struct BinWriter;
pub(crate) struct CsvWriter(bool);
pub(crate) struct TxtWriter;

trait Write {
    fn write(&mut self, tr: &Transaction, output: &mut impl io::Write) -> Result<(), Error>;
}

use crate::reader::BIN_MAGIC;
use crate::reader::BIN_MAX_DESC_LEN;
use crate::reader::BIN_MIN_RECORD_SIZE;
use crate::reader::CSV_HEADER;

impl Write for BinWriter {
    fn write(&mut self, tr: &Transaction, output: &mut impl io::Write) -> Result<(), Error> {
        if tr.description.len() > BIN_MAX_DESC_LEN {
            return Err(Error::DescriptionTooLong);
        }
        output.write_all(BIN_MAGIC)?;
        output.write_u32::<BigEndian>(BIN_MIN_RECORD_SIZE + (tr.description.len() as u32))?;
        output.write_u64::<BigEndian>(tr.tx_id)?;
        output.write_u8(tr.tx_type as u8)?;
        output.write_u64::<BigEndian>(tr.from_user_id)?;
        output.write_u64::<BigEndian>(tr.to_user_id)?;
        output.write_u64::<BigEndian>(tr.amount)?;
        output.write_u64::<BigEndian>(tr.timestamp)?;
        output.write_u8(tr.status as u8)?;
        output.write_u32::<BigEndian>(tr.description.len() as u32)?;
        output.write_all(tr.description.as_bytes())?;
        output.flush()?;
        Ok(())
    }
}

fn get_tr_type_str(tr_type: TrType) -> &'static str {
    match tr_type {
        TrType::Deposit => "DEPOSIT",
        TrType::Transfer => "TRANSFER",
        TrType::Withdrawal => "WITHDRAWAL",
    }
}

fn get_tr_status_str(tr_status: TrStatus) -> &'static str {
    match tr_status {
        TrStatus::Success => "SUCCESS",
        TrStatus::Failure => "FAILURE",
        TrStatus::Pending => "PENDING",
    }
}

impl Write for CsvWriter {
    fn write(&mut self, tr: &Transaction, output: &mut impl io::Write) -> Result<(), Error> {
        if !self.0 {
            writeln!(output, "{}", CSV_HEADER)?;
            self.0 = true;
        }

        writeln!(
            output,
            "{},{},{},{},{},{},{},\"{}\"",
            tr.tx_id,
            get_tr_type_str(tr.tx_type),
            tr.from_user_id,
            tr.to_user_id,
            tr.amount,
            tr.timestamp,
            get_tr_status_str(tr.status),
            tr.description.replace("\"", "\"\"") // escape double-quotes according to RFC 4180
        )?;

        Ok(())
    }
}

impl Write for TxtWriter {
    fn write(&mut self, tr: &Transaction, output: &mut impl io::Write) -> Result<(), Error> {
        writeln!(
            output,
            r#"TX_ID: {}
TX_TYPE: {}
FROM_USER_ID: {}
TO_USER_ID: {}
AMOUNT: {}
TIMESTAMP: {}
STATUS: {}
DESCRIPTION: "{}"
"#,
            tr.tx_id,
            get_tr_type_str(tr.tx_type),
            tr.from_user_id,
            tr.to_user_id,
            tr.amount,
            tr.timestamp,
            get_tr_status_str(tr.status),
            tr.description.replace("\"", "\"\"") // escape double-quotes according to RFC 4180
        )?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_bin_writer() {
        let writer = Writer::new("bin");
        assert!(writer.is_ok());
        assert!(matches!(writer.unwrap(), Writer::BinWriter(_)));
    }

    #[test]
    fn create_csv_writer() {
        let writer = Writer::new("csv");
        assert!(writer.is_ok());
        assert!(matches!(writer.unwrap(), Writer::CsvWriter(w) if w.0 == false));
    }

    #[test]
    fn create_txt_writer() {
        let writer = Writer::new("txt");
        assert!(writer.is_ok());
        assert!(matches!(writer.unwrap(), Writer::TxtWriter(_)));
    }

    #[test]
    fn write_to_bin_writer_1() {
        let mut buf = io::Cursor::new(Vec::new());
        let mut writer = Writer::new("bin").unwrap();

        let tr = Transaction {
            tx_id: 178,
            tx_type: TrType::Transfer,
            from_user_id: 500,
            to_user_id: 200,
            amount: 100000,
            timestamp: 8000,
            status: TrStatus::Pending,
            description: "Description ???".to_string(),
        };

        let result = writer.write(&tr, &mut buf);
        assert!(result.is_ok());
        let data = buf.into_inner();
        #[rustfmt::skip]
        let expected = [
            /* MAGIC        */ 0x59, 0x50, 0x42, 0x4e,
            /* RECORD_SIZE  */ 0, 0, 0, 61,
            /* TX_ID        */ 0, 0, 0, 0, 0, 0, 0, 178,
            /* TX_TYPE      */ 1,
            /* FROM_USER_ID */ 0, 0, 0, 0, 0, 0, 1, 244,
            /* TO_USER_ID   */ 0, 0, 0, 0, 0, 0, 0, 200,
            /* AMOUNT       */ 0, 0, 0, 0, 0, 1, 134, 160,
            /* TIMESTAMP    */ 0, 0, 0, 0, 0, 0, 31, 64,
            /* STATUS       */ 2,
            /* DESC_LEN     */ 0, 0, 0, 15,
            /* DESCRIPTION  */ b'D', b'e', b's', b'c', b'r', b'i', b'p', b't', b'i', b'o', b'n', b' ', b'?', b'?', b'?',
        ];
        assert_eq!(data, expected);
    }

    #[test]
    fn write_to_csv_writer_1() {
        let mut buf = io::Cursor::new(Vec::new());
        let mut writer = Writer::new("csv").unwrap();

        let tr = Transaction {
            tx_id: 178,
            tx_type: TrType::Transfer,
            from_user_id: 500,
            to_user_id: 200,
            amount: 100000,
            timestamp: 8000,
            status: TrStatus::Pending,
            description: "Description ???".to_string(),
        };

        let result = writer.write(&tr, &mut buf);
        assert!(result.is_ok());
        let data = buf.into_inner();
        #[rustfmt::skip]
        let expected =
            b"TX_ID,TX_TYPE,FROM_USER_ID,TO_USER_ID,AMOUNT,TIMESTAMP,STATUS,DESCRIPTION\n\
            178,TRANSFER,500,200,100000,8000,PENDING,\"Description ???\"\n";
        assert_eq!(data, expected);
    }

    #[test]
    fn write_to_csv_writer_2() {
        let mut buf = io::Cursor::new(Vec::new());
        let mut writer = Writer::new("csv").unwrap();

        let tr = Transaction {
            tx_id: 178,
            tx_type: TrType::Transfer,
            from_user_id: 500,
            to_user_id: 200,
            amount: 100000,
            timestamp: 8000,
            status: TrStatus::Pending,
            description: "\"Hello\", Yuriy\nHow \"are\" you!".to_string(),
        };

        let result = writer.write(&tr, &mut buf);
        assert!(result.is_ok());
        let data = buf.into_inner();
        #[rustfmt::skip]
        let expected =
            b"TX_ID,TX_TYPE,FROM_USER_ID,TO_USER_ID,AMOUNT,TIMESTAMP,STATUS,DESCRIPTION\n\
            178,TRANSFER,500,200,100000,8000,PENDING,\"\"\"Hello\"\", Yuriy\nHow \"\"are\"\" you!\"\n";
        assert_eq!(data, expected);
    }

    #[test]
    fn write_to_txt_writer_1() {
        let mut buf = io::Cursor::new(Vec::new());
        let mut writer = Writer::new("txt").unwrap();

        let tr = Transaction {
            tx_id: 178,
            tx_type: TrType::Transfer,
            from_user_id: 500,
            to_user_id: 200,
            amount: 100000,
            timestamp: 8000,
            status: TrStatus::Pending,
            description: "Description ???".to_string(),
        };

        let result = writer.write(&tr, &mut buf);
        assert!(result.is_ok());
        let data = buf.into_inner();
        #[rustfmt::skip]
        let expected =
            b"TX_ID: 178\n\
            TX_TYPE: TRANSFER\n\
            FROM_USER_ID: 500\n\
            TO_USER_ID: 200\n\
            AMOUNT: 100000\n\
            TIMESTAMP: 8000\n\
            STATUS: PENDING\n\
            DESCRIPTION: \"Description ???\"\n\
            \n";
        assert_eq!(data, expected);
    }

    #[test]
    fn write_to_txt_writer_2() {
        let mut buf = io::Cursor::new(Vec::new());
        let mut writer = Writer::new("txt").unwrap();

        let tr = Transaction {
            tx_id: 178,
            tx_type: TrType::Transfer,
            from_user_id: 500,
            to_user_id: 200,
            amount: 100000,
            timestamp: 8000,
            status: TrStatus::Pending,
            description: "\"Hello\", Yuriy\nHow \"are\" you!".to_string(),
        };

        let result = writer.write(&tr, &mut buf);
        assert!(result.is_ok());
        let data = buf.into_inner();
        #[rustfmt::skip]
        let expected =
            b"TX_ID: 178\n\
            TX_TYPE: TRANSFER\n\
            FROM_USER_ID: 500\n\
            TO_USER_ID: 200\n\
            AMOUNT: 100000\n\
            TIMESTAMP: 8000\n\
            STATUS: PENDING\n\
            DESCRIPTION: \"\"\"Hello\"\", Yuriy\nHow \"\"are\"\" you!\"\n\
            \n";
        assert_eq!(data, expected);
    }
}
