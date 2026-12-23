use std::cmp::Ordering;
use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use chrono::{DateTime, Utc};

// ============================================================================
// STRUCTS
// ============================================================================

/// Memory relationship/link between two memories
#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
#[allow(dead_code)]
pub struct MemoryLink {
    pub id: i32,
    pub source_memory_id: i32,
    pub target_memory_id: i32,
    pub relation_type: String,
    pub confidence: f32,
    pub created_at: DateTime<Utc>,
    pub notes: Option<String>,
    pub created_by: String,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct Memory {
    pub id: i32,
    pub title: Option<String>,
    pub content: String,
    pub source_type: Option<String>,
    pub session_id: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: Option<chrono::DateTime<chrono::Utc>>,
    #[sqlx(skip)]
    pub embedding: Option<Vec<f32>>,
    pub parent_scroll_id: Option<i32>,
    pub chunk_index: Option<i32>,
    pub user_id: Option<String>,
    pub namespace: String,
    pub is_syncable: bool,
    pub is_shareable: bool,
    pub event_type: Option<String>,
    pub event_date: Option<DateTime<Utc>>,
    pub link_count: i32,
    pub is_ephemeral: bool,
    pub expires_at: Option<DateTime<Utc>>,
    pub entities_detected: Option<serde_json::Value>,
    pub original_text: Option<String>,
    /// JSON array of lowercase topic words from the decision call (migration 0011).
    #[sqlx(default)]
    pub tags: Option<String>,
    /// NULL for a current memory; "completed" once the user answered a check-in question
    /// with "done" (labs/check_in, 2026-10-29); "superseded" once an "updates" link replaced it with a
    /// newer memory (migration 0022, 2026-10-23). A superseded memory leaves recall and
    /// stays visible in Memory Manager as history, with a way back.
    #[sqlx(default)]
    pub temporal_status: Option<String>,
    #[sqlx(default)]
    pub similarity: Option<f64>,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct MemoryRelationship {
    pub memory_id: i32,
    pub related_memory_id: i32,
    pub relation_type: String,
    pub confidence: f32,
    pub direction: String,
    pub created_at: DateTime<Utc>,
    pub notes: Option<String>,
    pub created_by: String,
}

// ============================================================================
// INTERNAL HELPERS
// ============================================================================

/// Row type for fetching just id + embedding blob (used by vector/hybrid search)
#[derive(sqlx::FromRow)]
struct EmbeddingRow {
    id: i32,
    embedding: Option<Vec<u8>>,
}

/// Row type for fetching id + embedding + entities (used by hybrid search)
#[derive(sqlx::FromRow)]
struct HybridRow {
    id: i32,
    embedding: Option<Vec<u8>>,
    entities_detected: Option<String>,
    namespace: String,
    tags: Option<String>,
}

pub(crate) fn blob_to_f32(blob: &[u8]) -> Vec<f32> {
    blob.chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

pub fn blob_to_f32_pub(blob: &[u8]) -> Vec<f32> {
    blob_to_f32(blob)
}

/// The text a memory's embedding is made from: the title and the fact together
/// ("Weight 305 this morning. User's weight was exactly 305 this morning.") since
/// 2026-10-25. The recall bench on a real database found the right memory in the
/// phone's top four for 21/29 questions this way against 19/29 for the fact alone
/// (labs/recall_bench). A title the content already starts with is not repeated.
pub const EMBEDDING_SCHEME: &str = "title_fact_v1";
pub fn embedding_text(title: Option<&str>, content: &str) -> String {
    match title.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) if !content.trim().to_lowercase().starts_with(&t.to_lowercase()) => format!("{}. {}", t.trim_end_matches('.'), content.trim()),
        _ => content.trim().to_string(),
    }
}

/// Once per database: when the embedding scheme changed, every memory with a title is
/// re-embedded in the background so recall and the new memories agree. The scheme in
/// use is kept in app_settings; nothing runs when it already matches.
pub async fn reembed_if_scheme_changed(pool: &SqlitePool) -> Result<usize, String> {
    let current: Option<String> = sqlx::query_scalar("SELECT value FROM app_settings WHERE key = 'memory_embedding_scheme'")
        .fetch_optional(pool).await.map_err(|e| e.to_string())?;
    if current.as_deref() == Some(EMBEDDING_SCHEME) { return Ok(0); }
    let rows: Vec<(i32, Option<String>, String)> = sqlx::query_as(
        "SELECT id, title, content FROM memories WHERE embedding IS NOT NULL AND title IS NOT NULL AND title != ''")
        .fetch_all(pool).await.map_err(|e| e.to_string())?;
    println!("[Memory] Embedding scheme {} -> {}: re-embedding {} memories", current.unwrap_or_else(|| "none".into()), EMBEDDING_SCHEME, rows.len());
    let mut done = 0usize;
    for chunk in rows.chunks(32) {
        let texts: Vec<String> = chunk.iter().map(|(_, t, c)| embedding_text(t.as_deref(), c)).collect();
        let embs = tokio::task::spawn_blocking(move || crate::llm::local_embeddings::generate_local_embeddings_batch(texts, Some(32)))
            .await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        for ((id, _, _), e) in chunk.iter().zip(embs) {
            let blob: Vec<u8> = e.iter().flat_map(|f| f.to_le_bytes()).collect();
            sqlx::query("UPDATE memories SET embedding = ? WHERE id = ?").bind(blob).bind(id).execute(pool).await.map_err(|e| e.to_string())?;
            done += 1;
        }
    }
    sqlx::query("INSERT INTO app_settings (key, value, updated_at) VALUES ('memory_embedding_scheme', ?, datetime('now')) ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at")
        .bind(EMBEDDING_SCHEME).execute(pool).await.map_err(|e| e.to_string())?;
    println!("[Memory] Re-embedded {} memories", done);
    Ok(done)
}

#[cfg(test)]
mod embedding_text_tests {
    #[test]
    fn title_joins_the_fact_once() {
        use super::embedding_text as e;
        assert_eq!(e(Some("Weight 305 this morning"), "User's weight was exactly 305 this morning."), "Weight 305 this morning. User's weight was exactly 305 this morning.");
        assert_eq!(e(Some("Keto bread: 1g carb per slice"), "Keto bread: 1g carb per slice of the brand I use."), "Keto bread: 1g carb per slice of the brand I use.");
        assert_eq!(e(None, "I park on level 3"), "I park on level 3");
        assert_eq!(e(Some("  "), "x"), "x");
    }
}

fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let na: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if na == 0.0 || nb == 0.0 { 0.0 } else { dot / (na * nb) }
}

/// Return the id of any existing memory for `user_id` whose embedding has cosine similarity
/// greater than `threshold` to `query_embedding`, or None. Replacement for the pgvector
/// `<=>` operator query — SQLite has no native vector ops, so we score in Rust.
#[allow(dead_code)]
pub async fn find_near_duplicate(
    pool: &SqlitePool,
    user_id: &str,
    query_embedding: &[f32],
    threshold: f32,
) -> Option<i32> {
    let rows: Vec<(i32, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT id, embedding FROM memories WHERE user_id = ? AND embedding IS NOT NULL",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
    .ok()?;

    for (id, blob) in rows {
        if let Some(b) = blob {
            if cosine_similarity(query_embedding, &blob_to_f32(&b)) > threshold {
                return Some(id);
            }
        }
    }
    None
}

/// Return the user's preferred name from user_profile.json, falling back to full_name.
/// Returns None if onboarding hasn't occurred yet.
pub async fn get_user_display_name(_pool: &SqlitePool, _user_id: &str) -> Option<String> {
    let path = crate::db::get_user_profile_path();
    let profile: serde_json::Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));

    let preferred = profile.get("preferred_name").and_then(|v| v.as_str()).unwrap_or("");
    if !preferred.is_empty() {
        return Some(preferred.to_string());
    }

    let full = profile.get("full_name").and_then(|v| v.as_str()).unwrap_or("");
    if !full.is_empty() {
        Some(full.to_string())
    } else {
        None
    }
}

