# Coding

> **Phase: implementation.** What code must satisfy. What to decide first is in
> [PLANNING.md](PLANNING.md); what to run afterwards is in [TESTING.md](TESTING.md).

"Production code" is everything under `crates/*/src/` outside `#[cfg(test)]`.
An exception is written as Rule 19 says, and only where a rule allows one.
The crates, modules and directories the rules name are listed once, in
[`scripts/audit/project.py`](scripts/audit/project.py).

## 1. Rules

| Rule | Requirement | Enforced by |
| :--- | :--- | :--- |
| **1** | A function is at most 50 lines. Exception: by `#[expect]` | clippy `too_many_lines` |
| **2** | No `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, `assert!`, `assert_eq!` or `assert_ne!` in production code. Use `?` and typed errors; state an invariant with `debug_assert!`. Exception, for the lints: by `#[expect]`, with a reason that states the invariant; an assert has none | clippy, with every feature, and `scripts/audit/source.py` for the asserts; the reason's content, **nothing** |
| **3** | No indexing or slicing (`a[i]`, `&a[i..j]`) in a module that parses untrusted bytes (a file, a mesh), listed in `UNTRUSTED_INPUT` by the commit that creates it (ADR-0009). Elsewhere code may index through ids validated when they were made. Such a module is also fuzzed (TESTING.md T6) | clippy `indexing_slicing`, in the audit, with every feature; that a parsing module is listed, **nothing** |
| **4** | No `unsafe` in a workspace member, and so no `static mut`, except in the one file `UNSAFE_MODULES` lists, brodo's memory mapping, and in a call of its `CacheFile::map` in the files `UNSAFE_CALLERS` lists. How each is written is below (ADR-0008, ADR-0036) | rustc `unsafe_code = "deny"`; clippy `undocumented_unsafe_blocks`, `multiple_unsafe_ops_per_block`; `scripts/audit/source.py` for where; the audit fails a crate that does not inherit the workspace lints |
| **5** | A structural absence is a type, not a sentinel or an `Option` | nothing |
| **6** | No `HashMap` or `HashSet`: their iteration order varies between runs. Use `BTreeMap`, `BTreeSet` or a `Vec` | clippy `disallowed_types` |
| **7** | No wildcard arm (`_ =>`) in a `match` over an enum, so a new variant breaks every decision on it. Exception: an external `#[non_exhaustive]` enum, by `#[expect]` | clippy `wildcard_enum_match_arm` and `match_wildcard_for_single_variants`; that the enum is external, **nothing** |
| **8** | Library crates return typed errors (`thiserror`). No `Result` whose error is a string, owned, borrowed, boxed or copied on write, or a boxed `dyn Error`, and no `anyhow`, except in an application crate (`APPLICATIONS`) | `scripts/audit/source.py --errors`, however the types nest or the lines break (ADR-0002) |
| **9** | No error discarded: no `let _ =` on a `#[must_use]` value, no `filter_map(Result::ok)` | clippy `let_underscore_must_use`; `scripts/audit/source.py --errors`, for `filter_map` and `flat_map` of `Result::ok` by any path or of a closure giving `.ok()` (ADR-0002) |
| **10** | `cargo fmt --all --check` passes; the build and clippy's default lints give no warning (`too_many_arguments` may be excepted), with the default features, with none, and with each feature alone; every public item has a doc comment, and every doc link resolves | the audit: `cargo fmt`, `cargo clippy -D warnings` with rustc `missing_docs` over each of those feature sets, `cargo doc -D warnings` (ADR-0021) |
| **11** | A crate depends only on crates below it in `LAYERS`, in every dependency kind | `scripts/audit/workspace.py` |
| **12** | Pure Rust: no normal or build dependency compiles C or C++ (none pulls `cc`) for any of `TARGETS`, with every feature on. Exception: by ADR, naming the crate that compiles C, and the audit's step changed to let it | `cargo tree`, in the audit, which fails where cargo cannot give the tree |
| **13** | A dependency's licence is on `deny.toml`'s allow-list, which holds permissive licences only (ADR-0005); it has no known advisory and comes from crates.io. The rule is the workspace's: `fuzz/`, never distributed, links libFuzzer, under the permissive NCSA licence | `cargo deny check` |
| **14** | No secret, no personal data, and no path outside the project (absolute or relative) is committed | betterleaks and `scripts/audit/paths.py` ([AUDITING.md](AUDITING.md) §2) |
| **15** | No recursion in production code; walk with an explicit stack (`Vec`). Exception: `// Bounded recursion: <the bound>` among the comments above the `fn`, naming what limits the depth | `scripts/audit/source.py`, from a call graph built on names: it misses recursion through closures, trait objects, and methods called on another receiver or by a path, and reads a body from the line after its signature, as `cargo fmt` (Rule 10) writes it |
| **16** | Every loop that iterates toward a condition (a retry, a convergence, a poll) stops at a maximum count from its configuration, and ending without reaching the condition is a typed result. Exception: a loop that improves a result whose promise, in its home (AGENTS.md), says the loop is bounded and does not include reaching the condition; there the bound is a named constant, the result as it stands at the bound, and the loop's documentation names the promise (ADR-0002) | clippy `infinite_loop` catches a loop with no exit; the bound itself, and the exception's promise, **nothing** |
| **17** | No `as` cast that can truncate, wrap or lose the sign (use `try_from`), and no `==` or `!=` between two floats (comparing with a literal zero is allowed). Exception: by `#[expect]` | clippy `cast_possible_truncation`, `cast_possible_wrap`, `cast_sign_loss`, `float_cmp` |
| **18** | No `dbg!` and no `print!`-family macros. An application crate may print, by a crate-level `#![expect]` | clippy `dbg_macro`, `print_stdout`, `print_stderr`; `scripts/audit/source.py` for where |
| **19** | An exception is `#[expect(lint, reason = "…")]`, never `#[allow]`, so it fails once nothing needs it. It covers only the lints of Rules 1, 2, 4 (`unsafe_code`, in the files Rule 4 names), 7, 10 (`too_many_arguments`), 17 and 18. No `rustflags` in the repository's cargo configuration (`.cargo/`) | clippy `allow_attributes`, `allow_attributes_without_reason`; `scripts/audit/source.py` for the lint list, directly or under `cfg_attr`, in every target and a `src/` file's test module (ADR-0021); `scripts/audit/workspace.py` for `rustflags`, and the audit runs with `RUSTFLAGS` empty |
| **20** | Every dependency is declared once in `[workspace.dependencies]` and inherited with `workspace = true`. A new external dependency is approved by the human before it is added | `scripts/audit/workspace.py`; the approval, **nothing** |
| **21** | Input or an option the project does not support is a typed error that names it, never a silent default | nothing |
| **22** | A public function or method that takes a setting, a value choosing how it works rather than what it works on, takes its settings as one `#[non_exhaustive]` struct made by `new` or `Default` and changed by `with_*` methods, as colino's `Options` and `Limits` are, taken by reference and not `Copy`, so that a setting is added later, one holding memory among them, without a new function or a broken call. A value naming which operation is done, as `Connectivity` names a labelling's, is an argument (ADR-0035) | nothing |
| **23** | A file under `crates/*/src/` is at most 500 lines, every line counted, its comments and blank lines among them, a module's `tests.rs` (TESTING.md T1) as any other, so that it is read whole, by a person or a coding agent, at little cost. A longer one is cut into files by role, its module's directory holding them, its public items re-exported where they were. No exception (ADR-0065) | `scripts/audit/source.py` |

