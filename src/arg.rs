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

use clap::Parser;
use colored::*;
use std::sync::LazyLock;

static AFTER_HELP: LazyLock<String> = LazyLock::new(|| {
    format!(
        "{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}",
        "Overview:".bold().underline(),
        "\n\n`grepq` searches the sequence line of FASTQ records for regular
expressions that are contained in a text or JSON file, or it searches for the
absence of those regular expressions when used with the `inverted` command. The 
FASTQ file on which it operates can be supplied uncompressed or in gzip or zstd
compressed format. Use the `tune` or `summarise` command in a simple shell script
to update the number and order of regex patterns in your pattern file according
to their matched frequency (refer to the examples directory of the `grepq` GitHub
repository, https://github.com/Rbfinch/grepq), further targeting and speeding up
the filtering process.",
        "\n\nExamples:".bold().underline(),
        "\n\nPrint only the matching sequences".italic(),
        "\n    grepq regex.txt file.fastq".bold(),
        "\n\nPrint the matching sequences with the record ID".italic(),
        "\n    grepq -I regex.txt file.fastq".bold(),
        "\n\nPrint the matching sequences in FASTA format".italic(),
        "\n    grepq -F regex.txt file.fastq".bold(),
        "\n\nPrint the matching sequences in FASTQ format".italic(),
        "\n    grepq -R regex.txt file.fastq".bold(),
        "\n\nSave the matching sequences in gzip compressed FASTQ format".italic(),
        "\n    grepq -R --write-gzip regex.txt file.fastq > output.fastq.gz".bold(),
        "\n\nRead the FASTQ file in gzip compressed format".italic(),
        "\n    grepq --read-gzip regex.txt file.fastq.gz".bold(),
        "\n\nRead and save the output in gzip compressed format, with fast compression"
            .italic(),
        "\n    grepq --read-gzip --write-gzip --fast regex.txt file.fastq.gz > output.fastq.gz"
            .bold(),
        "\n\nRead and save the output in gzip compressed format, with best compression"
            .italic(),
        "\n    grepq --read-gzip --write-gzip --best regex.txt file.fastq.gz > output.fastq.gz"
            .bold(),
        "\n\nRead and save the output in zstd compressed format, with best compression"
            .italic(),
        "\n    grepq --read-zstd --write-zstd --best regex.txt file.fastq.zst > output.fastq.zst"
            .bold(),
        "\n\nRead and save the output in zstd compressed format, with fast compression"
            .italic(),
        "\n    grepq --read-zstd --write-zstd --fast regex.txt file.fastq.zst > output.fastq.zst"
            .bold(),
        "\n\nCount the number of matching FASTQ records".italic(),
        "\n    grepq -c regex.txt file.fastq".bold(),
        "\n\nCount the matching FASTQ records, searching both strands of each read (the
reverse complement of each pattern is also searched for)"
            .italic(),
        "\n    grepq -c --reverse-complement regex.txt file.fastq".bold(),
        "\n\nRead the FASTQ records from standard input, for example to search a FASTQ file
compressed in a format other than gzip or zstd"
            .italic(),
        "\n    xz -dc file.fastq.xz | grepq -c regex.txt -".bold(),
        "\n\nPrint the matching records in FASTQ format, in the same order as in the FASTQ
file, using a single thread (by default, grepq uses one thread per logical CPU)"
            .italic(),
        "\n    grepq -R --threads 1 regex.txt file.fastq".bold(),
        "\n\nFor each matched pattern in a search of no more than 100000 matches, print the
    pattern and the number of matches"
            .italic(),
        "\n    grepq regex.txt file.fastq tune -n 100000 -c".bold(),
        "\n\nFor each matched pattern in a search of no more than 100000 matches of a
    gzip-compressed FASTQ file, print the pattern and the number of matches"
            .italic(),
        "\n    grepq --read-gzip regex.txt file.fastq.gz tune -n 100000 -c".bold(),
        "\n\nFor each matched pattern in a search of no more than 100000 matches of a
gzip-compressed FASTQ file, print the pattern and the number of matches to a 
JSON file called matches.json"
            .italic(),
        "\n    grepq --read-gzip regex.json file.fastq.gz tune -n 100000 -c --names --json-matches"
            .bold(),
        "\n\nAs above, but uses the summarise command to ensure that all FASTQ records are processed"
            .italic(),
        "\n    grepq --read-gzip regex.json file.fastq.gz summarise -c --names --json-matches"
            .bold(),
        "\n\nFor each matched pattern in a search of no more than 100000 matches of a
gzip-compressed FASTQ file, print the pattern and the number of matches to a 
JSON file called matches.json, and include the top three most frequent variants of
each pattern, and their respective counts"
            .italic(),
        "\n    grepq --read-gzip regex.json file.fastq.gz tune -n 100000 -c --names --json-matches --variants 3"
            .bold(),
        "\n\nAs above, but uses the summarise command to ensure that all FASTQ records are processed"
            .italic(),
        "\n    grepq --read-gzip regex.json file.fastq.gz summarise -c --names --json-matches --variants 3"
            .bold(),
        "\n\nAs above, but also include any further variants whose count ties with that of the
third most frequent variant, so that no variant is omitted arbitrarily"
            .italic(),
        "\n    grepq --read-gzip regex.json file.fastq.gz summarise -c --names --json-matches --variants 3 --include-ties"
            .bold(),
        "\n\nFor each matched pattern in a search of no more than 100000 matches of a
gzip-compressed FASTQ file, print the pattern and the number of matches to a JSON
file called matches.json, and include all variants of each pattern, and their
respective counts. Note that the `--variants` argument is not given when `--all`
is specified"
            .italic(),
        "\n    grepq --read-gzip regex.json file.fastq.gz tune -n 100000 -c --names --json-matches --all"
            .bold(),
        "\n\nAs above, but uses the summarise command to ensure that all FASTQ records are processed"
            .italic(),
        "\n    grepq --read-gzip regex.json file.fastq.gz summarise -c --names --json-matches --all"
            .bold(),
        "\n\nPrint the records where none of the regex patterns are found".italic(),
        "\n    grepq regex.txt file.fastq inverted".bold(),
        "\n\nPrint the records where none of the regex patterns are found, with the record ID"
            .italic(),
        "\n    grepq -I regex.txt file.fastq inverted".bold(),
        "\n\nPrint the records where none of the regex patterns are found, in FASTQ format"
            .italic(),
        "\n    grepq -R regex.txt file.fastq inverted".bold(),
        "\n\nCount the number of records where none of the regex patterns are found"
            .italic(),
        "\n    grepq -c regex.txt file.fastq inverted".bold(),
        "\n\nCount the total number of records in the FASTQ file using an empty pattern file"
            .italic(),
        "\n    grepq -c empty.txt file.fastq inverted".bold(),
        "\n\nFor a gzip-compressed FASTQ file, bucket matched sequences into separate files
named after each regexName, with the output in FASTQ format".italic(),
        "\n    grepq -R --bucket --read-gzip regex.json file.fastq.gz".bold(),
        "\n\nFor a gzip-compressed FASTQ file, bucket matched sequences into separate files
named after each regexName, with the output in FASTQ format, and write a SQLite
database file, limiting the number of tetranucleotides in the TNF and CTNF fields
to two, and replacing any bucket files from a previous run".italic(),
        "\n    grepq -R --read-gzip --writeSQL -N 2 --bucket --overwrite regex.json file.fastq.gz".bold(),
        "\n\nTips:".bold().underline(),
        "\n\n1. Predicates can be used to filter on the header field (= record ID line)
using a regex, minimum sequence length, and minimum average quality score
(supports Phred+33 and Phred+64). Predicates are specified in a JSON pattern file.
For an example, see 16S-iupac-and-predicates.json in the examples directory of the
`grepq` GitHub repository (https://github.com/Rbfinch/grepq). Note that regex 
supplied to filter on the header field is first passed as a string to the regex
engine, and then the regex engine is used to match the header field. If you get
an error message, be sure to escape any special characters in the regex pattern.

2. Use the `tune` or `summarise` command (`grepq tune -h` and `grepq summarise -h`
for instructions) in a simple shell script to update the number and order of regex
patterns in your pattern file according to their matched frequency, further targeting
and speeding up the filtering process. When the patterns file is given in JSON 
format, then specifying the `-c`, `--names` and `--json-matches` options (and
optionally `--variants`, `--all` or `--include-ties`) to the `tune` or `summarise`
command will output the matched pattern variants and their corresponding counts in
JSON format to a file called `matches.json`, allowing named regex sets, named regex
patterns, and named and unnamed variants. See 16S-iupac.json, 16S-no-iupac.json and
16S-iupac-and-predicates.json for examples of JSON pattern files, and matches.json
for an example of the output of
the `tune` or `summarise` command in JSON format (example files are located in the
examples directory of the `grepq` GitHub repository: https://github.com/Rbfinch/grepq)
(see also the Examples and Notes sections). To list all variants of a pattern, use
the `--all` option. Note that the `--variants` argument is not given when `--all`
is specified. Variants with equal counts are listed alphabetically; to include all
variants whose count ties with the last variant selected, rather than cutting off
at exactly the number given by `--variants`, add the `--include-ties` option.

3. Use the `inverted` command to identify records that do not match any of the
regex patterns in your pattern file.

4. Ensure you have enough storage space for output files.",
        "\n\nNotes:".bold().underline(),
        "\n\n1. `grepq` can output to several formats, including those that are
gzip or zstd compressed. `grepq`, however, will only accept a FASTQ file or a 
compressed (gzip or zstd) FASTQ file as the sequence data file. If you get an
error message, check that the input data file is a FASTQ file or a gzip or zstd
compressed FASTQ file, and that you have specified the correct file format 
(--read-gzip or --read-zstd for FASTQ files compressed by gzip and zstd,
respectively), and file path. To read the FASTQ data from standard input (for
example, from a pipe), give - as the FASTQ file.

2. Other than when the `tune` or `inverted` command is given, output to a SQLite
database is supported with the `--writeSQL` option. The SQLite database will contain a table
called `fastq_data` with the following fields: the fastq record (header, sequence
and quality fields), length of the sequence (length), percent GC content (GC),
percent GC content as an integer (GC_int), number of unique tetranucleotides in the
sequence (nTN), number of unique canonical tetranucleotides in the sequence (nCTN),
percent tetranucleotide frequency in the sequence (TNF), percent canonical 
tetranucleotide frequency in the sequence (CTNF), and a JSON array containing the
matched regex patterns, the matches and their position(s) in the FASTQ sequence 
(variants). If the pattern file was given in JSON format and contained a non-null
qualityEncoding field, then the average quality score for the sequence 
(average_quality) will also be written. The `--num-tetranucleotides` option can be
used to limit the number of tetranucleotides written to the TNF and CTNF fields of
the fastq_data SQLite table, these being the most or equal most frequent 
tetranucleotides and canonical tetranucleotides in the sequence of the matched 
FASTQ records. A summary of the invoked query (pattern and data files) is written
to a second table called `query`.

3. Pattern files must contain one regex pattern per line or be given in JSON
format, and patterns are case-sensitive (you can supply an empty pattern file,
with the `-c` option and the `inverted` command, to count the total number of
records in the FASTQ file). Blank lines in a plain text
pattern file are ignored, and an empty regexString in a JSON pattern file is an
error, since an empty pattern would match every record. Leading and trailing
whitespace is trimmed from patterns (with a warning). The regex patterns should
only include the DNA sequence characters (A, C, G, T), or IUPAC ambiguity codes
(N, R, Y, ...). In patterns that also contain regex syntax, uppercase IUPAC codes
are expanded inside character classes (A[RY]T is treated as A[AGCT]T). See
16S-no-iupac.txt, 16S-iupac.json and  
16S-iupac-and-predicates.json in the examples directory of the `grepq` GitHub
repository (https://github.com/Rbfinch/grepq) for examples of valid pattern files.
Regex patterns to match the header field (= record ID line) must comply with the
Rust regex library syntax (<https://docs.rs/regex/latest/regex/#syntax>). If you
get an error message, be sure to escape any special characters in the regex 
pattern.

4. When no options are provided, only the matching sequences are printed.

5. Only one of the -I, -F, or -R options can be used at a time. The count option
(-c) can be combined with any of them, in which case only the count is printed.

6. The --read-gzip [--read-zstd] and --write-gzip [--write-zstd] options can be
used separately, or together, and in combination with any of the other filtering
options (the --write-gzip [--write-zstd] option cannot be used with the `tune`
or `summarise` command). The --fast and --best options set the compression level
and require --write-gzip or --write-zstd.

7. The --bucket option writes matched records to files in the current directory,
named after each regexName (or after each pattern, for a plain text pattern file).
A bucket file is only created when a record matches its pattern, and existing
files are not overwritten unless the --overwrite option is given. The --bucket
and --writeSQL options cannot be used with the `inverted` command, and --writeSQL
cannot be used with the `tune` command.

8. Other than when the `tune` or `summarise` command is run, a FASTQ record is
deemed to match (and hence provided in the output) when any of the regex patterns
in the pattern file match the sequence of the FASTQ record.
        
9. When the count option (-c) is given with the `tune` or `summarise` command,
`grepq` will count the number of FASTQ records containing a sequence that is 
matched, for each matching regex in the pattern file. If, however, there are 
multiple occurrences of a given regex in a FASTQ record sequence, `grepq`
will count this as one match. The `tune` command stops after the number of
matches given by -n, or after examining that number of FASTQ records, whichever
comes first. To ensure all records are processed, use the `summarise` command
instead of the `tune` command.

10. When the count option (-c) is not given as part of the `tune` or `summarise`
command, `grepq` prints only the matched regex patterns (without counts), most
frequently matched first.",
        "\n\nLimitations:".bold().underline(),
        "\n\n1. Input must be FASTQ with 4-line records (header, sequence, +, quality).
Wrapped (multi-line) FASTQ, FASTA, SAM, BAM and CRAM are not supported.

2. Compressed input must be gzip (including BGZF) or zstd. Decompress other
formats and pipe the result to grepq, for example
`xz -dc reads.fastq.xz | grepq patterns.txt -`. The patterns file cannot be read
from standard input.

3. Paired-end reads are not handled as pairs: each record is matched on its own,
so in an interleaved file one mate may be output without the other, and
filtering R1 and R2 files separately gives different sets of reads. To keep
pairs together, filter one file and then extract the mates by record ID.

4. Matching is exact: mismatches, insertions and deletions are not tolerated, so
write the variation you want to match into patterns using IUPAC codes or regex
alternatives.

5. Only the forward strand of each read is searched, unless --reverse-complement
is given, which supports only patterns made of DNA bases, IUPAC codes and [...]
character classes of bases.

6. Matching is case-sensitive, so lowercase (soft-masked) bases in reads do not
match. IUPAC codes are expanded in patterns but not in reads: an N in a read
matches only N.

7. Regex look-around and backreferences are not supported, and a very large set
of patterns may exceed the regex engine's size limit.

8. Quality scores must be Phred+33 or Phred+64 encoded.

9. The `tune` and `summarise` commands count each pattern at most once per
record, record only the first match in each record as a variant, and read
records sequentially (--threads has no effect on them). In the SQLite database,
only non-overlapping matches of each pattern are listed.

10. Bucket files and the SQLite database are written to the current directory,
and the database name (`fastq_<timestamp>.db`) cannot be chosen. Unless
--threads 1 is given, matched records are not necessarily written in the same
order as in the FASTQ file.",
        "\n\nCitation:".bold().underline(),
        "\n\nIf you use grepq in your research, please cite as follows:",
        "\n\nCrosbie, N. D., (2025). grepq: A Rust application that quickly
filters FASTQ files by matching sequences to a set of regular expressions. 
Journal of Open Source Software, 10(110), 8048, <https://doi.org/10.21105/joss.08048>"
    )
});

#[derive(Parser)]
#[command(
    name = "grepq",
    author = "Nicholas D. Crosbie",
    version = clap::crate_version!(),
    about = "Quickly filter FASTQ files",
    long_about = "Copyright (c) 2024 - present: Nicholas D. Crosbie, licensed under the MIT License.",
    after_help = &**AFTER_HELP
)]
pub struct Cli {
    #[arg(long, hide = true)]
    pub markdown_help: bool,

    #[arg(
        short = 'I',
        long = "includeID",
        conflicts_with_all = ["with_full_record", "with_fasta"],
        help = "Include record ID in the output"
    )]
    pub with_id: bool,

    #[arg(
        short = 'R',
        long = "includeRecord",
        conflicts_with = "with_fasta",
        help = "Include record ID, sequence, separator, and quality field in the
output (i.e. FASTQ format)"
    )]
    pub with_full_record: bool,

    #[arg(short = 'F', long = "fasta", help = "Output in FASTA format")]
    pub with_fasta: bool,

    #[arg(
        short = 'c',
        long = "count",
        help = "Count the number of matching FASTQ records (when combined with -I, -F or
