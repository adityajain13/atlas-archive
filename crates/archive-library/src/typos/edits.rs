//! The person's own edits: a line, a word everywhere, or a text taken out.

use super::*;

/// The longest reader sentence sent to the edit, in code points.
pub(super) const SENTENCE_MAX: usize = 600;

/// How far a reader edit may grow a line, in code points.
pub(super) const GROW_MAX: usize = 300;

pub(super) fn cps(text: &str) -> usize {
    text.chars().count()
}

/// Trims and collapses whitespace in a line the person typed. Control characters are not
/// allowed, and a line cannot be empty.
pub(super) fn tidy_line(text: &str) -> Result<String> {
    if text.chars().any(|c| c.is_control() && !c.is_whitespace()) {
        return Err(Error::Invalid(
            "A line cannot hold control characters.".into(),
        ));
    }
    let out = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() {
        return Err(Error::Invalid("The line cannot be empty.".into()));
    }
    Ok(out)
}

/// The sentence around a place in a block, and the word at the place. A sentence that is
/// very long is cut to a window of `SENTENCE_MAX` around the word.
pub(super) fn sentence_around(block: &str, at: usize) -> EditSentence {
    let chars: Vec<char> = block.chars().collect();
    let len = chars.len();
    let p = at.min(len);

    // Word at the place: the place itself, or the character before it at a word's end.
    let is_word = |c: char| c.is_alphanumeric() || c == '\'' || c == '\u{2019}';
    let anchor = if p < len && is_word(chars[p]) {
        Some(p)
    } else if p > 0 && is_word(chars[p - 1]) {
        Some(p - 1)
    } else {
        None
    };
    let (w0, w1) = match anchor {
        Some(a) => {
            let mut s = a;
            while s > 0 && is_word(chars[s - 1]) {
                s -= 1;
            }
            let mut e = a;
            while e < len && is_word(chars[e]) {
                e += 1;
            }
            (s, e)
        }
        None => (p, p),
    };
    // Punctuation such as a trailing apostrophe is not part of the word.
    let mut ws = w0;
    let mut we = w1;
    while ws < we && !chars[ws].is_alphanumeric() {
        ws += 1;
    }
    while we > ws && !chars[we - 1].is_alphanumeric() {
        we -= 1;
    }
    let word: String = chars[ws..we].iter().collect();

    // A sentence ends at . ! ? or an ellipsis, then any closing quotes, then a space.
    let closing = |c: char| matches!(c, '"' | '\'' | '\u{201d}' | '\u{2019}' | '\u{bb}' | ')');
    let mut ends: Vec<usize> = Vec::new();
    for i in 0..len {
        if matches!(chars[i], '.' | '!' | '?' | '\u{2026}') {
            let mut j = i + 1;
            while j < len && closing(chars[j]) {
                j += 1;
            }
            if j == len || chars[j].is_whitespace() {
                ends.push(j);
            }
        }
    }
    let start = ends
        .iter()
        .copied()
        .filter(|e| *e <= ws)
        .max()
        .map(|e| {
            let mut s = e;
            while s < len && chars[s].is_whitespace() {
                s += 1;
            }
            s
        })
        .unwrap_or(0);
    let end = ends
        .iter()
        .copied()
        .find(|e| *e >= we.max(p))
        .unwrap_or(len);

    // Too long even as one sentence: keep a window around the word.
    let mut lo = start;
    let mut hi = end;
    if hi - lo > SENTENCE_MAX {
        lo = start.max(ws.saturating_sub(SENTENCE_MAX / 2));
        hi = end.min(lo + SENTENCE_MAX);
        lo = start.max(hi.saturating_sub(SENTENCE_MAX));
    }
    let sentence: String = chars[lo..hi].iter().collect();
    EditSentence {
        sentence,
        word,
        word_start: ws.saturating_sub(lo),
    }
}

