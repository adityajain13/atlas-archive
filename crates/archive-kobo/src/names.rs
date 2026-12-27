//! File names on the Kobo. The card may be FAT32 or exFAT, so names avoid the characters
//! and the reserved words that Windows and those file systems refuse.

/// Longest name before the extension, in characters.
const MAX_STEM_CHARS: usize = 120;
pub const EXTENSION: &str = ".kepub.epub";
/// Characters Windows and FAT do not allow in a file name.
const BAD_CHARS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// The name for a book, without a number: `Author - Title`, cleaned and cut to 120 characters.
pub fn stem_for(author: &str, title: &str) -> String {
    let author = author.trim();
    let title = title.trim();
    let raw = if author.is_empty() {
        title.to_string()
    } else {
        format!("{author} - {title}")
    };
    let clean: String = raw
        .chars()
        .map(|c| {
            if BAD_CHARS.contains(&c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cut: String = clean.chars().take(MAX_STEM_CHARS).collect();
    // A trailing dot or space is not allowed. A leading dot would hide the file.
    let mut stem = cut.trim_matches([' ', '.']).to_string();
    if stem.is_empty() {
        stem = "Untitled".to_string();
    }
    if RESERVED.contains(&stem.to_ascii_uppercase().as_str()) {
        stem = format!("_{stem}");
    }
    stem
}

/// The full file name for a stem. Number 1 is the plain name. Later numbers, from a
/// clash, are `Stem (2).kepub.epub` and so on. The stem is cut so the whole part before
/// the extension stays within 120 characters.
pub fn numbered(stem: &str, n: u32) -> String {
    if n <= 1 {
        return format!("{stem}{EXTENSION}");
    }
    let suffix = format!(" ({n})");
    let room = MAX_STEM_CHARS.saturating_sub(suffix.chars().count());
    let cut: String = stem.chars().take(room).collect();
    let cut = cut.trim_end_matches([' ', '.']);
    format!("{cut}{suffix}{EXTENSION}")
}

/// The first name for a book that `free` accepts. `free` gets a name and says whether it
/// is unused, compared case-insensitively by the caller.
pub fn choose(author: &str, title: &str, free: impl Fn(&str) -> bool) -> String {
    let stem = stem_for(author, title);
    let mut n = 1;
    loop {
        let candidate = numbered(&stem, n);
        if free(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_characters_become_underscores() {
        assert_eq!(
            stem_for("A<u>", "Why? Who/What|When*"),
            "A_u_ - Why_ Who_What_When_"
        );
    }

    #[test]
    fn trailing_dots_and_spaces_go() {
        assert_eq!(stem_for("Someone.", "Title... "), "Someone. - Title");
        assert_eq!(stem_for("", " ... "), "Untitled");
    }

    #[test]
    fn long_names_are_cut_to_120_characters() {
        let stem = stem_for("Author", &"x".repeat(300));
        assert_eq!(stem.chars().count(), 120);
        // The number counts toward the 120, so the part before the extension stays within it.
        let second = numbered(&stem, 2);
        assert_eq!(second.trim_end_matches(EXTENSION).chars().count(), 120);
        assert!(second.ends_with(" (2).kepub.epub"));
    }

    #[test]
    fn reserved_names_get_a_prefix() {
        assert_eq!(stem_for("", "con"), "_con");
        assert_eq!(stem_for("", "Console"), "Console");
    }

    #[test]
    fn clashes_get_a_number_and_the_first_free_one_is_used() {
        let taken = ["a - b.kepub.epub", "a - b (2).kepub.epub"];
        let name = choose("a", "b", |c| {
            !taken.iter().any(|t| t.eq_ignore_ascii_case(c))
        });
        assert_eq!(name, "a - b (3).kepub.epub");
    }
}
