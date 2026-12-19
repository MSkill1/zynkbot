//! Meal prep (Matt, 2026-12-18): "a way for you to look at what was in your kitchen and then
//! do meal prep, where you cook a large amount of chili, freeze most of it." It takes the
//! place of the week of dinners (meals.rs, WEEK_PLAN_IN_APP), which was built from his ask
//! of 3 December and was not what he meant.
//!
//! The Kitchen window's Meal prep button sends ASK. The model suggests two or three dishes
//! worth cooking in a large batch; the person picks one and gets its recipe for the batch.
//! What the model is told for this goes with those two messages only (`note`): nothing is
//! added to what the Kitchen kit says with every message. The suggestions change no list
//! (`suggestions_only`): things go on the Grocery list when a dish is picked, not for three
//! dishes of which two will not be cooked. After the dish is cooked and entered under Meals
//! you made, the Kitchen window asks how many portions went in the freezer
//! (KitchenModal.jsx, utils/mealPrep.js); that count is kept by the app (freezer.rs), not
//! by the model.

/// What the Kitchen window's Meal prep button sends. Not "what can I cook ...": that is a
/// question about tonight's dinner (dinner_ideas::asks_what_to_make) and would get the
/// "Something else" button under the reply. utils/mealPrep.js has the same sentence.
pub const ASK: &str = "Help me meal prep from what I have.";

/// With the message that asks: suggestions, no recipe, no list changed.
pub const SUGGEST_NOTE: &str = "The user wants to cook one dish in a large batch and freeze most of it. Suggest two or three dishes that freeze well and that they can mostly make from what is in the kitchen: dishes made in this kitchen that they liked first, never one they would not make again. For each, one or two lines: what it uses from the kitchen, what they would have to buy, and about how many portions a large batch makes. No recipe yet, and do not change the grocery list. End by asking which one they want to make.";

/// With the message after it, when that is short: the choice.
pub const PICK_NOTE: &str = "If the user is now choosing one of the dishes you suggested for a large batch, answer about that one dish only: its recipe for the large batch, the ingredients with amounts and then the steps, how many portions it makes, and what is missing from the kitchen. This answer may be longer than usual.";

fn plain(message: &str) -> String { message.trim().to_lowercase().replace(['\u{2019}', '\u{2018}'], "'") }

/// Does the message ask for meal prep? The button's sentence, and a short request that says
/// "meal prep" or "batch cooking". Not a report of having done it ("I did my meal prep
/// yesterday", "I made a big batch of chili"): that is a dish made, for the Kitchen kit as ever.
pub fn asked(message: &str) -> bool {
    // The words themselves: an earlier spoken message may be kept with a note after a blank line.
    let m = plain(message.trim().split("\n\n").next().unwrap_or(""));
    if m.trim_end_matches(['.', '!', '?']) == plain(ASK).trim_end_matches('.') { return true; }
    let names_it = ["meal prep", "meal-prep", "mealprep", "batch cook", "batch-cook", "cook in bulk", "cook ahead", "freezer meals"].iter().any(|p| m.contains(p));
    let reports = ["i did", "we did", "i made", "we made", "i cooked", "we cooked", "prepped", "yesterday", "last night", "last week", "already", "finished", "is done", "was "].iter().any(|p| m.contains(p));
    names_it && !reports && m.split_whitespace().count() <= 14
}

/// The note for the model, placed last with the Kitchen kit's block. `earlier`: the person's
/// messages before this one, oldest first.
pub fn note(message: &str, earlier: &[String]) -> Option<&'static str> {
    if asked(message) { return Some(SUGGEST_NOTE); }
    // The answer to "which one?": a few words ("the chili", "let's do the second one"). A
    // long message after the suggestions is about something else, or says all it needs.
    let follows = earlier.last().map_or(false, |e| asked(e));
    (follows && message.split_whitespace().count() <= 12).then_some(PICK_NOTE)
}

/// The suggestions change no list, whatever lines the reply wrote. Returns how many lines went.
pub fn suggestions_only(message: &str, actions: &mut Vec<crate::kits::KitAction>) -> usize {
    if !asked(message) { return 0; }
    let before = actions.len();
    actions.retain(|a| a.kit != "grocery" && !(a.kit == "kitchen" && matches!(a.verb.as_str(), "add" | "need" | "needed" | "out")));
    before - actions.len()
}