-R, only the count is printed)"
    )]
    pub count: bool,

    #[arg(
 //       short = 'x',
        long = "read-gzip",
        conflicts_with = "zstd_input",
        help = "Read the FASTQ file in gzip compressed format"
    )]
    pub gzip_input: bool,

    #[arg(
 //       short = 'z',
        long = "write-gzip",
        group = "output_compression",
        conflicts_with = "zstd_output",
        help = "Write the output in gzip compressed format"
    )]
    pub gzip_output: bool,

    #[arg(
        long = "read-zstd",
        help = "Read the FASTQ file in zstd compressed format"
    )]
    pub zstd_input: bool,

    #[arg(
        long = "write-zstd",
        group = "output_compression",
        help = "Write the output in zstd compressed format"
    )]
    pub zstd_output: bool,

    #[arg(
        short = 'f',
        long = "fast",
        help = "Use fast compression (requires --write-gzip or --write-zstd)",
        conflicts_with = "best_compression",
        requires = "output_compression"
    )]
    pub fast_compression: bool,

    #[arg(
        short = 'b',
        long = "best",
        help = "Use best compression (requires --write-gzip or --write-zstd)",
        requires = "output_compression"
    )]
    pub best_compression: bool,

    #[arg(
        long = "reverse-complement",
        help = "Also search for the reverse complement of each pattern, so that matches on
