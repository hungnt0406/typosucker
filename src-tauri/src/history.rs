//! Local history of checks (SQLite).

use crate::types::{AppError, CheckResult};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HistoryEntry {
    pub id: i64,
    /// RFC 3339, UTC.
    pub created_at: String,
    pub original: String,
    pub detected_language: String,
    pub explanation_languages: Vec<String>,
    pub model: String,
    pub result: CheckResult,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HistorySummary {
    pub id: i64,
    pub created_at: String,
    pub detected_language: String,
    /// First line of the original, at most 80 characters.
    pub first_line: String,
    pub mistake_count: usize,
}

pub struct HistoryStore {
    conn: Mutex<Connection>,
}

fn db_err(e: impl std::fmt::Display) -> AppError {
    AppError::History(e.to_string())
}

const FIRST_LINE_MAX: usize = 80;

impl HistoryStore {
    pub fn open(path: &Path) -> Result<Self, AppError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(db_err)?;
        }
        let conn = Connection::open(path).map_err(db_err)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
                original TEXT NOT NULL,
                detected_language TEXT NOT NULL,
                explanation_languages TEXT NOT NULL,
                model TEXT NOT NULL,
                mistake_count INTEGER NOT NULL,
                result TEXT NOT NULL
            );",
        )
        .map_err(db_err)?;
        Ok(HistoryStore { conn: Mutex::new(conn) })
    }

    pub fn add(&self, original: &str, langs: &[String], model: &str, result: &CheckResult) -> Result<i64, AppError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO history (original, detected_language, explanation_languages, model, mistake_count, result)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            (
                original,
                &result.detected_language,
                serde_json::to_string(langs).map_err(db_err)?,
                model,
                result.mistakes.len() as i64,
                serde_json::to_string(result).map_err(db_err)?,
            ),
        )
        .map_err(db_err)?;
        Ok(conn.last_insert_rowid())
    }

    /// Newest first; `query` is a case-insensitive substring of the original.
    pub fn list(&self, query: Option<&str>) -> Result<Vec<HistorySummary>, AppError> {
        // SQLite's LIKE folds case for ASCII only, so the match is done here.
        let needle = query.map(str::to_lowercase).filter(|q| !q.is_empty());
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT id, created_at, detected_language, original, mistake_count
                 FROM history ORDER BY id DESC",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    HistorySummary {
                        id: r.get(0)?,
                        created_at: r.get(1)?,
                        detected_language: r.get(2)?,
                        first_line: String::new(),
                        mistake_count: r.get::<_, i64>(4)? as usize,
                    },
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            let (mut summary, original) = row.map_err(db_err)?;
            if needle.as_ref().is_some_and(|n| !original.to_lowercase().contains(n.as_str())) {
                continue;
            }
            summary.first_line = original.lines().next().unwrap_or("").chars().take(FIRST_LINE_MAX).collect();
            out.push(summary);
        }
        Ok(out)
    }

    pub fn get(&self, id: i64) -> Result<Option<HistoryEntry>, AppError> {
        let conn = self.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT id, created_at, original, detected_language, explanation_languages, model, result
                 FROM history WHERE id = ?1",
                [id],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                    ))
                },
            )
            .map(Some)
            .or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                e => Err(e),
            })
            .map_err(db_err)?;
        row.map(|(id, created_at, original, detected_language, langs, model, result)| {
            Ok(HistoryEntry {
                id,
                created_at,
                original,
                detected_language,
                explanation_languages: serde_json::from_str(&langs).map_err(db_err)?,
                model,
                result: serde_json::from_str(&result).map_err(db_err)?,
            })
        })
        .transpose()
    }

    pub fn delete(&self, id: i64) -> Result<(), AppError> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM history WHERE id = ?1", [id]).map_err(db_err)?;
        Ok(())
    }

    pub fn clear(&self) -> Result<(), AppError> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM history", []).map_err(db_err)?;
        Ok(())
    }
}

/// Managed app state: the store, or the error from opening it. Every history
/// command (and Task 7's `check_text`) goes through `store()`.
pub struct HistoryState(pub Result<HistoryStore, AppError>);

