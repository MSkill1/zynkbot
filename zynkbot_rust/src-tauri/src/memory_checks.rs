//! Two checks on a memory the app makes on its own from a conversation, run before it is
//! written (Matt, 2026-12-20). Neither is run on a memory the user asked for with
//! "Remember:". Both rules were first tried by script on a real memory store, counts
//! only, and are the rules that were tried.
//!
//! 1. A short memory that only points at something: "The user liked this", "The user
//!    wants to try it". Cut loose from its conversation it says nothing, and it still takes
//!    one of the places recall has for a question. Only a memory of 15 words or fewer is
//!    judged this way (Matt, the same day): about two in three of the longer ones the
//!    patterns matched said a good deal besides the "this".
//! 2. A near copy: an earlier memory says the same in nearly the same words, and the new
//!    one adds no word of its own.

use regex::Regex;
use sqlx::{Row, SqlitePool};
use std::collections::BTreeSet;
use std::sync::LazyLock;

// ---------------------------------------------------------------------------
// 1. Points at something
// ---------------------------------------------------------------------------

/// A bare "this", "these" or "those": at the end of a clause, or before one of these.
const AFTER_A_BARE_THIS: &str = "so|and|or|but|is|was|are|were|will|would|should|could|can|has|had|to|for|because|if|when|while|than|then|as";

static BARE_THIS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i)\b(?:this|these|those)\b(?:\s*(?:[.,;:!?]|$)|\s+(?:{})\b)", AFTER_A_BARE_THIS)).unwrap()
});
static ENDS_ON_THAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:about|like|of|for|with|on|did|do|does|wants?|said|approved|confirmed|liked|likes)\s+that\s*(?:[.,;:!?]|$)").unwrap()
});
static ENDS_ON_IT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:it|them)\s*[.!?]?\s*$").unwrap());
static CAPITALIZED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[A-Z][a-zA-Z]+").unwrap());
static THE_RESULT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bthe (?:results?|above|following|same thing|answer|response|output|suggestion)\b").unwrap()
});
static SAYS_OF_WHAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s+(?:of|for|to|in|on|with|from|about|that|which|where|when)\b").unwrap()
});

/// The longest memory the patterns below are tried on, in words. A longer one that holds
/// a "this" is kept: it mostly says enough besides.
pub const POINTS_AT_MOST_WORDS: usize = 15;

/// Which pattern says the text points at something it does not name, or None. A text of
/// more than POINTS_AT_MOST_WORDS words is never judged.
///   1: a bare "this", "these" or "those", or a clause that ends on "about that" and the like
///   2: it ends on "it" or "them", names nothing after its first word, and does not say
///      itself what that is (`says_what_it_is`)
///   3: "the results", "the above", "the answer" and the like, with nothing saying of what
pub fn points_at_something(text: &str) -> Option<u8> {
    let t = text.trim();
    if t.split_whitespace().count() > POINTS_AT_MOST_WORDS {
        return None;
    }
    if BARE_THIS.is_match(t) || ENDS_ON_THAT.is_match(t) {
        return Some(1);
    }
    if ENDS_ON_IT.is_match(t) {
        let after_first_word = t.splitn(2, char::is_whitespace).nth(1).unwrap_or("").trim_start();
        if !CAPITALIZED.is_match(after_first_word) && !says_what_it_is(t) {
            return Some(2);
        }
    }
    if THE_RESULT.find_iter(t).any(|m| !SAYS_OF_WHAT.is_match(&t[m.end()..])) {
        return Some(3);
    }
    None
}

/// Words that join two parts of a sentence.
const JOINING_WORDS: &[&str] = &[
    "and", "but", "because", "so", "since", "when", "after", "before", "until", "although", "though", "while", "if", "then",
    "where", "which", "that", "as",
];

/// Words that point at something themselves.
const POINTING_WORDS: &[&str] = &["it", "them", "this", "that", "these", "those", "one", "ones"];

