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

use crate::arg::{Cli, Commands};
use crate::error::{GrepqError, GrepqResult};
use flate2::read::MultiGzDecoder;
use flate2::write::GzEncoder as MultiGzEncoder;
pub(crate) use flate2::Compression;
use regex::bytes::{Regex, RegexSet};
use seq_io::fastq::Reader;
use serde_json::Value;
use std::fs::File;
use std::io::BufWriter;
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use zstd::stream::{read::Decoder as ZstdDecoder, write::Encoder as ZstdEncoder};

// Static JSON schema used to validate the input patterns file.
static SCHEMA: &str = r#"
{
    "$schema": "http://json-schema.org/draft-07/schema#",
    "title": "grepq",
    "version": 2,
    "type": "object",
    "properties": {
        "regexSet": {
            "type": "object",
            "properties": {
                "regexSetName": {
                    "type": "string"
                },
                "regex": {
                    "type": "array",
                    "minItems": 1,
                    "items": {
                        "type": "object",
                        "properties": {
                            "regexName": {
                                "type": "string"
                            },
                            "regexString": {
                                "type": "string"
                            },
                            "variants": {
                                "type": "array",
                                "items": {
                                    "type": "object",
                                    "properties": {
                                        "variantName": {
                                            "type": "string"
                                        },
                                        "variantString": {
                                            "type": "string"
                                        }
                                    },
                                    "required": [
                                        "variantName",
                                        "variantString"
                                    ]
                                }
                            }
                        },
                        "required": [
                            "regexName",
                            "regexString"
                        ]
                    }
                },
                "headerRegex": {
                    "type": "string"
                },
                "minimumSequenceLength": {
                    "type": "number"
                },
                "minimumAverageQuality": {
                    "type": "number"
                },
                "qualityEncoding": {
                    "type": "string"
                }
            },
            "required": [
                "regexSetName",
                "regex"
            ]
        }
    },
    "required": [
        "regexSet"
    ]
}
"#;

pub type ParseResult = Result<
    (
        RegexSet,
        Option<String>,
        Option<u64>,
        Option<f32>,
        Option<String>,
        Vec<String>,           // regex_names
        Vec<(String, String)>, // variants
    ),
    GrepqError,
>;

// IUPAC nucleotide codes accepted in patterns.
const IUPAC_LEGAL: &str = "ACGTYRWSKMBDHVN";

// Quality encodings understood by `quality::average_quality`.
const QUALITY_ENCODINGS: [&str; 2] = ["Phred+33", "Phred+64"];

// Hint shown when a patterns file cannot be used.
const PATTERNS_HINT: &str = "patterns must be DNA sequences (A, C, G, T), IUPAC ambiguity codes (N, R, Y, ...),\n\
or Rust regex syntax (https://docs.rs/regex/latest/regex/#syntax); see 16S-no-iupac.txt,\n\
16S-iupac.json and 16S-iupac-and-predicates.json in the examples directory of\n\
https://github.com/Rbfinch/grepq";

// Function: convert_iupac_to_regex
// Converts IUPAC nucleotide codes to a regex pattern by replacing ambiguous characters.
// Returns an error naming the offending character if an illegal letter is encountered.
pub fn convert_iupac_to_regex(pattern: &str) -> Result<String, String> {
    // Check if the pattern *could* be an IUPAC pattern (all chars are alphabetic).
    let could_be_iupac = pattern.chars().all(|c| c.is_alphabetic());

    if could_be_iupac {
        // If it *could* be IUPAC, check for illegal characters.
        if let Some(c) = pattern
            .chars()
            .find(|c| !IUPAC_LEGAL.contains(c.to_ascii_uppercase()))
        {
            return Err(format!(
                "Illegal character found in pattern: '{}' in '{}' (allowed letters: A C G T and IUPAC codes R Y S W K M B D H V N)",
                c, pattern
            ));
        }

        // If it's a valid IUPAC pattern, convert it to uppercase and replace characters.
        let uppercase = pattern.to_uppercase();
        Ok(uppercase
            .replace('Y', "[CT]")
            .replace('R', "[AG]")
            .replace('W', "[AT]")
            .replace('S', "[CG]")
            .replace('K', "[GT]")
            .replace('M', "[AC]")
            .replace('B', "[CGT]")
            .replace('D', "[AGT]")
            .replace('H', "[ACT]")
            .replace('V', "[ACG]")
            .replace('N', "[ACGT]"))
    } else {
        // A regex pattern: expand IUPAC codes inside its character classes.
        Ok(expand_iupac_in_classes(pattern))
    }
}

// Function: iupac_bases
// The bases represented by an (uppercase) IUPAC nucleotide code.
fn iupac_bases(c: char) -> Option<&'static str> {
    Some(match c {
        'A' => "A",
        'C' => "C",
        'G' => "G",
        'T' => "T",
        'R' => "AG",
        'Y' => "CT",
        'S' => "CG",
        'W' => "AT",
        'K' => "GT",
        'M' => "AC",
        'B' => "CGT",
        'D' => "AGT",
        'H' => "ACT",
        'V' => "ACG",
        'N' => "ACGT",
        _ => return None,
    })
}