/// The words of a name: its runs of letters and digits, in lower case.
fn name_words(name: &str) -> Vec<String> {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Whether the words of `part` stand side by side, in their order, among the words of `whole`.
fn stands_in(part: &[String], whole: &[String]) -> bool {
    !part.is_empty() && part.len() <= whole.len() && whole.windows(part.len()).any(|w| w == part)
}

/// Whether a name in the question and a name stored with a memory are the same name, or one
/// is a part of the other by whole words: "ruth" meets "Ruth Rivers", and "lake arden" meets
/// "Arden".
///
/// Until 2026-12-23 it was enough for the letters of one to stand inside the other. The
/// memory check (labs/memory_check) counted what that did in a made-up person's 250
/// memories: of 297 meetings of a question's name with a memory, 41 were letters inside
/// another word. "dana" met the stored name "Ana", "hank" met "Thanksgiving", "mr" met
/// "Mrs", and "australia" and "christmas" met the "St" of a church's name, so a question
/// about the capital of Australia had three church memories on top. A memory that meets a
/// name comes back whatever its meaning score is, which is why a wrong meeting costs a place.
fn names_meet(asked: &[String], stored: &[String]) -> bool {
    stands_in(asked, stored) || stands_in(stored, asked)
}

/// A message of at most this many words can be a follow-up.
pub const FOLLOW_UP_WORDS: usize = 8;
/// The words that point back at someone or something said before.
const POINTING_WORDS: [&str; 12] = ["he", "she", "him", "her", "his", "hers", "they", "them", "their", "theirs", "it", "its"];

/// What the memory search is given in place of a follow-up, or None for any other message.
///
/// The search goes by the message alone. "When is her birthday?" after "Tell me about my
/// sister." names nobody and says nothing of its subject, so the search found the sister's
/// memories for the first message and lost them for the second. A message of at most
/// FOLLOW_UP_WORDS words that holds no name (`names`, from the name finder) and says he, she,
/// it or they is searched together with the person's message before it.
///
/// Measured in the memory check (labs/memory_check, 2026-12-23): of the six needed memories
/// of six follow-ups, a cloud model was handed 4, a computer's own model 3 and the phone's
/// model 2; searched this way 6, 5 and 4, and no other of the 94 questions changed. Wider
/// rules cost more than they found: every message that says "it" searched this way lost a
/// needed memory of "Where do I take my truck when it needs work?", and every message
/// searched with the one before it lost 12 of 110 for a cloud model. A long message before
/// (LONG_MESSAGE_WORDS or more) is left out: none was measured.
pub fn search_text(message: &str, names: &[String], said_before: Option<&str>) -> Option<String> {
    let before = said_before?.trim();
    if before.is_empty() || !names.is_empty() {
        return None;
    }
    if message.split_whitespace().count() > FOLLOW_UP_WORDS || before.split_whitespace().count() >= LONG_MESSAGE_WORDS {
        return None;
    }
    if !name_words(message).iter().any(|w| POINTING_WORDS.contains(&w.as_str())) {
        return None;
    }
    Some(format!("{before} {}", message.trim()))
}

/// The share of the question's names that meet a name stored with the memory.
fn entity_overlap_score(entities_json: &Option<String>, query_entities: &[String]) -> f64 {
    if query_entities.is_empty() {
        return 0.0;
    }
    let stored: Vec<Vec<String>> = entities_json
        .as_ref()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
        .and_then(|v| v.as_array().cloned())
        .map(|arr| {
            arr.iter()
                .filter_map(|e| e.get("word").and_then(|w| w.as_str()).map(name_words))
                .collect()
        })
        .unwrap_or_default();

    let matches = query_entities
        .iter()
        .filter(|qe| {
            let asked = name_words(qe);
            stored.iter().any(|se| names_meet(&asked, se))
        })
        .count();

    (matches as f64) / (query_entities.len() as f64)
}

// ============================================================================
// QUERY HINTS: what a question says about where to look (2026-11-04)
// ============================================================================

/// Beyond its meaning (the embedding) and the names in it (the name finder), a question
/// carries two signals the extractor already writes on every memory: the namespace its
/// words point at ("my family" → family, "my weight" → health) and its content words,
/// which the tags on a memory often repeat ("parents", "funeral"). Neither was read at
/// recall before 2026-11-04, so "What can you tell me about my family?" scored the family
/// facts under the 0.35 line: the word "family" is in neither "Albert's parents were
/// Hermann Einstein and Pauline Koch" nor its names. Built once per question.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct QueryHints {
    /// Canonical namespaces the question's words point at; empty when it names no topic.
    pub namespaces: Vec<String>,
    /// The question's content words, lowercased and stemmed, matched against tags.
    pub words: Vec<String>,
}

/// What a namespace hint and a tag match add to the hybrid score. A hint is a nudge, not
/// a filter: the extractor files some family facts under "personal", and what someone eats
/// is filed under health as often as kitchen. Set from the hint bench (labs/recall_bench,
/// 2026-11-04): tags at 0.25 lifted seven of 46 questions on a real database and hurt one
/// by a place; the namespace boost is what finds the Einstein demo's family facts for
/// "What can you tell me about my family?" (not returned before, 2nd with 0.05, 1st with
/// 0.15), but at 0.15 it also pushed a health memory from 21st to 47th for a question
/// that read as kitchen, past the cloud limit of 30, so 0.05.
pub const NAMESPACE_BOOST: f64 = 0.05;
pub const TAG_WEIGHT: f64 = 0.25;

/// Words that mark a question as being about a namespace. Plurals are listed, the words
/// are matched whole, and a question can point at more than one namespace.
const NAMESPACE_WORDS: &[(&str, &[&str])] = &[
    ("family", &["family", "families", "mother", "mom", "mum", "father", "dad", "parent", "parents",
        "son", "sons", "daughter", "daughters", "child", "children", "kid", "kids", "brother", "brothers",
        "sister", "sisters", "sibling", "siblings", "wife", "husband", "spouse", "grandmother", "grandma",
        "grandfather", "grandpa", "grandparents", "granddaughter", "grandson", "grandchildren", "aunt",
        "uncle", "cousin", "cousins", "nephew", "niece", "relative", "relatives", "in-laws", "married",
        "marriage", "wedding", "divorce", "divorced"]),
    ("health", &["health", "healthy", "doctor", "doctors", "medical", "medicine", "medication",
        "medications", "prescription", "weight", "diet", "keto", "blood", "glucose", "ketone", "ketones",
        "symptom", "symptoms", "sick", "illness", "disease", "hospital", "therapy", "therapist", "sleep",
        "exercise", "fitness", "pain", "injury", "allergy", "allergies", "dentist",
        // what someone eats is health as much as kitchen; the extractor files it both ways
        "eat", "ate", "eating", "food", "foods", "meal", "meals", "carbs", "calories", "nutrition"]),
    ("kitchen", &["recipe", "recipes", "cook", "cooking", "cooked", "bake", "baking", "baked", "meal",
        "meals", "breakfast", "lunch", "dinner", "supper", "eat", "ate", "eating", "food", "foods",
        "grocery", "groceries", "ingredient", "ingredients", "bread", "snack", "snacks", "kitchen",
        "oven", "fridge", "carbs", "calories"]),
    ("work", &["job", "project", "projects", "meeting", "meetings", "client", "clients", "business",
        "deadline", "deadlines", "company", "boss", "colleague", "colleagues", "coworker", "coworkers",
        "office", "customer", "customers", "workplace"]),
    ("career", &["career", "hired", "hiring", "salary", "promotion", "promoted", "employer", "resume",
        "interview", "interviews", "profession", "retire", "retired", "retirement"]),
    ("education", &["school", "schools", "university", "college", "degree", "studied", "studying",
        "class", "classes", "course", "courses", "teacher", "teachers", "student", "students", "lecture",
        "exam", "exams", "homework", "graduated", "graduation"]),
    ("travel", &["travel", "traveling", "travelling", "trip", "trips", "vacation", "journey", "flight",
        "flights", "hotel", "visited", "abroad", "airport", "passport", "itinerary"]),
    ("hobbies", &["hobby", "hobbies", "game", "games", "gaming", "guitar", "piano", "band", "sailing",
        "fishing", "hunting", "garden", "gardening", "hiking", "camping", "painting", "photography",
        "chess", "knitting", "woodworking", "collecting", "collection"]),
    ("technology", &["computer", "computers", "software", "hardware", "app", "apps", "laptop", "code",
        "coding", "programming", "server", "servers", "network", "wifi", "router", "printer", "password",
        "passwords", "linux", "windows", "android"]),
    ("politics", &["politics", "political", "election", "elections", "vote", "voting", "government",
        "president", "congress", "senate", "policy"]),
    ("science", &["science", "scientific", "physics", "chemistry", "biology", "experiment", "research",
        "quantum", "relativity"]),
    ("philosophy", &["philosophy", "philosophical", "belief", "beliefs", "religion", "religious", "faith",
        "ethics", "ethical", "spiritual"]),
    ("achievements", &["award", "awards", "prize", "prizes", "achievement", "achievements",
        "accomplishment", "accomplishments", "medal", "trophy"]),
    ("biography", &["born", "childhood", "hometown", "ancestry", "ancestors", "heritage", "funeral",
        "died", "upbringing"]),
];

