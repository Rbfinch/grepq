#!/usr/bin/env python3
"""Check that grepq's documentation is consistent and its examples run.

Usage (from the repository root, after `cargo build --release`):

    python3 test/check_docs.py [path/to/grepq]

Checks that:
  - help.md matches `grepq --help`, and the `tune` and `summarise` options;
  - cookbook.md lists the same examples as `grepq --help`;
  - README.md has balanced code fences and working table-of-contents links;
  - every grepq command in README.md, cookbook.md, `--help` and
    examples/cookbook.sh runs successfully against the example files.

Exits with status 1 if any check fails.
"""
import difflib
import os
import re
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GREPQ = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "target", "release", "grepq"))
ANSI = re.compile(r"\x1b\[[0-9;]*m")
IGNORE = {"-h,", "--help", "Print", "help", "(see", "a", "summary", "with", "'-h')", "-V,", "--version", "version"}
problems = 0


def read(name):
    with open(os.path.join(ROOT, name)) as f:
        return f.read()


def cli(args):
    return ANSI.sub("", subprocess.run([GREPQ] + args, capture_output=True, text=True).stdout)


def words(text):
    return re.sub(r"[*`<>_—]", "", text).split()


def report(name, differences, show=()):
    global problems
    status = "ok" if not differences else f"FAILED ({differences} differences)"
    print(f"{name}: {status}")
    for line in show:
        print("   ", line)
    problems += differences


def compare(name, a, b, ignore_deleted=frozenset()):
    ops = [
        op for op in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes()
        if op[0] != "equal" and not (op[0] == "delete" and set(a[op[1]:op[2]]) <= ignore_deleted)
    ]
    show = [f"{op}: help.md '{' '.join(a[i1:i2])[:80]}' / --help '{' '.join(b[j1:j2])[:80]}'"
            for op, i1, i2, j1, j2 in ops[:5]]
    report(name, len(ops), show)


if not os.access(GREPQ, os.X_OK) or "Overview:" not in cli(["--help"]):
    sys.exit(f"error: {GREPQ} is not a grepq binary (run `cargo build --release` first, or give its path)")

md = read("help.md")

# help.md text (Overview to Citation) vs --help
start = md.index("**Overview:**")
compare("help.md text vs --help", words(md[start: md.index("######", start)]),
        words("Overview:" + cli(["--help"]).split("Overview:", 1)[1]))

# help.md option lists vs --help of grepq, tune and summarise
sections = re.split(r"\n## `", md)
for title, args in [("grepq`", ["--help"]), ("grepq tune`", ["x", "y", "tune", "--help"]),
                    ("grepq summarise`", ["x", "y", "summarise", "--help"])]:
    section = next(s for s in sections if s.startswith(title))
    md_options = section[section.index("###### **Options:**") + len("###### **Options:**"):]
    out = cli(args).split("Options:")[1].split("Overview:")[0]
    compare(f"help.md options vs grepq {' '.join(args[2:3]) or ''}".rstrip(),
            [w for w in words(md_options) if w not in IGNORE],
            [w for w in words(out) if w not in IGNORE], IGNORE)

# cookbook.md examples vs help.md (i.e. --help) examples
example = re.compile(r"^\*\*((?:grepq|xz) .*)\*\*$", re.M)
help_examples = example.findall(md)
cookbook_examples = [e for e in example.findall(read("cookbook.md")) if not e.endswith(" -h") and e != "grepq --help"]
report("cookbook.md examples vs --help", int(help_examples != cookbook_examples),
       [f"{len(help_examples)} in help.md, {len(cookbook_examples)} in cookbook.md"] if help_examples != cookbook_examples else ())

# README.md structure
readme = read("README.md")
fences = len(re.findall(r"^```", readme, re.M))
report("README.md code fences", fences % 2, [f"{fences} fences"] if fences % 2 else ())
anchors = {re.sub(r"[^a-z0-9 -]", "", h.lower()).replace(" ", "-") for h in re.findall(r"^##+ (.+)$", readme, re.M)}
missing = [t for t in re.findall(r"\]\(#([a-z0-9-]+)\)", readme) if t not in anchors]
report("README.md table of contents links", len(missing), missing)

# Documented commands run against the example files
SUBSTITUTIONS = [(r"\./examples/", ""), (r"\bregex\.txt\b", "16S-no-iupac.txt"), (r"\bregex\.json\b", "16S-iupac.json"),
                 (r"\bfile\.fastq\.gz\b", "small-copy.fastq.gz"), (r"\bfile\.fastq\.zst\b", "small-copy.fastq.zst"),
                 (r"\bfile\.fastq\b", "small.fastq")]
lines = re.findall(r"^\s*grepq .*$", readme, re.M)
lines += [e for e in cookbook_examples if e.startswith("grepq ")]
lines += [l for l in cli(["--help"]).splitlines() if l.startswith("    grepq ")]
lines += re.findall(r"^grepq .*$", read("examples/cookbook.sh"), re.M)
commands = set()
for line in lines:
    command = re.sub(r"\s*[>|].*$", "", line.strip())[len("grepq "):].strip()
    for pattern, replacement in SUBSTITUTIONS:
        command = re.sub(pattern, replacement, command)
    if command not in ("-h", "--help") and not command.endswith(" -h"):
        commands.add(command)
needs_large_file = [c for c in commands if "SRX26365298" in c]
if not os.path.exists(os.path.join(ROOT, "examples", "SRX26365298.fastq.gz")):
    commands -= set(needs_large_file)
failures = []
with tempfile.TemporaryDirectory() as work:
    for name in os.listdir(os.path.join(ROOT, "examples")):
        if name != "matches.json":
            os.symlink(os.path.join(ROOT, "examples", name), os.path.join(work, name))
    for command in sorted(commands):
        if "--bucket" in command:  # each bucket example starts from an empty directory
            for name in os.listdir(work):
                if name.startswith("Primer-contig-") and not os.path.islink(os.path.join(work, name)):
                    os.remove(os.path.join(work, name))
        # stdout may be compressed (binary), and only the exit status and stderr matter.
        result = subprocess.run(f"'{GREPQ}' {command}", shell=True, cwd=work, stdout=subprocess.DEVNULL,
                                stderr=subprocess.PIPE, text=True, errors="replace")
        if result.returncode != 0:
            failures.append(f"grepq {command}: {result.stderr.strip().splitlines()[0] if result.stderr.strip() else result.returncode}")
skipped = f", {len(needs_large_file)} skipped (no SRX26365298.fastq.gz)" if not os.path.exists(
    os.path.join(ROOT, "examples", "SRX26365298.fastq.gz")) else ""
print(f"documented commands run ({len(commands)}{skipped}): {'ok' if not failures else 'FAILED'}")
for failure in failures:
    print("   ", failure)
problems += len(failures)

sys.exit(1 if problems else 0)