either strand are found (patterns may contain only DNA bases, IUPAC codes and
[...] character classes of bases)"
    )]
    pub reverse_complement: bool,

    #[arg(
        long = "bucket",
        help = "Write matched sequences to separate files in the current directory, named
after each regexName"
    )]
    pub bucket: bool,

    #[arg(
        long = "overwrite",
        help = "Allow --bucket to overwrite existing files",
        requires = "bucket"
    )]
    pub overwrite: bool,

    #[arg(
        long = "writeSQL",
        help = "Write matching records to SQLite database, along with length
of the sequence (length), percent GC content (GC), percent GC content as
an integer (GC_int), number of unique tetranucleotides in the sequence (nTN),
number of unique canonical tetranucleotides in the sequence (nCTN), percent 
tetranucleotide frequency in the sequence (TNF), percent canonical
tetranucleotide frequency in the sequence (CTNF), the matched patterns and their
positions in the sequence (variants), and average quality score for the sequence
(average_quality) if qualityEncoding is not null. Not available with the `tune`
or `inverted` command"
    )]
    pub write_sql: bool,

    #[arg(
        short = 'N',
        long = "num-tetranucleotides",
        help = "Limit the number of tetranucleotides written to the TNF and CTNF fields
of the fastq_data SQLite table, these being the most or equal most frequent
tetranucleotides and canonical tetranucleotides in the sequence of the matched
FASTQ records (ties are broken alphabetically)",
        requires = "write_sql"
    )]
    pub num_tetranucleotides: Option<usize>,

    #[arg(
        short = 't',
        long = "threads",
        value_name = "THREADS",
        value_parser = clap::value_parser!(u32).range(1..=1024),
        help = "Number of threads used to search the FASTQ file (default: the number