// Function: expand_iupac_in_classes
// Expands uppercase IUPAC codes inside the character classes of a regex pattern,
// for example A[RY]T becomes A[AGCT]T and [^R] becomes [^AG]. Only simple classes
// (letters, optionally negated with ^) are changed; classes containing ranges,
// escapes or other syntax, and escaped brackets, are left as they are.
pub fn expand_iupac_in_classes(pattern: &str) -> String {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::with_capacity(pattern.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            // Copy an escape sequence unchanged.
            out.push(c);
            if let Some(&next) = chars.get(i + 1) {
                out.push(next);
            }
            i += 2;
            continue;
        }
        if c == '[' {
            let negated = chars.get(i + 1) == Some(&'^');
            let body_start = i + 1 + usize::from(negated);
            let mut j = body_start;
            while j < chars.len() && chars[j].is_ascii_alphabetic() {
                j += 1;
            }
            if j > body_start && chars.get(j) == Some(&']') {
                let mut members = String::new();
                for &letter in &chars[body_start..j] {
                    let bases = iupac_bases(letter).map(str::to_string).unwrap_or_else(|| letter.to_string());
                    for base in bases.chars() {
                        if !members.contains(base) {
                            members.push(base);
                        }
                    }
                }
                out.push('[');
                if negated {
                    out.push('^');
                }
                out.push_str(&members);
                out.push(']');
                i = j + 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

// Function: validate_dna_sequence
// Validates that a given sequence contains only valid DNA nucleotides.
fn validate_dna_sequence(sequence: &str) -> Result<(), String> {
    if sequence.chars().all(|c| "ACTG".contains(c)) {
        Ok(())
    } else {
        Err(format!("Invalid DNA sequence: {}", sequence))
    }
}

// Function: regex_error
// Builds a user-friendly error for a pattern that the regex engine rejected.
fn regex_error(patterns_path: &str, location: &str, pattern: &str, err: &regex::Error) -> GrepqError {
    let unsupported = ["(?=", "(?!", "(?<=", "(?<!"]
        .iter()
        .any(|la| pattern.contains(la))
        || Regex::new(r"\\[1-9]").map(|r| r.is_match(pattern.as_bytes())).unwrap_or(false);
    let hint = if unsupported {
        "look-around assertions and backreferences are not supported by grepq's regex engine".to_string()
    } else if matches!(err, regex::Error::CompiledTooBig(_)) {
        "the pattern set is too large to compile; split it across several patterns files".to_string()
    } else {
        PATTERNS_HINT.to_string()
    };
    GrepqError::new(format!(
        "invalid pattern in '{}' ({}): '{}'\n{}",
        patterns_path, location, pattern, err
    ))
    .with_hint(hint)
}

// Function: compile_regex_set
// Compiles the converted patterns into a RegexSet. When the set fails to compile,
// each pattern is compiled individually so that the offending one can be named.
fn compile_regex_set(
    patterns_path: &str,
    regex_strings: &[String],
    locations: &[String],
) -> GrepqResult<RegexSet> {
    RegexSet::new(regex_strings).map_err(|set_err| {
        for (pattern, location) in regex_strings.iter().zip(locations) {
            if let Err(e) = Regex::new(pattern) {
                return regex_error(patterns_path, location, pattern, &e);
            }
        }
        regex_error(patterns_path, "pattern set", "<all patterns>", &set_err)
    })
}

// Function: compile_header_regex
// Compiles the optional header regex, returning a friendly error on failure.
pub fn compile_header_regex(header_regex: Option<String>) -> GrepqResult<Option<Regex>> {
    header_regex
        .map(|re| {
            Regex::new(&re).map_err(|e| {
                GrepqError::new(format!("invalid headerRegex '{}':\n{}", re, e)).with_hint(
                    "headerRegex must use Rust regex syntax; escape special characters (in JSON, a\n\
                     literal backslash must itself be escaped, e.g. \"\\\\.\")",
                )
            })
        })
        .transpose()
}

// Function: open_patterns_file
// Opens the patterns file, describing common failure causes.
fn open_patterns_file(patterns_path: &str) -> GrepqResult<File> {
    File::open(patterns_path).map_err(|e| missing_patterns_error(patterns_path, e))
}

fn missing_patterns_error(patterns_path: &str, e: io::Error) -> GrepqError {
    if e.kind() == io::ErrorKind::NotFound {
        let err = GrepqError::new(format!("patterns file '{}' not found", patterns_path));
        if looks_like_pattern(patterns_path) {
            err.with_hint(format!(
                "the first argument must be a FILE containing patterns (one per line, or JSON),\n\
                 not a pattern itself. For example:\n    \
                 echo '{}' > patterns.txt\n    \
                 grepq [OPTIONS] patterns.txt <FASTQ FILE>",
                patterns_path
            ))
        } else {
            err.with_hint("usage: grepq [OPTIONS] <PATTERNS FILE> <FASTQ FILE> [COMMAND]")
        }
    } else {
        GrepqError::new(format!("could not open patterns file '{}': {}", patterns_path, e))
    }
}

// Function: looks_like_pattern
// Heuristic: true when an argument looks like a sequence/regex rather than a file path.
fn looks_like_pattern(arg: &str) -> bool {
    !arg.is_empty()
        && !arg.contains('/')
        && !arg.contains('\\')
        && !arg.contains('.')
        && arg
            .chars()
            .all(|c| IUPAC_LEGAL.contains(c.to_ascii_uppercase()) || "[]()|?*+{},^$0123456789".contains(c))
}

// Function: complement_base
// Returns the complement of a DNA base or IUPAC ambiguity code.
fn complement_base(c: char) -> Option<char> {
    Some(match c.to_ascii_uppercase() {
        'A' => 'T',
        'T' => 'A',
        'C' => 'G',
        'G' => 'C',
        'R' => 'Y',
        'Y' => 'R',
        'S' => 'S',
        'W' => 'W',
        'K' => 'M',
        'M' => 'K',
        'B' => 'V',
        'V' => 'B',
        'D' => 'H',
        'H' => 'D',
        'N' => 'N',
        _ => return None,
    })
}

// Function: reverse_complement_pattern
// Returns the reverse complement of a pattern made of DNA bases, IUPAC codes and
// `[...]` character classes of bases. Other regex syntax cannot be reversed
// reliably, so it is reported as an error.
pub fn reverse_complement_pattern(pattern: &str) -> Result<String, String> {
    let unsupported = |what: String| Err(format!("{} in pattern '{}'", what, pattern));
    let mut tokens = Vec::new();
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if c == '[' {
            let mut class = String::from("[");
            loop {
                match chars.next() {
                    // A negated class: the complement of [^AG] is [^TC].
                    Some('^') if class == "[" => class.push('^'),
                    Some(']') if class.len() > 1 && class != "[^" => break,
                    Some(b) => match complement_base(b) {
                        Some(comp) => class.push(comp),
                        None => return unsupported(format!("'{}' inside a character class", b)),
                    },
                    None => return unsupported("an unclosed character class".to_string()),
                }
            }
            class.push(']');
            tokens.push(class);
        } else {
            match complement_base(c) {
                Some(comp) => tokens.push(comp.to_string()),
                None => return unsupported(format!("'{}'", c)),
            }
        }
    }
    tokens.reverse();
    Ok(tokens.concat())
}

// Function: reverse_complement_seq
// Returns the reverse complement of a sequence (used to report reverse-strand
// matches in the orientation of the pattern).
pub fn reverse_complement_seq(seq: &[u8]) -> Vec<u8> {
    seq.iter()
        .rev()
        .map(|&b| complement_base(b as char).map_or(b, |c| c as u8))
        .collect()
}

// Struct: SearchPatterns
// The compiled patterns used to search sequences. Entries 0..n are the patterns
// from the patterns file; with --reverse-complement, the reverse complement of
// each (non-palindromic) pattern follows. `origin` maps each entry back to the
// index of its pattern, so that results are reported per pattern.
pub struct SearchPatterns {
    pub set: RegexSet,
    pub regexes: Vec<Regex>,
    pub origin: Vec<usize>,
    pub reverse: Vec<bool>,
    pub forward: Vec<String>,
    pub reverse_index: Vec<Option<usize>>,
    pub reverse_complement: bool,
}

impl SearchPatterns {
    pub fn new(forward_set: &RegexSet, reverse_complement: bool, patterns_path: &str) -> GrepqResult<Self> {
        let forward: Vec<String> = forward_set.patterns().to_vec();
        let mut all = forward.clone();
        let mut origin: Vec<usize> = (0..forward.len()).collect();
        let mut reverse = vec![false; forward.len()];
        let mut reverse_index = vec![None; forward.len()];
        if reverse_complement {
            for (i, pattern) in forward.iter().enumerate() {
                let rc = reverse_complement_pattern(pattern).map_err(|e| {
                    GrepqError::new(format!(
                        "cannot search the reverse complement: unsupported {} in '{}'",
                        e, patterns_path
                    ))
                    .with_hint(
                        "--reverse-complement accepts only DNA bases, IUPAC codes and [...] character\n\
                         classes of bases; remove the option, or list the reverse complement of this\n\
                         pattern explicitly in the patterns file",
                    )
                })?;
                // A palindromic pattern matches both strands already.
                if &rc != pattern {
                    reverse_index[i] = Some(all.len());
                    all.push(rc);
                    origin.push(i);
                    reverse.push(true);
                }
            }
        }
        let set = if reverse_complement {
            RegexSet::new(&all).map_err(|e| GrepqError::new(format!("could not compile reverse-complement patterns: {}", e)))?
        } else {
            forward_set.clone()
        };
        let regexes = all
            .iter()
            .map(|p| Regex::new(p))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| GrepqError::new(format!("internal error compiling patterns: {}", e)))?;
        Ok(SearchPatterns { set, regexes, origin, reverse, forward, reverse_index, reverse_complement })
    }

    // Indices of the patterns (on either strand) that match a sequence, ascending.
    pub fn matched_patterns(&self, seq: &[u8]) -> Vec<usize> {
        let mut matched: Vec<usize> = self.set.matches(seq).into_iter().map(|j| self.origin[j]).collect();
        matched.sort_unstable();
        matched.dedup();
        matched
    }

    // The first match of pattern `i` in a sequence, in the orientation of the
    // pattern: a forward-strand match if there is one, otherwise the reverse
    // complement of a reverse-strand match. Returns (start, end, matched bases, strand).
    pub fn first_match(&self, i: usize, seq: &[u8]) -> Option<(usize, usize, Vec<u8>, char)> {
        if let Some(m) = self.regexes[i].find(seq) {
            return Some((m.start(), m.end(), seq[m.start()..m.end()].to_vec(), '+'));
        }
        let j = self.reverse_index[i]?;
        let m = self.regexes[j].find(seq)?;
        Some((m.start(), m.end(), reverse_complement_seq(&seq[m.start()..m.end()]), '-'))
    }
}

// Function: warn_trimmed
// Warns that leading or trailing whitespace was removed from the listed patterns
// (line numbers for text files, regexNames for JSON files).
fn warn_trimmed(patterns_path: &str, what: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    let plural = if items.len() == 1 { "" } else { "s" };
    crate::error::warn(&format!(
        "trimmed leading/trailing whitespace from {} pattern{} in patterns file '{}' ({}{} {})",
        items.len(),
        plural,
        patterns_path,
        what,
        plural,
        items.join(", ")
    ));
}

// Function: parse_patterns_file
// Parses a patterns file which may be JSON or plain text, validates it against a schema,
// and compiles regex patterns. It also extracts optional settings.
pub fn parse_patterns_file(patterns_path: &str) -> ParseResult {
    if patterns_path.ends_with(".json") {
        parse_json_patterns(patterns_path)
    } else {
        parse_text_patterns(patterns_path)
    }
}

fn parse_json_patterns(patterns_path: &str) -> ParseResult {
    // Open and parse the JSON file.
    let json_file = open_patterns_file(patterns_path)?;
    let json: Value = serde_json::from_reader(BufReader::new(json_file)).map_err(|e| {
        GrepqError::new(format!(
            "could not parse JSON patterns file '{}': {}",
            patterns_path, e
        ))
        .with_hint("check the file is valid JSON (e.g. with `jq . <file>`); see 16S-iupac.json in the examples directory")
    })?;
    let schema: Value = serde_json::from_str(SCHEMA)
        .map_err(|e| format!("internal error: failed to parse embedded schema: {}", e))?;
    let validator = jsonschema::validator_for(&schema)
        .map_err(|e| format!("internal error: failed to compile schema: {}", e))?;

    let error_messages: Vec<String> = validator
        .iter_errors(&json)
        .map(|error| {
            let location = error.instance_path().to_string();
            let location = if location.is_empty() { "/".to_string() } else { location };
            format!("  - at {}: {}", location, error)
        })
        .collect();
    if !error_messages.is_empty() {
        return Err(GrepqError::new(format!(
            "JSON patterns file '{}' does not match the grepq schema:\n{}",
            patterns_path,
            error_messages.join("\n")
        ))
        .with_hint(
            "a JSON patterns file needs a \"regexSet\" object with \"regexSetName\" and a non-empty\n\
             \"regex\" array of {\"regexName\", \"regexString\"} objects; see 16S-iupac.json in the\n\
             examples directory of https://github.com/Rbfinch/grepq",
        ));
    }

    let regex_set_json = &json["regexSet"];
    let regex_array = regex_set_json["regex"]
        .as_array()
        .ok_or("JSON patterns file: \"regexSet.regex\" must be an array")?;

    // Convert patterns using IUPAC-to-regex conversion, and collect names.
    let mut regex_strings = Vec::with_capacity(regex_array.len());
    let mut regex_names = Vec::with_capacity(regex_array.len());
    let mut locations = Vec::with_capacity(regex_array.len());
    let mut trimmed = Vec::new();
    for (i, r) in regex_array.iter().enumerate() {
        let raw = r["regexString"].as_str().unwrap_or_default();
        // Sequences never contain whitespace, so leading or trailing whitespace would stop a pattern matching.
        let regex_string = raw.trim();
        let name = r["regexName"].as_str().unwrap_or(regex_string).to_string();
        let location = format!("regex[{}] \"{}\"", i, name);
        if regex_string.trim().is_empty() {
            return Err(GrepqError::new(format!(
                "empty regexString in '{}' ({})",
                patterns_path, location
            ))
            .with_hint("an empty pattern would match every record; remove this entry or give it a pattern"));
        }
        if regex_string.len() != raw.len() {
            trimmed.push(format!("\"{}\"", name));
        }
        let converted = convert_iupac_to_regex(regex_string).map_err(|e| {
            GrepqError::new(format!("invalid pattern in '{}' ({}): {}", patterns_path, location, e))
                .with_hint(PATTERNS_HINT)
        })?;
        regex_strings.push(converted);
        regex_names.push(name);
        locations.push(location);
    }

    warn_trimmed(patterns_path, "regexName", &trimmed);
    let regex_set = compile_regex_set(patterns_path, &regex_strings, &locations)?;

    // Optional predicates.
    let header_regex = regex_set_json["headerRegex"].as_str().map(|s| s.to_string());
    compile_header_regex(header_regex.clone())?;

    let minimum_sequence_length = match &regex_set_json["minimumSequenceLength"] {
        Value::Null => None,
        v => Some(v.as_u64().ok_or_else(|| {
            GrepqError::new(format!(
                "invalid minimumSequenceLength {} in '{}': must be a non-negative whole number",
                v, patterns_path
            ))
        })?),
    };
    let minimum_quality = regex_set_json["minimumAverageQuality"]
        .as_f64()
        .map(|q| q as f32);
    let quality_encoding = regex_set_json["qualityEncoding"]
        .as_str()
        .map(|s| s.to_string());
    if let Some(enc) = &quality_encoding {
        if !QUALITY_ENCODINGS.contains(&enc.as_str()) {
            return Err(GrepqError::new(format!(
                "unsupported qualityEncoding \"{}\" in '{}'",
                enc, patterns_path
            ))
            .with_hint("qualityEncoding must be \"Phred+33\" or \"Phred+64\""));
        }
    }

    // Process regex variants with additional DNA validation.
    let mut variants = Vec::new();
    for (i, r) in regex_array.iter().enumerate() {
        if let Some(vs) = r.get("variants").and_then(|v| v.as_array()) {
            for variant in vs {
                let variant_name = variant["variantName"].as_str().unwrap_or_default().to_string();
                let variant_string = variant["variantString"].as_str().unwrap_or_default().to_string();
                validate_dna_sequence(&variant_string).map_err(|e| {
                    GrepqError::new(format!(
                        "invalid variant \"{}\" ({}) in '{}': {}",
                        variant_name, locations[i], patterns_path, e
                    ))
                    .with_hint("variantString may only contain the uppercase letters A, C, G and T")
                })?;
                variants.push((variant_name, variant_string));
            }
        }
    }

    Ok((
        regex_set,
        header_regex,
        minimum_sequence_length,
        minimum_quality,
        quality_encoding,
        regex_names, // Regex pattern names.
        variants,    // Regex variants.
    ))
}

fn parse_text_patterns(patterns_path: &str) -> ParseResult {
    // Process plain-text pattern files.
    let file = open_patterns_file(patterns_path)?;
    let reader = BufReader::new(file);
    let mut regex_strings = Vec::new();
    let mut locations = Vec::new();
    let mut blank_lines = Vec::new();
    let mut trimmed = Vec::new();
    for (i, line) in reader.lines().enumerate() {
        let line = line.map_err(|e| {
            let err = GrepqError::new(format!(
                "could not read patterns file '{}' (line {}): {}",
                patterns_path,
                i + 1,
                e
            ));
            if e.kind() == io::ErrorKind::InvalidData {
                err.with_hint("the patterns file must be plain UTF-8 text (one pattern per line) or JSON with a .json extension")
            } else {
                err
            }
        })?;
        // An empty pattern would match every record, so blank lines are skipped.
        if line.trim().is_empty() {
            blank_lines.push(i + 1);
            continue;
        }
        // Sequences never contain whitespace, so leading or trailing whitespace would stop a pattern matching.
        let pattern = line.trim();
        if pattern.len() != line.len() {
            trimmed.push((i + 1).to_string());
        }
        let location = format!("line {}", i + 1);
        let converted = convert_iupac_to_regex(pattern).map_err(|e| {
            GrepqError::new(format!("invalid pattern in '{}' ({}): {}", patterns_path, location, e))
                .with_hint(PATTERNS_HINT)
        })?;
        regex_strings.push(converted);
        locations.push(location);
    }
    if !blank_lines.is_empty() {
        let lines: Vec<String> = blank_lines.iter().map(|n| n.to_string()).collect();
        crate::error::warn(&format!(
            "ignored {} blank line{} in patterns file '{}' (line{} {})",
            blank_lines.len(),
            if blank_lines.len() == 1 { "" } else { "s" },
            patterns_path,
            if blank_lines.len() == 1 { "" } else { "s" },
            lines.join(", ")
        ));
    }
    warn_trimmed(patterns_path, "line", &trimmed);
    let regex_set = compile_regex_set(patterns_path, &regex_strings, &locations)?;
    let regex_names = regex_strings.clone(); // Use regex strings as names.
    Ok((regex_set, None, None, None, None, regex_names, Vec::new()))
}

// Compression formats recognised by their magic bytes.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum InputCompression {
    Gzip,
    Zstd,
    None,
}

