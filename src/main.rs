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

use mimalloc::MiMalloc;
#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

use arg::{Cli, Commands};
use clap::Parser;
use error::{GrepqError, GrepqResult};
use initialise::{
    compile_header_regex, create_reader, create_writer, fastq_error, parse_patterns_file,
    SearchPatterns,
};
use seq_io::fastq::Record;
use seq_io::parallel::parallel_fastq;
use serde_json::json;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Write};

mod arg;
mod error;
mod initialise;
mod inverted;
mod output;
mod quality;
mod summarise;
mod tune;

// Main entry point for the grepq tool.
// This file handles CLI argument parsing, SQL database connection (if enabled),
// and dispatches commands to the appropriate module functions. Errors are
// reported to the user as short messages with hints rather than panics.

fn main() {
    install_panic_hook();

    // Parse command line arguments using clap (usage errors are reported by clap).
    let cli = Cli::parse();

    // Invoked as: `$ my-app --markdown-help`
    if cli.markdown_help {
        clap_markdown::print_help_markdown::<Cli>();
        return;
    }

    if let Err(e) = run(&cli) {
        // A closed output pipe (e.g. `grepq ... | head`) is not an error.
        if e.broken_pipe {
            std::process::exit(0);
        }
        error::report(&e);
        std::process::exit(1);
    }
}

// Replace Rust's default panic output with a short message asking the user to
// report the problem; panics should only arise from bugs in grepq itself.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let payload = info.payload();
        let msg = payload
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown error".to_string());
        if msg.contains("Broken pipe") {
            std::process::exit(0);
        }
        let location = info
            .location()
            .map(|l| format!(" ({}:{})", l.file(), l.line()))
            .unwrap_or_default();
        error::report(
            &GrepqError::new(format!("grepq encountered an internal error{}: {}", location, msg))
                .with_hint("please report this at https://github.com/Rbfinch/grepq/issues"),
        );
    }));
}

