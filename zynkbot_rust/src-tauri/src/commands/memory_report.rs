//! "What do you know about me?" — a report built from the local memory graph.
//!
//! Everything here is a read over tables the app already keeps; nothing is
//! inferred by a model and nothing leaves the device. First slice (2026-09-08):
//! totals, categories, tags, people and places, a timeline of dated memories,
//! tone, and where extraction stopped. (A list of "belief changes", pairs of memories the
//! contradiction check had linked, was here until 2026-12-12: the pairs were often wrong.
//! How a person's views change over time is the planned Looking Back snap-in's job.)

use sqlx::Row;

fn s(row: &sqlx::sqlite::SqliteRow, col: &str) -> String {
    row.try_get::<Option<String>, _>(col).ok().flatten().unwrap_or_default()
}
fn n(row: &sqlx::sqlite::SqliteRow, col: &str) -> i64 {
    row.try_get::<i64, _>(col).unwrap_or(0)
}

/// Ids of memories the user stored with "Remember: ..." (marked in provenance_json at
/// write time). The Memory Manager uses it for its "Remembered on request" filter.
#[tauri::command]
pub async fn list_requested_memory_ids(user_id: String) -> Result<Vec<i64>, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("DB connect failed: {}", e))?;
    let rows = sqlx::query("SELECT id FROM memories WHERE user_id = ? AND provenance_json LIKE '%\"requested\":true%'")
        .bind(&user_id).fetch_all(&pool).await.map_err(|e| format!("Query failed: {}", e));
    pool.close().await;
    Ok(rows?.iter().map(|r| n(r, "id")).collect())
}

#[allow(non_snake_case)]
#[tauri::command]
pub async fn get_memory_report(user_id: String) -> Result<serde_json::Value, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("DB connect failed: {}", e))?;
    let r = build(&pool, &user_id).await.map_err(|e| format!("Report query failed: {}", e));
    pool.close().await;
    r
}