// Function: sniff_compression
// Identifies gzip or zstd data from the first bytes of a file.
pub fn sniff_compression(bytes: &[u8]) -> InputCompression {
    if bytes.starts_with(&[0x1f, 0x8b]) {
        InputCompression::Gzip
    } else if bytes.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        InputCompression::Zstd
    } else {
        InputCompression::None
    }
}

// Function: validate_inputs
// Checks the command line before any work is done, so that common mistakes
// (missing files, swapped arguments, wrong compression flags, unsupported
// flag combinations) are reported with an actionable message.
pub fn validate_inputs(cli: &Cli) -> GrepqResult<()> {
    // Output compression flags are ignored by tune and summarise, which print a summary.
    if matches!(cli.command, Some(Commands::Tune(_)) | Some(Commands::Summarise(_)))
        && (cli.gzip_output || cli.zstd_output)
    {
        return Err(GrepqError::new(
            "--write-gzip and --write-zstd cannot be used with the `tune` or `summarise` command",
        )
        .with_hint("remove the --write-gzip/--write-zstd option"));
    }

    // Output options that the commands do not support.
    let unsupported = match cli.command {
        Some(Commands::Inverted) if cli.bucket => Some(("--bucket", "inverted")),
        Some(Commands::Inverted) if cli.write_sql => Some(("--writeSQL", "inverted")),
        Some(Commands::Tune(_)) if cli.write_sql => Some(("--writeSQL", "tune")),
        _ => None,
    };
    if let Some((option, command)) = unsupported {
        let hint = if command == "tune" {
            "use the `summarise` command, which supports --writeSQL, or remove the option"
        } else {
            "remove the option"
        };
        return Err(GrepqError::new(format!(
            "{} cannot be used with the `{}` command",
            option, command
        ))
        .with_hint(hint));
    }

    // Patterns file.
    let fastq_like = |p: &str| {
        let p = p.to_ascii_lowercase();
        [".fastq", ".fq", ".fastq.gz", ".fq.gz", ".fastq.zst", ".fq.zst", ".gz", ".zst"]
            .iter()
            .any(|ext| p.ends_with(ext))
    };
    if fastq_like(&cli.patterns) {
        let hint = if cli.file.ends_with(".txt") || cli.file.ends_with(".json") {
            "the arguments appear to be swapped; the patterns file comes first:\n    grepq [OPTIONS] <PATTERNS FILE> <FASTQ FILE> [COMMAND]"
        } else {
            "the first argument must be a patterns file (plain text, one pattern per line, or JSON):\n    grepq [OPTIONS] <PATTERNS FILE> <FASTQ FILE> [COMMAND]"
        };
        return Err(GrepqError::new(format!(
            "'{}' looks like a FASTQ file, but a patterns file was expected",
            cli.patterns
        ))
        .with_hint(hint));
    }
    if cli.patterns == "-" {
        return Err(GrepqError::new("the patterns file cannot be read from standard input")
            .with_hint("give the path to a patterns file; standard input (\"-\") is supported for the FASTQ file only"));
    }
    match std::fs::metadata(&cli.patterns) {
        Err(e) => return Err(missing_patterns_error(&cli.patterns, e)),
        Ok(m) if m.is_dir() => {
            return Err(GrepqError::new(format!(
                "patterns file '{}' is a directory",
                cli.patterns
            )))
        }
        Ok(_) => {}
    }

    // Standard input ("-") is checked when it is read (see create_reader).
    if cli.file == "-" {
        return Ok(());
    }

    // FASTQ file.
    let fastq_path = Path::new(&cli.file);
    let metadata = std::fs::metadata(fastq_path).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            GrepqError::new(format!("FASTQ file '{}' not found", cli.file))
                .with_hint("usage: grepq [OPTIONS] <PATTERNS FILE> <FASTQ FILE> [COMMAND]")
        } else {
            GrepqError::new(format!("could not open FASTQ file '{}': {}", cli.file, e))
        }
    })?;
    if metadata.is_dir() {
        return Err(GrepqError::new(format!("FASTQ file '{}' is a directory", cli.file)));
    }

    // Only sniff regular files: reading from a pipe or FIFO would consume its data.
    // Device paths such as /dev/stdin may share a file offset with the caller, so
    // they are skipped too.
    if metadata.is_file() && metadata.len() > 0 && !cli.file.starts_with("/dev/") {
        let mut magic = [0u8; 4];
        let n = File::open(fastq_path)
            .and_then(|f| read_magic(&f, &mut magic))
            .map_err(|e| GrepqError::new(format!("could not read FASTQ file '{}': {}", cli.file, e)))?;
        check_compression_flags(cli, sniff_compression(&magic[..n]))?;
        check_not_fasta(cli, &magic[..n])?;
    }
    Ok(())
}

