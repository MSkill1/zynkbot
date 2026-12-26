//! Old memories that carry the "passing" mark are judged once more (Matt, 2026-12-26: "Go
//! ahead and judge the old memories again.").
//!
//! A memory with the mark leaves recall two weeks after its day. Until 2026-12-26 the models
//! put the mark on far more than passing facts (known issue 261): a flu shot of two months
//! before, a customer's kitchen cabinets. The one-time database step of that day (migration
//! 0035) could only judge a memory that holds a day, and most of the marked ones hold none.
//! So the model the person is using is asked again, with the wording of today
//! (`memory_prompts::passing_rule`), as of the day each fact was told.
//!
//! How it runs: after a message's memory job is done (`memory_jobs::run_worker`), one batch
//! of marked memories goes to the model that wrote that message's memories, newest first,
//! until none is left. It is one more model call after a message, for as many messages as
//! there are batches, and then never again on this device.
//!
//! What it may do: take the mark off, which is what the Memory Manager's Keep button does
//! (`commands::memory::keep_memory`), so the change reaches paired devices the same way. It
//! never puts a mark on, never deletes and never rewrites a memory. A line the model did not
//! answer, or answered "passing", stays as it was.
//!
//! Where a device stands is one row in app_settings, which does not travel between devices:
//! the lowest memory id judged so far, or "done".

use sqlx::SqlitePool;

/// Facts in one call to a cloud model.
pub const BATCH_CLOUD: usize = 20;
/// Facts in one call to a model on the device, which is held to `SCHEMA`.
pub const BATCH_ON_DEVICE: usize = 5;
const TEXT_CHARS: usize = 300;

/// What a model on the device is held to.
pub const SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "judged": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": { "n": { "type": "integer" }, "passing": { "type": "boolean" } },
        "required": ["n", "passing"]
      }
    }
  },
  "required": ["judged"]
}"#;

/// One marked memory as the model is shown it.
#[derive(Debug, Clone)]
pub struct Line { pub id: i32, pub told: String, pub about: Option<String>, pub text: String }

fn setting_key(user_id: &str) -> String { format!("passing_judged_again:{user_id}") }

pub fn prompt(subject: &str, lines: &[Line], on_device: bool) -> String {
    let rule = crate::memory_prompts::passing_rule(subject, on_device);
    let mut p = format!("These are facts that {subject} told an assistant on earlier days. Each line gives the day the fact was told, and the day it is about when one was named. \
For each line decide the mark \"passing\", judged as of the day the fact was told, not as of today: {rule}.\n\n\
Answer with JSON only, one entry for every line, like this: {{\"judged\":[{{\"n\":1,\"passing\":false}},{{\"n\":2,\"passing\":true}}]}}\n\n");
    for (i, l) in lines.iter().enumerate() {
        let text = crate::conversation_engine::cut_chars(&l.text.split_whitespace().collect::<Vec<_>>().join(" "), TEXT_CHARS);
        match &l.about {
            Some(day) => p.push_str(&format!("{}. (told {}; about {}) {}\n", i + 1, l.told, day, text)),
            None => p.push_str(&format!("{}. (told {}) {}\n", i + 1, l.told, text)),
        }
    }
    p
}

