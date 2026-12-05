#!/usr/bin/env bats

# Error-handling tests for grepq.
#
# Each test feeds grepq a bogus input or an invalid combination of options and
# checks that grepq exits with a non-zero status, prints a helpful message, and
# never panics. Fixtures are created in a per-test temporary directory.

setup() {
    REPO_ROOT="$(cd "$(dirname "${BATS_TEST_FILENAME}")/.." && pwd)"
    EXAMPLES_DIR="${REPO_ROOT}/examples"
    GREPQ="${APP:-${REPO_ROOT}/target/release/grepq}"
    case "$GREPQ" in
    /*) ;;
    # A relative path (e.g. ../target/release/grepq from run_tests.sh) is relative
    # to the examples directory, as in test.bats.
    */*) GREPQ="$(cd "${EXAMPLES_DIR}" && cd "$(dirname "$GREPQ")" && pwd)/$(basename "$GREPQ")" ;;
    *) GREPQ="$(command -v "$GREPQ")" ;;
    esac

    WORK="${BATS_TEST_TMPDIR}/work"
    mkdir -p "$WORK"
    cd "$WORK" || exit 1

    printf 'ACGT\n' >p.txt
    cp "${EXAMPLES_DIR}/small.fastq" reads.fq
    cp "${EXAMPLES_DIR}/small-copy.fastq.gz" reads.fq.gz
    cp "${EXAMPLES_DIR}/small-copy.fastq.zst" reads.fq.zst
}

teardown() {
    # Restore permissions so bats can clean up the temporary directory.
    chmod -R u+w "${BATS_TEST_TMPDIR}" 2>/dev/null || true
}

# Permissions are not enforced for root (e.g. in a container), so tests that rely
# on a read-only directory are skipped there.
skip_if_root() {
    if [ "$(id -u)" -eq 0 ]; then
        skip "file permissions are not enforced for root"
    fi
}

# Run grepq, capturing stdout and stderr together in $output.
grepq_run() {
    run "$GREPQ" "$@"
}

# Assert a failed run with a message containing every given substring, and no panic.
expect_error() {
    local expected_status=$1
    shift
    if [ "$status" -ne "$expected_status" ]; then
        echo "expected exit status ${expected_status}, got ${status}"
        echo "$output"
        return 1
    fi
    if [[ "$output" == *"panicked"* ]]; then
        echo "grepq panicked:"
        echo "$output"
        return 1
    fi
    local s
    for s in "$@"; do
        if [[ "$output" != *"$s"* ]]; then
            echo "expected output to contain: $s"
            echo "actual output:"
            echo "$output"
            return 1
        fi
    done
}

# --- Command-line arguments ---------------------------------------------------

@test "errors-1: a sequence given instead of a patterns file" {
    grepq_run AAAAAAA reads.fq.gz
    expect_error 1 "patterns file 'AAAAAAA' not found" "echo 'AAAAAAA' > patterns.txt"
}

@test "errors-2: missing patterns file" {
    grepq_run missing/patterns.txt reads.fq
    expect_error 1 "patterns file 'missing/patterns.txt' not found" "usage"
}

@test "errors-3: patterns file is a directory" {
    mkdir pdir
    grepq_run pdir reads.fq
    expect_error 1 "'pdir' is a directory"
}

@test "errors-4: missing FASTQ file" {
    grepq_run p.txt missing.fq
    expect_error 1 "FASTQ file 'missing.fq' not found"
}

@test "errors-5: FASTQ file is a directory" {
    grepq_run p.txt .
    expect_error 1 "'.' is a directory"
}

@test "errors-6: patterns and FASTQ arguments swapped" {
    grepq_run reads.fq p.txt
    expect_error 1 "looks like a FASTQ file" "swapped"
}

# --- Compression flags --------------------------------------------------------

@test "errors-7: gzip file read without --read-gzip" {
    grepq_run p.txt reads.fq.gz
    expect_error 1 "appears to be gzip-compressed" "--read-gzip"
}