// Function: input_name
// How the FASTQ input is named in messages.
pub fn input_name(cli: &Cli) -> String {
    if cli.file == "-" {
        "standard input".to_string()
    } else {
        format!("'{}'", cli.file)
    }
}

// Function: check_not_fasta
// Reports uncompressed input that starts like a FASTA file.
fn check_not_fasta(cli: &Cli, magic: &[u8]) -> GrepqResult<()> {
    if !cli.gzip_input && !cli.zstd_input && magic.first() == Some(&b'>') {
        return Err(GrepqError::new(format!(
            "{} looks like a FASTA file (it starts with '>')",
            input_name(cli)
        ))
        .with_hint("grepq only reads FASTQ files (4-line records: @header, sequence, +, quality)"));
    }
    Ok(())
}

// Function: read_magic
// Reads the first bytes of a file without moving its file offset where possible.
#[cfg(unix)]
fn read_magic(file: &File, buf: &mut [u8]) -> io::Result<usize> {
    use std::os::unix::fs::FileExt;
    file.read_at(buf, 0)
}

#[cfg(not(unix))]
fn read_magic(mut file: &File, buf: &mut [u8]) -> io::Result<usize> {
    io::Read::read(&mut file, buf)
}

// Function: check_compression_flags
// Compares the detected compression of the FASTQ file with the --read-* flags.
pub fn check_compression_flags(cli: &Cli, detected: InputCompression) -> GrepqResult<()> {
    let file = input_name(cli);
    let flag_for = |c: InputCompression| match c {
        InputCompression::Gzip => "--read-gzip",
        InputCompression::Zstd => "--read-zstd",
        InputCompression::None => "",
    };
    let name_of = |c: InputCompression| match c {
        InputCompression::Gzip => "gzip",
        InputCompression::Zstd => "zstd",
        InputCompression::None => "uncompressed",
    };
    let requested = if cli.gzip_input {
        InputCompression::Gzip
    } else if cli.zstd_input {
        InputCompression::Zstd
    } else {
        InputCompression::None
    };
    if requested == detected {
        return Ok(());
    }
    let err = if requested == InputCompression::None {
        GrepqError::new(format!("{} appears to be {}-compressed", file, name_of(detected)))
            .with_hint(format!("add the {} option to read it", flag_for(detected)))
    } else if detected == InputCompression::None {
        GrepqError::new(format!(
            "{} was given, but {} is not {}-compressed",
            flag_for(requested),
            file,
            name_of(requested)
        ))
        .with_hint(format!("remove the {} option to read an uncompressed FASTQ file", flag_for(requested)))
    } else {
        GrepqError::new(format!(
            "{} was given, but {} appears to be {}-compressed",
            flag_for(requested),
            file,
            name_of(detected)
        ))
        .with_hint(format!("use {} instead", flag_for(detected)))
    };
    Err(err)
}

