# Fanfiction Archive

A Windows library app for fanfic EPUBs. It cleans each fic as it is added, keeps
the original file untouched, draws a matching cover, and puts anything unsure on a
review list. Paste an AO3 or FF.net link and the app opens the page in its own window,
reads it at a person's pace, and makes the EPUB. The phone also downloads one voice, the
first time a fic is read aloud. It goes online for nothing else.

The cleaner finds author's notes, disclaimers, review requests and similar
non-story text at the start and end of fanfic chapters, and cuts them out of an
EPUB. Everything else in the book is left byte-identical. Every decision is saved
in a JSON report, so any cut can be restored, and borderline text goes to a
review list instead of being cut.

## Firefox extension

`apps/firefox` puts a small button by each fic on AO3 and FF.net that sends it to the app on the same PC, and marks the ones already in the library. It talks to the app through Firefox's native messaging, so nothing listens on the network.

## Reading

The built-in reader is the same on Windows and Android: scroll or pages, four themes, bundled fonts or your own, contents, bookmarks and search. The spot and the bookmarks sync between the phone and the PC. On the phone a fic can be read aloud, also with the screen off and from the buttons of a car. The voice runs on the phone itself: Piper's Alba, made from a recording by the University of Edinburgh (CC BY 4.0), through sherpa-onnx.

The library stands on shelves by reading status, by fandom, or your own. A link to an AO3 series brings in its parts, which stay together in order. One search goes through the text of every fic.

## Backup

Choose a folder on the PC, and once a week the whole library goes there as one file. The newest four are kept, and the app can go back to any of them.

On Windows it can also read your AO3 bookmarks and FF.net favourites: you sign in on the site's own page, the app reads the list one page at a time, and you choose which fics to add. It never sees or keeps your password.

## New chapters, old PDFs and a Kobo

Ongoing fics are checked once a day and new chapters are added by themselves. Changes to chapters you already have are never taken without asking. A PDF from an old fic site is swapped for a fresh copy through the link inside it, or turned into a fic when the story is gone. A Kobo plugged into the PC gets every fic, and keeps up to date.

## Sync on the same Wi-Fi

The PC and the phone can keep the same books. While the PC app runs with a paired phone,
it listens on TCP port 47855 and answers discovery on UDP port 47856. It accepts only
private-network and loopback addresses. A new phone is paired only after its 6 digit
code has been typed in. Pairing and later syncs use SPAKE2 and an encrypted Noise
channel, and the keys stay in the app's data folder. Nothing leaves the local network.

## Layout

- `crates/archive-core`: the library. It reads and writes EPUB bytes and does no
  other I/O. It uses only pure Rust dependencies.
- `crates/archive-cli`: the `atlas-archive` command.
- `crates/archive-fetch`: links, reading a fic's page, and building an EPUB from it.
- `crates/archive-library`: the library folder, database, covers and imports.
- `apps/desktop`: the app (Tauri and React). `npm ci`, then `npx tauri dev`.
  `npm run dev` alone shows the screens in a browser with made-up fics.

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

Made by [Aditya Jain](https://github.com/adityajain13).