/// The model's verdicts by line number (1 for the first line). A number outside the batch is
/// dropped, and a line answered twice counts by its first answer.
pub fn parse(answer: &str, lines: usize) -> Vec<(usize, bool)> {
    let re = regex::Regex::new(r#""n"\s*:\s*"?(\d+)"?\s*,\s*"passing"\s*:\s*"?(true|false)"?"#).unwrap();
    let mut out: Vec<(usize, bool)> = Vec::new();
    for c in re.captures_iter(answer) {
        let Ok(n) = c[1].parse::<usize>() else { continue };
        if n == 0 || n > lines || out.iter().any(|(m, _)| *m == n) { continue; }
        out.push((n, &c[2] == "true"));
    }
    out
}

/// One batch, when this device still has marked memories it has not judged again.
/// Ok(None): nothing left, now or before. Ok(Some((asked, taken off))) after a model call.
/// Err: the model could not be asked (no network, the user's message came first); the same
/// batch is tried again after the next message.
pub async fn one_batch(pool: &SqlitePool, user_id: &str, subject: &str, backend: &str) -> Result<Option<(usize, usize)>, String> {
    let key = setting_key(user_id);
    let stands: Option<String> = sqlx::query_scalar("SELECT value FROM app_settings WHERE key = ?").bind(&key)
        .fetch_optional(pool).await.map_err(|e| e.to_string())?;
    if stands.as_deref() == Some("done") { return Ok(None); }
    let below: i64 = match stands.and_then(|v| v.parse().ok()) {
        Some(id) => id,
        None => sqlx::query_scalar::<_, i64>("SELECT COALESCE(MAX(id), 0) + 1 FROM memories").fetch_one(pool).await.map_err(|e| e.to_string())?,
    };
    let on_device = crate::commands::chat::is_local_backend(backend);
    let batch = if on_device { BATCH_ON_DEVICE } else { BATCH_CLOUD };
    let rows: Vec<(i32, Option<String>, Option<String>, String)> = sqlx::query_as(
        "SELECT id, substr(created_at, 1, 10), substr(event_date, 1, 10), content FROM memories \
         WHERE user_id = ? AND is_ephemeral = 1 AND expires_at IS NOT NULL AND namespace != '_zynkbot' AND id < ? ORDER BY id DESC LIMIT ?")
        .bind(user_id).bind(below).bind(batch as i64).fetch_all(pool).await.map_err(|e| e.to_string())?;
    if rows.is_empty() {
        put(pool, &key, "done").await?;
        println!("[Memory] Old passing marks: all judged again on this device");
        return Ok(None);
    }
    let lines: Vec<Line> = rows.into_iter().map(|(id, told, about, text)| Line { id, told: told.unwrap_or_else(|| "an earlier day".into()), about, text }).collect();
    let answer = crate::call_backend_with_schema(&prompt(subject, &lines, on_device), backend, SCHEMA).await?;
    let verdicts = parse(&answer, lines.len());
    let mut taken_off = 0usize;
    for (n, passing) in &verdicts {
        if *passing { continue; }
        let done = sqlx::query("UPDATE memories SET is_ephemeral = 0, expires_at = NULL, updated_at = CURRENT_TIMESTAMP WHERE id = ? AND is_ephemeral = 1")
            .bind(lines[n - 1].id).execute(pool).await.map_err(|e| e.to_string())?;
        taken_off += done.rows_affected() as usize;
    }
    let lowest = lines.iter().map(|l| l.id).min().unwrap_or(0);
    put(pool, &key, &lowest.to_string()).await?;
    println!("[Memory] Old passing marks: {} judged again, {} answered, {} taken off", lines.len(), verdicts.len(), taken_off);
    Ok(Some((lines.len(), taken_off)))
}

async fn put(pool: &SqlitePool, key: &str, value: &str) -> Result<(), String> {
    sqlx::query("INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, datetime('now')) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at")
        .bind(key).bind(value).execute(pool).await.map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn pool() -> SqlitePool {
        let p = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&p).await.unwrap();
        p
    }

    #[test]
    fn the_model_sees_the_day_told_and_the_rule_of_today() {
        let lines = vec![
            Line { id: 7, told: "2026-11-03".into(), about: None, text: "Sam had a flu shot\nin September.".into() },
            Line { id: 5, told: "2026-11-01".into(), about: Some("2026-11-04".into()), text: "Sam sees Dr. Patel on Wednesday.".into() },
        ];
        let p = prompt("Sam", &lines, false);
        assert!(p.contains("1. (told 2026-11-03) Sam had a flu shot in September.\n"), "{p}");
        assert!(p.contains("2. (told 2026-11-01; about 2026-11-04) Sam sees Dr. Patel on Wednesday.\n"), "{p}");
        assert!(p.contains("as of the day the fact was told") && p.contains("anything that has already happened"), "{p}");
    }

    #[test]
    fn verdicts_are_read_leniently_and_only_for_lines_of_the_batch() {
        let v = parse("Here you go:\n```json\n{\"judged\":[{\"n\":1,\"passing\":false},{ \"n\" : 2 , \"passing\" : true },{\"n\":2,\"passing\":false},{\"n\":9,\"passing\":false},{\"n\":0,\"passing\":false}]}\n```", 3);
        assert_eq!(v, vec![(1, false), (2, true)]);
        assert!(parse("I cannot do that.", 3).is_empty());
    }

    /// Without a model: the bookkeeping. A device with nothing marked is done at once and
    /// asks no model; the row in app_settings says so.
    #[tokio::test]
    async fn a_device_with_nothing_marked_is_done_without_a_model_call() {
        let p = pool().await;
        sqlx::query("INSERT INTO memories (user_id, content, namespace) VALUES ('u', 'Sam is a carpenter.', 'personal')").execute(&p).await.unwrap();
        // The backend names no model that exists: a call would fail, and none is made.
        assert_eq!(one_batch(&p, "u", "Sam", "/nowhere/none.gguf").await.unwrap(), None);
        let stands: String = sqlx::query_scalar("SELECT value FROM app_settings WHERE key = 'passing_judged_again:u'").fetch_one(&p).await.unwrap();
        assert_eq!(stands, "done");
        assert_eq!(one_batch(&p, "u", "Sam", "/nowhere/none.gguf").await.unwrap(), None);
    }

    /// A model that cannot be asked changes nothing, and the batch waits.
    #[tokio::test]
    async fn a_model_that_cannot_be_asked_changes_nothing() {
        let p = pool().await;
        sqlx::query("INSERT INTO memories (user_id, content, namespace, is_ephemeral, expires_at) VALUES ('u', 'Sam had a flu shot in September.', 'personal', 1, '2026-11-20 00:00:00')").execute(&p).await.unwrap();
        assert!(one_batch(&p, "u", "Sam", "/nowhere/none.gguf").await.is_err());
        let marked: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memories WHERE is_ephemeral = 1 AND expires_at IS NOT NULL").fetch_one(&p).await.unwrap();
        assert_eq!(marked, 1);
        let stands: Option<String> = sqlx::query_scalar("SELECT value FROM app_settings WHERE key = 'passing_judged_again:u'").fetch_optional(&p).await.unwrap();
        assert_eq!(stands, None, "nothing is written down until a model has answered");
    }
}
