
# Changelog

Unreleased

* user-friendly error messages (with hints) replace panics for common mistakes, e.g. giving a
  pattern instead of a patterns file, missing or swapped files, invalid patterns (reported with
  their line number or regexName), malformed or schema-invalid JSON, invalid `headerRegex`,
  `qualityEncoding` or `variantString`, and malformed or truncated FASTQ/gzip/zstd input
* the FASTQ file's compression is checked against `--read-gzip`/`--read-zstd` before reading
* conflicting options are now rejected: `-I`/`-F`/`-R` together, `--read-gzip` with `--read-zstd`,
  `--write-gzip` with `--write-zstd`, `--fast` with `--best`, `--fast`/`--best` without a
  `--write-*` option, `--variants` with `--all`, and `--write-gzip`/`--write-zstd` with `tune` or
  `summarise`
* a closed output pipe (e.g. `grepq ... | head`) now exits quietly with status 0
* `--writeSQL` no longer fails when run twice within the same second (a numeric suffix is added to
  the database name)
* `--writeSQL` with `summarise` no longer re-reads the patterns file for every record, and bucket
  and `--writeSQL` output no longer recompile each regex for every record
* blank lines in a plain text patterns file are now ignored (with a warning) instead of
  matching every record; an empty `regexString` in a JSON patterns file is now an error
* leading and trailing whitespace is now trimmed (with a warning) from patterns in plain text and JSON
  patterns files; previously such patterns could never match
* reworded help note 5: `-I`, `-F` and `-R` are mutually exclusive, while `-c` may be combined
  with them; help note 3 now describes the handling of blank lines
* `tune` and `summarise` output is now deterministic: patterns with equal counts are listed in
  pattern-file order, and variants with equal counts are ordered (and, with `--variants`,
  selected) alphabetically; previously ties were resolved arbitrarily and could differ between runs
* tetranucleotides with equal frequencies in the TNF and CTNF fields of the SQLite database are now
  ordered (and, with `--num-tetranucleotides`, selected) alphabetically
* new `--include-ties` option for the `tune` and `summarise` commands: also includes variants whose
  count ties with the last variant selected by `--variants` (or the single most frequent variant
  by default), so that no tied variant is omitted arbitrarily
* new `-t`/`--threads` option to set the number of threads used to search the FASTQ file (default:
  the number of logical CPUs); with `--threads 1`, matched records are written in input order
* documented in README.md that record output order is not guaranteed to follow the input order
* options that a command ignored are now rejected with a message: `--bucket` or `--writeSQL` with
  `inverted`, `--writeSQL` with `tune`, and `--json-matches` without `-c` and `--names`
* documentation reviewed for correctness and consistency across `--help`, help.md, README.md and
  cookbook.md: corrected example file names, the description of `tune`/`summarise` output without
  `-c`, the `-n`, `-N`, `--fast`/`--best` and `--writeSQL` descriptions, a broken code block and the
  BibTeX citation in README.md; cookbook.md now lists all `--help` examples; examples/cookbook.sh
  no longer stops when run a second time; examples/matches.json regenerated
* new `--reverse-complement` option: also searches for the reverse complement of each pattern, so
  that matches on either strand are found; each pattern is counted once per record, variants are
  reported in the orientation of the pattern, and SQLite match details include the strand
* `-` can be given as the FASTQ file to read standard input (with the same compression and format
  checks as for files)
* `--bucket` no longer overwrites existing files unless the new `--overwrite` option is given, and
  only creates a bucket file when a record matches its pattern (no empty files are left behind);
  regexNames that map to the same file name now share one file
* uppercase IUPAC codes are now also expanded inside the character classes of regex patterns (for
  example `A[RY]T` is treated as `A[AGCT]T`, and `[^R]` as `[^AG]`); `--reverse-complement` also
  supports negated classes
* added a Limitations section to the help text, help.md and README.md
* added `test/errors.bats`, covering error handling with bogus inputs and deterministic output

1.6.7 (maintenance release)

* updated dependencies

1.6.6 (maintenance release)

* updated dependencies

1.6.5 (maintenance release)

* updated dependencies

1.6.4 (maintenance release)

* updated dependencies
* updated README.md

1.6.3 (maintenance release)

* updated dependencies
* updated README.md
* updated build.rs
* update help.md

1.6.2 (maintenance release)

