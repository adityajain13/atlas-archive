//! The person's own shelves, and the series of books. A shelf is only a name: it is there as long
//! as a book stands on it.

use crate::error::{Error, Result};
use crate::source;
use crate::stamp;
use crate::store;
use crate::types::{SeriesPart, Site};
use crate::Library;
use rusqlite::{params, Transaction};

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn shelf_name(name: &str) -> Result<String> {
    let name = source::tidy_title(name);
    if name.is_empty() {
        return Err(Error::Invalid("A shelf needs a name.".into()));
    }
    Ok(name)
}

fn put(tx: &Transaction<'_>, id: i64, shelves: &[String], at: i64) -> Result<()> {
    tx.execute(
        "UPDATE fics SET shelves = ?2 WHERE id = ?1",
        params![id, serde_json::to_string(shelves)?],
    )?;
    stamp::set(tx, id, "shelves", at)
}

impl Library {
    /// Puts books on a shelf, or takes them off it. A shelf that is there already keeps the
    /// spelling it has.
    pub fn shelve(&self, ids: &[i64], shelf: &str, on: bool) -> Result<()> {
        let mut name = shelf_name(shelf)?;
        let mut conn = self.conn();
        let rows = store::all_fics(&conn)?;
        if let Some(known) = rows
            .iter()
            .flat_map(|r| &r.shelves)
            .find(|s| same(s, &name))
        {
            name = known.clone();
        }
        let tx = conn.transaction()?;
        let at = stamp::next(&tx)?;
        for row in rows.iter().filter(|r| ids.contains(&r.id)) {
            let has = row.shelves.iter().any(|s| same(s, &name));
            if has == on {
                continue;
            }
            let mut shelves = row.shelves.clone();
            if on {
                shelves.push(name.clone());
                shelves.sort_by_key(|s| s.to_lowercase());
            } else {
                shelves.retain(|s| !same(s, &name));
            }
            put(&tx, row.id, &shelves, at)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Gives a shelf another name; one that is taken joins the two. `None` takes the shelf away,
    /// and its books stay in the library.
    pub fn rename_shelf(&self, from: &str, to: Option<&str>) -> Result<()> {
        let to = to.map(shelf_name).transpose()?;
        let mut conn = self.conn();
        let rows = store::all_fics(&conn)?;
        let tx = conn.transaction()?;
        let at = stamp::next(&tx)?;
        for row in rows
            .iter()
            .filter(|r| r.shelves.iter().any(|s| same(s, from)))
        {
            let mut shelves = row.shelves.clone();
            shelves.retain(|s| !same(s, from) && !to.as_ref().is_some_and(|t| same(s, t)));
            shelves.extend(to.clone());
            shelves.sort_by_key(|s| s.to_lowercase());
            put(&tx, row.id, &shelves, at)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Tells the books of AO3 works which series they are part of, as a page of AO3 has it. A
    /// series the person set by hand stays.
    pub fn series_found(&self, found: &[(String, SeriesPart)]) -> Result<bool> {
        let mut conn = self.conn();
        let rows = store::all_fics(&conn)?;
        let tx = conn.transaction()?;
        let mut changed = false;
        for row in rows.iter().filter(|r| r.site == Site::Ao3) {
            let mut series = row.series.clone();
            for (_, part) in found
                .iter()
                .filter(|(n, _)| Some(n) == row.site_number.as_ref())
            {
                match series.iter_mut().find(|s| s.number == part.number) {
                    Some(s) => *s = part.clone(),
                    None => series.push(part.clone()),
                }
            }
            if series == row.series || store::edited_fields(&tx, row.id)?.contains("series") {
                continue;
            }
            tx.execute(
                "UPDATE fics SET series = ?2 WHERE id = ?1",
                params![row.id, serde_json::to_string(&series)?],
            )?;
            changed = true;
        }
        tx.commit()?;
        Ok(changed)
    }
}