@test "errors-8: zstd file read without --read-zstd" {
    grepq_run p.txt reads.fq.zst
    expect_error 1 "appears to be zstd-compressed" "--read-zstd"
}

@test "errors-9: --read-gzip with an uncompressed file" {
    grepq_run --read-gzip p.txt reads.fq
    expect_error 1 "is not gzip-compressed" "remove the --read-gzip option"
}

@test "errors-10: --read-zstd with a gzip file" {
    grepq_run --read-zstd p.txt reads.fq.gz
    expect_error 1 "appears to be gzip-compressed" "use --read-gzip instead"
}

@test "errors-11: truncated gzip file" {
    head -c 300 reads.fq.gz >trunc.fq.gz
    grepq_run --read-gzip p.txt trunc.fq.gz
    expect_error 1 "could not decompress gzip input" "gzip -t"
}

@test "errors-12: truncated zstd file" {
    head -c 300 reads.fq.zst >trunc.fq.zst
    grepq_run --read-zstd p.txt trunc.fq.zst
    expect_error 1 "could not decompress zstd input" "zstd -t"
}

@test "errors-13: gzip data read through a pipe is still decompressed" {
    run bash -c "'$GREPQ' -c --read-gzip p.txt /dev/stdin < reads.fq.gz"
    [ "$status" -eq 0 ]
    expected=$("$GREPQ" -c --read-gzip p.txt reads.fq.gz)
    [ "$output" = "$expected" ]
}

# --- Malformed FASTQ ----------------------------------------------------------

@test "errors-14: FASTA file instead of FASTQ" {
    printf '>seq1\nACGT\n' >reads.fasta
    grepq_run p.txt reads.fasta
    expect_error 1 "looks like a FASTA file"
}

@test "errors-15: random bytes instead of FASTQ" {
    printf '\001\002\003\004 not fastq\n' >random.bin
    grepq_run p.txt random.bin
    expect_error 1 "is not a valid FASTQ file" "grepq only reads FASTQ files"
}

@test "errors-16: FASTQ record with missing '+' separator" {
    printf '@r1\nACGTACGT\nIIIIIIII\n' >nosep.fq
    grepq_run p.txt nosep.fq
    expect_error 1 "is not a valid FASTQ file" "'+' separator"
}

@test "errors-17: FASTQ record with unequal sequence and quality lengths" {
    printf '@r1\nACGTACGT\n+\nIIII\n' >unequal.fq
    grepq_run p.txt unequal.fq
    expect_error 1 "is not a valid FASTQ file" "quality length"
}

@test "errors-18: malformed FASTQ is reported by every command" {
    printf '@r1\nACGTACGT\nIIIIIIII\n' >nosep.fq
    for cmd in "inverted" "summarise -c" "tune -n 10 -c"; do
        # shellcheck disable=SC2086
        run "$GREPQ" p.txt nosep.fq $cmd
        expect_error 1 "is not a valid FASTQ file"
    done
}

# --- Patterns files -----------------------------------------------------------

@test "errors-19: illegal IUPAC character" {
    printf 'ACGT\nAXTG\n' >illegal.txt
    grepq_run illegal.txt reads.fq
    expect_error 1 "illegal.txt' (line 2)" "'X'"
}

@test "errors-20: unbalanced parenthesis in a regex" {
    printf 'AC(GT\n' >paren.txt
    grepq_run paren.txt reads.fq
    expect_error 1 "(line 1)" "unclosed group"
}

@test "errors-21: unclosed character class" {
    printf 'AC[GT\n' >brack.txt
    grepq_run brack.txt reads.fq
    expect_error 1 "unclosed character class"
}

@test "errors-22: look-around is unsupported" {
    printf 'AC(?=GT)\n' >look.txt
    grepq_run look.txt reads.fq
    expect_error 1 "look-around assertions and backreferences are not supported"
}

@test "errors-23: binary (gzip) patterns file" {
    head -c 100 reads.fq.gz >binary.txt
    grepq_run binary.txt reads.fq
    expect_error 1 "could not read patterns file" "UTF-8"
}