// Function: fastq_error
// Converts a seq_io FASTQ error into a user-friendly message.
pub fn fastq_error(cli: &Cli, e: seq_io::fastq::Error) -> GrepqError {
    use seq_io::fastq::Error as FqError;
    match e {
        FqError::Io(io_err) => {
            if cli.gzip_input || cli.zstd_input {
                let (name, tool) = if cli.gzip_input { ("gzip", "gzip -t") } else { ("zstd", "zstd -t") };
                GrepqError::new(format!(
                    "could not decompress {} input {}: {}",
                    name, input_name(cli), io_err
                ))
                .with_hint(format!(
                    "the file may be truncated or corrupted; check it with `{} {}`",
                    tool, cli.file
                ))
            } else {
                GrepqError::io(format!("could not read FASTQ input {}", input_name(cli)), io_err)
            }
        }
        other => {
            let detail = other.to_string();
            let detail = detail.strip_prefix("FASTQ parse error: ").unwrap_or(&detail).to_string();
            let hint = match other {
                FqError::InvalidStart { found: b'>', .. } => {
                    "this looks like a FASTA file; grepq only reads FASTQ files".to_string()
                }
                _ => "grepq only reads FASTQ files (4-line records: @header, sequence, +, quality),\n\
                      optionally gzip- or zstd-compressed (use --read-gzip or --read-zstd)"
                    .to_string(),
            };
            GrepqError::new(format!("{} is not a valid FASTQ file: {}", input_name(cli), detail))
                .with_hint(hint)
        }
    }
}

