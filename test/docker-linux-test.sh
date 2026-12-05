#!/usr/bin/env bash
# Build grepq and run all test suites on Debian, inside a Docker container.
#
# Run from the repository root (the repository is mounted read-only and copied
# into the container, so the host tree is not modified):
#
#   docker run --rm -v "$PWD":/src:ro rust:1-bookworm bash /src/test/docker-linux-test.sh
#
# Add --platform linux/amd64 to test x86-64 on an Apple Silicon Mac (emulated,
# much slower). The large-file tests run if examples/SRX26365298.fastq.gz is
# present. grepq is built as root, but the test suites run as an unprivileged
# user so that file permissions are enforced.
set -euo pipefail

echo "== system: $(. /etc/os-release && echo "$PRETTY_NAME") $(uname -m), $(rustc --version)"
apt-get update -qq
DEBIAN_FRONTEND=noninteractive apt-get install -y -qq \
    build-essential cmake pkg-config libsqlite3-dev libzstd-dev sqlite3 \
    jq python3 git xz-utils zstd hyperfine bats rsync >/dev/null 2>&1
echo "== bats $(bats --version), $(hyperfine --version)"

mkdir -p /work
rsync -a --exclude target --exclude .git /src/ /work/
cd /work

echo "== cargo build --release"
cargo build --release 2>&1 | tail -1
./target/release/grepq -V

echo "== cargo test"
cargo test 2>&1 | grep -E "test result|FAILED|panicked" | head -1

useradd -m tester
chown -R tester /work
run_as_tester() { su tester -c "cd /work && $1"; }

status=0
summarise() {
    local log=$1
    echo "ok: $(grep -c '^ok' "$log") not ok: $(grep -c '^not ok' "$log") skipped: $(grep -c '# skip' "$log")"
    if grep -q '^not ok' "$log"; then
        grep -A10 '^not ok' "$log"
        status=1
    fi
}

echo "== test/run_tests.sh (test-ubuntu.bats + errors.bats)"
run_as_tester "cd test && ./run_tests.sh" > /tmp/run_tests.txt 2>&1 || true
summarise /tmp/run_tests.txt

echo "== test/test.bats (full suite)"
run_as_tester "APP=/work/target/release/grepq bats test/test.bats" > /tmp/test_bats.txt 2>&1 || true
summarise /tmp/test_bats.txt

echo "== done"
exit $status