/// The selected text, a line for each block, and which of the same texts in the chapter it is.
/// Counted the way the core finds it: by the characters that are not spaces.
pub(super) fn selected(blocks: &[String], span: TextSpan) -> Option<(String, usize)> {
    let (b0, b1) = (
        usize::try_from(span.block).ok()?,
        usize::try_from(span.end_block).ok()?,
    );
    let (c0, c1) = (span.char.max(0) as usize, span.end_char.max(0) as usize);
    if b1 >= blocks.len() || (b0, c0) >= (b1, c1) {
        return None;
    }
    let part = |b: usize, from: usize, to: usize| -> String {
        blocks[b]
            .chars()
            .take(to)
            .skip(from)
            .collect::<String>()
            .trim()
            .to_string()
    };
    let lines: Vec<String> = (b0..=b1)
        .map(|b| {
            let from = if b == b0 { c0 } else { 0 };
            part(b, from, if b == b1 { c1 } else { usize::MAX })
        })
        .filter(|l| !l.is_empty())
        .collect();
    let text = lines.join("\n");
    let mut head: Vec<char> = blocks[..b0].iter().flat_map(|b| marks_of(b)).collect();
    head.extend(marks_of(&part(b0, 0, c0)));
    let all: Vec<char> = blocks.iter().flat_map(|b| marks_of(b)).collect();
    let nth = starts_of(&all, &marks_of(&text))
        .iter()
        .position(|&s| s == head.len())
        .unwrap_or(0);
    Some((text, nth))
}

/// Which occurrence of `sentence` in a chapter is the one at `at` in block `block`. Occurrences
/// are counted the way the core counts them: in order through the chapter's blocks.
pub(super) fn occurrence_at(
    blocks: &[String],
    block: usize,
    at: usize,
    sentence: &str,
) -> Option<usize> {
    let before: usize = blocks[..block]
        .iter()
        .map(|b| b.matches(sentence).count())
        .sum();
    let text = &blocks[block];
    let span = cps(sentence);
    let found: Vec<usize> = text
        .match_indices(sentence)
        .map(|(byte, _)| cps(&text[..byte]))
        .collect();
    // The occurrence that holds the place, or else the nearest one.
    let (k, _) = found.iter().enumerate().min_by_key(|(_, s)| {
        if at >= **s && at <= **s + span {
            0
        } else {
            at.abs_diff(**s)
        }
    })?;
    Some(before + k)
}

/// The offered change, from one sentence to its edited form: the one run of 1 to 3 words
/// that differs, when it is a real word change and not only punctuation or case.
pub(super) fn offer_for(old: &str, new: &str) -> Option<(String, String)> {
    let a: Vec<&str> = old.split_whitespace().collect();
    let b: Vec<&str> = new.split_whitespace().collect();
    let mut pre = 0;
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < a.len() - pre && suf < b.len() - pre && a[a.len() - 1 - suf] == b[b.len() - 1 - suf]
    {
        suf += 1;
    }
    let run_a = &a[pre..a.len() - suf];
    let run_b = &b[pre..b.len() - suf];
    if run_a.is_empty() || run_b.is_empty() || run_a.len() > 3 || run_b.len() > 3 {
        return None;
    }
    let outer = |run: &[&str]| {
        run.join(" ")
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_string()
    };
    let (wa, wb) = (outer(run_a), outer(run_b));
    if wa.is_empty() || wb.is_empty() || wa == wb {
        return None;
    }
    // Only a case change of a short word is not worth offering.
    if wa.to_lowercase() == wb.to_lowercase() && cps(&wa) <= 2 {
        return None;
    }
    Some((wa, wb))
}

/// Replaces a sentence's text in a stored reader edit, or the row to put back after a failure.
/// The same change with less and less of the line around it, widest first.
pub(super) fn narrowing(old: &str, new: &str) -> Vec<(String, String)> {
    let a: Vec<&str> = old.split(' ').collect();
    let b: Vec<&str> = new.split(' ').collect();
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let mut out: Vec<(String, String)> = Vec::new();
    for keep in (1..=head.max(tail).max(1)).rev() {
        let from = head.saturating_sub(keep);
        let left = tail.saturating_sub(keep);
        let pair = (
            a[from..a.len() - left].join(" "),
            b[from..b.len() - left].join(" "),
        );
        if out.last() != Some(&pair) {
            out.push(pair);
        }
    }
    out
}

