"""The project's own settings for the audit: the one file to edit when the crates change.

A crate is named by its package name, and its directory under `crates/` has the same name.
Changing this file is changing a rule (AGENTS.md, "Changing the rules").
"""

# CODING.md Rule 11. A crate may depend only on crates earlier in this list.
LAYERS = [
    "brodo",
    "colino",
    "pentola",
    "mestolo",
]

# Application crates: they may print (Rule 18) and use `anyhow` or `String` errors (Rule 8).
APPLICATIONS = ["mestolo"]

# Modules that parse untrusted bytes (a file, a mesh), as directories or files under
# `crates/<crate>/src/`. Indexing and slicing are banned in them (Rule 3), and their crate
# is fuzzed (TESTING.md T6). A module is listed in the commit that creates it (ADR-0009).
UNTRUSTED_INPUT = [
    "crates/brodo/src/archive.rs",
    "crates/brodo/src/archive",
    "crates/brodo/src/quantise.rs",
    "crates/brodo/src/cache.rs",
    "crates/brodo/src/cache",
    "crates/brodo/src/hermite.rs",
    "crates/brodo/src/hermite",
    "crates/brodo/src/levels.rs",
    "crates/brodo/src/levels",
    "crates/brodo/src/view.rs",
    "crates/brodo/src/view",
    "crates/brodo/src/vdb_read.rs",
    "crates/brodo/src/vdb_read",
    "crates/colino/src/any.rs",
    "crates/colino/src/obj.rs",
    "crates/colino/src/stl.rs",
    "crates/colino/src/threemf.rs",
    "crates/colino/src/threemf",
]

# The fuzz targets that read each of them (TESTING.md T6), a module's file and its directory
# by one name: a module listed above names here a target for each way in which it reads.
FUZZ_TARGETS = {
    "crates/brodo/src/archive": ["archive"],
    "crates/brodo/src/quantise": ["archive"],
    "crates/brodo/src/cache": ["cache_file"],
    "crates/brodo/src/hermite": ["hermite", "hermite_levels"],
    "crates/brodo/src/levels": ["levels"],
    "crates/brodo/src/view": ["grid_view"],
    "crates/brodo/src/vdb_read": ["vdb"],
    "crates/colino/src/any": ["any"],
    "crates/colino/src/obj": ["obj"],
    "crates/colino/src/stl": ["stl"],
    "crates/colino/src/threemf": ["threemf"],
}

# The one file allowed to contain `unsafe` (Rule 4, ADR-0008): brodo's memory-mapping
# module, once it exists. At most one entry.
UNSAFE_MODULES = ["crates/brodo/src/mapping.rs"]

# Files outside it that may call `CacheFile::map`, an `unsafe fn` (ADR-0036): there alone,
# `unsafe` may appear, and only as `unsafe { CacheFile::map(`, under the file's
# `#![expect(unsafe_code, …)]` (Rule 4).
UNSAFE_CALLERS = ["crates/brodo/tests/cache_format.rs", "crates/brodo/benches/brodo.rs"]

# The one file that names the directory tests write in (TESTING.md T15, ADR-0048): each test
# writes under its own directory, which this file's `scratch::dir` gives.
TEST_SCRATCH = "crates/brodo/tests/support/scratch.rs"

# Directories for output and the environments tools build (CODING.md L2): git-ignored,
# skipped by the document and path scans and by betterleaks; `paths.py` holds the three
# to this list.
OUTPUT_DIRS = ["target", "out"]

# The files that state or enforce a rule, as paths from the root (AGENTS.md, "Changing the
# rules"): a commit touching one names an ADR it stages (`commit_msg_check.py`), and every
# path AGENTS.md names there is one (`documents.py`). Cargo.toml's lint levels are a rule
# too, read from its diff.
RULE_FILES = (
    r"^(AGENTS|PLANNING|CODING|TESTING|AUDITING)\.md$"
    r"|^(clippy|rustfmt|rust-toolchain|deny)\.toml$|^\.betterleaks\.toml$"
    r"|^scripts/(audit|hooks)/|^\.claude/settings\.json$|^\.agents/hooks\.json$"
    r"|^\.github/workflows/|^\.cargo/mutants\.toml$"
)

# Spikes run before their output was committed (PLANNING.md §3, ADR-0001): their reports'
# figures stand as recorded, held to no output. A spike added later is never listed here.
SPIKES_WITHOUT_OUTPUT = [
    "archive",
    "bench",
    "chunkread",
    "dilate",
    "entryread",
    "farfield",
    "ghost",
    "hermitesparse",
    "merge",
    "mutants",
    "parvar",
    "quantise",
    "rangecode",
    "recheck",
    "region",
    "remap",
    "rootsparse",
    "sah",
    "sign",
    "thawmemory",
    "thin",
    "threads",
    "updrift",
    "value",
    "vdb",
    "vdbclass",
    "vdbmemory",
    "vdbread",
    "vdbvec",
    "vtk"
,
]

# The limits the gate's tests run under, each test binary with its descendants killed past
# either by `rss_guard.py` (TESTING.md §4, ADR-0023): resident memory in MiB and CPU
# seconds, each well above the largest a binary of the gate reached.
TEST_GUARD_MIB = "2048"
TEST_GUARD_CPU_SECONDS = "1800"

# The targets the project is built for (Rule 12). Adding one is a claim that it is.
TARGETS = ["aarch64-apple-darwin", "x86_64-unknown-linux-gnu"]


def crate_of(path: str) -> str:
    """The crate a path under `crates/<crate>/src/` belongs to."""
    return path.split("/")[1]


if __name__ == "__main__":
    import sys

    # `python3 scripts/audit/project.py NAME` prints a setting, a list space-separated, for
    # the shell.
    value = globals()[sys.argv[1]]
    print(value if isinstance(value, str) else " ".join(value))