/// Words a question is made of that say nothing about its topic.
const QUESTION_STOP_WORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "of", "to", "in", "on", "at", "for", "with", "from", "by",
    "about", "into", "out", "up", "down", "over", "again", "than", "then", "there", "here", "this",
    "that", "these", "those", "it", "its", "i", "me", "my", "mine", "myself", "you", "your", "yours",
    "we", "our", "us", "he", "she", "they", "them", "his", "her", "their", "what", "which", "who",
    "whom", "whose", "when", "where", "why", "how", "is", "are", "was", "were", "be", "been", "being",
    "am", "do", "does", "did", "doing", "have", "has", "had", "having", "can", "could", "would",
    "should", "will", "shall", "may", "might", "must", "tell", "told", "know", "knew", "remember",
    "recall", "think", "thought", "say", "said", "like", "want", "need", "please", "something",
    "anything", "everything", "nothing", "thing", "things", "stuff", "still", "also", "really",
    "just", "much", "many", "more", "most", "any", "some", "all", "both", "each", "few", "other",
    "such", "no", "not", "nor", "only", "own", "same", "so", "too", "very", "yet", "ever", "never",
    "always", "now", "get", "got", "give", "let", "make", "made", "use", "used", "going", "go",
    "went", "come", "came", "one", "ones", "way", "lot", "lots", "kind", "sort", "far",
];

/// A word reduced for matching: lowercased, punctuation stripped, a plural ending removed.
fn stem_word(word: &str) -> String {
    let w: String = word
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '\'')
        .collect::<String>()
        .to_lowercase();
    let w = w.trim_matches(|c| c == '-' || c == '\'').to_string();
    let w = w.strip_suffix("'s").map(str::to_string).unwrap_or(w);
    let n = w.chars().count();
    if n > 4 && w.ends_with("ies") {
        format!("{}y", &w[..w.len() - 3])
    } else if n > 4 && (w.ends_with("ses") || w.ends_with("xes") || w.ends_with("shes") || w.ends_with("ches")) {
        w[..w.len() - 2].to_string()
    } else if n > 3 && w.ends_with('s') && !w.ends_with("ss") {
        w[..w.len() - 1].to_string()
    } else {
        w
    }
}

/// Read a question for the namespaces it points at and the words worth matching.
pub fn query_hints(question: &str) -> QueryHints {
    let raw: Vec<String> = question
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | '?' | '!' | ';' | ':' | '"' | '(' | ')' | '/'))
        .filter(|t| !t.is_empty())
        .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();

    let mut namespaces: Vec<String> = Vec::new();
    for (ns, markers) in NAMESPACE_WORDS {
        let hit = raw.iter().any(|t| {
            let t = t.strip_suffix("'s").unwrap_or(t);
            markers.contains(&t)
        });
        if hit && !namespaces.iter().any(|n| n == ns) {
            namespaces.push((*ns).to_string());
        }
    }

    let mut words: Vec<String> = Vec::new();
    for t in &raw {
        if QUESTION_STOP_WORDS.contains(&t.as_str()) {
            continue;
        }
        let w = stem_word(t);
        if w.chars().count() >= 3 && !QUESTION_STOP_WORDS.contains(&w.as_str()) && !words.contains(&w) {
            words.push(w);
        }
    }
    QueryHints { namespaces, words }
}

