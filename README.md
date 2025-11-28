### Module 1 Project
### Reading, Parsing, and Analyzing Data in Rust

#### Financial Data Reading and Writing Library

The library contains two structures:
- `TrReader` - reads data from any input implementing the std::io::Read trait.
- `TrWriter` - writes data to any output implementing the std::io::Write trait.

The library supports three data formats:
- `YPBankBinFormat` (`bin`, `binary`)
- `YPBankCsvFormat` (`csv`)
- `YPBankTextFormat` (`txt`, `text`)

#### Data Conversion Utility

Converts data from any supported format to any other supported format.
Supports both files and standard input/output streams.

Usage:
`converter [--input=<file>] --input-format=<format> [--output=<file>] --output-format=<format>`

By default, `stdin` is used as `input` and `stdout` is used as `output`.

#### Data Comparison Utility

Compares data files (possibly in different formats) with each other.

Usage:
`comparer --file1=<file> --format1=<format>  --file2=<file> --format2=<format>`

The comparison results are output to `stdout`.
