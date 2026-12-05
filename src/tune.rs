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

use crate::arg::Cli;
use crate::error::{GrepqError, GrepqResult};
use crate::initialise::{
    compile_header_regex, create_reader, fastq_error, parse_patterns_file, SearchPatterns,
};
use crate::quality;
//use log::info;
use seq_io::fastq::Record;
use serde_json::json;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Write};

// Main function to run the tune command
pub fn run_tune(cli: &Cli, num_matches: usize, include_count: bool) -> GrepqResult<()> {
    let patterns_path = &cli.patterns;

    // Parse the patterns file
    let (regex_set, header_regex, minimum_sequence_length, minimum_quality, quality_encoding, _, _) =
        parse_patterns_file(patterns_path)?;

    let header_regex = compile_header_regex(header_regex)?;

    // With --reverse-complement, each pattern is also searched for on the reverse strand.
    let patterns = SearchPatterns::new(&regex_set, cli.reverse_complement, &cli.patterns)?;
    let mut out = io::stdout().lock();
    let mut reader = create_reader(cli)?;

    let mut match_counts: HashMap<String, usize> = HashMap::new();
    let mut match_strings: HashMap<String, HashMap<String, usize>> = HashMap::new();
    let mut total_matches = 0;

    // Iterate through each record in the reader
    let mut records_processed = 0;
    while let Some(result) = reader.next() {
        let record = match result {
            Ok(record) => record,
            Err(e) => return Err(fastq_error(cli, e)),
        };

        // Check sequence length, header, and quality
        let seq_len_check = minimum_sequence_length
            .map(|len| record.seq().len() >= len as usize)
            .unwrap_or(true);
        let header_check = header_regex
            .as_ref()
            .map(|re| re.is_match(record.head()))
            .unwrap_or(true);
        let qual_check = minimum_quality
            .map(|min_q| {
                quality::average_quality(
                    record.qual(),
                    quality_encoding.as_deref().unwrap_or("Phred+33"),
                ) >= min_q
            })
            .unwrap_or(true);

        // If all checks pass, match the sequence against the regex set
        if seq_len_check && header_check && qual_check {
            // Each pattern is counted once per record, whichever strand it matched.
            for mat in patterns.matched_patterns(record.seq()) {
                // Patterns are already IUPAC-converted.
                let converted_pattern = patterns.forward[mat].clone();
                *match_counts.entry(converted_pattern.clone()).or_insert(0) += 1;
                let entry = match_strings.entry(converted_pattern.clone()).or_default();
                // The variant is reported in the orientation of the pattern.
                let Some((_, _, variant, _)) = patterns.first_match(mat, record.seq()) else {
                    continue;
                };
                *entry
                    .entry(String::from_utf8_lossy(&variant).to_string())
                    .or_insert(0) += 1;
                total_matches += 1;
                //  info!("Total matches: {}", total_matches);
                if total_matches >= num_matches {
                    break;
                }
            }
        }
        records_processed += 1;
        //  info!("Records processed: {}", records_processed);
        if total_matches >= num_matches || records_processed >= num_matches {
            break;
        }
    }

    // Sort by descending count; ties keep the order of the patterns file so that
    // the output is deterministic.
    let mut pattern_order: HashMap<&str, usize> = HashMap::new();
    for (i, pattern) in patterns.forward.iter().enumerate() {
        pattern_order.entry(pattern.as_str()).or_insert(i);
    }
    let mut match_counts: Vec<_> = match_counts.into_iter().collect();
    match_counts.sort_by(|a, b| {
        b.1.cmp(&a.1).then_with(|| {
            pattern_order
                .get(a.0.as_str())
                .cmp(&pattern_order.get(b.0.as_str()))
        })
    });

    // Handle JSON patterns file
    if patterns_path.ends_with(".json") {
        let json: serde_json::Value = serde_json::from_reader(io::BufReader::new(
            File::open(patterns_path)
                .map_err(|e| GrepqError::io(format!("could not open '{}'", patterns_path), e))?,
        ))
        .map_err(|e| GrepqError::new(format!("could not parse '{}': {}", patterns_path, e)))?;
        let regex_set_name = json["regexSet"]["regexSetName"]
            .as_str()
            .unwrap_or("Unknown");

        if matches!(cli.command.as_ref(), Some(crate::arg::Commands::Tune(t)) if t.include_names) {
            writeln!(out, "Regex Set Name: {}", regex_set_name).map_err(GrepqError::write)?;
        }

        let regex_array = json["regexSet"]["regex"]
            .as_array()
            .ok_or("JSON patterns file: \"regexSet.regex\" must be an array")?;
        let mut regex_matches = vec![];

        for regex in regex_array {
            let regex_string = regex["regexString"].as_str().unwrap_or_default().trim();
            let converted_regex_string = crate::initialise::convert_iupac_to_regex(regex_string)?;
            let regex_name = regex["regexName"].as_str().unwrap_or("Unknown");
            let count = match_counts
                .iter()
                .find(|(pattern, _)| pattern == &converted_regex_string)
                .map(|(_, count)| count)
                .unwrap_or(&0);

            let mut most_frequent_matches: Vec<_> = match_strings
                .get(&converted_regex_string)
                .map(|matches| {
                    let mut matches_vec: Vec<_> = matches.iter().collect();
                    // Most frequent first; ties are broken alphabetically so that
                    // the variants reported (and their order) are deterministic.
                    matches_vec.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
                    matches_vec
                })
                .unwrap_or_default();

            // Determine how many variant matches to include (default 1), and
            // whether variants tied at the cut-off are also included.
            let (top_n, include_ties) = match cli.command.as_ref() {
                Some(crate::arg::Commands::Tune(opts)) if opts.all_variants => (usize::MAX, false),
                Some(crate::arg::Commands::Tune(opts)) => (opts.variants.unwrap_or(1), opts.include_ties),
                _ => (1, false),
            };
            crate::output::truncate_with_ties(&mut most_frequent_matches, top_n, include_ties, |m| *m.1);

            let variants_array = regex["variants"]
                .as_array()
                .unwrap_or_else(|| Box::leak(Box::new(Vec::new())));
            let variants = variants_array;
            let most_frequent_matches_json: Vec<_> = most_frequent_matches
                .into_iter()
                .map(|(seq, count)| {
                    let variant_name = variants.iter().find_map(|variant| {
                        if variant["variantString"].as_str() == Some(seq) {
                            variant["variantName"].as_str().map(|s| s.to_string())
                        } else {
                            None
                        }
                    });
                    json!({"variant": seq, "count": count, "variantName": variant_name})
                })
                .collect();

            regex_matches.push(json!({
                "regexName": regex_name,
                "regexString": regex_string,
                "regexCount": count,
                "variants": most_frequent_matches_json
            }));

            if matches!(cli.command.as_ref(), Some(crate::arg::Commands::Tune(t)) if t.include_names)
            {
                if include_count {
                    writeln!(out, "{} ({}): {}", regex_name, regex_string, count).map_err(GrepqError::write)?;
                } else {
                    writeln!(out, "{} ({})", regex_name, regex_string).map_err(GrepqError::write)?;
                }
            } else if *count > 0 {
                if include_count {
                    writeln!(out, "{}: {}", regex_string, count).map_err(GrepqError::write)?;
                } else {
                    writeln!(out, "{}", regex_string).map_err(GrepqError::write)?;
                }
            }
        }

        if let Some(crate::arg::Commands::Tune(tune)) = &cli.command {
            if tune.json_matches && tune.include_names && include_count {
                let json_output = json!({
                    "regexSet": {
                        "regexSetName": regex_set_name,
                        "regex": regex_matches
                    }
                });
                let file = File::create("matches.json")
                    .map_err(|e| GrepqError::io("could not create matches.json", e))?;
                serde_json::to_writer(io::BufWriter::new(file), &json_output)
                    .map_err(|e| GrepqError::new(format!("could not write matches.json: {}", e)))?;
            }
        }
    } else {
        for (pattern, count) in &match_counts {
            if count > &0 {
                if include_count {
                    writeln!(out, "{}: {}", pattern, count).map_err(GrepqError::write)?;
                } else {
                    writeln!(out, "{}", pattern).map_err(GrepqError::write)?;
                }
            }
        }
    }

    out.flush().map_err(GrepqError::write)?;
    Ok(())
}