/// Does a sentence that ends on "it" or "them" say itself what that is? "Sam sold his
/// aluminum jon boat in 2024 because he never used it" does: it has two parts, and the
/// first, before "because", names the boat. "The user wants to try it" does not. Found on
/// 2026-12-26 by the second half of the memory check: pattern 2 threw out three whole facts
/// of 250, the boat among them, because a common noun is no capitalized name (Matt that
/// day: "Why would something ending on it affect whether a memory is created?").
///
/// The rule: after the sentence's first word comes a joining word, and the part before
/// that word holds at least two words that carry something and no word that points
/// itself. The first word is left out because it is the one the fact is about ("Sam",
/// "The user"), so "Gravel was ordered and the user paid for it" is still not seen.
fn says_what_it_is(text: &str) -> bool {
    let lower = text.to_lowercase().replace('\u{2019}', "'");
    let after_first_word = lower.trim().splitn(2, char::is_whitespace).nth(1).unwrap_or("");
    let mut words: Vec<&str> = WORD.find_iter(after_first_word).map(|m| m.as_str()).collect();
    if matches!(words.last().copied(), Some("it") | Some("them")) {
        words.pop();
    }
    words.iter().enumerate().any(|(at, word)| {
        if !JOINING_WORDS.contains(word) {
            return false;
        }
        let part = &words[..at];
        !part.iter().any(|w| POINTING_WORDS.contains(w)) && part.iter().filter(|w| !SMALL_WORDS.contains(*w)).count() >= 2
    })
}

// ---------------------------------------------------------------------------
// 2. Near copy
// ---------------------------------------------------------------------------

/// How alike the two embeddings have to be, of 1.00. Measured again on 2026-12-26, when the
/// sentence model's call was corrected (`memory_check::scale_bench`, a private copy of a
/// real store): 116 pairs of texts reached 0.87 before and 99 reach it with the corrected
/// vectors, 87 of them the same pairs, so the number stays.
pub const NEAR_COPY_COSINE: f32 = 0.87;

