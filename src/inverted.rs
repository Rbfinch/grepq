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

// Main functionality for the inverted command.
// This command filters FASTQ records using a variety of criteria (sequence length, quality, header, regex)
// and either counts matching records or outputs them in one of several formats.
use crate::arg::Cli;
use crate::error::{GrepqError, GrepqResult};
use crate::initialise::{
    compile_header_regex, create_reader, create_writer, fastq_error, parse_patterns_file,
    SearchPatterns,
};
use crate::output::{write_full_record, write_record_with_fasta, write_record_with_id};
use seq_io::fastq::Record;
use seq_io::parallel::parallel_fastq;
use std::io::Write;

// Main function to run the inverted command
pub fn run_inverted(cli: &Cli) -> GrepqResult<()> {
    // Extract CLI options for output mode.
    let with_id = cli.with_id;
    let with_full_record = cli.with_full_record;
    let with_fasta = cli.with_fasta;
    let count = cli.count;

    // Parse the patterns file to extract regex patterns and optional filter parameters.
    let (regex_set, header_regex, minimum_sequence_length, minimum_quality, quality_encoding, _, _) =
        parse_patterns_file(&cli.patterns)?;

    // Compile the optional header regex.
    let header_regex = compile_header_regex(header_regex)?;

    // The patterns to search for (with their reverse complements, if requested).
    let regex_set = SearchPatterns::new(&regex_set, cli.reverse_complement, &cli.patterns)?.set;

    // Create input reader and output writer based on CLI flags.
    let reader = create_reader(cli)?;
    let mut writer = create_writer(cli)?;

    // Determine which filters to apply.
    let check_seq_len = minimum_sequence_length.is_some();
    let check_qual = minimum_quality.is_some();
    let check_header = header_regex.is_some();

    // Initialize buffers to reuse memory.
    let mut seq_buffer = Vec::new();
    let mut qual_buffer = Vec::new();
    let mut head_buffer = Vec::new();

    if count {
        // Count mode: Only count records that match the filter criteria.
        let mut match_count = 0;
        parallel_fastq(
            reader,
            cli.num_threads(),
            cli.num_threads() as usize,
            |record, found| {
                // Worker thread: Apply filters on each record.
                *found = false;
                let seq_len_check = !check_seq_len
                    || minimum_sequence_length.is_some_and(|len| record.seq().len() >= len as usize);
                let qual_check = !check_qual
                    || minimum_quality.is_some_and(|min_q| {
                        crate::quality::average_quality(
                            record.qual(),
                            quality_encoding.as_deref().unwrap_or("Phred+33"),
                        ) >= min_q
                    });
                let header_check =
                    !check_header || header_regex.as_ref().is_some_and(|re| re.is_match(record.head()));
                let regex_check = !regex_set.is_match(record.seq());

                // Mark record as matching if all conditions are met.
                if seq_len_check && qual_check && header_check && regex_check {
                    *found = true;
                }
            },
            |_, found| {
                // Main thread: Increment count based on the worker's flag.
                if *found {
                    match_count += 1;
                }
                None::<GrepqError>
            },
        )
        .map_err(|e| fastq_error(cli, e))?;
        // Output the count.
        writeln!(writer, "{}", match_count).map_err(GrepqError::write)?;
    } else {
        // Record output mode: Write records based on the selected output format.
        let write_error = parallel_fastq(
            reader,
            cli.num_threads(),
            cli.num_threads() as usize,
            |record, found| {
                // Worker thread: Check filter criteria.
                *found = false;
                let seq_len_check = !check_seq_len
                    || minimum_sequence_length.is_some_and(|len| record.seq().len() >= len as usize);
                let qual_check = !check_qual
                    || minimum_quality.is_some_and(|min_q| {
                        crate::quality::average_quality(
                            record.qual(),
                            quality_encoding.as_deref().unwrap_or("Phred+33"),
                        ) >= min_q
                    });
                let header_check =
                    !check_header || header_regex.as_ref().is_some_and(|re| re.is_match(record.head()));
                let regex_check = !regex_set.is_match(record.seq());

                if seq_len_check && qual_check && header_check && regex_check {
                    *found = true;
                }
            },
            |record, found| {
                // Main thread: Write the record in the appropriate format if it passed the filters.
                if *found {
                    let result = if with_id {
                        // Output only the record ID.
                        write_record_with_id(
                            &mut writer,
                            &record,
                            &mut head_buffer,
                            &mut seq_buffer,
                        )
                    } else if with_full_record {
                        // Output the full FASTQ record.
                        write_full_record(
                            &mut writer,
                            &record,
                            &mut head_buffer,
                            &mut seq_buffer,
                            &mut qual_buffer,
                        )
                    } else if with_fasta {
                        // Output in FASTA format.
                        write_record_with_fasta(
                            &mut writer,
                            &record,
                            &mut head_buffer,
                            &mut seq_buffer,
                        )
                    } else {
                        // Default: output the raw sequence followed by a newline.
                        writer
                            .write_all(record.seq())
                            .and_then(|_| writer.write_all(b"\n"))
                    };
                    if let Err(e) = result {
                        // Stop processing on the first write error.
                        return Some(GrepqError::write(e));
                    }
                }
                None
            },
        )
        .map_err(|e| fastq_error(cli, e))?;
        if let Some(e) = write_error {
            return Err(e);
        }
    }
    // Finish the output stream (flushes buffers and finalises compressed output).
    writer.finish().map_err(GrepqError::write)?;
    Ok(())
}
