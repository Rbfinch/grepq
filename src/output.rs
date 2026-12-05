// MIT License

// Copyright (c) 2024 - present Nicholas D. Crosbie

// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:

// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.

// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

use rusqlite::{Connection, Result as SqlResult};
use seq_io::fastq::{Record, RefRecord};
use std::fs::read_to_string;
use std::io::{self, Write};
use crate::error::{GrepqError, GrepqResult};

// Write record with ID
// Function: write_record_with_id
// Description: Writes only the FASTQ record's ID and sequence.
// Parameters:
// - writer: Output handler to write the formatted data.
// - record: Reference to the current FASTQ record.
// - head_buffer: Buffer used to temporarily hold the header.
// - seq_buffer: Buffer used to temporarily hold the sequence.
#[inline(always)]
pub fn write_record_with_id<W: Write>(
    writer: &mut W,
    record: &RefRecord,
    head_buffer: &mut Vec<u8>,
    seq_buffer: &mut Vec<u8>,
) -> io::Result<()> {
    head_buffer.clear(); // Ensure header buffer is empty.
    seq_buffer.clear(); // Ensure sequence buffer is empty.
    head_buffer.extend_from_slice(record.head()); // Cache header from record.
    seq_buffer.extend_from_slice(record.seq()); // Cache sequence from record.
    writer.write_all(b"@")?; // FASTQ header prefix.
    writer.write_all(head_buffer)?; // Write header.
    writer.write_all(b"\n")?; // Newline separator.
    writer.write_all(seq_buffer)?; // Write sequence.
    writer.write_all(b"\n")?; // Newline after sequence.
    Ok(())
}

// Write full record
// Function: write_full_record
// Description: Writes the complete FASTQ record (header, sequence, and quality).
// Parameters:
// - writer: Output writer stream.
// - record: Reference to the current FASTQ record.
// - head_buffer: Buffer used to store the header temporarily.
// - seq_buffer: Buffer used to store the sequence temporarily.
// - qual_buffer: Buffer used to store the quality scores temporarily.
#[inline(always)]
pub fn write_full_record<W: Write>(
    writer: &mut W,
    record: &RefRecord,
    head_buffer: &mut Vec<u8>,
    seq_buffer: &mut Vec<u8>,
    qual_buffer: &mut Vec<u8>,
) -> io::Result<()> {
    head_buffer.clear(); // Clear header buffer.
    seq_buffer.clear(); // Clear sequence buffer.
    qual_buffer.clear(); // Clear quality buffer.
    head_buffer.extend_from_slice(record.head()); // Cache header.
    seq_buffer.extend_from_slice(record.seq()); // Cache sequence.
    qual_buffer.extend_from_slice(record.qual()); // Cache quality scores.
    writer.write_all(b"@")?; // Begin FASTQ record with '@'.
    writer.write_all(head_buffer)?; // Write header.
    writer.write_all(b"\n")?; // Newline.
    writer.write_all(seq_buffer)?; // Write sequence.
    writer.write_all(b"\n")?; // Newline.
    writer.write_all(b"+")?; // Separator line for quality.
    writer.write_all(b"\n")?; // Newline.
    writer.write_all(qual_buffer)?; // Write quality scores.
    writer.write_all(b"\n")?; // Newline.
    Ok(())
}

// Write record in FASTA format
// Function: write_record_with_fasta
// Description: Converts a FASTQ record to FASTA format.
// Parameters:
// - writer: Output writer stream.
// - record: Reference to the current FASTQ record.
// - head_buffer: Buffer to store the header temporarily.
// - seq_buffer: Buffer to store the sequence temporarily.
#[inline(always)]
pub fn write_record_with_fasta<W: Write>(
    writer: &mut W,
    record: &RefRecord,
    head_buffer: &mut Vec<u8>,
    seq_buffer: &mut Vec<u8>,
) -> io::Result<()> {
    head_buffer.clear(); // Clear header buffer.
    seq_buffer.clear(); // Clear sequence buffer.
    head_buffer.extend_from_slice(record.head()); // Cache header.
    seq_buffer.extend_from_slice(record.seq()); // Cache sequence.
    writer.write_all(b">")?; // FASTA header prefix.
    writer.write_all(head_buffer)?; // Write header.
    writer.write_all(b"\n")?; // Newline.
    writer.write_all(seq_buffer)?; // Write sequence.
    writer.write_all(b"\n")?; // Newline.
    Ok(())
}

// Function: default_db_name
// Returns the timestamped SQLite database file name used for --writeSQL output.
// If a database with that name already exists (e.g. two runs within the same
// second), a numeric suffix is added so that an existing database is never reused.
pub fn default_db_name() -> String {
    let timestamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
    let base = format!("fastq_{}", timestamp);
    let mut name = format!("{}.db", base);
    let mut n = 2;
    while std::path::Path::new(&name).exists() {
        name = format!("{}_{}.db", base, n);
        n += 1;
    }
    name
}

