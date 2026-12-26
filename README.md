# Atlas Archive: note remover

Atlas Archive finds author's notes, disclaimers, review requests and similar
non-story text at the start and end of fanfic chapters, and cuts them out of an
EPUB. Everything else in the book is left byte-identical. Every decision is saved
in a JSON report, so any cut can be restored, and borderline text goes to a
review list instead of being cut.

## Layout

- `crates/archive-core`: the library. It reads and writes EPUB bytes and does no
  other I/O. It uses only pure Rust dependencies.
- `crates/archive-cli`: the `atlas-archive` command.

## Run it

```sh
cargo build --release

# Clean one book. Writes BOOK.clean.epub next to it. Never overwrites the input.
target/release/atlas-archive clean BOOK.epub --report BOOK.report.json

# Print the cuts and review items of a report in plain words.
target/release/atlas-archive show BOOK.report.json

# Clean every EPUB under a folder, keeping the folder layout.
target/release/atlas-archive batch LIBRARY_DIR CLEAN_DIR

# Score the classifier against a folder of labelled corpus files.
target/release/atlas-archive check crates/archive-cli/tests/corpus
```

Saved answers are a JSON object that maps an item's key to `"cut"` or `"keep"`.
Pass them with `--answers`. Keys come from the report.

## Test

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
```

The tests build their EPUBs in code from invented text.