of logical CPUs). With 1 thread, matched records are written in the same order as
in the FASTQ file. Has no effect on the `tune` and `summarise` commands, which
read records sequentially"
    )]
    pub threads: Option<u32>,

    #[arg(help = "Path to the patterns file in plain text or JSON format")]
    pub patterns: String,

    #[arg(help = "Path to the FASTQ file (uncompressed, or gzip or zstd compressed), or - to
read standard input")]
    pub file: String,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

impl Cli {
    // Number of worker threads for parallel FASTQ processing: the --threads
    // value if given, otherwise the number of logical CPUs.
    pub fn num_threads(&self) -> u32 {
        self.threads
            .unwrap_or_else(|| num_cpus::get().clamp(1, 1024) as u32)
    }
}

#[derive(Parser)]
pub enum Commands {
    #[command(about = "Tune the regex patterns by analyzing matched substrings")]
    Tune(Tune),
    #[command(about = "Print records where none of the regex patterns are found")]
    Inverted,
    #[command(about = "Summarise records matching regex patterns and variants in
the FASTQ file")]
    Summarise(Summarise),
}

#[derive(Parser)]
pub struct Summarise {
    #[arg(short = 'c', help = "Include count of records for matching patterns")]
    pub include_count: bool,

    #[arg(
        long = "names",
        help = "Include regexSetName and regexName in the output (JSON pattern files)"
    )]
    pub include_names: bool,

    #[arg(
        long = "json-matches",
        help = "Write the output to a JSON file called matches.json (requires -c and