// Function: open_output_db
// Creates the --writeSQL database (with or without the average_quality column)
// and records the query, returning user-friendly errors that name the database.
pub fn open_output_db(
    with_quality: bool,
    patterns_file: &str,
    queried_file: &str,
) -> GrepqResult<Connection> {
    let db_name = default_db_name();
    let conn = if with_quality {
        create_sqlite_db_with_quality_named(&db_name)
    } else {
        create_sqlite_db_named(&db_name)
    }
    .map_err(|e| GrepqError::sql(format!("could not create SQLite database '{}'", db_name), e))?;
    write_regex_to_db(&conn, patterns_file, queried_file).map_err(|e| {
        GrepqError::sql(format!("could not write query to SQLite database '{}'", db_name), e)
    })?;
    Ok(conn)
}

// Function: create_sqlite_db_named
// Description: Creates a SQLite database file for storing FASTQ records without quality metrics.
fn create_sqlite_db_named(db_name: &str) -> SqlResult<Connection> {
    let conn = Connection::open(db_name)?;

    // Create fastq_data table with essential record fields.
    conn.execute(
        "CREATE TABLE fastq_data (
            header TEXT,
            sequence TEXT,
            quality TEXT,
            length INTEGER,
            GC REAL,
            GC_int INTEGER,
            nTN INTEGER,
            nCTN INTEGER,
            TNF TEXT,
            CTNF TEXT,
            variants TEXT
        )",
        [],
    )?;

    // Create query table for storing the patterns and queried file information.
    conn.execute(
        "CREATE TABLE query (
            query TEXT,
            queried_file TEXT
        )",
        [],
    )?;

    Ok(conn)
}

// Function: create_sqlite_db_with_quality_named
// Description: Creates a SQLite database file for storing FASTQ records including quality metrics and variants.
fn create_sqlite_db_with_quality_named(db_name: &str) -> SqlResult<Connection> {
    let conn = Connection::open(db_name)?;

    // Create fastq_data table with extra fields for quality and variant information.
    conn.execute(
        "CREATE TABLE fastq_data (
            header TEXT,
            sequence TEXT,
            quality TEXT,
            length INTEGER,
            GC REAL,
            GC_int INTEGER,
            nTN INTEGER,
            nCTN INTEGER,
            TNF TEXT,
            CTNF TEXT,
            average_quality REAL,
            variants TEXT
        )",
        [],
    )?;

    // Create query table as above.
    conn.execute(
        "CREATE TABLE query (
            query TEXT,
            queried_file TEXT
        )",
        [],
    )?;

    Ok(conn)
}

// Function: write_regex_to_db
// Description: Inserts regex pattern data and query information into the SQLite database.
// Parameters:
// - conn: Reference to the open SQLite connection.
// - patterns_file: Path to the file containing regex patterns (JSON or text).
// - queried_file: The file that was queried using these patterns.
pub fn write_regex_to_db(
    conn: &Connection,
    patterns_file: &str,
    queried_file: &str,
) -> SqlResult<()> {
    // Read entire contents of the patterns file.
    let file_content = read_to_string(patterns_file)
        .map_err(|e| rusqlite::Error::InvalidParameterName(e.to_string()))?;

    if patterns_file.ends_with(".json") {
        // For JSON files, store the full content as a single entry.
        conn.execute(
            "INSERT INTO query (query, queried_file) VALUES (?1, ?2)",
            [&file_content, queried_file],
        )?;
    } else {
        // For text files, split each non-empty line into separate rows.
        // Only the first row gets the queried_file information.
        let mut first = true;
        for line in file_content.lines() {
            if !line.trim().is_empty() {
                let file_param = if first {
                    first = false;
                    queried_file
                } else {
                    "" // Subsequent lines: queried_file remains empty.
                };

                conn.execute(
                    "INSERT INTO query (query, queried_file) VALUES (?1, ?2)",
                    [line.trim(), file_param],
                )?;
            }
        }
    }
    Ok(())
}

// Function: truncate_with_ties
// Keeps the first `n` items of a list sorted by descending count. When
// `include_ties` is true, items whose count equals that of the n-th item are
// also kept, so that no item is dropped arbitrarily from a tie at the cut-off.
pub fn truncate_with_ties<T>(items: &mut Vec<T>, n: usize, include_ties: bool, count: impl Fn(&T) -> usize) {
    if n >= items.len() {
        return;
    }
    let mut keep = n;
    if include_ties && n > 0 {
        let cutoff = count(&items[n - 1]);
        while keep < items.len() && count(&items[keep]) == cutoff {
            keep += 1;
        }
    }
    items.truncate(keep);
}