impl Library {
    /// The sentence around a place in the reader's text of a book, and the word there.
    /// Block numbers and chapters are the reader's own.
    pub fn edit_sentence_at(
        &self,
        fic_id: i64,
        chapter: i64,
        block: i64,
        char_at: i64,
    ) -> Result<EditSentence> {
        self.with_book(fic_id, |book| {
            if chapter < 0 || chapter as usize >= book.chapter_count() {
                return Err(Error::Invalid("That place is not in this book.".into()));
            }
            let blocks = book.blocks(chapter as usize)?;
            let text = blocks
                .get(block.max(0) as usize)
                .filter(|_| block >= 0)
                .ok_or_else(|| Error::Invalid("That place is not in this book.".into()))?;
            Ok(sentence_around(text, char_at.max(0) as usize))
        })
    }

    /// Saves the reader's change to one sentence. A change to a sentence an earlier change
    /// made is folded into that change. Returns whether anything changed, and offers the
    /// same change everywhere when it is a word change.
    pub fn edit_save(
        &self,
        fic_id: i64,
        chapter: i64,
        block: i64,
        char_at: i64,
        sentence_old: String,
        sentence_new: String,
    ) -> Result<EditSaved> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        if sentence_old.is_empty() {
            return Err(Error::Invalid("That line could not be found.".into()));
        }
        let new = tidy_line(&sentence_new)?;
        if cps(&new) > cps(&sentence_old) + GROW_MAX {
            return Err(Error::Invalid(
                "Only small edits: a line can grow by up to 300 characters at a time.".into(),
            ));
        }
        if new == sentence_old {
            return Ok(EditSaved {
                changed: false,
                offer: None,
            });
        }
        // Where the sentence is, counted the way the clean copy counts it.
        let paths = {
            let conn = self.conn();
            store::report(&conn, fic_id)?
                .map(|s| s.chapter_paths)
                .unwrap_or_default()
        };
        let (spine, nth) = self.with_book(fic_id, |book| {
            if chapter < 0 || chapter as usize >= book.chapter_count() {
                return Err(Error::Invalid("That place is not in this book.".into()));
            }
            let c = chapter as usize;
            let blocks = book.blocks(c)?;
            if block < 0 || block as usize >= blocks.len() {
                return Err(Error::Invalid("That place is not in this book.".into()));
            }
            let nth = occurrence_at(
                &blocks,
                block as usize,
                char_at.max(0) as usize,
                &sentence_old,
            )
            .ok_or_else(|| Error::Invalid("That line has changed. Open it again.".into()))?;
            Ok((book.spine_index(c, &paths), nth))
        })?;

        let (target, undo, removed_now) = {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let folded = store::edits_of(&tx, fic_id)?.into_iter().find(|e| {
                !e.removed && !e.everywhere && e.chapter == spine as i64 && e.new == sentence_old
            });
            let at = stamp::next(&tx)?;
            let out = match folded {
                Some(e) => {
                    let removed = new == e.old;
                    tx.execute(
                        "UPDATE text_edits SET new = ?2, removed = ?3, at = ?4 WHERE id = ?1",
                        params![e.id, new, removed as i64, at],
                    )?;
                    (e.id.clone(), Undo::Restore(e), removed)
                }
                None => {
                    let id = stamp::random_hex()?;
                    tx.execute(
                        "INSERT INTO text_edits (id, fic_id, everywhere, chapter, nth, old, new, made_at, at, removed)
                         VALUES (?1, ?2, 0, ?3, ?4, ?5, ?6, ?7, ?7, 0)",
                        params![id, fic_id, spine as i64, nth as i64, sentence_old, new, at],
                    )?;
                    (id.clone(), Undo::Delete(id), false)
                }
            };
            tx.commit()?;
            out
        };

        self.rebuild_locked(fic_id, None)?;
        if !removed_now {
            let places = {
                let conn = self.conn();
                store::report(&conn, fic_id)?
                    .and_then(|s| s.edit_places.get(&target).copied())
                    .unwrap_or(0)
            };
            if places == 0 {
                self.put_back_edit(fic_id, undo)?;
                return Err(Error::Invalid("That line could not be changed.".into()));
            }
        }