// ── the batch that was picked ───────────────────────────────────────────────
// One row for a dish picked for a large batch: tagged `kit:kitchen`, `prep` and
// `day:YYYY-MM-DD` (the day it was picked), with the words it was called by as the title:
// what the person said ("the chili") and the first line of the recipe that came back. The
// Kitchen window reads the rows (commands::kits::kitchen_prep). When a dish entered under
// Meals you made is called by one of those words, it asks how many portions went in the
// freezer, and the number goes into the freezer's list under the dish's name (`frozen`).
// The row goes when that is answered with a number, and by itself after PENDING_DAYS.
// Nothing here is told to the model.

const KIT_TAG: &str = "kit:kitchen";
const PREP_TAG: &str = "prep";
/// How long a picked dish waits to be cooked before the app stops asking about it.
pub const PENDING_DAYS: i64 = 10;

#[derive(Debug, Clone, serde::Serialize, PartialEq)]
pub struct Picked {
    pub id: i32,
    /// What the person called the dish and the recipe's first line, as "said | first line".
    pub words: String,
    /// YYYY-MM-DD, the day it was picked.
    pub day: String,
}

/// Is the reply a recipe? More than a sentence, with amounts in it. "OK, another time then."
/// after the suggestions is not, and no dish was picked. The phone's own model writes a
/// recipe as one paragraph ("2 lbs ground beef, 2 large onions (diced), 4 cans ..."), so
/// lines are not counted.
pub fn looks_like_a_recipe(reply: &str) -> bool {
    reply.trim().chars().count() >= 120 && reply.chars().filter(|c| c.is_ascii_digit()).count() >= 3
}

/// The words a picked dish is known by: what the person said, and the recipe's opening. That
/// is its first line, and the second when that is no item of a list ("- 3 lb ground beef",
/// "1. Brown the beef"); each up to its first colon or bracket, where the name ends:
/// "1. Beef chili: Uses ground beef, ..." is "Beef chili", and "Chili recipe (large batch, 10
/// portions):" is "Chili recipe". The dish's name is nearly always there.
pub fn words_of(pick: &str, reply: &str) -> String {
    let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
    let dressing = |c: char| matches!(c, '#' | '*' | '_' | '`' | ':' | '|') || c.is_whitespace();
    let item = |l: &str| l.starts_with(['-', '•', '–']) || l.chars().next().map_or(false, |c| c.is_ascii_digit());
    let title = |l: &str| -> String {
        // "1. " or "2) " before a name is numbering, not part of it.
        let l = l.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches(['.', ')']).trim_start();
        let end = l.char_indices().find(|(i, c)| matches!(c, ':' | '(') && *i >= 3).map_or(l.len(), |(i, _)| i);
        cut(l[..end].trim_matches(dressing), 100).replace('|', " ")
    };
    let lines: Vec<&str> = reply.lines().map(|l| l.trim_matches(dressing)).filter(|l| !l.is_empty()).take(2).collect();
    let opening = lines.iter().enumerate().filter(|(i, l)| *i == 0 || !item(l)).map(|(_, l)| title(l));
    std::iter::once(cut(&pick.trim().replace('|', " "), 80)).chain(opening).filter(|s| !s.trim().is_empty()).collect::<Vec<_>>().join(" | ")
}

/// A dish was picked for a large batch and its recipe given: kept, so that the Kitchen
/// window can ask about the freezer when the dish is made. None when the reply is no recipe.
pub async fn picked(pool: &sqlx::SqlitePool, user_id: &str, pick: &str, reply: &str) -> Result<Option<Picked>, String> {
    if !looks_like_a_recipe(reply) { return Ok(None); }
    let words = words_of(pick, reply);
    if words.is_empty() { return Ok(None); }
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    let id = crate::memory::insert_memory(pool, Some(&words), &format!("Kitchen: a dish picked for a large batch on {}.", day), Some("kit"), None, None, None, None,
        Some(user_id), crate::meals::NAMESPACE, true, false, Some(serde_json::json!([])), None, None, None).await.map_err(|e| e.to_string())?;
    crate::kits::write_tags(pool, id, &[KIT_TAG.to_string(), PREP_TAG.to_string(), format!("day:{}", day)]).await?;
    Ok(Some(Picked { id, words, day }))
}