// Run grepq for the parsed command line.
fn run(cli: &Cli) -> GrepqResult<()> {
    // Check files, arguments and compression flags before doing any work.
    initialise::validate_inputs(cli)?;

    // Dispatch commands: tune, summarise, or inverted.
    match &cli.command {
        Some(Commands::Tune(tune)) => return tune::run_tune(cli, tune.num_matches, tune.include_count),
        Some(Commands::Summarise(summarise)) => {
            return summarise::run_summarise(cli, summarise.include_count)
        }
        Some(Commands::Inverted) => return inverted::run_inverted(cli),
        None => {}
    }

    // Default processing: parse patterns file and prepare for record filtering.
    let (
        regex_set,
        header_regex,
        minimum_sequence_length,
        minimum_quality,
        quality_encoding,
        regex_names,
        _,
    ) = parse_patterns_file(&cli.patterns)?;

    // Check if the pattern file is a text file.
    let is_text_file = cli.patterns.ends_with(".txt");

    // Store quality encoding as a string slice for further processing.
    let quality_encoding = quality_encoding.as_deref();

    // Ensure the number of regex patterns matches the number of regex names.
    if regex_set.patterns().len() != regex_names.len() {
        return Err(GrepqError::new(
            "internal error: the number of regex patterns and regex names do not match",
        ));
    }

    // Compile the optional header regex filter.
    let header_regex = compile_header_regex(header_regex)?;

    // The patterns to search for (with their reverse complements, if requested),
    // each also compiled individually for bucketing and SQL match details.
    let patterns = SearchPatterns::new(&regex_set, cli.reverse_complement, &cli.patterns)?;

    // Bucket file names, one per pattern. Existing files are not overwritten
    // unless --overwrite is given; this is checked before any work is done.
    let bucket_files = if cli.bucket && !cli.count {
        Some(bucket_file_names(cli, &regex_names)?)
    } else {
        None
    };

    // Set up SQL database connection if writing SQL output. The average_quality
    // column is included when the JSON patterns file sets qualityEncoding.
    let db_conn = if cli.write_sql {
        Some(output::open_output_db(
            quality_encoding.is_some(),
            &cli.patterns,
            &cli.file,
        )?)
    } else {
        None
    };

    // Create input reader and output writer.
    let reader = create_reader(cli)?;
    let mut writer = create_writer(cli)?;

    // Extract output mode flags from CLI options.
    let with_id = cli.with_id;
    let with_full_record = cli.with_full_record;
    let with_fasta = cli.with_fasta;
    let count = cli.count;

    // Determine which filters to apply.
    let check_seq_len = minimum_sequence_length.is_some();
    let check_qual = minimum_quality.is_some();
    let check_header = header_regex.is_some();

    // Initialize reusable buffers.
    let mut seq_buffer = Vec::new();
    let mut qual_buffer = Vec::new();
    let mut head_buffer = Vec::new();

    // Worker thread: Apply filter checks for sequence length, quality, header, and regex.
    let passes_filters = |record: &seq_io::fastq::RefRecord| -> bool {
        let seq_len_check = !check_seq_len
            || minimum_sequence_length.is_some_and(|len| record.seq().len() >= len as usize);
        let qual_check = !check_qual
            || minimum_quality.is_some_and(|min_q| {
                average_quality(record.qual(), quality_encoding.unwrap_or("Phred+33")) >= min_q
            });
        let header_check = !check_header
            || header_regex
                .as_ref()
                .is_some_and(|re| re.is_match(record.head()));
        seq_len_check && qual_check && header_check && patterns.set.is_match(record.seq())
    };

    if count {
        // Counting mode: Count records that match filter criteria.
        let mut match_count = 0;
        parallel_fastq(
            reader,
            cli.num_threads(),
            cli.num_threads() as usize,
            |record, found| {
                *found = passes_filters(&record);
            },
            |_, found| {
                // Main thread: Increment count when a record passes filters.
                if *found {
                    match_count += 1;
                }
                None::<GrepqError>
            },
        )
        .map_err(|e| fastq_error(cli, e))?;
        // Write the final count to output.
        writeln!(writer, "{}", match_count).map_err(GrepqError::write)?;
    } else {
        // Mode for writing records to files or stdout. Bucket files are created
        // when their first record matches, so no empty files are left behind.
        let mut bucket_writers: HashMap<String, BufWriter<File>> = HashMap::new();

        let write_error = parallel_fastq(
            reader,
            cli.num_threads(),
            cli.num_threads() as usize,
            |record, found| {
                // Worker thread: Check the same filter criteria as in count mode.
                *found = passes_filters(&record);
            },
            |record, found| {
                // Main thread: Depending on flags, write the record in various formats.
                if !*found {
                    return None;
                }
                if let Some(ref db) = db_conn {
                    // Process SQL write: extract match details and record quality statistics.
                    let mut matches_info = vec![];
                    for (j, regex) in patterns.regexes.iter().enumerate() {
                        let pattern = &patterns.forward[patterns.origin[j]];
                        for matched in regex.find_iter(record.seq()) {
                            let mut info = json!({
                                "pattern": pattern,
                                "match": String::from_utf8_lossy(&record.seq()[matched.start()..matched.end()]).to_string(),
                                "start": matched.start(),
                                "end": matched.end()
                            });
                            // With --reverse-complement, record which strand matched.
                            if patterns.reverse_complement {
                                info["strand"] = json!(if patterns.reverse[j] { "-" } else { "+" });
                            }
                            matches_info.push(info);
                        }
                    }
                    let avg_quality = quality_encoding
                        .map(|encoding| quality::average_quality(record.qual(), encoding))
                        .unwrap_or(0.0);
                    let (tnf, ntn) = quality::tetranucleotide_frequencies(record.seq(), cli.num_tetranucleotides);
                    let (ctnf, nctn) = quality::canonical_tetranucleotide_frequencies(record.seq(), cli.num_tetranucleotides);
                    let gc = quality::gc_content(record.seq());
                    let gc_int = gc.round() as i64;
                    let matches_json = serde_json::to_string(&matches_info).unwrap_or_else(|_| "[]".to_string());

                    // Insert record details into the SQLite database, using the
                    // appropriate statement and number of parameters.
                    let result = if quality_encoding.is_some() && !is_text_file {
                        db.execute(
                            "INSERT INTO fastq_data (header, sequence, quality, length, GC, GC_int, nTN, nCTN, TNF, CTNF, average_quality, variants) 
                             VALUES (?1, ?2, ?3, ?4, ROUND(?5, 2), ?6, ?7, ?8, ?9, ?10, ROUND(?11, 2), ?12)",
                            rusqlite::params![
                                String::from_utf8_lossy(record.head()),
                                String::from_utf8_lossy(record.seq()),
                                String::from_utf8_lossy(record.qual()),
                                record.seq().len() as i64,
                                gc,
                                gc_int,
                                ntn as i64,
                                nctn as i64,
                                tnf,
                                ctnf,
                                avg_quality,
                                matches_json,
                            ],
                        )
                    } else {
                        db.execute(
                            "INSERT INTO fastq_data (header, sequence, quality, length, GC, GC_int, nTN, nCTN, TNF, CTNF, variants) 
                             VALUES (?1, ?2, ?3, ?4, ROUND(?5, 2), ?6, ?7, ?8, ?9, ?10, ?11)",
                            rusqlite::params![
                                String::from_utf8_lossy(record.head()),
                                String::from_utf8_lossy(record.seq()),
                                String::from_utf8_lossy(record.qual()),
                                record.seq().len() as i64,
                                gc,
                                gc_int,
                                ntn as i64,
                                nctn as i64,
                                tnf,
                                ctnf,
                                matches_json,
                            ],
                        )
                    };
                    if let Err(e) = result {
                        return Some(GrepqError::sql("could not write record to SQLite database", e));
                    }
                }

                let result = if let Some(ref bucket_files) = bucket_files {
                    // Write to the bucket file of each pattern that matched (on either strand).
                    let mut result = Ok(());
                    for i in patterns.matched_patterns(record.seq()) {
                        let file_name = &bucket_files[i];
                        if !bucket_writers.contains_key(file_name) {
                            match File::create(file_name) {
                                Ok(file) => {
                                    bucket_writers.insert(file_name.clone(), BufWriter::new(file));
                                }
                                Err(e) => return Some(bucket_create_error(file_name, e)),
                            }
                        }
                        let Some(writer) = bucket_writers.get_mut(file_name) else {
                            continue;
                        };
                        result = write_record(
                            writer,
                            &record,
                            OutputMode { with_id, with_full_record, with_fasta },
                            &mut head_buffer,
                            &mut seq_buffer,
                            &mut qual_buffer,
                        );
                        if result.is_err() {
                            break;
                        }
                    }
                    result
                } else {
                    write_record(
                        &mut writer,
                        &record,
                        OutputMode { with_id, with_full_record, with_fasta },
                        &mut head_buffer,
                        &mut seq_buffer,
                        &mut qual_buffer,
                    )
                };
                // Stop processing on the first write error.
                result.err().map(GrepqError::write)
            },
        )
        .map_err(|e| fastq_error(cli, e))?;
        if let Some(e) = write_error {
            return Err(e);
        }

        // Flush bucket files so that write errors (e.g. a full disk) are reported.
        for (file_name, writer) in bucket_writers.iter_mut() {
            writer
                .flush()
                .map_err(|e| GrepqError::io(format!("could not write bucket file '{}'", file_name), e))?;
        }
    }
    // Finish the output stream (flushes buffers and finalises compressed output).
    writer.finish().map_err(GrepqError::write)?;

    // Ensure the database connection is properly closed, if one was established.
    if let Some(conn) = db_conn {
        conn.close()
            .map_err(|(_, e)| GrepqError::sql("could not close SQLite database", e))?;
    }
    Ok(())
}