        let offer = match offer_for(&sentence_old, &new) {
            Some((old_words, new_words)) => {
                let clean = fs::read(self.layout.clean(fic_id))?;
                let places = ctypo::count_everywhere(&clean, &old_words)?;
                (places > 0).then_some(EditOffer {
                    old: old_words,
                    new: new_words,
                    places,
                })
            }
            None => None,
        };
        Ok(EditSaved {
            changed: true,
            offer,
        })
    }

    /// Deletes a text the person selected in the reader: a part of a line, or paragraphs of one
    /// chapter. It is kept as one of the reader's edits, with nothing in its place, and
    /// [`Library::edit_remove`] brings the text back. Returns the id of the edit.
    pub fn edit_cut(&self, fic_id: i64, span: TextSpan) -> Result<String> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let away = || Error::Invalid("That place is not in this book.".into());
        let paths = {
            let conn = self.conn();
            store::report(&conn, fic_id)?
                .map(|s| s.chapter_paths)
                .unwrap_or_default()
        };
        let (spine, path, old, nth) = self.with_book(fic_id, |book| {
            let c = usize::try_from(span.chapter).map_err(|_| away())?;
            if c >= book.chapter_count() {
                return Err(away());
            }
            let (old, nth) = selected(&book.blocks(c)?, span).ok_or_else(away)?;
            Ok((book.spine_index(c, &paths), book.path(c), old, nth))
        })?;
        if marks_of(&old).is_empty() {
            return Err(Error::Invalid("There is no text to delete there.".into()));
        }
        // What is around it is read before it goes.
        let context =
            cut_place(&fs::read(self.layout.clean(fic_id))?, &path, &old, nth)?.map(|at| {
                serde_json::json!({
                    "chapter": spine,
                    "start": at.start,
                    "end": at.end,
                    "chapter_length": at.source.len(),
                    "text": old,
                    "html": &at.source[at.start..at.end],
                    "before": lines_before(&at.source, at.start),
                    "after": lines_after(&at.source, at.end),
                })
                .to_string()
            });
        let id = stamp::random_hex()?;
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let at = stamp::next(&tx)?;
            tx.execute(
                "INSERT INTO text_edits (id, fic_id, everywhere, chapter, nth, old, new, made_at, at, removed, context)
                 VALUES (?1, ?2, 0, ?3, ?4, ?5, '', ?6, ?6, 0, ?7)",
                params![id, fic_id, spine as i64, nth as i64, old, at, context],
            )?;
            tx.commit()?;
        }
        self.rebuild_locked(fic_id, None)?;
        let places = {
            let conn = self.conn();
            store::report(&conn, fic_id)?
                .and_then(|s| s.edit_places.get(&id).copied())
                .unwrap_or(0)
        };
        if places == 0 {
            self.put_back_edit(fic_id, Undo::Delete(id))?;
            return Err(Error::Invalid("That text could not be deleted.".into()));
        }
        Ok(id)
    }

    /// The person's own words in place of a fix. `line` is what stands in the clean copy around
    /// the fix now, and `text` what it should say. The fix is answered the way it stands and the
    /// change becomes one of the reader's edits, already kept. Returns the id of that edit.
    pub fn fix_edit(&self, fic_id: i64, key: &str, line: &str, text: &str) -> Result<String> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let new = tidy_line(text)?;
        let line = tidy_line(line)?;
        if new == line {
            return Err(Error::Invalid("Nothing would change.".into()));
        }
        if cps(&new) > cps(&line) + GROW_MAX {
            return Err(Error::Invalid(
                "Only small edits: a line can grow by up to 300 characters at a time.".into(),
            ));
        }
        let (chapter, path, fixed) = {
            let conn = self.conn();
            let stored = store::report(&conn, fic_id)?.ok_or(Error::NoFic(fic_id))?;
            let fix = stored
                .typos
                .iter()
                .find(|f| f.key == key)
                .ok_or_else(|| Error::NoItem(key.to_string()))?;
            // The clean copy has a cover page in front, so its chapter is known by its path.
            let path = stored.chapter_paths.get(fix.chapter).cloned();
            (
                fix.chapter,
                path.unwrap_or_default(),
                fix.state == FixState::Fixed,
            )
        };
        let clean = fs::read(self.layout.clean(fic_id))?;
        // Another fix or a spelling can have changed a word nearby, so the widest line that is
        // there just once is used.
        let mut found = None;
        for (old, new) in narrowing(&line, &new) {
            if ctypo::count_line(&clean, &path, &old)? == 1 {
                found = Some((old, new));
                break;
            }
        }
        let Some((old, new)) = found else {
            return Err(Error::Invalid(
                "That line has changed. Hold the word in the story to edit it there.".into(),
            ));
        };
        let id = stamp::random_hex()?;
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let batch: i64 = tx.query_row(
                "SELECT COALESCE(MAX(batch), 0) + 1 FROM answers WHERE batch > 0",
                [],
                |r| r.get(0),
            )?;
            let when = now_iso();
            let at = stamp::next(&tx)?;
            tx.execute(
                "INSERT INTO text_edits (id, fic_id, everywhere, chapter, nth, old, new, made_at, at, removed)
                 VALUES (?1, ?2, 0, ?3, 0, ?4, ?5, ?6, ?6, 0)",
                params![id, fic_id, chapter as i64, old, new, at],
            )?;
            let own = format!("{EDIT_PREFIX}{id}");
            let stands = if fixed { "cut" } else { "keep" };
            for (k, word) in [(key, stands), (own.as_str(), "cut")] {
                tx.execute(
                    "INSERT INTO answers (fic_id, key, decision, at, batch, at_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![fic_id, k, word, when, batch, at],
                )?;
            }
            tx.commit()?;
        }
        self.rebuild_locked(fic_id, None)?;
        let places = {
            let conn = self.conn();
            store::report(&conn, fic_id)?
                .and_then(|s| s.edit_places.get(&id).copied())
                .unwrap_or(0)
        };
        if places == 0 {
            {
                let conn = self.conn();
                conn.execute(
                    "DELETE FROM answers WHERE batch = (SELECT MAX(batch) FROM answers WHERE batch > 0) AND fic_id = ?1",
                    params![fic_id],
                )?;
            }
            self.put_back_edit(fic_id, Undo::Delete(id))?;
            return Err(Error::Invalid("That line could not be changed.".into()));
        }
        Ok(id)
    }

    /// Takes back a reader edit that could not change anything, then rebuilds the book.
    pub(super) fn put_back_edit(&self, fic_id: i64, undo: Undo) -> Result<()> {
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            match undo {
                Undo::Delete(id) => {
                    tx.execute("DELETE FROM text_edits WHERE id = ?1", params![id])?;
                }
                Undo::Restore(e) => {
                    tx.execute(
                        "UPDATE text_edits SET new = ?2, removed = ?3, at = ?4 WHERE id = ?1",
                        params![e.id, e.new, e.removed as i64, e.at],
                    )?;
                }
            }
            tx.commit()?;
        }
        self.rebuild_locked(fic_id, None)
    }

    /// Changes one word everywhere in the book, as a new reader edit. Returns how many places changed.
    pub fn edit_everywhere(&self, fic_id: i64, old: String, new: String) -> Result<usize> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let old = tidy_line(&old)?;
        let new = tidy_line(&new)?;
        if old.split_whitespace().count() > 3 || new.split_whitespace().count() > 3 {
            return Err(Error::Invalid(
                "Only a word or a few words can change everywhere.".into(),
            ));
        }
        if old == new {
            return Err(Error::Invalid("Nothing would change.".into()));
        }
        let id = {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let id = stamp::random_hex()?;
            let at = stamp::next(&tx)?;
            tx.execute(
                "INSERT INTO text_edits (id, fic_id, everywhere, chapter, nth, old, new, made_at, at, removed)
                 VALUES (?1, ?2, 1, 0, 0, ?3, ?4, ?5, ?5, 0)",
                params![id, fic_id, old, new, at],
            )?;
            tx.commit()?;
            id
        };
        self.rebuild_locked(fic_id, None)?;
        let conn = self.conn();
        Ok(store::report(&conn, fic_id)?
            .and_then(|s| s.edit_places.get(&id).copied())
            .unwrap_or(0))
    }

    /// Removes one of the reader's edits. The removal is kept, so it reaches the other devices.
    pub fn edit_remove(&self, fic_id: i64, id: &str) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let known: Option<i64> = tx
                .query_row(
                    "SELECT removed FROM text_edits WHERE id = ?1 AND fic_id = ?2",
                    params![id, fic_id],
                    |r| r.get(0),
                )
                .optional()?;
            match known {
                None => {
                    return Err(Error::Invalid("That change is not in this book.".into()));
                }
                Some(1) => return Ok(()),
                Some(_) => {}
            }
            let at = stamp::next(&tx)?;
            tx.execute(
                "UPDATE text_edits SET removed = 1, at = ?2 WHERE id = ?1",
                params![id, at],
            )?;
            tx.commit()?;
        }
        self.rebuild_locked(fic_id, None)
    }
}