// Function: open_file
// Opens the given file path and returns a File handle.
pub fn open_file(file_path: &str) -> GrepqResult<File> {
    File::open(file_path)
        .map_err(|e| GrepqError::new(format!("could not open FASTQ file '{}': {}", file_path, e)))
}

// Function: create_reader
// Creates a buffered reader for the input file, handling compression based on CLI flags.
pub fn create_reader(cli: &Cli) -> GrepqResult<Reader<Box<dyn BufRead + Send>>> {
    // The raw input: the FASTQ file, or standard input when the path is "-".
    let source: Box<dyn BufRead + Send> = if cli.file == "-" {
        let mut stdin = BufReader::with_capacity(1024 * 1024, io::stdin());
        // Peek at the first bytes (without consuming them) to check the
        // compression flags, as is done for files in validate_inputs.
        let peeked = stdin
            .fill_buf()
            .map_err(|e| GrepqError::io("could not read standard input", e))?;
        let magic = &peeked[..peeked.len().min(4)];
        if !magic.is_empty() {
            check_compression_flags(cli, sniff_compression(magic))?;
            check_not_fasta(cli, magic)?;
        }
        Box::new(stdin)
    } else {
        Box::new(BufReader::new(open_file(&cli.file)?))
    };
    let reader: Box<dyn BufRead + Send> = if cli.gzip_input {
        // Use Gzip decompression.
        Box::new(BufReader::new(MultiGzDecoder::new(source)))
    } else if cli.zstd_input {
        // Use Zstd decompression.
        let decoder = ZstdDecoder::with_buffer(source).map_err(|e| {
            GrepqError::new(format!("could not read zstd input {}: {}", input_name(cli), e))
                .with_hint("the input may be truncated or corrupted; check it with `zstd -t`")
        })?;
        Box::new(BufReader::new(decoder))
    } else {
        source
    };
    Ok(Reader::with_capacity(reader, 8 * 1024 * 1024))
}