static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+(?:[.,]\d+)?").unwrap());
static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[A-Z][a-z]{2,}\b").unwrap());
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]+(?:'\p{L}+)?").unwrap());

/// Words that carry no fact of their own.
const SMALL_WORDS: &[&str] = &[
    "a", "an", "the", "is", "are", "was", "were", "be", "been", "being", "am", "to", "of", "in", "on", "at", "for", "and", "or",
    "but", "that", "this", "these", "those", "it", "its", "his", "her", "their", "them", "they", "he", "she", "him", "you", "your",
    "i", "my", "me", "we", "our", "us", "with", "as", "by", "from", "into", "about", "than", "then", "so", "if", "when", "while",
    "has", "have", "had", "do", "does", "did", "will", "would", "can", "could", "should", "may", "might", "must", "just", "also",
    "very", "really",
];

/// Words that turn a sentence around or end what it says. One of these on one side only
/// and the two texts are never a copy of each other, however alike they look.
const TURNING_WORDS: &[&str] = &[
    "not", "no", "never", "none", "nothing", "nobody", "neither", "nor", "without", "cannot", "longer", "anymore", "stopped",
    "quit", "former", "formerly", "except", "unless", "hardly", "barely", "rarely", "seldom", "ex",
];

static TURNING: LazyLock<BTreeSet<String>> = LazyLock::new(|| {
    TURNING_WORDS.iter().flat_map(|w| [w.to_string(), root(w).to_string()]).collect()
});

/// A word without its ending, crudely: "walks", "walked" and "walking" count as one word.
fn root(word: &str) -> &str {
    for ending in ["'s", "ing", "ed", "es", "s"] {
        if word.ends_with(ending) && word.chars().count() - ending.len() >= 3 {
            return &word[..word.len() - ending.len()];
        }
    }
    word
}

/// The words of a text that carry something, each once, without their endings.
/// "doesn't" counts as "not".
fn words_of(text: &str) -> BTreeSet<String> {
    let lower = text.to_lowercase().replace('\u{2019}', "'");
    let mut out = BTreeSet::new();
    for m in WORD.find_iter(&lower) {
        let mut word = m.as_str();
        if let Some(without) = word.strip_suffix("n't") {
            out.insert("not".to_string());
            word = without;
        }
        if !word.is_empty() && !SMALL_WORDS.contains(&word) {
            out.insert(root(word).to_string());
        }
    }
    out
}

/// The numbers in a text, in order of size as text, each as often as it stands there.
fn numbers_in(text: &str) -> Vec<String> {
    let mut found: Vec<String> = NUMBER.find_iter(text).map(|m| m.as_str().to_string()).collect();
    found.sort();
    found
}

/// The names in a text: words with a capital and two or more small letters, after the
/// text's first character, so that a sentence's own capital does not make a name.
fn names_in(text: &str) -> BTreeSet<String> {
    let rest = text.char_indices().nth(1).map(|(i, _)| &text[i..]).unwrap_or("");
    NAME.find_iter(rest).map(|m| m.as_str().to_lowercase()).collect()
}

/// True when `new` says nothing that `earlier` does not: the same numbers, the same
/// names, no word of its own, and no turning word on one side only. A text that adds a
/// word is kept, whatever the word: it may be a detail ("on weekends"), a changed value
/// ("green" for "blue") or a plain rewording, and words alone cannot tell which.
/// (Of 44 memories the looser rule without this condition would have left out of one
/// real store, 16 added a word, 3 of them a turning word; counted 2026-12-20, no text read.)
pub fn adds_nothing(new: &str, earlier: &str) -> bool {
    if numbers_in(new) != numbers_in(earlier) || names_in(new) != names_in(earlier) {
        return false;
    }
    let (new_words, earlier_words) = (words_of(new), words_of(earlier));
    if new_words.is_empty() || new_words.difference(&earlier_words).next().is_some() {
        return false;
    }
    !earlier_words.difference(&new_words).any(|w| TURNING.contains(w))
}

/// The earlier memory that `text` is a near copy of, with how alike the two are, or None.
/// Looked for among the user's memories that came from conversation, that recall still
/// finds, and that are not passing facts (a passing fact leaves recall after its day, and
/// the copy that was skipped for it would be gone with it).
pub async fn find_near_copy(pool: &SqlitePool, user_id: &str, text: &str, embedding: &[f32]) -> Option<(i32, f32)> {
    let rows = sqlx::query(
        "SELECT id, content, embedding FROM memories \
         WHERE user_id = ? AND embedding IS NOT NULL \
         AND source_type IN ('conversation', 'hands_free', 'user_explanation') \
         AND (temporal_status IS NULL OR temporal_status NOT IN ('superseded', 'completed')) \
         AND (expires_at IS NULL OR substr(expires_at, 1, 10) >= date('now')) \
         AND (is_ephemeral IS NULL OR is_ephemeral = 0)",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
    .ok()?;
    let mut best: Option<(i32, f32)> = None;
    for row in rows {
        let (Ok(id), Ok(content), Ok(blob)) = (row.try_get::<i32, _>("id"), row.try_get::<String, _>("content"), row.try_get::<Vec<u8>, _>("embedding")) else { continue };
        let earlier = crate::memory::blob_to_f32(&blob);
        if earlier.len() != embedding.len() {
            continue;
        }
        let cosine = crate::llm::local_embeddings::cosine_similarity(embedding, &earlier);
        if cosine >= NEAR_COPY_COSINE && best.map_or(true, |(_, c)| cosine > c) && adds_nothing(text, &content) {
            best = Some((id, cosine));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_this_or_that_points_at_something() {
        for text in [
            "The user liked this.",
            "The user thinks this is a good plan.",
            "The user wants those, and soon.",
            "The user asked about that.",
            "The user approved that",
            "Sam said that.",
        ] {
            assert_eq!(points_at_something(text), Some(1), "{}", text);
        }
    }

    #[test]
    fn it_and_them_at_the_end_point_at_something_unless_a_name_stands_before() {
        assert_eq!(points_at_something("The user wants to try it."), Some(2));
        assert_eq!(points_at_something("Sam will pick them up tomorrow and store them"), Some(2));
        assert_eq!(points_at_something("  The user bought it!  "), Some(2));
        // A name after the first word says what "it" is.
        assert_eq!(points_at_something("The user has a dog called Rex and walks it."), None);
        // The first word's own capital is not a name.
        assert_eq!(points_at_something("Gravel was ordered and the user paid for it."), Some(2));
    }

    /// The three facts the memory check lost on 2026-12-26, and what must still go.
    #[test]
    fn a_sentence_that_says_itself_what_it_is_is_kept() {
        for text in [
            "Sam keeps his father's 1950s wood lathe in the shop and still uses it.",
            "Sam likes spicy food and grows his own hot peppers for it.",
            "Sam sold his aluminum jon boat in 2024 because he never used it.",
            "Sam sold their aluminum jon boat in 2024 because they never used it.",
            "The user bought a kayak and loves it.",
            "The user's doctor looked at the rash and prescribed a cream for it.",
        ] {
            assert_eq!(points_at_something(text), None, "{}", text);
        }
        for text in [
            // One part only: nothing says what "it" is.
            "The user wants to try it.",
            "Sam told his doctor about it.",
            "Sam's sister recommended it.",
            // Two parts, and the first points itself or says too little.
            "The user liked it and wants more of it.",
            "Sam tried it and liked it.",
            "Sam thinks that he will need it.",
            "Sam was happy and thanked her for it.",
            "Sam will pick them up tomorrow and store them",
        ] {
            assert_eq!(points_at_something(text), Some(2), "{}", text);
        }
    }

    #[test]
    fn the_results_point_at_something_unless_the_text_says_of_what() {
        assert_eq!(points_at_something("The user was pleased with the results."), Some(3));
        assert_eq!(points_at_something("The user wants to keep the above"), Some(3));
        assert_eq!(points_at_something("The user did the same thing again on Monday."), Some(3));
        assert_eq!(points_at_something("The user was pleased with the results of the soil test."), None);
        assert_eq!(points_at_something("The user wants the answer in one sentence."), None);
        // One that says of what does not excuse another that does not.
        assert_eq!(points_at_something("The user liked the result of the first coat and repeated the same thing."), Some(3));
    }

    #[test]
    fn only_a_memory_of_fifteen_words_or_fewer_is_judged() {
        let fifteen = "The user talked to the roofer about the gutters on Monday and then approved that.";
        let sixteen = "The user talked to the roofer about the gutters on Monday morning and then approved that.";
        assert_eq!(fifteen.split_whitespace().count(), 15);
        assert_eq!(sixteen.split_whitespace().count(), 16);
        assert_eq!(points_at_something(fifteen), Some(1));
        assert_eq!(points_at_something(sixteen), None);
        // Each of the three patterns is left alone in a longer memory.
        assert_eq!(points_at_something("The user painted the shed twice last spring, sanded the door of the garage, and was pleased with it."), None);
        assert_eq!(points_at_something("After the second coat on the shed and a full week of dry weather the user was pleased with the results."), None);
    }

    #[test]
    fn a_fact_that_names_what_it_is_about_is_kept() {
        for text in [
            "The fence on the north side needs two new posts.",
            "The user likes this recipe for chili.",
            "The spare light bulbs are on the top shelf.",
            "The user said that the invoice for the gravel is due on Friday.",
            "The box of screws is in the left drawer, and Lee knows where it is kept.",
            "Those two invoices were paid in March.",
            "",
        ] {
            assert_eq!(points_at_something(text), None, "{}", text);
        }
    }

    #[test]
    fn a_shorter_or_reordered_copy_adds_nothing() {
        assert!(adds_nothing("The gravel comes on Friday.", "The gravel for the drive comes on Friday."));
        assert!(adds_nothing("On Friday the gravel for the drive comes.", "The gravel for the drive comes on Friday."));
        assert!(adds_nothing("The user walks the fence line.", "The user walked the fence line."));
        assert!(adds_nothing("The invoice is for 40 dollars.", "The invoice for the gravel is for 40 dollars."));
    }

    #[test]
    fn a_text_with_a_word_of_its_own_is_never_a_copy() {
        // A detail.
        assert!(!adds_nothing("The gravel for the drive comes on Friday.", "The gravel comes on Friday."));
        // A changed value.
        assert!(!adds_nothing("The screws are in the right drawer.", "The screws are in the left drawer."));
        assert!(!adds_nothing("The fence will be painted green.", "The fence will be painted blue."));
        // A changed number or name.
        assert!(!adds_nothing("The invoice is for 45 dollars.", "The invoice is for 40 dollars."));
        assert!(!adds_nothing("The user fixed the gate with Ann.", "The user fixed the gate with Lee."));
        assert!(!adds_nothing("The gravel comes on Monday.", "The gravel comes on Friday."));
        // Nothing to go by: no word that carries anything.
        assert!(!adds_nothing("It is so.", "The gravel comes today."));
    }

    #[test]
    fn a_turning_word_on_one_side_only_is_never_a_copy() {
        assert!(!adds_nothing("The user does not like the red paint.", "The user does like the red paint."));
        assert!(!adds_nothing("The user does like the red paint.", "The user does not like the red paint."));
        assert!(!adds_nothing("The user likes the red paint.", "The user doesn't like the red paint."));
        assert!(!adds_nothing("The user works at the mill.", "The user no longer works at the mill."));
        assert!(!adds_nothing("The user orders gravel from the yard.", "The user never orders gravel from the yard."));
        // On both sides it changes nothing.
        assert!(adds_nothing("The user does not like the red paint.", "The user doesn\u{2019}t like the red paint at all."));
    }

    #[test]
    fn words_in_another_script_are_words_too() {
        assert!(!adds_nothing("Забор покрасят в зелёный.", "Забор покрасят в синий."));
        assert!(adds_nothing("Забор покрасят в синий.", "Забор покрасят в синий."));
    }

    async fn pool_with(rows: &[(&str, &str, [f32; 3], &str, Option<&str>, Option<&str>, bool)]) -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        for (user, content, embedding, source, status, expires, passing) in rows {
            let blob: Vec<u8> = embedding.iter().flat_map(|f| f.to_le_bytes()).collect();
            sqlx::query("INSERT INTO memories (user_id, content, embedding, source_type, temporal_status, expires_at, is_ephemeral, namespace) VALUES (?, ?, ?, ?, ?, ?, ?, 'personal')")
                .bind(*user).bind(*content).bind(blob).bind(*source).bind(*status).bind(*expires).bind(*passing)
                .execute(&pool).await.unwrap();
        }
        pool
    }

    const SAME: [f32; 3] = [1.0, 0.0, 0.0];
    const CLOSE: [f32; 3] = [0.9, 0.3, 0.0]; // 0.95 of 1.00 with SAME
    const FAR: [f32; 3] = [0.6, 0.8, 0.0]; // 0.60

    #[tokio::test]
    async fn a_near_copy_is_found_among_the_users_live_conversation_memories() {
        let pool = pool_with(&[
            ("sam", "The gravel for the drive comes on Friday.", CLOSE, "conversation", None, None, false),
            ("sam", "The spare light bulbs are on the top shelf.", FAR, "conversation", None, None, false),
        ]).await;
        let found = find_near_copy(&pool, "sam", "The gravel comes on Friday.", &SAME).await;
        assert_eq!(found.map(|(id, _)| id), Some(1));
        assert!((found.unwrap().1 - 0.9487).abs() < 0.001);
        // A word of its own, and it is no copy, however alike.
        assert_eq!(find_near_copy(&pool, "sam", "The gravel comes on Friday at noon.", &SAME).await, None);
        // The same words about something far off are no copy either.
        assert_eq!(find_near_copy(&pool, "sam", "The spare light bulbs are on the top shelf.", &SAME).await, None);
    }

    #[tokio::test]
    async fn another_users_a_kits_a_replaced_an_expired_and_a_passing_memory_do_not_count() {
        let text = "The gravel for the drive comes on Friday.";
        let pool = pool_with(&[
            ("lee", text, SAME, "conversation", None, None, false),
            ("sam", text, SAME, "kit", None, None, false),
            ("sam", text, SAME, "conversation", Some("superseded"), None, false),
            ("sam", text, SAME, "conversation", Some("completed"), None, false),
            ("sam", text, SAME, "conversation", None, Some("2001-01-01T00:00:00+00:00"), false),
            ("sam", text, SAME, "conversation", None, None, true),
        ]).await;
        assert_eq!(find_near_copy(&pool, "sam", text, &SAME).await, None);
        // A hands-free one and an answer to a question card count like a typed one.
        for source in ["hands_free", "user_explanation"] {
            let pool = pool_with(&[("sam", text, SAME, source, None, None, false)]).await;
            assert!(find_near_copy(&pool, "sam", text, &SAME).await.is_some(), "{}", source);
        }
    }
}