/// Fraction of the question's words that appear in a memory's tags (a tag is one or
/// more words; each is stemmed the same way as the question).
fn tag_overlap_score(tags_json: &Option<String>, words: &[String]) -> f64 {
    if words.is_empty() {
        return 0.0;
    }
    let tag_words: Vec<String> = tags_json
        .as_ref()
        .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
        .map(|tags| {
            tags.iter()
                .flat_map(|t| t.split(|c: char| c.is_whitespace() || c == '-' || c == '_' || c == '/').map(stem_word).collect::<Vec<_>>())
                .filter(|w| !w.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if tag_words.is_empty() {
        return 0.0;
    }
    let matches = words.iter().filter(|w| tag_words.contains(w)).count();
    (matches as f64) / (words.len() as f64)
}

/// The hybrid score of one memory for one question. `semantic` is the cosine between the
/// embeddings, `entity` the share of the question's names found in the memory (60/40 blend
/// when any name matches, meaning alone otherwise, as since 2025), `namespace_hit` whether
/// the memory sits in a namespace the question points at, `tag_overlap` the share of the
/// question's words found in the memory's tags. The two hint terms are added on top, so a
/// memory just under the threshold on meaning gets in when the question names its topic.
pub fn hybrid_score(semantic: f64, entity: f64, namespace_hit: bool, tag_overlap: f64, namespace_boost: f64, tag_weight: f64) -> f64 {
    let base = if entity > 0.0 { (entity * 0.6) + (semantic * 0.4) } else { semantic };
    base + if namespace_hit { namespace_boost } else { 0.0 } + tag_weight * tag_overlap
}

/// For the bench: the share of a question's words found in these tags.
#[cfg(test)]
pub fn tag_overlap_score_pub(tags_json: &Option<String>, words: &[String]) -> f64 {
    tag_overlap_score(tags_json, words)
}

/// For the memory check: the share of a question's names found among a memory's names.
#[cfg(test)]
pub fn entity_overlap_score_pub(entities_json: &Option<String>, query_entities: &[String]) -> f64 {
    entity_overlap_score(entities_json, query_entities)
}

#[cfg(test)]
mod name_tests {
    use super::*;

    fn stored(names: &[&str]) -> Option<String> {
        Some(serde_json::json!(names.iter().map(|n| serde_json::json!({ "word": n })).collect::<Vec<_>>()).to_string())
    }
    fn asked(names: &[&str]) -> Vec<String> { names.iter().map(|n| n.to_string()).collect() }

    /// A name meets a stored name by whole words, in either direction.
    #[test]
    fn a_name_meets_a_stored_name_by_whole_words() {
        assert_eq!(entity_overlap_score(&stored(&["Ruth Rivers"]), &asked(&["ruth"])), 1.0);
        assert_eq!(entity_overlap_score(&stored(&["Arden"]), &asked(&["lake arden"])), 1.0);
        assert_eq!(entity_overlap_score(&stored(&["Ruth"]), &asked(&["ruth's"])), 1.0);
        assert_eq!(entity_overlap_score(&stored(&["St. Anne"]), &asked(&["st anne"])), 1.0);
        assert_eq!(entity_overlap_score(&stored(&["Ruth", "Biscuit"]), &asked(&["ruth", "walt"])), 0.5);
    }

    /// Letters inside another word are not a meeting (the cases the memory check counted).
    #[test]
    fn letters_inside_another_word_are_no_meeting() {
        assert_eq!(entity_overlap_score(&stored(&["Ana"]), &asked(&["dana"])), 0.0);
        assert_eq!(entity_overlap_score(&stored(&["Thanksgiving"]), &asked(&["hank"])), 0.0);
        assert_eq!(entity_overlap_score(&stored(&["Mrs"]), &asked(&["mr"])), 0.0);
        assert_eq!(entity_overlap_score(&stored(&["St"]), &asked(&["australia"])), 0.0);
        assert_eq!(entity_overlap_score(&stored(&["Driftwood"]), &asked(&["dr"])), 0.0);
        // words in another order, or with a word between them, are not the name either
        assert_eq!(entity_overlap_score(&stored(&["Rivers Ruth"]), &asked(&["ruth rivers"])), 0.0);
        assert_eq!(entity_overlap_score(&stored(&["Ruth Ann Rivers"]), &asked(&["ruth rivers"])), 0.0);
    }

    #[test]
    fn no_names_no_score() {
        assert_eq!(entity_overlap_score(&stored(&["Ruth"]), &[]), 0.0);
        assert_eq!(entity_overlap_score(&None, &asked(&["ruth"])), 0.0);
        assert_eq!(entity_overlap_score(&stored(&["..."]), &asked(&["ruth"])), 0.0);
        assert_eq!(entity_overlap_score(&stored(&["Ruth"]), &asked(&["?"])), 0.0);
    }

    /// A short follow-up that points back is searched with the message before it; nothing else is.
    #[test]
    fn a_short_follow_up_is_searched_with_the_message_before() {
        let nobody: Vec<String> = Vec::new();
        assert_eq!(search_text("When is her birthday?", &nobody, Some("Tell me about my sister.")).as_deref(),
            Some("Tell me about my sister. When is her birthday?"));
        assert_eq!(search_text("How old is it?", &nobody, Some(" What do I drive? ")).as_deref(), Some("What do I drive? How old is it?"));
        assert_eq!(search_text("And what's it called?", &nobody, Some("Do I have a dog?")).as_deref(), Some("Do I have a dog? And what's it called?"));
        // it names someone
        assert_eq!(search_text("When is Ruth's birthday?", &asked(&["ruth"]), Some("Tell me about my sister.")), None);
        // it points at nothing
        assert_eq!(search_text("What's for dinner?", &nobody, Some("Tell me about my sister.")), None);
        // it is no short message
        assert_eq!(search_text("Where do I take my truck when it needs work on the brakes?", &nobody, Some("Good morning.")), None);
        // nothing was said before
        assert_eq!(search_text("When is her birthday?", &nobody, None), None);
        assert_eq!(search_text("When is her birthday?", &nobody, Some("  ")), None);
        // a long message before is left out
        let long = vec!["word"; LONG_MESSAGE_WORDS].join(" ");
        assert_eq!(search_text("When is her birthday?", &nobody, Some(&long)), None);
    }

    /// A linked memory comes along unless it was replaced, is finished, or has run out.
    #[tokio::test]
    async fn a_link_does_not_bring_back_a_memory_that_ran_out() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let mut ids = Vec::new();
        for (title, fact) in [
            ("Ruth's visit", "Sam's sister Ruth visits in March."),
            ("Ruth's train", "Ruth arrives by train on Friday."),
            ("Ruth's dog", "Ruth has a dog named Biscuit."),
            ("Ruth's old address", "Ruth lives in Dover."),
            ("The guest room", "Sam painted the guest room for Ruth's visit."),
        ] {
            ids.push(insert_memory(&pool, Some(title), fact, Some("conversation"), Some("talk-1"), None, None, None,
                Some("sam"), "family", true, false, None, None, None, None).await.unwrap());
        }
        for other in &ids[1..] {
            create_memory_link(&pool, ids[0], *other, "related", 0.8, None, "system").await.unwrap();
        }
        // the train ran out yesterday, the dog runs out tomorrow, the old address was replaced, the room is finished
        let now = Utc::now();
        sqlx::query("UPDATE memories SET is_ephemeral = 1, expires_at = ? WHERE id = ?").bind(now - chrono::Duration::days(1)).bind(ids[1]).execute(&pool).await.unwrap();
        sqlx::query("UPDATE memories SET is_ephemeral = 1, expires_at = ? WHERE id = ?").bind(now + chrono::Duration::days(1)).bind(ids[2]).execute(&pool).await.unwrap();
        set_temporal_status(&pool, ids[3], Some("superseded")).await.unwrap();
        set_temporal_status(&pool, ids[4], Some("completed")).await.unwrap();

        let found = vec![get_memory(&pool, ids[0]).await.unwrap().unwrap()];
        let linked: Vec<i32> = linked_to(&pool, &found).await.iter().map(|m| m.id).collect();
        assert_eq!(linked, vec![ids[2]]);
    }
}

/// Fetch full Memory rows for a list of IDs (similarity field left as None, set by caller).
async fn fetch_memories_by_ids(
    pool: &SqlitePool,
    ids: &[i32],
) -> Result<Vec<Memory>, sqlx::Error> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
    let sql = format!(
        "SELECT id, title, content, source_type, session_id, created_at, updated_at, tags,
                parent_scroll_id, chunk_index, user_id, namespace,
                is_syncable, is_shareable, event_type,
                CASE WHEN length(event_date) = 10 THEN event_date || 'T00:00:00+00:00' ELSE event_date END AS event_date,
                link_count, is_ephemeral, expires_at, entities_detected, original_text, temporal_status
         FROM memories WHERE id IN ({})",
        placeholders
    );
    let mut query = sqlx::query_as::<_, Memory>(&sql);
    for id in ids {
        query = query.bind(id);
    }
    query.fetch_all(pool).await
}

// ============================================================================
// VECTOR SEARCH
// ============================================================================

/// Search for similar memories using vector similarity (Rust-side cosine computation).
/// Returns only memories with similarity >= 0.50.
#[allow(dead_code)]
pub async fn vector_search(
    pool: &SqlitePool,
    query_embedding: Vec<f32>,
    user_id: Option<&str>,
    session_id: Option<&str>,
    namespace: Option<&str>,
    limit: i32,
) -> Result<Vec<Memory>, sqlx::Error> {
    const MIN_SIMILARITY: f64 = 0.50;

    println!(
        "[VectorSearch] MIN_SIMILARITY={} (Rust-side cosine)",
        MIN_SIMILARITY
    );

    // Step 1: fetch (id, embedding_blob) for all candidates matching filters
    let mut sql =
        String::from("SELECT id, embedding FROM memories WHERE embedding IS NOT NULL");
    if user_id.is_some() {
        sql.push_str(" AND user_id = ?");
    }
    if session_id.is_some() {
        sql.push_str(" AND session_id = ?");
    }
    if namespace.is_some() {
        sql.push_str(" AND namespace = ?");
    }

    let mut q = sqlx::query_as::<_, EmbeddingRow>(&sql);
    if let Some(uid) = user_id {
        q = q.bind(uid);
    }
    if let Some(sid) = session_id {
        q = q.bind(sid);
    }
    if let Some(ns) = namespace {
        q = q.bind(ns);
    }
    let rows = q.fetch_all(pool).await?;

    // Step 2: score in Rust
    let mut scored: Vec<(i32, f64)> = rows
        .iter()
        .filter_map(|r| {
            let blob = r.embedding.as_ref()?;
            let sim = cosine_similarity(&query_embedding, &blob_to_f32(blob)) as f64;
            if sim >= MIN_SIMILARITY { Some((r.id, sim)) } else { None }
        })
        .collect();

    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
    scored.truncate(limit as usize);

    // Step 3: fetch full rows for top IDs
    let id_scores: HashMap<i32, f64> = scored.iter().cloned().collect();
    let ids: Vec<i32> = scored.iter().map(|(id, _)| *id).collect();

    let mut memories = fetch_memories_by_ids(pool, &ids).await?;
    for m in &mut memories {
        m.similarity = id_scores.get(&m.id).copied();
    }
    memories.sort_by(|a, b| b.similarity.partial_cmp(&a.similarity).unwrap_or(Ordering::Equal));

    println!("[VectorSearch] Returned {} memories:", memories.len());
    for (i, m) in memories.iter().enumerate() {
        if let Some(sim) = m.similarity {
            println!(
                "  [{}] Memory {} - Similarity: {:.3} ({}%)",
                i + 1,
                m.id,
                sim,
                (sim * 100.0) as i32
            );
        }
    }

    Ok(memories)
}

// ============================================================================
// HYBRID SEARCH
// ============================================================================

/// Hybrid search combining entity matching + semantic similarity (Rust-side).
///
/// Scoring: entity_overlap * 0.6 + semantic_similarity * 0.4 when entities match,
/// pure semantic similarity otherwise.  Threshold: 0.35.
///
/// Vector search is a linear scan: all candidate rows are fetched from SQLite and
/// cosine similarity is computed in Rust. This is correct and fast at typical personal
/// memory counts. At very large scale (hundreds of thousands of memories), sqlite-vec
/// would replace this with an indexed ANN search — see ROADMAP.md.
#[allow(dead_code)]
pub async fn hybrid_search(
    pool: &SqlitePool,
    query_embedding: Vec<f32>,
    query_entities: Vec<String>,
    hints: &QueryHints,
    user_id: Option<&str>,
    session_id: Option<&str>,
    namespace: Option<&str>,
    limit: i32,
) -> Result<Vec<Memory>, sqlx::Error> {
    hybrid_search_multi(pool, &[query_embedding], query_entities, hints, user_id, session_id, namespace, limit).await
}

/// A long message is searched by its parts as well as whole (2026-11-12). A 114-word
/// question about a hair routine, embedded as one text, scored every hair memory under
/// the 0.35 line and recalled nothing; the 20-word fact the pipeline extracted from the
/// same message scored them at 58-62%. Messages under LONG_MESSAGE_WORDS get no parts.
/// Sentences are grouped in order until a part holds CHUNK_WORDS words, or a sixth of
/// the message for a very long one, so a message yields about MAX_CHUNKS parts at most;
/// a run-on sentence with no punctuation (dictation) is cut by words. The parts are
/// embedded on the device like the message, about 0.4 s each on a phone.
pub const LONG_MESSAGE_WORDS: usize = 40;
pub const CHUNK_WORDS: usize = 20;
pub const MAX_CHUNKS: usize = 6;
pub fn recall_chunks(message: &str) -> Vec<String> {
    let words = message.split_whitespace().count();
    if words < LONG_MESSAGE_WORDS { return Vec::new(); }
    let target = CHUNK_WORDS.max((words + MAX_CHUNKS - 1) / MAX_CHUNKS);
    // Sentences, with a run-on sentence cut into pieces of `target` words.
    let mut pieces: Vec<String> = Vec::new();
    for sentence in message.split_inclusive(|c: char| matches!(c, '.' | '?' | '!' | '\n')) {
        // A stray "." from an ellipsis is not a word.
        let ws: Vec<&str> = sentence.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).collect();
        if ws.is_empty() { continue; }
        if ws.len() > 2 * target {
            for w in ws.chunks(target) { pieces.push(w.join(" ")); }
        } else {
            pieces.push(ws.join(" "));
        }
    }
    let mut chunks: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut current_words = 0;
    for piece in pieces {
        let n = piece.split_whitespace().count();
        if !current.is_empty() { current.push(' '); }
        current.push_str(&piece);
        current_words += n;
        if current_words >= target {
            chunks.push(std::mem::take(&mut current));
            current_words = 0;
        }
    }
    if current_words >= 4 {
        chunks.push(current);
    } else if !current.is_empty() {
        if let Some(last) = chunks.last_mut() { last.push(' '); last.push_str(&current); }
    }
    chunks
}