// Struct ZstdWriter
// A wrapper for writing Zstd compressed data.
struct ZstdWriter<W: Write> {
    encoder: Option<ZstdEncoder<'static, W>>,
}

impl<W: Write> ZstdWriter<W> {
    // Create a new ZstdWriter with specified compression level.
    fn new(writer: W, compression_level: i32) -> io::Result<Self> {
        let mut encoder = ZstdEncoder::new(writer, compression_level)?;
        encoder.include_checksum(true)?;
        Ok(Self {
            encoder: Some(encoder),
        })
    }
}

impl<W: Write> Write for ZstdWriter<W> {
    // Write data to the underlying Zstd encoder.
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Some(encoder) = &mut self.encoder {
            encoder.write(buf)
        } else {
            Err(io::Error::other("Encoder has been finalized"))
        }
    }

    // Flush the encoder.
    fn flush(&mut self) -> io::Result<()> {
        if let Some(encoder) = &mut self.encoder {
            encoder.flush()
        } else {
            Ok(())
        }
    }
}

impl<W: Write> Drop for ZstdWriter<W> {
    // Finalize the encoder when ZstdWriter is dropped.
    fn drop(&mut self) {
        if let Some(encoder) = self.encoder.take() {
            let _ = encoder.finish();
        }
    }
}