* fixed DOI issue in JOSS paper

1.6.1 (maintenance release)

* updates to error handling
* fixed clippy warnings for more idiomatic Rust

1.6.0 (maintenance release)

* updated JOSS paper and README.md
* updated dependencies

1.5.9 (maintenance release)

* removed Dockerfile support
* corresponding updates to documentation

1.5.8

* inclusion of canonical tetranucleotide output when `writeSQL` invoked
* corresponding updates to documentation

1.5.7 (maintenance release)

* updated README.md to clarify use of test.sh script

1.5.6 (maintenance release)

* added build.rs
* updated README.md with new installation instructions

1.5.5 (maintenance release)

* updated dependencies
* fixed typo in README.md

1.5.4

* improvement to command-line parsing when `writeSQL` is invoked
* updates to documentation

1.5.3

* updates to documentation
* addition of two help scripts for SQLite output, `summarise.sql` and `variants-as-json-array.sql`

1.5.2

* updates to documentation

1.5.1

* updated testing scripts
* added export_fastq.sql to examples directory
* corresponding updates to documentation

1.5.0

* added variants field to `writeSQL` command
* fixed summarise command performance regression
* corresponding updates to documentation

1.4.9

* added `writeSQL` command
* corresponding updates to documentation

1.4.8

* added `summarise`command
* corresponding updates to documentation
* add bash bats (TAP-compliant) testing harness

1.4.7

* added support to bucket matched regex to files
* fixed bug in `tune` subcommand that caused inflated count output
* documentation updates

1.4.6

* documentation updates

1.4.5

* updates to several dependencies
* documentation updates

1.4.4

* Support for named variants
* Corresponding changes documentation

1.4.3

* Addition of the --all option to output all variants to matches.json
* Corresponding changes documentation

1.4.2

* Addition of variants output to matches.json
* Corresponding changes documentation

1.4.1

* Updates to README.md

1.4.0

* Inclusion of unit tests and benchmarks via cfg(test) & criterion
* Updates to README.md, --help, cookbook.sh and cookbook.md

1.3.9

* Minor updates to README.md

1.3.8

* support for zstd compression
* corresponding changes to README.md,
--help, cookbook.sh and cookbook.md

1.3.7

* Minor updates to README.md

1.3.6

* Faster gzip support
* Minor updates to README.md

1.3.5

* Support for FASTA output
* Minor updates to test.sh and README.md

1.3.4

* Updates to README.md

1.3.3

* Minor improvements to README.md

1.3.2

* Minor improvements to README.md

1.3.1

* Minor improvements to help text and README.md

1.3.0

* Minor change to README.md

1.2.9

* Updates to README.md
* Updates to cookbook.md
* Addition of cookbook.sh

1.2.8

* Addition of cookbook.md
* Updates to README.md

1.2.7

* Support for IUPAC ambiguity codes
* Updates to README.md and help text
* Fixed bug in `tune` command that caused incorrect output

1.2.6

* Updates to README.md

1.2.5

* Addition of predicates to filter on header field (with regex), minimum sequence length, and minimum quality score (supports Phred+33 and Phred+64)
* No longer need to specify -j for JSON pattern files
* Updates to README.md

1.2.4

* Updates to README.md

1.2.3

* Updates to README.md

1.2.2

* Updates to README.md and help text

1.2.1

* Updates to README.md

1.2.0

* Updates to README.md and help messages

1.1.9

* Updates to README.md
* json support for regex input and tune subcommand output

1.1.8

* Updates to README.md
* gzip support

1.1.7

* Updates to README.md

1.1.6

* Added CITATION.cff

1.1.5

* Parallelized the all but the `tune` subcommand
* Changes to README.md*

1.1.4

* Fixed preprint link in README.md

1.1.3

* Added SARS-CoV-2 example to README.md

1.1.2

* Added the `inverted` subcommand
* Updated README.md

1.1.1

* Minor changes to README.md

1.1.0

* Minor changes to README.md

1.0.9

* Added the `tune` subcommand
* Reorganized the code to make it more modular and easier to maintain
* Changes to -h [--help] and README.md

1.0.8

* Minor changes to -h [--help] and README.md

1.0.7

* Minor changes to README.md

1.0.6

* Minor changes to README.md

1.0.5

* Minor updates to -h [--help]
* Minor updates to README.md
* Addition of CHANGELOG.md