/// The dishes picked and not yet answered for, newest first. Rows older than PENDING_DAYS are deleted here.
pub async fn pending(pool: &sqlx::SqlitePool, user_id: &str) -> Vec<Picked> {
    pending_on(pool, user_id, chrono::Local::now().date_naive()).await
}

pub async fn pending_on(pool: &sqlx::SqlitePool, user_id: &str, today: chrono::NaiveDate) -> Vec<Picked> {
    let rows: Vec<(i32, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, title, tags FROM memories WHERE user_id = ? AND namespace = ? AND tags LIKE ? ORDER BY id DESC")
        .bind(user_id).bind(crate::meals::NAMESPACE).bind(format!("%\"{}\"%", PREP_TAG)).fetch_all(pool).await.unwrap_or_default();
    let oldest = (today - chrono::Duration::days(PENDING_DAYS)).format("%Y-%m-%d").to_string();
    let (keep, gone): (Vec<Picked>, Vec<Picked>) = rows.into_iter().filter_map(|(id, title, tags)| {
        let tags = crate::kits::parse_tags(tags.as_deref().unwrap_or("[]"));
        if !tags.iter().any(|t| t == PREP_TAG) { return None; }
        Some(Picked { id, words: title.unwrap_or_default(), day: crate::kits::tag_value(&tags, "day:").unwrap_or("").to_string() })
    }).partition(|p| p.day >= oldest);
    if !gone.is_empty() { let _ = crate::kits::delete_rows(pool, &gone.iter().map(|p| p.id).collect::<Vec<_>>()).await; }
    keep
}

/// "How many portions went in the freezer?", answered with a number: so many are in the
/// freezer under the dish's name, the dish is noted as frozen (so the Kitchen does not then
/// ask whether making it used those portions up), and the batch is answered for. The
/// leftovers in the fridge stay as they are: some of a batch is eaten that week. Returns the
/// freezer's entry now. Answered "None", `count` 0: nothing goes in, and the batch is
/// answered for all the same, on every device.
pub async fn frozen(pool: &sqlx::SqlitePool, user_id: &str, prep_id: i32, meal_id: i32, count: u32) -> Result<String, String> {
    if count == 0 {
        crate::kits::delete_rows(pool, &[prep_id]).await?;
        return Ok(String::new());
    }
    let meal = crate::meals::list(pool, user_id).await.into_iter().find(|m| m.id == meal_id).ok_or_else(|| "That dish is not in the list any more.".to_string())?;
    let touched = crate::freezer::add(pool, &[(meal.name.clone(), count)]).await?;
    crate::meals::mark_frozen(pool, meal_id).await?;
    crate::kits::delete_rows(pool, &[prep_id]).await?;
    Ok(touched.first().map(|(n, c)| crate::freezer::entry(n, *c)).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn pool() -> sqlx::SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        for m in sqlx::migrate!("./migrations").iter() {
            if m.migration_type.is_down_migration() { continue; }
            sqlx::raw_sql(&m.sql).execute(&pool).await.unwrap_or_else(|e| panic!("migration {} failed: {}", m.version, e));
        }
        pool
    }

    const RECIPE: &str = "**Big-Batch Beef Chili**\nMakes about 10 portions.\n\n- 3 lb ground beef\n- 4 cans kidney beans\n- 2 onions\n\nBrown the beef, add the rest, and simmer for 90 minutes.\nYou are missing kidney beans. Freeze what you do not eat in portions.";

    #[tokio::test]
    async fn a_picked_dish_is_kept_until_its_portions_are_in_the_freezer() {
        let pool = pool().await;
        // "OK, another time" after the suggestions picks nothing.
        assert_eq!(picked(&pool, "u", "never mind", "OK, another time then.").await.unwrap(), None);
        assert!(pending(&pool, "u").await.is_empty());
        let p = picked(&pool, "u", "the chili", RECIPE).await.unwrap().expect("a recipe came back");
        assert_eq!(p.words, "the chili | Big-Batch Beef Chili | Makes about 10 portions.");
        assert_eq!(pending(&pool, "u").await, vec![p.clone()]);
        // It is no dish made, no planned day and no recipe, and another person's is not this one's.
        assert!(crate::meals::list(&pool, "u").await.is_empty());
        assert!(crate::meals::week(&pool, "u").await.is_empty());
        assert!(crate::recipes::list(&pool, "u").await.is_empty());
        assert!(pending(&pool, "someone else").await.is_empty());
        // The dish is made; six portions go in the freezer; the leftovers in the fridge stay.
        let made = crate::meals::add(&pool, "u", "Beef chili").await.unwrap();
        assert_eq!(frozen(&pool, "u", p.id, made.id, 6).await.unwrap(), "Beef chili ×6");
        assert!(pending(&pool, "u").await.is_empty());
        assert_eq!(crate::freezer::entries(&crate::kits::answers(&pool, "kitchen").await), vec![("Beef chili".to_string(), 6)]);
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        assert!(crate::meals::has_leftovers(&crate::meals::list(&pool, "u").await[0], &today));
        // The dish is noted as frozen: the Kitchen does not then ask whether making it used those portions up.
        assert!(!made.frozen && crate::meals::list(&pool, "u").await[0].frozen);
        // A second batch of the same dish adds to what is there.
        let p = picked(&pool, "u", "chili again", RECIPE).await.unwrap().unwrap();
        assert_eq!(frozen(&pool, "u", p.id, made.id, 4).await.unwrap(), "Beef chili ×10");
    }

    /// "None": nothing goes in the freezer, the dish is not noted as frozen, and the batch is
    /// answered for, so that a second device does not ask again.
    #[tokio::test]
    async fn none_puts_nothing_in_the_freezer_and_the_batch_is_answered_for() {
        let pool = pool().await;
        let p = picked(&pool, "u", "the chili", RECIPE).await.unwrap().unwrap();
        let made = crate::meals::add(&pool, "u", "Beef chili").await.unwrap();
        assert_eq!(frozen(&pool, "u", p.id, made.id, 0).await.unwrap(), "");
        assert!(pending(&pool, "u").await.is_empty());
        assert!(crate::freezer::entries(&crate::kits::answers(&pool, "kitchen").await).is_empty());
        assert!(!crate::meals::list(&pool, "u").await[0].frozen);
    }

    #[tokio::test]
    async fn a_picked_dish_never_cooked_stops_being_asked_about() {
        let pool = pool().await;
        let p = picked(&pool, "u", "the chili", RECIPE).await.unwrap().unwrap();
        let today = chrono::Local::now().date_naive();
        assert_eq!(pending_on(&pool, "u", today + chrono::Duration::days(PENDING_DAYS)).await, vec![p]);
        assert!(pending_on(&pool, "u", today + chrono::Duration::days(PENDING_DAYS + 1)).await.is_empty());
        // And the row is gone, not only hidden.
        assert!(pending_on(&pool, "u", today).await.is_empty());
    }

    #[test]
    fn the_words_a_picked_dish_is_known_by() {
        assert_eq!(words_of("the chili", RECIPE), "the chili | Big-Batch Beef Chili | Makes about 10 portions.");
        assert_eq!(words_of("the first one", "Great choice!\n\n**Big-Batch Beef Chili**\n\nIngredients:\n- 3 lb ground beef"), "the first one | Great choice! | Big-Batch Beef Chili");
        assert_eq!(words_of("  let's do the second one ", "\n\n## Chicken tortilla soup (large batch)\n1. ..."), "let's do the second one | Chicken tortilla soup");
        // As the phone's own model wrote them (2026-12-18).
        assert_eq!(words_of("the first one", "1. Beef chili: Uses ground beef, onions, canned tomatoes, and kidney beans. You have ground beef."), "the first one | Beef chili");
        assert_eq!(words_of("The chili.", "Chili recipe (large batch, 10 portions):\n\n- 3 lbs ground beef\n- 2 medium onions, diced"), "The chili. | Chili recipe");
        assert_eq!(words_of("", "Pulled pork:\n4 lb pork shoulder"), "Pulled pork");
        assert_eq!(words_of("", ""), "");
        assert!(looks_like_a_recipe(RECIPE));
        // As the phone's own model wrote one (2026-12-18): a single paragraph.
        assert!(looks_like_a_recipe("1. Beef chili: 2 lbs ground beef, 2 large onions (diced), 4 cans (14 oz each) canned tomatoes (diced), 1 cup kidney beans (add in last 15 minutes). Makes about 10 portions. You need to buy the kidney beans."));
        assert!(!looks_like_a_recipe("Sure. Which of the three would you like?"));
        assert!(!looks_like_a_recipe("OK, another time then."));
    }

    #[test]
    fn the_button_and_a_short_request_ask_for_meal_prep_and_a_report_does_not() {
        for yes in [ASK, "help me meal prep from what i have", "Help me meal prep from what I have", "meal prep ideas", "Let's do some meal prep this weekend",
            "can you help me with meal prep?", "I want to batch cook something on Sunday", "what are good freezer meals?", "Meal-prep, please"] {
            assert!(asked(yes), "{yes}");
        }
        for no in ["I did my meal prep yesterday", "we made a big batch of chili", "I meal prepped on Sunday", "the meal prep is done", "what can I make tonight?",
            "Something else for tonight, please.", "put six pounds of hamburger in the freezer", "who wrote Moby Dick?", "",
            "I read that meal prep saves money and I have been wondering for a long time whether it would be worth it for a household of two people"] {
            assert!(!asked(no), "{no}");
        }
        assert!(asked(&format!("{}\n\n(a note the app put after the words)", ASK)));
        // It is not a question about tonight's dinner: no "Something else" under its reply.
        assert!(!crate::dinner_ideas::asks_what_to_make(ASK));
        assert!(!crate::dinner_ideas::wants_something_else(ASK));
    }

    #[test]
    fn the_model_is_told_what_to_do_with_the_ask_and_with_the_choice_after_it_only() {
        assert_eq!(note(ASK, &[]), Some(SUGGEST_NOTE));
        assert_eq!(note("the chili", &[ASK.to_string()]), Some(PICK_NOTE));
        assert_eq!(note("let's do the second one, for eight", &["what can I make tonight?".to_string(), ASK.to_string()]), Some(PICK_NOTE));
        // Asked again, it is the ask again.
        assert_eq!(note("meal prep ideas", &[ASK.to_string()]), Some(SUGGEST_NOTE));
        // Two messages on, or with no ask before, nothing is added.
        assert_eq!(note("the chili", &[ASK.to_string(), "the chili".to_string()]), None);
        assert_eq!(note("the chili", &[]), None);
        assert_eq!(note("what can I make tonight?", &["we're out of eggs".to_string()]), None);
        // A long message after the suggestions speaks for itself.
        assert_eq!(note("actually forget that, I would rather know how long cooked rice keeps in the fridge before it goes bad", &[ASK.to_string()]), None);
        // The suggestions come with no recipe and no change to the list; the choice brings both.
        assert!(SUGGEST_NOTE.contains("No recipe yet") && SUGGEST_NOTE.contains("do not change the grocery list") && SUGGEST_NOTE.contains("how many portions"));
        assert!(PICK_NOTE.contains("recipe for the large batch") && PICK_NOTE.contains("that one dish only") && PICK_NOTE.contains("what is missing"));
    }

    #[test]
    fn the_suggestions_change_no_list() {
        let line = |kit: &str, verb: &str, item: &str| crate::kits::KitAction { kit: kit.into(), verb: verb.into(), fields: vec![item.into()] };
        let mut acts = vec![line("grocery", "add", "kidney beans"), line("kitchen", "add", "tomatoes"), line("todo", "add", "defrost the beef")];
        assert_eq!(suggestions_only(ASK, &mut acts), 2);
        assert_eq!(acts.len(), 1);
        assert_eq!(acts[0].kit, "todo");
        // The choice after it may put things on the list.
        let mut acts = vec![line("grocery", "add", "kidney beans")];
        assert_eq!(suggestions_only("the chili", &mut acts), 0);
        assert_eq!(acts.len(), 1);
    }
}