@test "errors-24: malformed JSON patterns file" {
    printf '{"regexSet": ' >bad.json
    grepq_run bad.json reads.fq
    expect_error 1 "could not parse JSON patterns file" "line 1 column"
}

@test "errors-25: JSON patterns file that does not match the schema" {
    printf '{"regexSet": {"regex": []}}' >schema.json
    grepq_run schema.json reads.fq
    expect_error 1 "does not match the grepq schema" "regexSetName" "less than 1 item"
}

@test "errors-26: unsupported qualityEncoding" {
    printf '{"regexSet": {"regexSetName": "x", "qualityEncoding": "Phred+99", "regex": [{"regexName": "a", "regexString": "ACGT"}]}}' >qual.json
    grepq_run qual.json reads.fq
    expect_error 1 "unsupported qualityEncoding" "Phred+33"
}

@test "errors-27: invalid headerRegex" {
    printf '{"regexSet": {"regexSetName": "x", "headerRegex": "SRR(", "regex": [{"regexName": "a", "regexString": "ACGT"}]}}' >hdr.json
    grepq_run hdr.json reads.fq
    expect_error 1 "invalid headerRegex" "escape special characters"
}

@test "errors-28: invalid variantString" {
    printf '{"regexSet": {"regexSetName": "x", "regex": [{"regexName": "a", "regexString": "ACGT", "variants": [{"variantName": "v", "variantString": "ACGN"}]}]}}' >var.json
    grepq_run var.json reads.fq
    expect_error 1 "invalid variant" "ACGN"
}

@test "errors-29: invalid pattern is reported by every command" {
    printf 'AXTG\n' >illegal.txt
    for cmd in "inverted" "summarise -c" "tune -n 10 -c"; do
        # shellcheck disable=SC2086
        run "$GREPQ" illegal.txt reads.fq $cmd
        expect_error 1 "Illegal character"
    done
}

@test "errors-44: blank lines in a patterns file are ignored with a warning" {
    printf 'ACGT\n\nGGCC\n' >blank.txt
    printf 'ACGT\nGGCC\n' >noblank.txt
    run "$GREPQ" -c blank.txt reads.fq
    [ "$status" -eq 0 ]
    [[ "$output" == *"warning: ignored 1 blank line"*"(line 2)"* ]]
    expected=$("$GREPQ" -c noblank.txt reads.fq)
    [ "$("$GREPQ" -c blank.txt reads.fq 2>/dev/null)" = "$expected" ]
}

@test "errors-45: a patterns file of only blank lines matches nothing" {
    printf '\n\n' >onlyblank.txt
    [ "$("$GREPQ" -c onlyblank.txt reads.fq 2>/dev/null)" = "0" ]
}

@test "errors-46: empty regexString in a JSON patterns file" {
    printf '{"regexSet": {"regexSetName": "x", "regex": [{"regexName": "a", "regexString": ""}]}}' >emptyre.json
    grepq_run emptyre.json reads.fq
    expect_error 1 "empty regexString" "would match every record"
}

@test "errors-47: leading and trailing whitespace is trimmed from patterns with a warning" {
    printf 'ACGT  \n\tGGCC\n' >ws.txt
    printf 'ACGT\nGGCC\n' >clean.txt
    run "$GREPQ" -c ws.txt reads.fq
    [ "$status" -eq 0 ]
    [[ "$output" == *"warning: trimmed leading/trailing whitespace from 2 patterns"*"(lines 1, 2)"* ]]
    [ "$("$GREPQ" -c ws.txt reads.fq 2>/dev/null)" = "$("$GREPQ" -c clean.txt reads.fq)" ]
}

