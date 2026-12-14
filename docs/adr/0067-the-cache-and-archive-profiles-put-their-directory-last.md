# ADR-0067: The cache and archive profiles put their directory last

- **Status**: Accepted
- **Date**: 2026-12-13

## Context

Version 2 of the cache and archive profiles (docs/formats.md §3, §8) puts the directory
right after the header, the header holding the count of entries, and places every part by
its block from the start of the file. `cache::Writer::create` and `archive::Writer::create`
therefore take the count before the first entry, and `finish` seeks back over the
directory's zeros to fill it. A producer that learns how many entries it writes only as it
writes them cannot stream them, nor write to a pipe, which cannot seek. Issue 37 asked for
a version with the directory last; B-031 had named it among what frames in one file would
need. Issue 36, a smaller archive codec, would raise the archive profile's version too, but
stays held until `ruzstd` compresses above its fastest level (ROADMAP.md §4).

## Decision

The owner decided, on 2026-12-13, as proposed:

- **Version 3 of both profiles puts the directory last.** The header, without a count of
  entries; then each entry, as version 2 places it, from block 1; then the directory, one
  block an entry; then a last block holding the count of entries, `u32`, the rest zero. The
  directory starts the count's blocks before the last block, so the last block names no
  offset: one would only repeat what the count gives, a reader refusing it when it
  disagreed. The same entries still give the same bytes, every part following the one
  before with no gap; a reader reads the last block first. The archive's header keeps its
  codec and its leaves a chunk.
- **The archive profile is raised to 3 now, and again when issue 36 lands**, since issue 36
  is held: raising it once for both would hold this change for a codec not yet chosen.
- **Version 2 is still read, and written on request by `to_bytes` and `write`**, which are
  given every entry at once, the version chosen in `WriteOptions` (TESTING.md V6,
  ADR-0038). A writer taking entries one by one writes version 3 alone and refuses
  version 2: it would have to write every byte twice, entries first and then the file again
  behind a directory placed first.
- **Entries are written to any `std::io::Write` by a `StreamWriter`**, of the cache and of
  the archive, writing each part once and in order with no seek, and giving back the writer
  at `finish`. `Writer` keeps writing to a path through a hidden file renamed over it, its
  `create` taking no count. `CacheError::EntryCount` goes, as nothing states a count.
- **Hermite data stays at version 3.** Its set is the same bytes in a cache file of either
  version; a reader takes it from both.
- The changes are breaks, recorded under CHANGELOG.md's `### Breaking` for 3.0.0. Version 3
  of each profile gains test vectors (docs/formats.md §7), its readers are fuzzed, and a
  write to a pipe is tested.

## Consequences

A writer needs to know nothing of the entries to come, and a reader of a file at a path
reads its last block before its directory. A file cut short is refused as before, not
recovered: nothing names where an entry ends but the directory, which comes last. Readers
carry version 2's layout beside version 3's until the release after the next version. The
document's reader, `scripts/audit/formats.py`, reads both versions as docs/formats.md
states them, so that the committed files of each are held to the document; it no longer
requires a grid's layout version to equal its file's, since a cache file of version 3
holds frozen buffers of layout version 2. The test
`a_writer_short_of_its_count_or_dropped_leaves_the_old_file` goes with the count it held
a writer to (TESTING.md T2); what else it held, a writer dropped unfinished leaving the
old file, `a_writer_refuses_version_2_and_one_dropped_leaves_the_old_file` holds.

## Amendment: an archive's version is told

- **Date**: 2026-12-14

`CacheFile::version` gave 3 for every archive read, the version of the cache file it is
read into, and `Listing` gave none, so that no user could tell an archive of version 2 from
one of version 3, nor whether an older reader takes it. T14's survey before 3.0.0 found it.
The owner decided, on 2026-12-14, as proposed for P16:

- `CacheFile::version` gives the version of the file read: a cache file's, or an archive's
  for a `CacheFile` that `archive::read` or `archive::from_bytes` made. The cache file in
  memory is still checked as version 3.
- `Listing::version` gives the listed archive's.
- The first is a break, recorded under CHANGELOG.md's `### Breaking` for 3.0.0.

## Amendment: the version read is a `Version`

- **Date**: 2026-12-14

`CacheFile::version` and `Listing::version` gave the version read as a `u32`, while a
writer is told the version to write as `cache::Version` or `archive::Version`: a reader
writing a file back at the version it read (ADR-0038) went through a number the types do
not check. The two profiles' versions are raised apart, the archive's again with issue 36,
so one type cannot hold both. The review before 3.0.0 found it. The owner decided, on
2026-12-14, that the version read is given as the writer's type; as proposed:

- `CacheFile::version` gives an `Option<cache::Version>`: the cache file's, and none for
  the cache file an archive is read into.
- `CacheFile::archive_version`, with the feature `archive`, gives an
  `Option<archive::Version>`: the archive's a `CacheFile` was read from, by
  `archive::read` or `archive::from_bytes`, and none for a cache file read as one; of the
  two, exactly one is given. `Listing::version` gives the listed archive's. This replaces
  the first point of the amendment above.
- `cache::Version::number` and `archive::Version::number` give the number docs/formats.md
  writes, for a reader showing it.
- A frozen grid's version, `FrozenGrid::version` and `GridView::version`, stays a `u32`:
  no writer chooses it, so nothing is written back by it.
- A break, recorded under CHANGELOG.md's `### Breaking` for 3.0.0.