**Rule 4, how `unsafe` is written.**

- The file in `UNSAFE_MODULES` carries `#![expect(unsafe_code, reason = "…")]`, each
  `unsafe` block holds one operation under a `// SAFETY:` comment, and its tests run under
  Miri (TESTING.md T7). It defines `CacheFile::map`, an `unsafe fn`.
- The files in `UNSAFE_CALLERS`, brodo's own test and benchmark of mapping, may call it, as
  `unsafe { CacheFile::map(…) }` under a `// SAFETY:` comment and the file's
  `#![expect(unsafe_code, …)]`, and hold no other `unsafe`.

## 2. Where files go

The directories are listed in ARCHITECTURE.md §3.

| Rule | Requirement | Enforced by |
| :--- | :--- | :--- |
| **L1** | Every workspace member is in `crates/`. `spikes/` and `fuzz/` are never members (ADR-0006) | `scripts/audit/workspace.py` |
| **L2** | Output, and the environments tools build (a Python virtual environment and the like), go under `target/` or `out/`, both git-ignored | `scripts/audit/paths.py`: the directories are listed once, as `OUTPUT_DIRS` in `scripts/audit/project.py`, and each is git-ignored and in `.betterleaks.toml`'s allow-list at the root; the document and path scans read every file git would commit, and the secret scan skips only what `.gitignore` ignores at the root, so a directory of an output's name deeper in the tree is read. That output goes there, **nothing** |
| **L3** | The root holds the documents AGENTS.md lists, the licence files, workspace, git and tool configuration, and the directories ARCHITECTURE.md §3 names. Every entry at the root is named in §3's tree, a new one added there first | `scripts/audit/workspace.py`, over the files git tracks or would add |
| **L4** | A script, a `.py` or `.sh` file or an executable one, lives in `scripts/audit/` (checks), `scripts/hooks/` (git hooks and the agents' guards); a spike's own scripts stay in its directory (PLANNING.md §3) | `scripts/audit/workspace.py`, over the files git tracks or would add |
