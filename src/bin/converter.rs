use std::fs::File;
use std::io;
use std::process::ExitCode;

use clap::{Arg, Command};
use findata::{TrReader, TrWriter};

fn main() -> ExitCode {
    const VERSION: &str = env!("CARGO_PKG_VERSION");

    let matches = Command::new("converter")
        .version(VERSION)
        .about("Financial Data Converter")
        .long_about(concat!(
            "Financial Data Converter.\n",
            "Used to convert transaction data from one format to another.\n",
            "Supported file formats: bin (binary), csv, txt (text)"
        ))
        .arg(
            Arg::new("input")
                .long("input")
                .value_name("file")
                .default_value("")
                .hide_default_value(true)
                .help("Input file. Default is standard input"),
        )
        .arg(
            Arg::new("input-format")
                .long("input-format")
                .value_name("format")
                .help("Input file format")
                .required(true),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .value_name("file")
                .default_value("")
                .hide_default_value(true)
                .help("Output file. Default is standard output"),
        )
        .arg(
            Arg::new("output-format")
                .long("output-format")
                .value_name("format")
                .help("Output file format")
                .required(true),
        )
        .get_matches();

    let input = matches.get_one::<String>("input").expect("default");
    let input: Box<dyn io::Read> = if input.is_empty() {
        Box::new(io::stdin().lock())
    } else {
        match File::open(input) {
            Ok(file) => Box::new(file),
            Err(err) => {
                eprintln!("Failed to open input file '{input}': {err}");
                return ExitCode::FAILURE;
            }
        }
    };

    let output = matches.get_one::<String>("output").expect("default");
    let output: Box<dyn io::Write> = if output.is_empty() {
        Box::new(io::stdout().lock())
    } else {
        match File::create(output) {
            Ok(file) => Box::new(file),
            Err(err) => {
                eprintln!("Failed to open output file '{output}': {err}");
                return ExitCode::FAILURE;
            }
        }
    };

    let input_format = matches.get_one::<String>("input-format").expect("required");

    let reader = if let Ok(reader) = TrReader::new(input_format, input) {
        reader
    } else {
        eprintln!("'{input_format}' format is not supported for the input file");
        return ExitCode::FAILURE;
    };

    let output_format = matches
        .get_one::<String>("output-format")
        .expect("required");

    let mut writer = if let Ok(writer) = TrWriter::new(output_format, output) {
        writer
    } else {
        eprintln!("'{output_format}' format is not supported for the output file");
        return ExitCode::FAILURE;
    };

    for tr in reader.transactions() {
        match tr {
            Ok(tr) => match writer.write(&tr) {
                Ok(()) => {}
                Err(err) => {
                    eprintln!("Error writing to output file: {err}");
                    return ExitCode::FAILURE;
                }
            },
            Err(err) => {
                eprintln!("Error reading from input file: {err}");
                if !err.is_recoverable() {
                    return ExitCode::FAILURE;
                }
            }
        }
    }

    ExitCode::SUCCESS
}