@test "errors-48: leading and trailing whitespace in a JSON regexString is trimmed for every command" {
    printf '{"regexSet": {"regexSetName": "x", "regex": [{"regexName": "a", "regexString": " ACGT "}]}}' >ws.json
    printf '{"regexSet": {"regexSetName": "x", "regex": [{"regexName": "a", "regexString": "ACGT"}]}}' >clean.json
    run "$GREPQ" -c ws.json reads.fq
    [[ "$output" == *"(regexName \"a\")"* ]]
    [ "$("$GREPQ" -c ws.json reads.fq 2>/dev/null)" = "$("$GREPQ" -c clean.json reads.fq)" ]
    [ "$("$GREPQ" ws.json reads.fq summarise -c --names 2>/dev/null)" = "$("$GREPQ" clean.json reads.fq summarise -c --names)" ]
    [ "$("$GREPQ" ws.json reads.fq tune -n 1000 -c --names 2>/dev/null)" = "$("$GREPQ" clean.json reads.fq tune -n 1000 -c --names)" ]
}

# --- Conflicting options (usage errors, exit status 2) ------------------------

@test "errors-30: -I with -F" {
    grepq_run -I -F p.txt reads.fq
    expect_error 2 "cannot be used with"
}

@test "errors-31: -R with -F" {
    grepq_run -R -F p.txt reads.fq
    expect_error 2 "cannot be used with"
}

@test "errors-32: --read-gzip with --read-zstd" {
    grepq_run --read-gzip --read-zstd p.txt reads.fq.gz
    expect_error 2 "cannot be used with"
}

@test "errors-33: --write-gzip with --write-zstd" {
    grepq_run --write-gzip --write-zstd p.txt reads.fq
    expect_error 2 "cannot be used with"
}

@test "errors-34: --fast with --best" {
    grepq_run --write-gzip --fast --best p.txt reads.fq
    expect_error 2 "cannot be used with"
}

@test "errors-35: --fast without an output compression option" {
    grepq_run --fast p.txt reads.fq
    expect_error 2 "--write-gzip|--write-zstd"
}

@test "errors-36: --variants with --all" {
    grepq_run p.txt reads.fq tune -n 10 --variants 3 --all
    expect_error 2 "cannot be used with"
}

@test "errors-37: --write-gzip with summarise" {
    grepq_run --write-gzip p.txt reads.fq summarise
    expect_error 1 "cannot be used with the \`tune\` or \`summarise\` command"
}

@test "errors-49: --bucket or --writeSQL with inverted, and --writeSQL with tune" {
    run "$GREPQ" --bucket p.txt reads.fq inverted
    expect_error 1 "--bucket cannot be used with the \`inverted\` command"
    run "$GREPQ" --writeSQL p.txt reads.fq inverted
    expect_error 1 "--writeSQL cannot be used with the \`inverted\` command"
    run "$GREPQ" --writeSQL p.txt reads.fq tune -n 10
    expect_error 1 "--writeSQL cannot be used with the \`tune\` command" "summarise"
}

@test "errors-50: --json-matches requires -c and --names" {
    for cmd in "summarise" "tune -n 10"; do
        # shellcheck disable=SC2086
        run "$GREPQ" "${EXAMPLES_DIR}/16S-iupac.json" reads.fq $cmd --json-matches
        expect_error 2 "required arguments were not provided" "--names"
        # shellcheck disable=SC2086
        run "$GREPQ" "${EXAMPLES_DIR}/16S-iupac.json" reads.fq $cmd --names --json-matches
        expect_error 2 "required arguments were not provided" "-c"
    done
}

@test "errors-38: -c combined with -R is still accepted" {
    grepq_run -c -R p.txt reads.fq
    [ "$status" -eq 0 ]
}

# --- Output -------------------------------------------------------------------

@test "errors-39: bucket files in a read-only directory" {
    skip_if_root
    mkdir ro
    chmod 555 ro
    cd ro
    run "$GREPQ" --bucket -R "${EXAMPLES_DIR}/16S-iupac.json" ../reads.fq
    expect_error 1 "could not create bucket file" "writable"
}

@test "errors-40: SQLite database in a read-only directory" {
    skip_if_root
    mkdir ro
    chmod 555 ro
    cd ro
    run "$GREPQ" --writeSQL "${EXAMPLES_DIR}/16S-iupac.json" ../reads.fq
    expect_error 1 "could not create SQLite database" "writable"
}