// Trait OutputWriter
// A writer for grepq's standard output that can be finished explicitly, so that
// errors raised while flushing buffers or finalising compressed streams are
// reported rather than silently ignored on drop.
pub trait OutputWriter: Write {
    fn finish(self: Box<Self>) -> io::Result<()>;
}

impl OutputWriter for io::StdoutLock<'static> {
    fn finish(mut self: Box<Self>) -> io::Result<()> {
        self.flush()
    }
}

impl OutputWriter for BufWriter<io::StdoutLock<'static>> {
    fn finish(mut self: Box<Self>) -> io::Result<()> {
        self.flush()
    }
}

impl OutputWriter for MultiGzEncoder<io::StdoutLock<'static>> {
    fn finish(self: Box<Self>) -> io::Result<()> {
        let mut inner = (*self).finish()?;
        inner.flush()
    }
}

impl OutputWriter for ZstdWriter<io::StdoutLock<'static>> {
    fn finish(mut self: Box<Self>) -> io::Result<()> {
        match self.encoder.take() {
            Some(encoder) => encoder.finish()?.flush(),
            None => Ok(()),
        }
    }
}

// Function: create_writer
// Creates a writer for the output file, handling various compression or formatting options based on CLI flags.
pub fn create_writer(cli: &Cli) -> GrepqResult<Box<dyn OutputWriter>> {
    let stdout_lock = io::stdout().lock();

    let writer: Box<dyn OutputWriter> = if cli.gzip_output {
        // Write output using Gzip compression.
        let compression = if cli.fast_compression {
            Compression::fast()
        } else if cli.best_compression {
            Compression::best()
        } else {
            Compression::default()
        };
        Box::new(MultiGzEncoder::new(stdout_lock, compression))
    } else if cli.zstd_output {
        // Write output using Zstd compression.
        let level = if cli.fast_compression {
            1
        } else if cli.best_compression {
            21
        } else {
            3
        };
        Box::new(
            ZstdWriter::new(stdout_lock, level)
                .map_err(|e| GrepqError::new(format!("could not start zstd compression: {}", e)))?,
        )
    } else if cli.with_fasta {
        // Write output in FASTA format.
        Box::new(BufWriter::new(stdout_lock))
    } else {
        // Default to writing plain output.
        Box::new(stdout_lock)
    };
    Ok(writer)
}