impl HistoryState {
    pub fn store(&self) -> Result<&HistoryStore, AppError> {
        self.0.as_ref().map_err(Clone::clone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Mistake, Styles, Suggestion};
    use std::collections::BTreeMap;
    use tempfile::TempDir;

    fn result(mistakes: usize) -> CheckResult {
        let explanations: BTreeMap<String, String> =
            [("English".to_string(), "why".to_string())].into_iter().collect();
        CheckResult {
            detected_language: "English".into(),
            mistakes: (0..mistakes)
                .map(|i| Mistake {
                    start: i,
                    end: i + 1,
                    wrong: "go".into(),
                    fix: "went".into(),
                    category: "verb tense".into(),
                    explanations: explanations.clone(),
                    located: true,
                })
                .collect(),
            corrected: "She went to school yesterday".into(),
            styles: Styles {
                casual: "c".into(),
                elegant: "e".into(),
                fun: "f".into(),
                professional: "p".into(),
            },
            suggestions: vec![Suggestion { title: "t".into(), example: "x".into(), explanations }],
        }
    }

    fn store() -> (TempDir, HistoryStore) {
        let dir = TempDir::new().unwrap();
        let s = HistoryStore::open(&dir.path().join("history.sqlite3")).unwrap();
        (dir, s)
    }

    fn add(s: &HistoryStore, original: &str) -> i64 {
        s.add(original, &["English".to_string()], "m", &result(1)).unwrap()
    }

    #[test]
    fn lists_newest_first() {
        let (_d, s) = store();
        let a = add(&s, "one");
        let b = add(&s, "two");
        let c = add(&s, "three");
        let ids: Vec<i64> = s.list(None).unwrap().iter().map(|h| h.id).collect();
        assert_eq!(ids, vec![c, b, a]);
    }

    #[test]
    fn summary_has_language_count_and_utc_timestamp() {
        let (_d, s) = store();
        s.add("She go to school", &[], "m", &result(2)).unwrap();
        let h = &s.list(None).unwrap()[0];
        assert_eq!(h.detected_language, "English");
        assert_eq!(h.mistake_count, 2);
        assert_eq!(h.first_line, "She go to school");
        let t = h.created_at.as_bytes();
        assert_eq!(t.len(), 20, "{}", h.created_at); // 2026-11-23T10:00:00Z
        assert!(h.created_at.ends_with('Z') && t[4] == b'-' && t[10] == b'T');
    }

    #[test]
    fn search_is_case_insensitive() {
        let (_d, s) = store();
        add(&s, "She go to school");
        add(&s, "Hello world");
        let found = s.list(Some("GO")).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].first_line, "She go to school");
    }

    #[test]
    fn search_finds_non_ascii_text_case_insensitively() {
        let (_d, s) = store();
        add(&s, "Tôi đi học hôm qua");
        add(&s, "ÉCOLE publique");
        add(&s, "unrelated");
        assert_eq!(s.list(Some("học")).unwrap().len(), 1);
        assert_eq!(s.list(Some("école")).unwrap().len(), 1);
        assert_eq!(s.list(Some("HỌC")).unwrap().len(), 1);
    }

    #[test]
    fn search_treats_sql_wildcards_literally() {
        let (_d, s) = store();
        add(&s, "100% sure");
        add(&s, "plain");
        assert_eq!(s.list(Some("%")).unwrap().len(), 1);
        assert_eq!(s.list(Some("_")).unwrap().len(), 0);
    }

    #[test]
    fn empty_query_lists_everything() {
        let (_d, s) = store();
        add(&s, "a");
        add(&s, "b");
        assert_eq!(s.list(Some("")).unwrap().len(), 2);
    }

    #[test]
    fn get_returns_what_was_added() {
        let (_d, s) = store();
        let r = result(2);
        let langs = vec!["Vietnamese".to_string(), "English".to_string()];
        let id = s.add("She go\nto school", &langs, "gpt-x", &r).unwrap();
        let e = s.get(id).unwrap().unwrap();
        assert_eq!(e.id, id);
        assert_eq!(e.original, "She go\nto school");
        assert_eq!(e.detected_language, "English");
        assert_eq!(e.explanation_languages, langs);
        assert_eq!(e.model, "gpt-x");
        assert_eq!(e.result, r);
    }

    #[test]
    fn get_unknown_id_is_none() {
        let (_d, s) = store();
        assert_eq!(s.get(42).unwrap(), None);
    }

    #[test]
    fn delete_removes_one() {
        let (_d, s) = store();
        let a = add(&s, "one");
        let b = add(&s, "two");
        s.delete(a).unwrap();
        let ids: Vec<i64> = s.list(None).unwrap().iter().map(|h| h.id).collect();
        assert_eq!(ids, vec![b]);
        assert_eq!(s.get(a).unwrap(), None);
    }

    #[test]
    fn clear_removes_all() {
        let (_d, s) = store();
        add(&s, "one");
        add(&s, "two");
        s.clear().unwrap();
        assert!(s.list(None).unwrap().is_empty());
    }

    #[test]
    fn entries_survive_reopening() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("history.sqlite3");
        let id = add(&HistoryStore::open(&path).unwrap(), "kept");
        let s = HistoryStore::open(&path).unwrap();
        assert_eq!(s.get(id).unwrap().unwrap().original, "kept");
    }

    #[test]
    fn open_creates_missing_parent_dirs() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("a/b/history.sqlite3");
        assert!(HistoryStore::open(&path).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn open_fails_with_history_error_in_a_read_only_dir() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new().unwrap();
        let ro = dir.path().join("ro");
        std::fs::create_dir(&ro).unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
        let outcome = HistoryStore::open(&ro.join("missing/history.sqlite3"));
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(outcome, Err(AppError::History(m)) if !m.is_empty()));
    }

    #[test]
    fn open_fails_with_history_error_on_a_corrupt_file() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("history.sqlite3");
        std::fs::write(&path, vec![b'x'; 4096]).unwrap();
        assert!(matches!(HistoryStore::open(&path), Err(AppError::History(_))));
    }

    #[test]
    fn first_line_is_cut_to_80_chars_on_a_char_boundary() {
        let (_d, s) = store();
        add(&s, &"học".repeat(40)); // 160 chars, several multi-byte
        let line = &s.list(None).unwrap()[0].first_line;
        assert_eq!(line.chars().count(), 80);
        assert!(line.starts_with("họchọc"));
    }

    #[test]
    fn first_line_stops_at_the_first_newline() {
        let (_d, s) = store();
        add(&s, "first\nsecond");
        assert_eq!(s.list(None).unwrap()[0].first_line, "first");
    }

    #[test]
    fn state_that_failed_to_open_reports_the_open_error_from_store() {
        let state = HistoryState(Err(AppError::History("disk is full".into())));
        assert!(matches!(state.store(), Err(AppError::History(m)) if m == "disk is full"));
    }
}