@test "errors-41: matches.json in a read-only directory" {
    skip_if_root
    mkdir ro
    chmod 555 ro
    cd ro
    run "$GREPQ" "${EXAMPLES_DIR}/16S-iupac.json" ../reads.fq summarise -c --names --json-matches
    expect_error 1 "could not create matches.json"
}

@test "errors-42: repeated --writeSQL runs in the same second create separate databases" {
    "$GREPQ" --writeSQL p.txt reads.fq >/dev/null
    "$GREPQ" --writeSQL p.txt reads.fq >/dev/null
    "$GREPQ" --writeSQL p.txt reads.fq >/dev/null
    [ "$(find . -name 'fastq_*.db' | wc -l)" -eq 3 ]
}

@test "errors-43: a closed output pipe exits quietly" {
    # The inverted output of small.fastq (about 0.7 MB) is larger than a pipe buffer,
    # so grepq is still writing when head closes the pipe.
    for args in "" "-R" "-F" "--write-gzip" "--write-zstd"; do
        run bash -c "'$GREPQ' $args '${EXAMPLES_DIR}/16S-no-iupac.txt' '${EXAMPLES_DIR}/small.fastq' inverted 2>stderr.txt | head -c 10 >/dev/null; exit \${PIPESTATUS[0]}"
        [ "$status" -eq 0 ]
        [ ! -s stderr.txt ]
    done
}

# --- Deterministic output -----------------------------------------------------

# Run a command several times and require identical output every time.
assert_repeatable() {
    local first i out
    first=$("$@")
    for i in 1 2 3 4 5; do
        out=$("$@")
        if [ "$out" != "$first" ]; then
            echo "output differed between runs of: $*"
            diff <(echo "$first") <(echo "$out") | head -20
            return 1
        fi
    done
}

@test "determinism-1: tune and summarise text output is identical across runs" {
    assert_repeatable "$GREPQ" "${EXAMPLES_DIR}/16S-no-iupac.txt" reads.fq summarise -c
    assert_repeatable "$GREPQ" "${EXAMPLES_DIR}/16S-no-iupac.txt" reads.fq tune -n 2000 -c
}

@test "determinism-2: tied variants in matches.json are chosen deterministically" {
    for args in "--variants 1" "--variants 3" "--all"; do
        # shellcheck disable=SC2086
        assert_repeatable bash -c "'$GREPQ' --read-gzip '${EXAMPLES_DIR}/16S-no-iupac.json' reads.fq.gz summarise -c --names --json-matches $args >/dev/null && cat matches.json"
        # shellcheck disable=SC2086
        assert_repeatable bash -c "'$GREPQ' --read-gzip '${EXAMPLES_DIR}/16S-no-iupac.json' reads.fq.gz tune -n 2000 -c --names --json-matches $args >/dev/null && cat matches.json"
    done
}

@test "determinism-3: TNF and CTNF in the SQLite database are identical across runs" {
    command -v sqlite3 >/dev/null || skip "sqlite3 not installed"
    dump_db() {
        rm -f fastq_*.db
        "$GREPQ" --writeSQL -N 2 "${EXAMPLES_DIR}/16S-iupac.json" reads.fq >/dev/null
        # Row order follows thread completion, so compare the rows sorted.
        sqlite3 fastq_*.db "SELECT header, TNF, CTNF FROM fastq_data;" | sort
    }
    assert_repeatable dump_db
}

@test "determinism-4: --include-ties keeps every variant tied at the cut-off" {
    variant_counts() {
        "$GREPQ" --read-gzip "${EXAMPLES_DIR}/16S-no-iupac.json" reads.fq.gz summarise -c --names --json-matches "$@" >/dev/null &&
            python3 -I -c 'import json; r = json.load(open("matches.json"))["regexSet"]["regex"]; print(json.dumps({x["regexName"]: [v["count"] for v in x["variants"]] for x in r}))'
    }
    plain=$(variant_counts --variants 2)
    ties=$(variant_counts --variants 2 --include-ties)
    all=$(variant_counts --all)
    python3 -I - "$plain" "$ties" "$all" <<'END_PYTHON'
import json, sys
plain, ties, everything = (json.loads(a) for a in sys.argv[1:])
extra = 0
for name, counts in everything.items():
    n = len(plain[name])
    assert ties[name][:n] == plain[name], name  # ties only ever add variants
    expected = [c for c in counts if c >= plain[name][-1]] if n else []
    assert ties[name] == expected, (name, ties[name], expected)
    extra += len(ties[name]) - n
assert extra > 0, "fixture has no ties at the cut-off"
END_PYTHON
    run "$GREPQ" p.txt reads.fq.gz summarise --all --include-ties
    [ "$status" -eq 2 ]
}