--names, and a JSON pattern file)",
        requires_all = ["include_count", "include_names"]
    )]
    pub json_matches: bool,

    #[arg(
        long = "variants",
        help = "Number of top most frequent variants to include in the output"
    )]
    pub variants: Option<usize>,

    #[arg(
        long = "all",
        help = "Include all variants in the output",
        conflicts_with = "variants"
    )]
    pub all_variants: bool,

    #[arg(
        long = "include-ties",
        help = "Also include variants whose count ties with the last variant selected by
--variants (or the single most frequent variant, if --variants is not given), so
that more than the requested number of variants may be listed",
        conflicts_with = "all_variants"
    )]
    pub include_ties: bool,
}

#[derive(Parser)]
pub struct Tune {
    #[arg(
        help = "Stop after this number of matches, or after examining this number of
FASTQ records, whichever comes first",
        short = 'n'
    )]
    pub num_matches: usize,

    #[arg(short = 'c', help = "Include count of records for matching patterns")]
    pub include_count: bool,

    #[arg(
        long = "names",
        help = "Include regexSetName and regexName in the output (JSON pattern files)"
    )]
    pub include_names: bool,

    #[arg(
        long = "json-matches",
        help = "Write the output to a JSON file called matches.json (requires -c and
--names, and a JSON pattern file)",
        requires_all = ["include_count", "include_names"]
    )]
    pub json_matches: bool,

    #[arg(
        long = "variants",
        help = "Number of top most frequent variants to include in the output"
    )]
    pub variants: Option<usize>,

    #[arg(
        long = "all",
        help = "Include all variants in the output",
        conflicts_with = "variants"
    )]
    pub all_variants: bool,

    #[arg(
        long = "include-ties",
        help = "Also include variants whose count ties with the last variant selected by
--variants (or the single most frequent variant, if --variants is not given), so
that more than the requested number of variants may be listed",
        conflicts_with = "all_variants"
    )]
    pub include_ties: bool,
}