/// A memory's meaning score against the query texts: the message first, then its parts.
/// `combine_similarity` says how the message's own score and the best part's are joined.
pub fn best_similarity(queries: &[Vec<f32>], memory: &[f32]) -> f64 {
    let Some((whole, parts)) = queries.split_first() else { return 0.0 };
    let whole = cosine_similarity(whole, memory) as f64;
    let best_part = parts.iter().map(|q| cosine_similarity(q, memory) as f64).fold(f64::MIN, f64::max);
    if parts.is_empty() { whole } else { combine_similarity(whole, best_part) }
}

/// How the message's own similarity and its best part's are joined: their mean. Measured
/// on chunk_bench 2026-11-12: the better of the two rescued the 114-word hair question
/// (not returned at all, then rank 2) but let a part about test strips push the expected
/// keto-reading memory from rank 1 to 6 on the 51 older questions; the mean rescued the
/// hair question to rank 1 and changed no other rank (docs/BENCHMARKS.md, section 2).
pub fn combine_similarity(whole: f64, best_part: f64) -> f64 {
    (whole + best_part) / 2.0
}

/// `hybrid_search` with several query embeddings: the message and its parts (see
/// `recall_chunks`). A memory's semantic score is its best against any of them.
#[allow(clippy::too_many_arguments)]
pub async fn hybrid_search_multi(
    pool: &SqlitePool,
    query_embeddings: &[Vec<f32>],
    query_entities: Vec<String>,
    hints: &QueryHints,
    user_id: Option<&str>,
    session_id: Option<&str>,
    namespace: Option<&str>,
    limit: i32,
) -> Result<Vec<Memory>, sqlx::Error> {
    const MIN_SIMILARITY: f64 = 0.35;

    let query_entities_lower: Vec<String> =
        query_entities.iter().map(|e| e.to_lowercase()).collect();

    // Step 1: fetch candidates that have an embedding or entity data
    let mut sql = String::from(
        "SELECT id, embedding, entities_detected, namespace, tags FROM memories \
         WHERE (embedding IS NOT NULL OR (entities_detected IS NOT NULL AND entities_detected != '[]')) \
         AND (temporal_status IS NULL OR temporal_status NOT IN ('superseded', 'completed')) \
         AND (expires_at IS NULL OR substr(expires_at, 1, 10) >= date('now'))",
    );
    // Exclude system memories EXCEPT when explicitly searching the system user.
    // Zynkbot system-doc queries pass user_id = "system"; without this guard the
    // blanket `user_id != 'system'` contradicted the caller's `user_id = 'system'`
    // filter and returned 0 rows for every Zynkbot question.
    if user_id != Some("system") {
        sql.push_str(" AND user_id != 'system'");
    }
    if user_id.is_some() {
        sql.push_str(" AND user_id = ?");
    }
    if session_id.is_some() {
        sql.push_str(" AND session_id = ?");
    }
    if namespace.is_some() {
        sql.push_str(" AND namespace = ?");
    }

    let mut q = sqlx::query_as::<_, HybridRow>(&sql);
    if let Some(uid) = user_id {
        q = q.bind(uid);
    }
    if let Some(sid) = session_id {
        q = q.bind(sid);
    }
    if let Some(ns) = namespace {
        q = q.bind(ns);
    }
    let rows = q.fetch_all(pool).await?;

    // Step 2: score in Rust
    let mut scored: Vec<(i32, f64)> = rows
        .iter()
        .filter_map(|r| {
            let semantic = r
                .embedding
                .as_ref()
                .map(|b| best_similarity(query_embeddings, &blob_to_f32(b)))
                .unwrap_or(0.0);

            let entity =
                entity_overlap_score(&r.entities_detected, &query_entities_lower);
            let namespace_hit = hints.namespaces.iter().any(|n| *n == r.namespace);
            let tags = tag_overlap_score(&r.tags, &hints.words);
            let score = hybrid_score(semantic, entity, namespace_hit, tags, NAMESPACE_BOOST, TAG_WEIGHT);

            if score >= MIN_SIMILARITY || entity > 0.0 {
                Some((r.id, score))
            } else {
                None
            }
        })
        .collect();

    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
    scored.truncate(limit as usize);

    // Step 3: fetch full rows for top IDs
    let id_scores: HashMap<i32, f64> = scored.iter().cloned().collect();
    let ids: Vec<i32> = scored.iter().map(|(id, _)| *id).collect();

    let mut memories = fetch_memories_by_ids(pool, &ids).await?;
    for m in &mut memories {
        m.similarity = id_scores.get(&m.id).copied();
    }
    memories.sort_by(|a, b| b.similarity.partial_cmp(&a.similarity).unwrap_or(Ordering::Equal));

    if query_embeddings.len() > 1 {
        println!("[HybridSearch] Searched with the message and {} parts of it", query_embeddings.len() - 1);
    }
    println!("[HybridSearch] Returned {} memories:", memories.len());
    for (i, m) in memories.iter().enumerate() {
        if let Some(sim) = m.similarity {
            println!(
                "  [{}] Memory {} - Score: {:.3} ({}%) - {}",
                i + 1,
                m.id,
                sim,
                (sim * 100.0) as i32,
                m.title.as_ref().unwrap_or(&"(no title)".to_string())
            );
        }
    }

    Ok(memories)
}