# --- Threads ------------------------------------------------------------------

@test "threads-1: invalid --threads values are rejected" {
    for t in 0 1025 abc; do
        run "$GREPQ" --threads "$t" p.txt reads.fq
        expect_error 2 "invalid value"
    done
}

@test "threads-2: results are the same for any number of threads" {
    expected=$("$GREPQ" -c "${EXAMPLES_DIR}/16S-no-iupac.txt" reads.fq)
    for t in 1 2 3 8; do
        [ "$("$GREPQ" -c -t "$t" "${EXAMPLES_DIR}/16S-no-iupac.txt" reads.fq)" = "$expected" ]
        [ "$("$GREPQ" -c -t "$t" "${EXAMPLES_DIR}/16S-no-iupac.txt" reads.fq inverted)" = "$("$GREPQ" -c "${EXAMPLES_DIR}/16S-no-iupac.txt" reads.fq inverted)" ]
        # The same set of records is matched, whatever the order.
        [ "$("$GREPQ" -R -t "$t" "${EXAMPLES_DIR}/16S-no-iupac.txt" reads.fq | paste - - - - | sort | cksum)" = \
          "$("$GREPQ" -R -t 1 "${EXAMPLES_DIR}/16S-no-iupac.txt" reads.fq | paste - - - - | sort | cksum)" ]
    done
}

# Fail if record IDs (numbered in file order, e.g. @SRX22685872.17) are out of order.
assert_input_order() {
    awk 'NR % 4 == 1 { split($1, a, "."); if (NR > 1 && a[2] + 0 < prev) { print "out of order: " $1; bad = 1 } prev = a[2] + 0 } END { exit bad }'
}

@test "threads-3: with one thread, matched records are written in input order" {
    "$GREPQ" -R -t 1 "${EXAMPLES_DIR}/16S-no-iupac.txt" "${EXAMPLES_DIR}/small.fastq" inverted | assert_input_order
}

@test "threads-4: with one thread, input order is kept for a large file" {
    # SRX26365298.fastq.gz is not in the repository (it is gitignored), so this
    # test only runs where the file has been added to the examples directory.
    [ -f "${EXAMPLES_DIR}/SRX26365298.fastq.gz" ] || skip "SRX26365298.fastq.gz not present"
    "$GREPQ" -R -t 1 --read-gzip "${EXAMPLES_DIR}/16S-no-iupac.txt" "${EXAMPLES_DIR}/SRX26365298.fastq.gz" | assert_input_order
}

# --- Bucket files ---------------------------------------------------------------

@test "bucket-1: existing bucket files are not overwritten without --overwrite" {
    printf 'keep me\n' >Primer-contig-03.fastq
    run "$GREPQ" -R --bucket "${EXAMPLES_DIR}/16S-iupac.json" reads.fq
    expect_error 1 "bucket file already exists: Primer-contig-03.fastq" "--overwrite"
    [ "$(cat Primer-contig-03.fastq)" = "keep me" ]
    "$GREPQ" -R --bucket --overwrite "${EXAMPLES_DIR}/16S-iupac.json" reads.fq
    [ "$(head -c 1 Primer-contig-03.fastq)" = "@" ]
}

@test "bucket-2: bucket files are only created for patterns that match" {
    # ACGT[X] can never match (reads contain no X).
    printf 'ACGTACGT\nACGT[X]\n' >two.txt
    "$GREPQ" -R --bucket two.txt reads.fq
    [ -s ACGTACGT.fastq ]
    [ ! -e 'ACGT[X].fastq' ]
}

