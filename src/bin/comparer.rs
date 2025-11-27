use std::fs::File;
use std::io;
use std::process::ExitCode;

use clap::{Arg, Command};
use findata::{TrReader, TrWriter};

fn main() -> ExitCode {
    const VERSION: &str = env!("CARGO_PKG_VERSION");

    let matches = Command::new("comparer")
        .version(VERSION)
        .about("Financial Data Comparer")
        .long_about(concat!(
            "Financial Data Comparer.\n",
            "Used to compare financial data in two files.\n",
            "Supported file formats: bin (binary), csv, txt (text)"
        ))
        .arg(
            Arg::new("file1")
                .long("file1")
                .value_name("file")
                .help("File no. 1")
                .required(true),
        )
        .arg(
            Arg::new("format1")
                .long("format1")
                .value_name("format")
                .help("File no. 1 format")
                .required(true),
        )
        .arg(
            Arg::new("file2")
                .long("file2")
                .value_name("file")
                .help("File no. 2")
                .required(true),
        )
        .arg(
            Arg::new("format2")
                .long("format2")
                .value_name("format")
                .help("File no. 2 format")
                .required(true),
        )
        .get_matches();

    let file1 = matches.get_one::<String>("file1").expect("required");
    let file1 = match File::open(file1) {
        Ok(file) => file,
        Err(err) => {
            eprintln!("Failed to open file no. 1 '{file1}': {err}");
            return ExitCode::FAILURE;
        }
    };

    let file2 = matches.get_one::<String>("file2").expect("required");
    let file2 = match File::open(file2) {
        Ok(file) => file,
        Err(err) => {
            eprintln!("Failed to open file no. 2 '{file2}': {err}");
            return ExitCode::FAILURE;
        }
    };

    let format1 = matches.get_one::<String>("format1").expect("required");

    let reader1 = if let Ok(reader) = TrReader::new(format1, file1) {
        reader
    } else {
        eprintln!("'{format1}' format is not supported for the file no. 1");
        return ExitCode::FAILURE;
    };

    let format2 = matches.get_one::<String>("format2").expect("required");

    let reader2 = if let Ok(reader) = TrReader::new(format2, file2) {
        reader
    } else {
        eprintln!("'{format2}' format is not supported for the file no. 2");
        return ExitCode::FAILURE;
    };

    let mut diff_writer =
        TrWriter::new("txt", io::stdout().lock()).expect("'txt' writer must be available");

    let mut it1 = reader1.transactions();
    let mut it2 = reader2.transactions();

    let mut tr_count = 0;
    let mut n_diffs = 0;

    loop {
        let r1: Option<findata::Transaction> = loop {
            match it1.next() {
                Some(r) => {
                    if r.is_ok() {
                        break Some(r.unwrap());
                    }
                }
                None => break None,
            }
        };

        let r2: Option<findata::Transaction> = loop {
            match it2.next() {
                Some(r) => {
                    if r.is_ok() {
                        break Some(r.unwrap());
                    }
                }
                None => break None,
            }
        };

        if r1.is_none() && r2.is_none() {
            if n_diffs == 0 {
                println!("The contents of the files are identical.");
            }
            break;
        } else if r1.is_none() {
            println!("File no. 2 contains more transactions than file no. 1.");
            break;
        } else if r2.is_none() {
            println!("File no. 1 contains more transactions than file no. 2.");
            break;
        } else {
            tr_count += 1;
            let tr1 = r1.expect("must be a transaction");
            let tr2 = r2.expect("must be a transaction");
            if tr1 != tr2 {
                n_diffs += 1;
                println!("Transactions #{tr_count} is different:");
                println!("=== transaction from file no. 1 ===");
                let _ = diff_writer.write(&tr1);
                let _ = diff_writer.flush();
                println!("=== transaction from file no. 2 ===");
                let _ = diff_writer.write(&tr2);
                let _ = diff_writer.flush();
            }
        }
    }

    ExitCode::SUCCESS
}