// ============================================================================
// The steps of recall around the search, shared by the reply path and the memory check
// ============================================================================
// Moved here from `commands/chat.rs` as they stood (2026-12-23), so that the memory check
// (`memory_check.rs`, labs/memory_check) runs the same code a reply runs.

/// The names picked out of a message, without the words that are no names: stop words
/// dilute the entity overlap score in hybrid search.
pub fn meaningful_names(all_entities: Vec<String>) -> Vec<String> {
    let stop_words: std::collections::HashSet<&str> = vec![
        "i", "me", "my", "myself", "we", "our", "ours", "ourselves", "you", "your", "yours",
        "yourself", "yourselves", "he", "him", "his", "himself", "she", "her", "hers", "herself",
        "it", "its", "itself", "they", "them", "their", "theirs", "themselves",
        "what", "which", "who", "whom", "this", "that", "these", "those",
        "am", "is", "are", "was", "were", "be", "been", "being", "have", "has", "had", "having",
        "do", "does", "did", "doing", "a", "an", "the", "and", "but", "if", "or", "because", "as",
        "until", "while", "of", "at", "by", "for", "with", "about", "against", "between", "into",
        "through", "during", "before", "after", "above", "below", "to", "from", "up", "down", "in",
        "out", "on", "off", "over", "under", "again", "further", "then", "once",
        "here", "there", "when", "where", "why", "how", "all", "both", "each", "few", "more", "most",
        "other", "some", "such", "no", "nor", "not", "only", "own", "same", "so", "than", "too",
        "very", "s", "t", "can", "will", "just", "don", "should", "now",
        ".", ",", "!", "?", ";", ":", "-", "'", "\"",
        // Add common words that aren't meaningful as entities
        "never", "always", "anything", "something", "nothing", "everything",
        // Contractions the fallback extractor let through as names ("i'm", 2026-11-12)
        "i'm", "i've", "i'd", "i'll", "it's", "that's", "there's", "what's", "let's", "don't", "can't",
        "didn't", "won't", "isn't", "wasn't", "you're", "we're", "they're", "im", "ive", "dont",
    ].into_iter().collect();

    all_entities
        .into_iter()
        .filter(|e| !stop_words.contains(e.as_str()) && e.len() > 1)  // Keep entities longer than 1 char
        .collect()
}

/// What recall may hand over of the search's result for a question that is not about
/// Zynkbot itself: none of Zynkbot's built-in texts, and no rows of a kit's list.
pub fn the_persons_own(recalled_memories: Vec<Memory>) -> Vec<Memory> {
    recalled_memories.into_iter()
        .filter(|m| m.namespace != "_zynkbot")
        // Food log entries are not recalled as memories: there are several a day, and the
        // Diet block carries the day and the week when the snap-in is on (2026-12-06).
        .filter(|m| crate::kits::shown_as_memory(&m.namespace, m.source_type.as_deref()))
        .collect()
}

/// ONE-HOP GRAPH TRAVERSAL: For each recalled memory, pull in all directly
/// linked memories regardless of relation type (related, contradicts, updates,
/// resolves), skipping memories a newer one has replaced, ones that are finished, and ones
/// whose time has run out. Links are sorted by confidence so the
/// strongest associations are included first. Capped at 8 hop-memories total to
/// bound prompt size; build_memory_context enforces the final per-model limit.
pub async fn linked_to(pool: &SqlitePool, recalled_memories: &[Memory]) -> Vec<Memory> {
    const MAX_HOP_MEMORIES: usize = 8;
    let mut linked_memories: Vec<Memory> = Vec::new();
    let already_included_ids: std::collections::HashSet<i32> = recalled_memories.iter()
        .map(|m| m.id)
        .collect();
    let mut already_included_content: std::collections::HashSet<String> = recalled_memories.iter()
        .map(|m| m.content.clone())
        .collect();

    'outer: for mem in recalled_memories {
        if let Ok(mut links) = get_memory_links(pool, mem.id).await {
            // Strongest links first so the cap preserves the most meaningful ones
            links.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal));
            for link in links {
                if linked_memories.len() >= MAX_HOP_MEMORIES {
                    break 'outer;
                }
                let linked_id = if link.source_memory_id == mem.id {
                    link.target_memory_id
                } else {
                    link.source_memory_id
                };
                if already_included_ids.contains(&linked_id)
                    || linked_memories.iter().any(|m| m.id == linked_id)
                {
                    continue;
                }
                if let Ok(Some(linked_mem)) = get_memory(pool, linked_id).await {
                    if matches!(linked_mem.temporal_status.as_deref(), Some("superseded") | Some("completed")) {
                        continue;
                    }
                    // A passing memory whose day is over is no longer found by the search
                    // (`hybrid_search_multi`, by the same day). Until 2026-12-23 a link still
                    // brought it back: in the memory check (labs/memory_check) 93 run-out
                    // memories stood in the lists under the replies to 94 questions, and 5
                    // were handed to a cloud model.
                    if linked_mem.expires_at.map_or(false, |at| at.date_naive() < Utc::now().date_naive()) {
                        continue;
                    }
                    if already_included_content.contains(&linked_mem.content) {
                        continue;
                    }
                    println!("[RUST] 🔗 Graph traversal: memory #{} → linked #{} ({:?}) via '{}' (conf {:.2})",
                        mem.id, linked_id, linked_mem.title, link.relation_type, link.confidence);
                    already_included_content.insert(linked_mem.content.clone());
                    linked_memories.push(linked_mem);
                }
            }
        }
    }

    if !linked_memories.is_empty() {
        println!("[RUST] ✅ Graph traversal added {} linked memories", linked_memories.len());
    }
    linked_memories
}

// ============================================================================
// CRUD — list / get / delete
// ============================================================================

/// List all memories (no vector search, just filtering).
#[allow(dead_code)]
pub async fn list_memories(
    pool: &SqlitePool,
    user_id: Option<&str>,
    session_id: Option<&str>,
    namespace: Option<&str>,
) -> Result<Vec<Memory>, sqlx::Error> {
    let mut sql = String::from(
        "SELECT id, title, content, source_type, session_id, created_at, updated_at, tags,
                parent_scroll_id, chunk_index, user_id, namespace,
                is_syncable, is_shareable, event_type,
                CASE WHEN length(event_date) = 10 THEN event_date || 'T00:00:00+00:00' ELSE event_date END AS event_date,
                link_count, is_ephemeral, expires_at, entities_detected, original_text, temporal_status
         FROM memories WHERE user_id != 'system'",
    );

    if user_id.is_some() {
        sql.push_str(" AND user_id = ?");
    }
    if session_id.is_some() {
        sql.push_str(" AND session_id = ?");
    }
    if namespace.is_some() {
        sql.push_str(" AND namespace = ?");
    }
    sql.push_str(" ORDER BY datetime(created_at) DESC");

    let mut query = sqlx::query_as::<_, Memory>(&sql);
    if let Some(uid) = user_id {
        query = query.bind(uid);
    }
    if let Some(sid) = session_id {
        query = query.bind(sid);
    }
    if let Some(ns) = namespace {
        query = query.bind(ns);
    }

    query.fetch_all(pool).await
}

/// Get a single memory by ID.
pub async fn get_memory(
    pool: &SqlitePool,
    memory_id: i32,
) -> Result<Option<Memory>, sqlx::Error> {
    sqlx::query_as::<_, Memory>(
        "SELECT id, title, content, source_type, session_id, created_at, updated_at, tags,
                parent_scroll_id, chunk_index, user_id, namespace,
                is_syncable, is_shareable, event_type,
                CASE WHEN length(event_date) = 10 THEN event_date || 'T00:00:00+00:00' ELSE event_date END AS event_date,
                link_count, is_ephemeral, expires_at, entities_detected, original_text, temporal_status
         FROM memories WHERE id = ?",
    )
    .bind(memory_id)
    .fetch_optional(pool)
    .await
}