@test "bucket-3: --overwrite requires --bucket" {
    run "$GREPQ" --overwrite p.txt reads.fq
    expect_error 2 "--bucket"
}

# --- Standard input -------------------------------------------------------------

@test "stdin-1: '-' reads the FASTQ file from standard input" {
    expected=$("$GREPQ" -R "${EXAMPLES_DIR}/16S-no-iupac.txt" reads.fq)
    [ "$("$GREPQ" -R "${EXAMPLES_DIR}/16S-no-iupac.txt" - <reads.fq)" = "$expected" ]
    [ "$("$GREPQ" -R --read-gzip "${EXAMPLES_DIR}/16S-no-iupac.txt" - <reads.fq.gz)" = "$expected" ]
    [ "$("$GREPQ" -R --read-zstd "${EXAMPLES_DIR}/16S-no-iupac.txt" - <reads.fq.zst)" = "$expected" ]
    [ "$(cat reads.fq | "$GREPQ" -c "${EXAMPLES_DIR}/16S-no-iupac.txt" - inverted)" = "$("$GREPQ" -c "${EXAMPLES_DIR}/16S-no-iupac.txt" reads.fq inverted)" ]
    [ "$("$GREPQ" "${EXAMPLES_DIR}/16S-no-iupac.txt" - summarise -c <reads.fq)" = "$("$GREPQ" "${EXAMPLES_DIR}/16S-no-iupac.txt" reads.fq summarise -c)" ]
}

@test "stdin-2: standard input is checked for compression and FASTA" {
    run bash -c "'$GREPQ' -c p.txt - < reads.fq.gz"
    expect_error 1 "standard input appears to be gzip-compressed" "--read-gzip"
    run bash -c "'$GREPQ' -c --read-gzip p.txt - < reads.fq"
    expect_error 1 "is not gzip-compressed"
    run bash -c "printf '>s\nACGT\n' | '$GREPQ' -c p.txt -"
    expect_error 1 "standard input looks like a FASTA file"
    run bash -c "'$GREPQ' -c p.txt - < /dev/null"
    [ "$status" -eq 0 ] && [ "$output" = "0" ]
}

@test "stdin-3: the patterns file cannot be read from standard input" {
    run "$GREPQ" - reads.fq
    expect_error 1 "patterns file cannot be read from standard input"
}

# --- Reverse complement ---------------------------------------------------------

@test "revcomp-1: --reverse-complement also matches the reverse strand" {
    printf 'GGGCCCAA\n' >fwd.txt
    printf '@r1\nTTGGGCCC\n+\nIIIIIIII\n@r2\nGGGCCCAA\n+\nIIIIIIII\n@r3\nAAAAAAAA\n+\nIIIIIIII\n' >rc.fq
    [ "$("$GREPQ" -c fwd.txt rc.fq)" = "1" ]
    [ "$("$GREPQ" -c --reverse-complement fwd.txt rc.fq)" = "2" ]
    [ "$("$GREPQ" -c --reverse-complement fwd.txt rc.fq inverted)" = "1" ]
    [ "$("$GREPQ" --reverse-complement fwd.txt rc.fq summarise -c)" = "GGGCCCAA: 2" ]
}

@test "revcomp-2: the 16S patterns already list reverse complements, so counts are unchanged" {
    [ "$("$GREPQ" -c --reverse-complement "${EXAMPLES_DIR}/16S-no-iupac.txt" reads.fq)" = "$("$GREPQ" -c "${EXAMPLES_DIR}/16S-no-iupac.txt" reads.fq)" ]
}

@test "revcomp-3: variants found on the reverse strand are reported in the pattern's orientation" {
    printf '{"regexSet": {"regexSetName": "x", "regex": [{"regexName": "p", "regexString": "GGGCCCAA", "variants": [{"variantName": "v1", "variantString": "GGGCCCAA"}]}]}}' >rc.json
    printf '@r1\nTTGGGCCC\n+\nIIIIIIII\n' >rc.fq
    "$GREPQ" --reverse-complement rc.json rc.fq summarise -c --names --json-matches --all >/dev/null
    python3 -I -c 'import json; v = json.load(open("matches.json"))["regexSet"]["regex"][0]["variants"]; assert v == [{"count": 1, "variant": "GGGCCCAA", "variantName": "v1"}], v'
}

