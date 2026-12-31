//! Merges one fic's state from the other side into this library.

use super::*;

/// Whether the other side's value wins. Newer stamp wins; equal stamps go to the larger
/// value by bytes. Two zero stamps never merge: the value then follows the original.
pub(super) fn stamped_wins(local: &Stamped, remote: &Stamped) -> bool {
    if remote.at == 0 && local.at == 0 {
        return false;
    }
    if remote.at != local.at {
        return remote.at > local.at;
    }
    remote.value > local.value
}

/// Whether the other side's version of a reader change wins. The newer stamp wins; on a tie
/// a removal wins, then the larger new text, so both sides agree.
pub(super) fn edit_wins(remote: &EditState, local: Option<&EditState>) -> bool {
    let Some(l) = local else {
        return true;
    };
    if remote.at != l.at {
        return remote.at > l.at;
    }
    if remote.removed != l.removed {
        return remote.removed;
    }
    remote.new > l.new
}

/// Ties between two spots with the same stamp go to the larger place, so both sides agree.
pub(super) fn spot_order(s: &SpotState) -> (i64, i64, i64, &str) {
    (s.chapter, s.block, s.ch, s.text.as_str())
}

impl Library {
    pub(super) fn merge_fic(
        &self,
        matched: Option<i64>,
        rf: &FicState,
        from_name: &str,
        fandom_info: &[FandomState],
        report: &mut ApplyReport,
    ) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let Some(id) = matched else {
            if rf.removed {
                // Removed before the other side ever had it: not brought over.
                return Ok(());
            }
            let Some((id, prepared)) = self.create_from(rf)? else {
                report.skipped += 1;
                return Ok(());
            };
            let mut quiet = false;
            let built = self.state_of(id).and_then(|local| {
                self.merge_live(id, &local, rf, fandom_info)?;
                quiet = self.merge_reader(id, &local, rf, from_name, true)?;
                // With no answers the book just read is already the finished one.
                let ready = rf.answers.is_empty().then_some(prepared);
                self.rebuild_locked(id, ready)
            });
            if let Err(e) = built {
                // Leave no half-made book behind; the original file stays.
                let conn = self.conn();
                let _ = conn.execute("DELETE FROM fics WHERE id = ?1", params![id]);
                return Err(e);
            }
            report.added += 1;
            if quiet {
                report.quiet += 1;
            }
            return Ok(());
        };
        if id < 0 {
            // Deleted for good here. The other device keeps or removes its own copy.
            return Ok(());
        }
        let local = self.state_of(id)?;
        if rf.removed {
            if local.removed {
                if self.clear_ask(id)? {
                    report.asks_cleared += 1;
                }
            } else if !self.is_kept(&local.uid, &rf.uid, rf.removed_at)? {
                let conn = self.conn();
                conn.execute(
                    "INSERT OR REPLACE INTO asks (fic_id, from_name, removed_at) VALUES (?1, ?2, ?3)",
                    params![id, from_name, rf.removed_at],
                )?;
                report.asks_added += 1;
            } else if self.clear_ask(id)? {
                report.asks_cleared += 1;
            }
            return Ok(());
        }
        if self.clear_ask(id)? {
            report.asks_cleared += 1;
        }
        if local.removed {
            return Ok(());
        }
        if self.merge_reader(id, &local, rf, from_name, false)? {
            report.quiet += 1;
        }
        if self.merge_live(id, &local, rf, fandom_info)? {
            self.rebuild_locked(id, None)?;
            report.changed += 1;
        }
        Ok(())
    }

    /// Makes a book from a received original. Its fields come from the merge that follows.
    pub(super) fn create_from(&self, rf: &FicState) -> Result<Option<(i64, build::Prepared)>> {
        let path = self.layout.original(&rf.current);
        if !path.exists() {
            return Ok(None);
        }
        let bytes = fs::read(&path)?;
        let prepared = match build::prepare(&bytes, &Options::default(), &Answers::default()) {
            Ok(p) => p,
            Err(_) => return Ok(None),
        };
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let id = insert_book(&tx, &prepared, &rf.current, &rf.added_at, &rf.uid)?;
        if rf.current_at > 0 {
            stamp::set(&tx, id, "original", rf.current_at)?;
        }
        tx.commit()?;
        Ok(Some((id, prepared)))
    }

    /// Merges the reading spot, bookmarks and checks of one live book. The newest spot
    /// wins, the newest version of each bookmark wins, and a removal is kept. The checks
    /// merge quietly too. Returns whether anything changed. Nothing is rebuilt for this.
    /// `fresh` is true for a book made from `rf`'s own original just now.
    pub(super) fn merge_reader(
        &self,
        id: i64,
        local: &FicState,
        rf: &FicState,
        from_name: &str,
        fresh: bool,
    ) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut changed = false;
        let mut spot_arrived_at = 0;

        if let Some(rs) = &rf.spot {
            let wins = match &local.spot {
                None => true,
                Some(ls) => rs.at > ls.at || (rs.at == ls.at && spot_order(rs) > spot_order(ls)),
            };
            if wins && local.spot.as_ref() != Some(rs) {
                tx.execute(
                    "INSERT OR REPLACE INTO spots (fic_id, chapter, block, char, text, progress, at, device) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![id, rs.chapter, rs.block, rs.ch, rs.text, rs.progress, rs.at, from_name],
                )?;
                spot_arrived_at = rs.at;
                changed = true;
            }
        }

        for rb in &rf.bookmarks {
            let local_bm = local.bookmarks.iter().find(|b| b.id == rb.id);
            let wins = match local_bm {
                None => true,
                Some(lb) => rb.at > lb.at || (rb.at == lb.at && rb.removed && !lb.removed),
            };
            if !wins {
                continue;
            }
            tx.execute(
                "INSERT OR REPLACE INTO bookmarks (id, fic_id, chapter, block, char, text, note, created_at, at, removed) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    rb.id,
                    id,
                    rb.chapter,
                    rb.block,
                    rb.ch,
                    rb.text,
                    rb.note,
                    rb.created_at,
                    rb.at,
                    rb.removed as i64
                ],
            )?;
            changed = true;
        }

        // Checks. The side that looked last says what it found. New chapters travel with
        // the original they were added to. A spot saved after they arrived means they were seen.
        if rf.checked_at > local.checked_at {
            tx.execute(
                "INSERT INTO checks (fic_id, checked_at, gone) VALUES (?1, ?2, ?3)
                 ON CONFLICT(fic_id) DO UPDATE SET checked_at = excluded.checked_at, gone = excluded.gone",
                params![id, rf.checked_at, rf.gone as i64],
            )?;
            changed = true;
        }
        let (mut new_chapters, mut last_added) = (local.new_chapters, local.last_added_at);
        if fresh || original_wins(local, rf) {
            new_chapters = rf.new_chapters;
            last_added = rf.last_added_at;
        }
        if spot_arrived_at > 0 && spot_arrived_at > last_added {
            new_chapters = 0;
        }
        if new_chapters != local.new_chapters || last_added != local.last_added_at {
            tx.execute(
                "INSERT INTO checks (fic_id, new_chapters, last_added_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(fic_id) DO UPDATE SET new_chapters = excluded.new_chapters,
                    last_added_at = excluded.last_added_at",
                params![id, new_chapters, last_added],
            )?;
            changed = true;
        }

        tx.commit()?;
        Ok(changed)
    }

    /// Merges one live book with its remote twin. Returns whether anything changed.
    /// The rebuild is the caller's job.
    pub(super) fn merge_live(
        &self,
        id: i64,
        local: &FicState,
        rf: &FicState,
        fandom_info: &[FandomState],
    ) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut changed = false;

        if original_wins(local, rf) {
            if !self.layout.original(&rf.current).exists() {
                return Err(Error::Invalid(
                    "A book's original has not arrived yet.".into(),
                ));
            }
            let has_row: i64 = tx.query_row(
                "SELECT COUNT(*) FROM originals WHERE fic_id = ?1 AND sha256 = ?2",
                params![id, rf.current],
                |r| r.get(0),
            )?;
            if has_row == 0 {
                tx.execute(
                    "INSERT INTO originals (fic_id, sha256, added_at, current) VALUES (?1, ?2, ?3, 0)",
                    params![id, rf.current, now_iso()],
                )?;
            }
            tx.execute(
                "UPDATE originals SET current = 0 WHERE fic_id = ?1",
                params![id],
            )?;
            tx.execute(
                "UPDATE originals SET current = 1 WHERE fic_id = ?1 AND sha256 = ?2",
                params![id, rf.current],
            )?;
            if rf.current_at > 0 {
                stamp::set(&tx, id, "original", rf.current_at)?;
            } else {
                stamp::clear(&tx, id, "original")?;
            }
            changed = true;
        }

        let edit_fields = ["title", "author", "pairing", "summary", "fic_status"];
        let pairs: [(&str, &Stamped, &Stamped); 6] = [
            ("title", &local.title, &rf.title),
            ("author", &local.author, &rf.author),
            ("pairing", &local.pairing, &rf.pairing),
            ("summary", &local.summary, &rf.summary),
            ("fic_status", &local.fic_status, &rf.fic_status),
            ("reading_status", &local.reading_status, &rf.reading_status),
        ];
        for (field, l, r) in pairs {
            if !stamped_wins(l, r) {
                continue;
            }
            let value = r.value.trim().to_string();
            match field {
                "title" | "author" if value.is_empty() => continue,
                "fic_status" if FicStatus::parse(&value).is_none() => continue,
                "reading_status" if ReadingStatus::parse(&value).is_none() => continue,
                _ => {}
            }
            let stored: Option<String> = if value.is_empty() {
                None
            } else {
                Some(value.clone())
            };
            match field {
                "title" => tx.execute(
                    "UPDATE fics SET title = ?2 WHERE id = ?1",
                    params![id, value],
                )?,
                "author" => tx.execute(
                    "UPDATE fics SET author = ?2 WHERE id = ?1",
                    params![id, value],
                )?,
                "pairing" => tx.execute(
                    "UPDATE fics SET pairing = ?2 WHERE id = ?1",
                    params![id, stored],
                )?,
                "summary" => tx.execute(
                    "UPDATE fics SET summary = ?2 WHERE id = ?1",
                    params![id, stored],
                )?,
                "fic_status" => tx.execute(
                    "UPDATE fics SET fic_status = ?2 WHERE id = ?1",
                    params![id, value],
                )?,
                _ => tx.execute(
                    "UPDATE fics SET reading_status = ?2 WHERE id = ?1",
                    params![id, value],
                )?,
            };
            if r.at > 0 {
                stamp::set(&tx, id, field, r.at)?;
                if edit_fields.contains(&field) {
                    tx.execute(
                        "INSERT OR IGNORE INTO edits (fic_id, field) VALUES (?1, ?2)",
                        params![id, field],
                    )?;
                }
            } else {
                stamp::clear(&tx, id, field)?;
            }
            changed = true;
        }

        for (field, l, r) in [
            ("shelves", &local.shelves, &rf.shelves),
            ("series", &local.series, &rf.series),
        ] {
            // Only a list as this version writes it is taken.
            let fine = if field == "shelves" {
                serde_json::from_str::<Vec<String>>(&r.value).is_ok()
            } else {
                serde_json::from_str::<Vec<SeriesPart>>(&r.value).is_ok()
            };
            if !fine || !stamped_wins(l, r) {
                continue;
            }
            tx.execute(
                &format!("UPDATE fics SET {field} = ?2 WHERE id = ?1"),
                params![id, r.value],
            )?;
            if r.at > 0 {
                stamp::set(&tx, id, field, r.at)?;
                if field == "series" {
                    tx.execute(
                        "INSERT OR IGNORE INTO edits (fic_id, field) VALUES (?1, 'series')",
                        params![id],
                    )?;
                }
            }
            changed = true;
        }

        if stamped_wins(&local.source, &rf.source) {
            if let Some((site, url)) = rf.source.value.split_once('|') {
                let url = Some(url).filter(|u| crate::source::parse_source_url(u).is_some());
                store::set_source(&tx, id, Site::parse(site), url)?;
                tx.execute(
                    "INSERT OR IGNORE INTO edits (fic_id, field) VALUES (?1, 'source')",
                    params![id],
                )?;
                stamp::set(&tx, id, "source", rf.source.at)?;
                changed = true;
            }
        }

        let same_names = local.fandoms.at == rf.fandoms.at
            && fandom_names(&local.fandoms)
                .iter()
                .map(|n| n.to_lowercase())
                .eq(fandom_names(&rf.fandoms).iter().map(|n| n.to_lowercase()));
        if stamped_wins(&local.fandoms, &rf.fandoms) && !same_names {
            let names = fandom_names(&rf.fandoms);
            if !names.is_empty() {
                tx.execute("DELETE FROM fic_fandoms WHERE fic_id = ?1", params![id])?;
                for (pos, name) in names.iter().enumerate() {
                    let fid = ensure_fandom(
                        &tx,
                        name,
                        fandom_info
                            .iter()
                            .find(|f| f.name.eq_ignore_ascii_case(name)),
                    )?;
                    tx.execute(
                        "INSERT OR IGNORE INTO fic_fandoms (fic_id, fandom_id, position) VALUES (?1, ?2, ?3)",
                        params![id, fid, pos as i64],
                    )?;
                }
                tx.execute(
                    "INSERT OR IGNORE INTO edits (fic_id, field) VALUES (?1, 'fandoms')",
                    params![id],
                )?;
                stamp::set(&tx, id, "fandoms", rf.fandoms.at)?;
                changed = true;
            }
        }

        for (key, ra) in &rf.answers {
            if !matches!(ra.decision.as_str(), "cut" | "keep" | "none") {
                continue;
            }
            let (ld, lat) = local
                .answers
                .get(key)
                .map(|a| (a.decision.as_str(), a.at))
                .unwrap_or(("", 0));
            let wins = ra.at > lat || (ra.at == lat && ra.decision.as_str() > ld);
            if wins && (ra.decision != ld || ra.at != lat) {
                tx.execute(
                    "INSERT INTO answers (fic_id, key, decision, at, batch, at_ms) VALUES (?1, ?2, ?3, ?4, 0, ?5)",
                    params![id, key, ra.decision, iso_time(ra.at / 1000), ra.at],
                )?;
                changed = true;
            }
        }

        // The reader's changes. A newer version of a change replaces the local one; the
        // text is rebuilt by the caller when anything here changed.
        for re in &rf.edits {
            let local_edit = local.edits.iter().find(|e| e.id == re.id);
            if !edit_wins(re, local_edit) {
                continue;
            }
            tx.execute(
                "INSERT OR REPLACE INTO text_edits (id, fic_id, everywhere, chapter, nth, old, new, made_at, at, removed)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    re.id,
                    id,
                    re.everywhere as i64,
                    re.chapter,
                    re.nth,
                    re.old,
                    re.new,
                    re.made_at,
                    re.at,
                    re.removed as i64
                ],
            )?;
            changed = true;
        }

        if rf.uid < local.uid {
            tx.execute(
                "UPDATE fics SET uid = ?2 WHERE id = ?1",
                params![id, rf.uid],
            )?;
            tx.execute(
                "UPDATE kept_removals SET fic_uid = ?2 WHERE fic_uid = ?1",
                params![local.uid, rf.uid],
            )?;
        }

        tx.commit()?;
        Ok(changed)
    }
}
