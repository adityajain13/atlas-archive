# Word lists

Used by `typos.rs`. Each file is a sorted list, one entry per line. The first three are compressed with zlib.

- `known.txt.z`: words that are never called a mistake. From the public-domain word list in the npm package `word-list`, and from the frequency data of `wordfreq` (Robyn Speer, CC BY-SA 4.0).
- `common.txt.z`: everyday words. From `wordfreq` (CC BY-SA 4.0).
- `misspelt.txt.z`: a misspelling and its one correction. From the dictionary of `codespell`, which builds on Wikipedia's list of common misspellings (CC BY-SA 3.0). Entries that are real words, or how a person may speak, are left out.
- `canadian.txt`: an American spelling and the Canadian one, as plain text. Made for this app, and under its licence. Words that are only sometimes spelt another way (check, story, license) are left out.

The first three lists stay under the licences named above.