#[allow(non_snake_case)]
async fn build(pool: &sqlx::SqlitePool, user_id: &str) -> Result<serde_json::Value, sqlx::Error> {
    // "Mine" = not the app's own self-description and not demo data. Always
    // qualified with the memories alias: two of the queries join memories twice
    // and an unqualified `namespace` was ambiguous (first run, 2026-09-08).
    let mine = |alias: &str| format!(
        "{a}.user_id = ? AND {a}.namespace != '_zynkbot' AND COALESCE({a}.source_type,'') != 'demo_data'", a = alias);
    let MINE = mine("m");
    // The day a memory was stored, on this device's clock. Taken from the first ten
    // letters of the stored world time, a memory from the evening showed the next day's
    // date in these lists (2026-12-23, Matt: "update the correct time on the About Me page").
    // An event date is a calendar day already and is shown as it is.
    let DAY = "COALESCE(date(m.created_at, 'localtime'), substr(m.created_at, 1, 10))";

    let totals = sqlx::query(&format!(
        "SELECT COUNT(*) AS memories, MIN(created_at) AS first_at, MAX(created_at) AS last_at,
                SUM(CASE WHEN event_date IS NOT NULL THEN 1 ELSE 0 END) AS dated,
                SUM(CASE WHEN tags != '[]' THEN 1 ELSE 0 END) AS tagged
         FROM memories m WHERE {MINE}"))
        .bind(user_id).fetch_one(pool).await?;
    let links: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM memory_links l JOIN memories m ON m.id = l.source_memory_id WHERE {MINE}"))
        .bind(user_id).fetch_one(pool).await?;
    let entities_total: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM memory_entities e JOIN memories m ON m.id = e.memory_id WHERE {MINE}"))
        .bind(user_id).fetch_one(pool).await?;
    let pending_enrichment: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM memories m WHERE {MINE} AND m.provenance_json IS NULL AND COALESCE(m.source_type,'') IN ('conversation','hands_free')"))
        .bind(user_id).fetch_one(pool).await?;
    let sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM conversation_sessions WHERE user_id = ?")
        .bind(user_id).fetch_one(pool).await?;
    let messages: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM conversation_messages WHERE user_id = ?")
        .bind(user_id).fetch_one(pool).await?;

    let namespaces: Vec<serde_json::Value> = sqlx::query(&format!(
        "SELECT m.namespace AS namespace, COUNT(*) AS c FROM memories m WHERE {MINE} GROUP BY m.namespace ORDER BY c DESC"))
        .bind(user_id).fetch_all(pool).await?
        .iter().map(|r| serde_json::json!({"name": s(r, "namespace"), "count": n(r, "c")})).collect();

    let tags: Vec<serde_json::Value> = sqlx::query(&format!(
        "SELECT lower(t.value) AS tag, COUNT(*) AS c FROM memories m, json_each(m.tags) t
         WHERE {MINE} AND json_valid(m.tags) GROUP BY lower(t.value) ORDER BY c DESC LIMIT 20"))
        .bind(user_id).fetch_all(pool).await?
        .iter().map(|r| serde_json::json!({"tag": s(r, "tag"), "count": n(r, "c")})).collect();

    let mut entities = serde_json::Map::new();
    for kind in ["person", "place", "org", "thing"] {
        let rows = sqlx::query(&format!(
            "SELECT e.name AS name, COUNT(*) AS c FROM memory_entities e JOIN memories m ON m.id = e.memory_id
             WHERE {MINE} AND e.kind = ? GROUP BY e.canonical ORDER BY c DESC, e.name LIMIT 12"))
            .bind(user_id).bind(kind).fetch_all(pool).await?;
        entities.insert(kind.to_string(), serde_json::Value::Array(
            rows.iter().map(|r| serde_json::json!({"name": s(r, "name"), "count": n(r, "c")})).collect()));
    }

    let timeline: Vec<serde_json::Value> = sqlx::query(&format!(
        "SELECT m.id AS id, m.title AS title, substr(m.event_date, 1, 10) AS day, m.namespace AS namespace FROM memories m
         WHERE {MINE} AND m.event_date IS NOT NULL ORDER BY m.event_date DESC LIMIT 20"))
        .bind(user_id).fetch_all(pool).await?
        .iter().map(|r| serde_json::json!({"id": n(r, "id"), "title": s(r, "title"), "day": s(r, "day"), "namespace": s(r, "namespace")})).collect();

    let tone: Vec<serde_json::Value> = sqlx::query(&format!(
        "SELECT m.sentiment_label AS label, COUNT(*) AS c FROM memories m WHERE {MINE} GROUP BY m.sentiment_label ORDER BY c DESC"))
        .bind(user_id).fetch_all(pool).await?
        .iter().map(|r| serde_json::json!({"label": s(r, "label"), "count": n(r, "c")})).collect();

    let recent: Vec<serde_json::Value> = sqlx::query(&format!(
        "SELECT m.id AS id, m.title AS title, {DAY} AS day, m.namespace AS namespace, m.tags AS tags FROM memories m
         WHERE {MINE} ORDER BY m.created_at DESC LIMIT 10"))
        .bind(user_id).fetch_all(pool).await?
        .iter().map(|r| serde_json::json!({"id": n(r, "id"), "title": s(r, "title"), "day": s(r, "day"), "namespace": s(r, "namespace"), "tags": s(r, "tags")})).collect();

    let extraction: Vec<serde_json::Value> = sqlx::query(
        "SELECT COALESCE(last_extraction, 'not recorded') AS outcome, COUNT(*) AS c
         FROM conversation_sessions WHERE user_id = ? GROUP BY outcome ORDER BY c DESC")
        .bind(user_id).fetch_all(pool).await?
        .iter().map(|r| serde_json::json!({"outcome": s(r, "outcome"), "count": n(r, "c")})).collect();

    let kitchen: Vec<serde_json::Value> = sqlx::query(&format!(
        "SELECT m.id AS id, m.title AS title, COALESCE(substr(m.event_date, 1, 10), {DAY}) AS day FROM memories m
         WHERE {MINE} AND m.namespace = 'kitchen' ORDER BY COALESCE(m.event_date, m.created_at) DESC LIMIT 10"))
        .bind(user_id).fetch_all(pool).await?
        .iter().map(|r| serde_json::json!({"id": n(r, "id"), "title": s(r, "title"), "day": s(r, "day")})).collect();

    let hands_free: Vec<serde_json::Value> = sqlx::query(&format!(
        "SELECT m.id AS id, m.title AS title, {DAY} AS day FROM memories m
         WHERE {MINE} AND m.source_type = 'hands_free' ORDER BY m.created_at DESC LIMIT 30"))
        .bind(user_id).fetch_all(pool).await?
        .iter().map(|r| serde_json::json!({"id": n(r, "id"), "title": s(r, "title"), "day": s(r, "day")})).collect();

    // "Remember: ..." memories, newest first. Marked at write time in provenance_json
    // (2026-09-09); anything stored before that date has no mark and is not listed.
    let requested: Vec<serde_json::Value> = sqlx::query(&format!(
        "SELECT m.id AS id, m.title AS title, {DAY} AS day FROM memories m
         WHERE {MINE} AND m.provenance_json LIKE '%\"requested\":true%' ORDER BY m.created_at DESC LIMIT 100"))
        .bind(user_id).fetch_all(pool).await?
        .iter().map(|r| serde_json::json!({"id": n(r, "id"), "title": s(r, "title"), "day": s(r, "day")})).collect();

    Ok(serde_json::json!({
        "requested": requested,
        "hands_free": hands_free,
        "generated_at": chrono::Utc::now().to_rfc3339(),
        "totals": {
            "memories": n(&totals, "memories"),
            "pending_enrichment": pending_enrichment,
            "dated": n(&totals, "dated"),
            "tagged": n(&totals, "tagged"),
            "links": links,
            "entities": entities_total,
            "sessions": sessions,
            "messages": messages,
            "first_at": s(&totals, "first_at"),
            "last_at": s(&totals, "last_at"),
        },
        "namespaces": namespaces,
        "tags": tags,
        "entities": entities,
        "timeline": timeline,
        "tone": tone,
        "recent": recent,
        "extraction": extraction,
        "kitchen": kitchen,
    }))
}


/// One-time enrichment of memories stored before the decision call returned
/// event date / namespace / tags / tone / entities. Runs in the background,
/// one memory every ~1.5 s, and marks each in `provenance_json` so it is never
/// repeated. Started automatically by the app after launch; there is no button,
/// because once every memory is marked there is nothing left for it to do.
/// Only the new fields change; content and title are untouched.
#[tauri::command]
pub async fn enrich_memory_backlog(user_id: String, backend: String) -> Result<serde_json::Value, String> {
    static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if RUNNING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Ok(serde_json::json!({ "queued": 0, "status": "already running" }));
    }
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| { RUNNING.store(false, std::sync::atomic::Ordering::SeqCst); format!("DB connect failed: {}", e) })?;
    let rows = sqlx::query(
        "SELECT id, content, substr(created_at, 1, 10) AS day, namespace FROM memories
         WHERE user_id = ? AND provenance_json IS NULL
           AND COALESCE(source_type, '') IN ('conversation', 'hands_free')
           AND namespace != '_zynkbot'
         ORDER BY id ASC LIMIT 2000",
    )
    .bind(&user_id)
    .fetch_all(&pool)
    .await
    .map_err(|e| { RUNNING.store(false, std::sync::atomic::Ordering::SeqCst); e.to_string() })?;
    let total = rows.len();
    if total == 0 {
        pool.close().await;
        RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
        return Ok(serde_json::json!({ "queued": 0, "status": "nothing to do" }));
    }
    println!("[Enrich] {} older memories to annotate with {}", total, backend);

    tokio::spawn(async move {
        let mut done = 0usize;
        let mut failed = 0usize;
        for row in rows {
            let id: i64 = row.try_get("id").unwrap_or(0);
            let content: String = row.try_get("content").unwrap_or_default();
            let day: String = row.try_get("day").unwrap_or_default();
            let old_ns: String = row.try_get("namespace").unwrap_or_else(|_| "personal".to_string());
            let said_on = chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d")
                .unwrap_or_else(|_| chrono::Utc::now().date_naive());
            let stamp = serde_json::json!({ "enriched": chrono::Utc::now().to_rfc3339(), "by": backend }).to_string();

            match crate::ask_llm_for_extras(&content, said_on, &backend).await {
                Ok(extras) => {
                    let ns = crate::memory_extras::resolve_namespace(extras.namespace.as_deref(), &old_ns);
                    let event_date = crate::memory_extras::validate_event_date(extras.event_date.as_deref(), &content, said_on + chrono::Duration::days(1))
                        .map(|d| d.and_hms_opt(0, 0, 0).unwrap().and_utc());
                    let tags = crate::memory_extras::clean_tags(extras.tags.as_deref());
                    let (label, score) = crate::memory_extras::tone_to_sentiment(extras.tone.as_deref());
                    let ents = crate::memory_extras::clean_entities(extras.entities.as_deref());
                    let r = sqlx::query(
                        "UPDATE memories SET namespace = ?, event_date = COALESCE(?, event_date), tags = ?,
                                sentiment_label = ?, sentiment_score = ?, provenance_json = ? WHERE id = ?")
                        .bind(&ns)
                        .bind(event_date.map(|d| d.format("%Y-%m-%dT%H:%M:%S+00:00").to_string()))
                        .bind(serde_json::to_string(&tags).unwrap_or_else(|_| "[]".into()))
                        .bind(label).bind(score).bind(&stamp).bind(id)
                        .execute(&pool).await;
                    if r.is_ok() {
                        let _ = crate::memory::insert_memory_entities(&pool, id as i32, &ents).await;
                        done += 1;
                    } else {
                        failed += 1;
                    }
                }
                Err(e) => {
                    failed += 1;
                    println!("[Enrich] memory {} skipped: {}", id, e);
                    // A dead backend (no key, model not loaded) fails every row the same
                    // way; stop after a run of failures rather than hammering it.
                    if failed >= 5 && done == 0 {
                        println!("[Enrich] backend not usable — will retry on a later launch");
                        break;
                    }
                }
            }
            if (done + failed) % 10 == 0 {
                println!("[Enrich] {}/{} done ({} failed)", done + failed, total, failed);
            }
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        }
        println!("[Enrich] finished: {} annotated, {} failed, {} total", done, failed, total);
        pool.close().await;
        RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
    });

    Ok(serde_json::json!({ "queued": total, "status": "started" }))
}

/// The report behind the About page, on a data folder of the test's own. The background
/// pass over older memories is left out: it asks a model. Every text is made up.
#[cfg(test)]
mod tests {
    use super::*;

    struct Home { dir: std::path::PathBuf, pool: sqlx::SqlitePool }

    impl Home {
        async fn new() -> Home {
            let dir = std::env::temp_dir().join(format!("zynkbot-report-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(dir.join("zynkbot")).unwrap();
            std::env::set_var("XDG_DATA_HOME", &dir);
            assert_eq!(crate::db::get_app_data_dir(), dir.join("zynkbot"), "the app is not using the test data folder");
            let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(4)
                .after_connect(|conn, _| Box::pin(async move {
                    sqlx::query("PRAGMA busy_timeout=15000").execute(&mut *conn).await?;
                    Ok(())
                }))
                .connect(&crate::db::get_db_url()).await.expect("open the test database");
            sqlx::migrate!("./migrations").run(&pool).await.expect("migrate the test database");
            Home { dir, pool }
        }

        /// One stored row, written `days_ago` days back. `source` is how it came in:
        /// "conversation", "hands_free", "kit", "demo_data".
        async fn add(&self, user: &str, namespace: &str, source: &str, title: &str, days_ago: i64) -> i32 {
            let id = crate::memory::insert_memory(&self.pool, Some(title), &format!("{} (the text)", title), Some(source),
                Some("talk-1"), None, None, None, Some(user), namespace, true, false, Some(serde_json::json!([])),
                None, None, None).await.expect("store a row");
            self.run(&format!("UPDATE memories SET created_at = datetime('now', '-{} days') WHERE id = {}", days_ago, id)).await;
            id
        }

        async fn run(&self, sql: &str) {
            sqlx::query(sql).execute(&self.pool).await.unwrap_or_else(|e| panic!("{}: {}", sql, e));
        }
    }

    impl Drop for Home {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); }
    }

    fn on_a_new_database<F: std::future::Future<Output = ()>>(f: F) {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(f)
    }

    /// One field of every line of one of the report's lists.
    fn column<'a>(report: &'a serde_json::Value, list: &str, field: &str) -> Vec<&'a str> {
        report[list].as_array().unwrap_or_else(|| panic!("the report has no list {}", list))
            .iter().map(|line| line[field].as_str().unwrap_or("")).collect()
    }

    /// A list of counted things as "name count" lines.
    fn counted(list: &serde_json::Value, name: &str) -> Vec<String> {
        list.as_array().unwrap().iter().map(|x| format!("{} {}", x[name].as_str().unwrap_or(""), x["count"])).collect()
    }

    #[test]
    fn the_report_counts_one_persons_memories_newest_first() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let dog = home.add("sam", "personal", "conversation", "A dog named Biscuit", 5).await;
            let fence = home.add("sam", "work", "conversation", "The fence job in Dover", 3).await;
            let gate = home.add("sam", "work", "hands_free", "The gate code changed", 1).await;
            home.add("alex", "personal", "conversation", "A bike with a flat tire", 2).await;
            home.add("sam", "_zynkbot", "system", "What Zynkbot is", 0).await;
            home.add("sam", "personal", "demo_data", "A made-up sample", 0).await;
            home.run(&format!("UPDATE memories SET event_date = '2026-03-14T00:00:00+00:00', tags = '[\"Dog\",\"pets\"]' WHERE id = {}", dog)).await;
            home.run(&format!("UPDATE memories SET event_date = '2026-06-02T00:00:00+00:00', tags = '[\"dog\"]' WHERE id = {}", fence)).await;
            home.run(&format!("UPDATE memories SET provenance_json = '{{\"requested\":true}}' WHERE id = {}", fence)).await;
            home.run(&format!("UPDATE memories SET sentiment_label = 'positive' WHERE id IN ({}, {})", dog, fence)).await;
            crate::memory::create_memory_link(&home.pool, fence, gate, "related", 0.9, None, "user").await.unwrap();
            let names = |name: &str, kind: &str| crate::memory_extras::EntityOut { name: name.into(), kind: kind.into() };
            crate::memory::insert_memory_entities(&home.pool, dog, &[names("Biscuit", "thing")]).await.unwrap();
            crate::memory::insert_memory_entities(&home.pool, fence, &[names("Dover", "place"), names("Biscuit", "thing")]).await.unwrap();
            crate::memory::insert_memory_entities(&home.pool, gate, &[names("Alex", "person")]).await.unwrap();
            home.run("INSERT INTO conversation_sessions (session_id, user_id, last_extraction) VALUES ('talk-1', 'sam', 'stored'), ('talk-2', 'sam', NULL), ('talk-3', 'sam', 'stored'), ('talk-9', 'alex', 'stored')").await;
            home.run("INSERT INTO conversation_messages (session_id, user_id, role, content) VALUES ('talk-1', 'sam', 'user', 'Hello'), ('talk-1', 'sam', 'assistant', 'Hello, Sam'), ('talk-9', 'alex', 'user', 'Hi')").await;

            let report = get_memory_report("sam".into()).await.unwrap();
            let totals = &report["totals"];
            assert_eq!(totals["memories"], 3, "{}", totals);
            assert_eq!((&totals["dated"], &totals["tagged"], &totals["links"], &totals["entities"]),
                (&serde_json::json!(2), &serde_json::json!(2), &serde_json::json!(1), &serde_json::json!(4)), "{}", totals);
            assert_eq!((&totals["sessions"], &totals["messages"]), (&serde_json::json!(3), &serde_json::json!(2)), "{}", totals);
            // Not yet gone over by the background pass: the two with no mark on them.
            assert_eq!(totals["pending_enrichment"], 2, "{}", totals);
            assert!(totals["first_at"].as_str().unwrap() < totals["last_at"].as_str().unwrap());
            chrono::DateTime::parse_from_rfc3339(report["generated_at"].as_str().unwrap()).expect("the time the report was made");

            assert_eq!(counted(&report["namespaces"], "name"), ["work 2", "personal 1"]);
            assert_eq!(counted(&report["tags"], "tag"), ["dog 2", "pets 1"]);
            assert_eq!(counted(&report["entities"]["thing"], "name"), ["Biscuit 2"]);
            assert_eq!(counted(&report["entities"]["place"], "name"), ["Dover 1"]);
            assert_eq!(counted(&report["entities"]["person"], "name"), ["Alex 1"]);
            assert_eq!(counted(&report["entities"]["org"], "name"), [] as [&str; 0]);
            assert_eq!(counted(&report["tone"], "label"), ["positive 2", "neutral 1"]);
            assert_eq!(counted(&report["extraction"], "outcome"), ["stored 2", "not recorded 1"]);

            assert_eq!(column(&report, "recent", "title"), ["The gate code changed", "The fence job in Dover", "A dog named Biscuit"]);
            assert_eq!(column(&report, "timeline", "title"), ["The fence job in Dover", "A dog named Biscuit"]);
            assert_eq!(column(&report, "timeline", "day"), ["2026-06-02", "2026-03-14"]);
            assert_eq!(column(&report, "hands_free", "title"), ["The gate code changed"]);
            assert_eq!(column(&report, "requested", "title"), ["The fence job in Dover"]);
            assert_eq!(list_requested_memory_ids("sam".into()).await.unwrap(), [fence as i64]);
            assert!(list_requested_memory_ids("alex".into()).await.unwrap().is_empty());

            // Someone with nothing stored gets an empty report, not an error.
            let empty = get_memory_report("nobody".into()).await.unwrap();
            assert_eq!(empty["totals"]["memories"], 0);
            assert!(empty["recent"].as_array().unwrap().is_empty());
        });
    }

    /// The lists show the day on this device's clock (2026-12-23): a memory stored at 8:30
    /// in the evening in New York carries that day, whatever the day is in world time. The
    /// day something happened is a calendar day and is not shifted. On a machine set to
    /// world time the days are the same.
    #[test]
    fn the_lists_show_the_day_on_this_clock() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let walk = home.add("sam", "personal", "hands_free", "Sam walked Biscuit by the river", 0).await;
            let soup = home.add("sam", "kitchen", "conversation", "Lentil soup for the week", 0).await;
            let trip = home.add("sam", "kitchen", "conversation", "The picnic in Salem", 0).await;
            home.run(&format!("UPDATE memories SET created_at = '2026-03-02T01:30:00+00:00', provenance_json = '{{\"requested\":true}}' WHERE id IN ({}, {}, {})", walk, soup, trip)).await;
            home.run(&format!("UPDATE memories SET event_date = '2026-02-14T00:00:00+00:00' WHERE id = {}", trip)).await;
            let at = chrono::DateTime::parse_from_rfc3339("2026-03-02T01:30:00+00:00").unwrap().with_timezone(&chrono::Utc);
            let day = crate::conversation_engine::stored_day(at).to_string();

            let report = get_memory_report("sam".into()).await.unwrap();
            assert_eq!(column(&report, "recent", "day"), [day.as_str(); 3]);
            assert_eq!(column(&report, "hands_free", "day"), [day.as_str()]);
            assert_eq!(column(&report, "requested", "day"), [day.as_str(); 3]);
            let mut kitchen: Vec<(&str, &str)> = column(&report, "kitchen", "title").into_iter().zip(column(&report, "kitchen", "day")).collect();
            kitchen.sort();
            assert_eq!(kitchen, [("Lentil soup for the week", day.as_str()), ("The picnic in Salem", "2026-02-14")]);
            assert_eq!(column(&report, "timeline", "day"), ["2026-02-14"]);
        });
    }
}