@test "revcomp-4: SQLite match details record the strand" {
    command -v sqlite3 >/dev/null || skip "sqlite3 not installed"
    printf 'GGGCCCAA\n' >fwd.txt
    printf '@r1\nTTGGGCCC\n+\nIIIIIIII\n' >rc.fq
    "$GREPQ" --writeSQL --reverse-complement fwd.txt rc.fq >/dev/null
    [[ "$(sqlite3 fastq_*.db 'SELECT variants FROM fastq_data;')" == *'"strand":"-"'* ]]
}

@test "revcomp-5: patterns that cannot be reverse-complemented are reported" {
    printf 'GG(CC)+\n' >bad.txt
    run "$GREPQ" --reverse-complement bad.txt reads.fq
    expect_error 1 "unsupported '(' in pattern 'GG(CC)+'" "IUPAC codes and [...] character"
}



@test "revcomp-6: --reverse-complement works for IUPAC and standard patterns, in JSON and text files" {
    # The 16S pattern files list each primer and its reverse complement ("...R").
    # Searching only the forward primers with --reverse-complement must match the
    # same records as searching all the patterns without it.
    python3 -I - "${EXAMPLES_DIR}" <<'END_PYTHON'
import json, sys
examples = sys.argv[1]
for src, stem in [("16S-iupac.json", "iupac"), ("16S-no-iupac.json", "std")]:
    d = json.load(open(f"{examples}/{src}"))
    full = d["regexSet"]["regex"]
    fwd = [x for x in full if not x["regexName"].endswith("R")]
    d["regexSet"]["regex"] = fwd
    json.dump(d, open(f"{stem}-fwd.json", "w"))
    open(f"{stem}-fwd.txt", "w").write("".join(x["regexString"] + "\n" for x in fwd))
    open(f"{stem}-full.txt", "w").write("".join(x["regexString"] + "\n" for x in full))
END_PYTHON
    records() { "$GREPQ" -R "$@" | paste - - - - | sort | cksum; }
    for stem in iupac std; do
        for ext in json txt; do
            [ "$(records --reverse-complement "${stem}-fwd.${ext}" reads.fq)" = "$(records "${stem}-full.txt" reads.fq)" ]
            [ "$("$GREPQ" -c --reverse-complement "${stem}-fwd.${ext}" reads.fq inverted)" = "$("$GREPQ" -c "${stem}-full.txt" reads.fq inverted)" ]
        done
    done
}

@test "revcomp-7: IUPAC codes inside character classes are expanded, on both strands" {
    # Rewrite the IUPAC primers with each ambiguity code in its own class, e.g.
    # RAATWGRCGGGG -> [R]AAT[W]G[R]CGGGG, which takes the regex (class) path.
    python3 -I - "${EXAMPLES_DIR}" <<'END_PYTHON'
import json, sys
d = json.load(open(f"{sys.argv[1]}/16S-iupac.json"))["regexSet"]["regex"]
cls = lambda p: "".join(c if c in "ACGT" else f"[{c}]" for c in p)
open("class-full.txt", "w").write("".join(cls(x["regexString"]) + "\n" for x in d))
open("class-fwd.txt", "w").write("".join(cls(x["regexString"]) + "\n" for x in d if not x["regexName"].endswith("R")))
END_PYTHON
    grep -q '\[R\]' class-full.txt
    records() { "$GREPQ" -R "$@" | paste - - - - | sort | cksum; }
    expected=$(records "${EXAMPLES_DIR}/16S-iupac.json" reads.fq)
    [ "$(records class-full.txt reads.fq)" = "$expected" ]
    [ "$(records --reverse-complement class-fwd.txt reads.fq)" = "$expected" ]
}