/// Delete a memory by ID.
#[allow(dead_code)]
pub async fn delete_memory(
    pool: &SqlitePool,
    memory_id: i32,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM memories WHERE id = ?")
        .bind(memory_id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

// ============================================================================
// INSERT / UPDATE
// ============================================================================

/// Insert a new memory into the database.
#[allow(dead_code)]
#[allow(clippy::too_many_arguments)]
pub async fn insert_memory(
    pool: &SqlitePool,
    title: Option<&str>,
    content: &str,
    source_type: Option<&str>,
    session_id: Option<&str>,
    embedding: Option<Vec<f32>>,
    parent_scroll_id: Option<i32>,
    chunk_index: Option<i32>,
    user_id: Option<&str>,
    namespace: &str,
    is_syncable: bool,
    is_shareable: bool,
    entities_detected: Option<serde_json::Value>,
    event_type: Option<&str>,
    event_date: Option<DateTime<Utc>>,
    original_text: Option<&str>,
) -> Result<i32, sqlx::Error> {
    let embedding_vec: Option<Vec<u8>> = embedding
        .map(|v| v.iter().flat_map(|f| f.to_le_bytes()).collect());

    let result = sqlx::query_scalar::<_, i32>(
        "INSERT INTO memories (
            title, content, source_type, session_id, embedding,
            parent_scroll_id, chunk_index, user_id, namespace,
            is_syncable, is_shareable, entities_detected, event_type, event_date,
            original_text
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        RETURNING id",
    )
    .bind(title)
    .bind(content)
    .bind(source_type)
    .bind(session_id)
    .bind(embedding_vec)
    .bind(parent_scroll_id)
    .bind(chunk_index)
    .bind(user_id)
    .bind(namespace)
    .bind(is_syncable)
    .bind(is_shareable)
    // The column takes no NULL, and its default of '[]' does not apply to a NULL that is
    // handed over. A caller with no list (the explanation typed on the card about two
    // stored memories, KI-245) was refused by the database: it gets the empty list.
    .bind(entities_detected.unwrap_or_else(|| serde_json::json!([])))
    .bind(event_type)
    .bind(event_date)
    .bind(original_text)
    .fetch_one(pool)
    .await?;

    Ok(result)
}

/// Update an existing memory's title and/or content.
#[allow(dead_code)]
pub async fn update_memory(
    pool: &SqlitePool,
    memory_id: i32,
    title: Option<&str>,
    content: Option<&str>,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE memories
         SET title = COALESCE(?, title),
             content = COALESCE(?, content)
         WHERE id = ?",
    )
    .bind(title)
    .bind(content)
    .bind(memory_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

// ============================================================================
// MEMORY LINKS — Semantic Relationship Graph
// ============================================================================

/// Get all links for a specific memory (bidirectional, via memory_relationships view).
pub async fn get_memory_relationships(
    pool: &SqlitePool,
    memory_id: i32,
) -> Result<Vec<MemoryRelationship>, sqlx::Error> {
    sqlx::query_as::<_, MemoryRelationship>(
        "SELECT memory_id, related_memory_id, relation_type,
                confidence, direction, created_at, notes, created_by
         FROM memory_relationships
         WHERE memory_id = ?
         ORDER BY datetime(created_at) DESC",
    )
    .bind(memory_id)
    .fetch_all(pool)
    .await
}

/// Get all direct links for a memory (raw memory_links table, both directions).
#[allow(dead_code)]
pub async fn get_memory_links(
    pool: &SqlitePool,
    memory_id: i32,
) -> Result<Vec<MemoryLink>, sqlx::Error> {
    sqlx::query_as::<_, MemoryLink>(
        "SELECT id, source_memory_id, target_memory_id, relation_type,
                confidence, created_at, notes, created_by
         FROM memory_links
         WHERE source_memory_id = ? OR target_memory_id = ?
         ORDER BY datetime(created_at) DESC",
    )
    .bind(memory_id)
    .bind(memory_id)
    .fetch_all(pool)
    .await
}

/// The relationship types the app stores (migration 0022, 2026-10-23). Each one makes
/// the app do something different: "contradicts" asks the user, "updates" replaces an
/// older memory and keeps it as history, "related" pulls the linked memory into recall,
/// "resolves" is the user's own explanation of a settled conflict.
pub const RELATION_TYPES: [&str; 4] = ["contradicts", "updates", "related", "resolves"];

/// The stored name for a relationship type, including the names used before 0022 (an
/// older device may still send them). `None` for a type that is no longer stored.
pub fn normalize_relation_type(t: &str) -> Option<&'static str> {
    match t {
        "contradicts" => Some("contradicts"),
        "updates" => Some("updates"),
        "related" | "supports" | "elaborates" | "caused_by" => Some("related"),
        "resolves" => Some("resolves"),
        _ => None,
    }
}

/// Mark a memory as replaced by a newer one (`Some("superseded")`) or current again
/// (`None`). Bumps updated_at so the change syncs.
pub async fn set_temporal_status(pool: &SqlitePool, memory_id: i32, status: Option<&str>) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE memories SET temporal_status = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(status)
        .bind(memory_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Create a new memory link (semantic relationship).
#[allow(dead_code)]
pub async fn create_memory_link(
    pool: &SqlitePool,
    source_memory_id: i32,
    target_memory_id: i32,
    relation_type: &str,
    confidence: f32,
    notes: Option<&str>,
    created_by: &str,
) -> Result<i32, sqlx::Error> {
    if !RELATION_TYPES.contains(&relation_type) {
        return Err(sqlx::Error::Protocol(format!(
            "Invalid relation_type: {}. Must be one of: {:?}",
            relation_type, RELATION_TYPES
        )));
    }
    if !(0.0..=1.0).contains(&confidence) {
        return Err(sqlx::Error::Protocol(format!(
            "Invalid confidence: {}. Must be between 0.0 and 1.0",
            confidence
        )));
    }

    let link_id = sqlx::query_scalar::<_, i32>(
        "INSERT INTO memory_links
         (source_memory_id, target_memory_id, relation_type, confidence, notes, created_by)
         VALUES (?, ?, ?, ?, ?, ?)
         RETURNING id",
    )
    .bind(source_memory_id)
    .bind(target_memory_id)
    .bind(relation_type)
    .bind(confidence)
    .bind(notes)
    .bind(created_by)
    .fetch_one(pool)
    .await?;

    sqlx::query(
        "UPDATE memories SET updated_at = datetime('now') WHERE id = ?",
    )
    .bind(source_memory_id)
    .execute(pool)
    .await?;

    Ok(link_id)
}

/// Delete a memory link by ID.
#[allow(dead_code)]
pub async fn delete_memory_link(
    pool: &SqlitePool,
    link_id: i32,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM memory_links WHERE id = ?")
        .bind(link_id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

/// Get full memory graph for a memory (includes content of related memories).
/// Currently supports depth=1 (direct connections only).
#[allow(dead_code)]
pub async fn get_memory_graph(
    pool: &SqlitePool,
    memory_id: i32,
    _depth: i32,
) -> Result<Vec<(MemoryRelationship, Memory)>, sqlx::Error> {
    let relationships = get_memory_relationships(pool, memory_id).await?;
    let mut graph_data = Vec::new();
    for rel in relationships {
        if let Some(related_memory) = get_memory(pool, rel.related_memory_id).await? {
            graph_data.push((rel, related_memory));
        }
    }
    Ok(graph_data)
}


/// Fields the decision call now supplies (2026-09-07): tags, tone, and a
/// possibly better event date / namespace than the NLP guess. Applied after
/// insert so the many `insert_memory` callers keep their signature.
pub async fn set_memory_extras(
    pool: &SqlitePool,
    memory_id: i32,
    tags: &[String],
    sentiment_label: &str,
    sentiment_score: f64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE memories SET tags = ?, sentiment_label = ?, sentiment_score = ? WHERE id = ?")
        .bind(serde_json::to_string(tags).unwrap_or_else(|_| "[]".to_string()))
        .bind(sentiment_label)
        .bind(sentiment_score)
        .bind(memory_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// One row per named thing in a memory (memory_entities, migration 0011).
pub async fn insert_memory_entities(
    pool: &SqlitePool,
    memory_id: i32,
    entities: &[crate::memory_extras::EntityOut],
) -> Result<usize, sqlx::Error> {
    let mut n = 0;
    for e in entities {
        let canonical = e.name.trim().to_lowercase();
        let r = sqlx::query(
            "INSERT OR IGNORE INTO memory_entities (memory_id, name, canonical, kind) VALUES (?, ?, ?, ?)",
        )
        .bind(memory_id)
        .bind(e.name.trim())
        .bind(&canonical)
        .bind(&e.kind)
        .execute(pool)
        .await?;
        n += r.rows_affected() as usize;
    }
    Ok(n)
}

/// Write a raised card down so it survives the window being gone (migration 0024).
pub async fn insert_memory_card(pool: &SqlitePool, user_id: &str, session_id: &str, payload: &serde_json::Value) -> Result<i64, sqlx::Error> {
    let stored = payload.get("stored_memory_id").and_then(|v| v.as_i64());
    let conflicting = payload.pointer("/memoryA/id").and_then(|v| v.as_i64());
    let r = sqlx::query(
        "INSERT INTO memory_cards (user_id, session_id, stored_memory_id, conflicting_memory_id, payload_json) VALUES (?, ?, ?, ?, ?)")
        .bind(user_id).bind(session_id).bind(stored).bind(conflicting).bind(payload.to_string())
        .execute(pool).await?;
    Ok(r.last_insert_rowid())
}

#[cfg(test)]
mod query_hint_tests {
    use super::*;

    #[test]
    fn a_family_question_points_at_family_and_keeps_its_topic_words() {
        let h = query_hints("What can you tell me about my family?");
        assert_eq!(h.namespaces, vec!["family"]);
        assert_eq!(h.words, vec!["family"]);
        let h = query_hints("Tell me about my parents.");
        assert_eq!(h.namespaces, vec!["family"]);
        assert_eq!(h.words, vec!["parent"]);
    }

    #[test]
    fn a_question_can_point_at_more_than_one_namespace() {
        let h = query_hints("What is my family's religious background?");
        assert!(h.namespaces.contains(&"family".to_string()));
        assert!(h.namespaces.contains(&"philosophy".to_string()));
        assert!(h.words.contains(&"religiou".to_string()) || h.words.contains(&"religious".to_string()));
    }

    #[test]
    fn a_question_with_no_topic_has_no_namespace() {
        let h = query_hints("What did I say yesterday?");
        assert!(h.namespaces.is_empty());
        let h = query_hints("Where do I live?");
        assert!(h.namespaces.is_empty());
        assert_eq!(h.words, vec!["live"]);
    }

    #[test]
    fn tags_match_on_stemmed_words() {
        let tags = Some(r#"["parents","departure"]"#.to_string());
        assert!((tag_overlap_score(&tags, &["parent".to_string()]) - 1.0).abs() < 1e-9);
        let tags = Some(r#"["family background","religion"]"#.to_string());
        let words = query_hints("What is my family's religious background?").words;
        assert!(tag_overlap_score(&tags, &words) > 0.0);
        assert_eq!(tag_overlap_score(&None, &words), 0.0);
        assert_eq!(tag_overlap_score(&Some("[]".into()), &words), 0.0);
        assert_eq!(tag_overlap_score(&tags, &[]), 0.0);
    }

    #[test]
    fn hints_add_to_the_score_and_never_take_from_it() {
        let plain = hybrid_score(0.30, 0.0, false, 0.0, NAMESPACE_BOOST, TAG_WEIGHT);
        assert!((plain - 0.30).abs() < 1e-9);
        let boosted = hybrid_score(0.30, 0.0, true, 0.5, NAMESPACE_BOOST, TAG_WEIGHT);
        assert!(boosted > plain);
        assert!((boosted - (0.30 + NAMESPACE_BOOST + 0.5 * TAG_WEIGHT)).abs() < 1e-9);
        // the 60/40 blend for a name match is unchanged
        let named = hybrid_score(0.30, 1.0, false, 0.0, NAMESPACE_BOOST, TAG_WEIGHT);
        assert!((named - 0.72).abs() < 1e-9);
    }

    #[test]
    fn stemming_folds_plurals_and_possessives() {
        assert_eq!(stem_word("parents"), "parent");
        assert_eq!(stem_word("families"), "family");
        assert_eq!(stem_word("family's"), "family");
        assert_eq!(stem_word("classes"), "class");
        assert_eq!(stem_word("ALS"), "als");
        assert_eq!(stem_word("glass"), "glass");
    }
}

#[cfg(test)]
mod recall_chunk_tests {
    use super::{recall_chunks, best_similarity, LONG_MESSAGE_WORDS, MAX_CHUNKS};

    const HAIR: &str = "So I have the new conditioner and shampoo here, and the long-term conditioner. What is the procedure I'm supposed to use? I'm supposed to do a regular shower, use the new shampoo, use the new conditioner. And then after that, you know, wash my body. And then after that, put in this new... Thick paste conditioner for 15 minutes? I mean, I'm not gonna stand in the bathtub for 15 minutes. Should I go and sit down without letting my hair touch anything and let it soak in for 15 minutes, and then get back in the shower and rinse it out? Should I remove all the old stuff? I do have that serum thing.";

    #[test]
    fn a_short_message_has_no_parts() {
        assert!(recall_chunks("What is my current weight?").is_empty());
        let just_under: String = vec!["word"; LONG_MESSAGE_WORDS - 1].join(" ");
        assert!(recall_chunks(&just_under).is_empty());
    }

    #[test]
    fn a_long_message_is_cut_at_sentences_and_covers_every_word() {
        let parts = recall_chunks(HAIR);
        assert!(parts.len() >= 4 && parts.len() <= MAX_CHUNKS + 1, "{} parts", parts.len());
        let words: usize = parts.iter().map(|p| p.split_whitespace().count()).sum();
        assert_eq!(words, HAIR.split_whitespace().count());
        assert!(parts.iter().all(|p| p.split_whitespace().count() <= 45), "{:?}", parts);
        assert!(parts[0].starts_with("So I have the new conditioner"));
        // Every part ends where a sentence ends.
        assert!(parts.iter().all(|p| p.ends_with(['.', '?', '!'])), "{:?}", parts);
    }

    #[test]
    fn dictation_without_punctuation_is_cut_by_words() {
        let run_on: String = (0..100).map(|i| format!("w{i}")).collect::<Vec<_>>().join(" ");
        let parts = recall_chunks(&run_on);
        assert!(parts.len() >= 4 && parts.len() <= MAX_CHUNKS + 1, "{} parts", parts.len());
        let words: usize = parts.iter().map(|p| p.split_whitespace().count()).sum();
        assert_eq!(words, 100);
    }

    #[test]
    fn a_very_long_message_still_yields_about_six_parts() {
        let long: String = (0..60).map(|i| format!("Sentence number {i} says a few more words here.")).collect::<Vec<_>>().join(" ");
        let parts = recall_chunks(&long);
        assert!(parts.len() <= MAX_CHUNKS + 1, "{} parts", parts.len());
    }

    #[test]
    fn best_similarity_is_the_mean_of_the_message_and_its_best_part() {
        let m = vec![1.0, 0.0];
        let whole = vec![0.0, 1.0];
        let far = vec![0.0, 1.0];
        let part = vec![1.0, 0.0];
        assert!((best_similarity(&[whole.clone()], &m) - 0.0).abs() < 1e-6, "no parts: the message's own score");
        assert!((best_similarity(&[whole.clone(), far, part.clone()], &m) - 0.5).abs() < 1e-6, "the best part counts, averaged with the message");
        assert!((best_similarity(&[part.clone(), part], &m) - 1.0).abs() < 1e-6);
    }
}
