//! The Scanner kit (Matt, 2026-12-06: the barcode scanner as a kit of its own, bought once,
//! and free for good with the Diet snap-in). Its job apart from Diet: point the phone at a
//! package, see what it is and what is in it, and put it on the grocery list by name.
//!
//! A barcode is looked up at Open Food Facts (diet_online::scan), which is a food database:
//! food from most countries is there, and most things that are not food are not. For those
//! the person types the name once and this file keeps it, so the next scan of that barcode
//! is answered from the device and asks nobody.
//!
//! The kept names are memory rows in the kit's namespace (so they sync, and "Forget
//! everything from this kit" removes them), tagged `code:<digits>`. They stay out of the
//! memory screens and out of recall (kits::SHOWN_AS_MEMORY).

use sqlx::SqlitePool;

pub const NAMESPACE: &str = "scanner";
const TAG: &str = "kit:scanner";

fn code_tag(code: &str) -> String { format!("code:{}", code) }

/// 12 digits and the same 13 with a zero in front are one barcode (UPC-A inside EAN-13).
pub fn canonical(code: &str) -> String {
    let d: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    if d.len() == 12 { format!("0{}", d) } else { d }
}

async fn row(pool: &SqlitePool, user_id: &str, code: &str) -> Option<(i32, String)> {
    let r: Option<(i32, Option<String>)> = sqlx::query_as(
        "SELECT id, title FROM memories WHERE user_id = ? AND namespace = ? AND tags LIKE ? ORDER BY id DESC LIMIT 1")
        .bind(user_id).bind(NAMESPACE).bind(format!("%\"{}\"%", code_tag(&canonical(code)))).fetch_optional(pool).await.ok().flatten();
    r.map(|(id, t)| (id, t.unwrap_or_default())).filter(|(_, t)| !t.trim().is_empty())
}

/// The name the person gave this barcode, if any.
pub async fn name_for(pool: &SqlitePool, user_id: &str, code: &str) -> Option<String> {
    row(pool, user_id, code).await.map(|(_, name)| name)
}

/// Keeps a name for a barcode; a second name for the same barcode replaces the first.
pub async fn remember(pool: &SqlitePool, user_id: &str, code: &str, name: &str) -> Result<(), String> {
    let (code, name) = (canonical(code), name.trim().chars().take(80).collect::<String>());
    if !(8..=14).contains(&code.len()) { return Err("That is not a barcode number.".into()); }
    if name.is_empty() { return Err("Type what it is called first.".into()); }
    if let Some((id, _)) = row(pool, user_id, &code).await { crate::kits::delete_rows(pool, &[id]).await?; }
    let text = format!("Scanner: the barcode ending {} is \"{}\".", &code[code.len() - 4..], name);
    let id = crate::memory::insert_memory(pool, Some(&name), &text, Some("kit"), None, None, None, None,
        Some(user_id), NAMESPACE, true, false, Some(serde_json::json!([])), None, None, None).await.map_err(|e| e.to_string())?;
    crate::kits::write_tags(pool, id, &[TAG.to_string(), code_tag(&code)]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn pool() -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        for m in sqlx::migrate!("./migrations").iter() {
            if m.migration_type.is_down_migration() { continue; }
            sqlx::raw_sql(&m.sql).execute(&pool).await.unwrap_or_else(|e| panic!("migration {} failed: {}", m.version, e));
        }
        pool
    }

    #[tokio::test]
    async fn a_name_typed_for_a_barcode_is_kept_replaced_and_forgotten_with_the_kit() {
        let pool = pool().await;
        assert_eq!(name_for(&pool, "u", "037000138785").await, None);
        remember(&pool, "u", "037000138785", "  Dish soap ").await.unwrap();
        // Scanned as 12 digits or read as 13, it is the same package; another person's is not.
        assert_eq!(name_for(&pool, "u", "0037000138785").await.as_deref(), Some("Dish soap"));
        assert_eq!(name_for(&pool, "u", "037000138785").await.as_deref(), Some("Dish soap"));
        assert_eq!(name_for(&pool, "someone else", "037000138785").await, None);
        remember(&pool, "u", "0037000138785", "Dawn dish soap").await.unwrap();
        assert_eq!(name_for(&pool, "u", "037000138785").await.as_deref(), Some("Dawn dish soap"));
        let rows: Vec<(String, Option<String>)> = sqlx::query_as("SELECT namespace, source_type FROM memories").fetch_all(&pool).await.unwrap();
        assert_eq!(rows.len(), 1, "the second name replaces the first");
        assert!(!crate::kits::shown_as_memory(&rows[0].0, rows[0].1.as_deref()), "a kept name is not shown as a memory");
        assert!(remember(&pool, "u", "12", "x").await.is_err() && remember(&pool, "u", "037000138785", " ").await.is_err());
        assert_eq!(crate::kits::forget(&pool, "u", "scanner").await.unwrap(), 1);
        assert_eq!(name_for(&pool, "u", "037000138785").await, None);
    }

    #[tokio::test]
    async fn buying_diet_brings_the_scanner_for_good() {
        use crate::kits::{access, get, set_unlocked, Access};
        let pool = pool().await;
        let (scanner, diet) = (get("scanner").unwrap(), get("diet").unwrap());
        assert_ne!(access(&pool, scanner).await.0, Access::Owned);
        set_unlocked(&pool, "diet").await.unwrap();
        assert_eq!(access(&pool, diet).await.0, Access::Owned);
        assert_eq!(access(&pool, scanner).await.0, Access::Owned);
        // Written as bought in its own right, so it does not hang on Diet's setting.
        let own: Option<String> = sqlx::query_scalar("SELECT value FROM app_settings WHERE key = 'kit_scanner_unlocked'").fetch_optional(&pool).await.unwrap();
        assert_eq!(own.as_deref(), Some("1"));
        // The other way round it does not hold: the scanner alone is not Diet.
        let pool = self::pool().await;
        set_unlocked(&pool, "scanner").await.unwrap();
        assert_eq!(access(&pool, scanner).await.0, Access::Owned);
        assert_ne!(access(&pool, diet).await.0, Access::Owned);
    }

    #[test]
    fn a_upc_and_its_ean_are_one_barcode() {
        assert_eq!(canonical("0 29000 02077 1"), "0029000020771");
        assert_eq!(canonical("0029000020771"), "0029000020771");
        assert_eq!(canonical("96385074"), "96385074");
    }
}