// Returns the bucket file name for each pattern (named after its regexName, or
// after the pattern itself for a plain text patterns file), refusing to
// overwrite existing files unless --overwrite is given.
fn bucket_file_names(cli: &Cli, regex_names: &[String]) -> GrepqResult<Vec<String>> {
    let suffix = if cli.with_fasta {
        ".fasta"
    } else if cli.with_full_record {
        ".fastq"
    } else {
        ""
    };
    let names: Vec<String> = regex_names
        .iter()
        .map(|name| format!("{}{}", name.replace(' ', "-").replace('\'', ""), suffix))
        .collect();
    if !cli.overwrite {
        let mut existing: Vec<&String> = names
            .iter()
            .filter(|n| std::path::Path::new(n.as_str()).exists())
            .collect();
        existing.sort();
        existing.dedup();
        if !existing.is_empty() {
            let shown: Vec<&str> = existing.iter().take(5).map(|n| n.as_str()).collect();
            let more = if existing.len() > 5 {
                format!(" (and {} more)", existing.len() - 5)
            } else {
                String::new()
            };
            return Err(GrepqError::new(format!(
                "{} bucket file{} already exist{}: {}{}",
                existing.len(),
                if existing.len() == 1 { "" } else { "s" },
                if existing.len() == 1 { "s" } else { "" },
                shown.join(", "),
                more
            ))
            .with_hint("add --overwrite to replace existing bucket files, or run grepq in another directory"));
        }
    }
    Ok(names)
}

// Error for a bucket file that could not be created.
fn bucket_create_error(file_name: &str, e: std::io::Error) -> GrepqError {
    GrepqError::new(format!("could not create bucket file '{}': {}", file_name, e)).with_hint(
        "bucket files are named after each regexName and written to the current\n\
         directory; check that it is writable and that names are valid file names",
    )
}

// Output format flags for a matched record.
#[derive(Clone, Copy)]
struct OutputMode {
    with_id: bool,
    with_full_record: bool,
    with_fasta: bool,
}

// Write one matched record to `writer` in the selected output format.
#[inline(always)]
fn write_record<W: Write>(
    writer: &mut W,
    record: &seq_io::fastq::RefRecord,
    mode: OutputMode,
    head_buffer: &mut Vec<u8>,
    seq_buffer: &mut Vec<u8>,
    qual_buffer: &mut Vec<u8>,
) -> std::io::Result<()> {
    if mode.with_id {
        output::write_record_with_id(writer, record, head_buffer, seq_buffer)
    } else if mode.with_full_record {
        output::write_full_record(writer, record, head_buffer, seq_buffer, qual_buffer)
    } else if mode.with_fasta {
        output::write_record_with_fasta(writer, record, head_buffer, seq_buffer)
    } else {
        writer.write_all(record.seq())?;
        writer.write_all(b"\n")
    }
}

// Inline function: average_quality calculates the average quality of a sequence.
#[inline(always)]
fn average_quality(qual: &[u8], encoding: &str) -> f32 {
    quality::average_quality(qual, encoding)
}
