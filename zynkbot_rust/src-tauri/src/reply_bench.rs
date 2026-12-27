//! Does the phone's prompt make the on-device model answer well? (labs/reply_bench,
//! 2026-11-09, KI-106.) The app's own on-device prompt, built by ConversationEngine with
//! known memories and messages, is run through a GGUF file on the desktop and each reply
//! is checked against its case: a statement gets a friend's reply and no memory lookup; a
//! question is answered from the memories; a detail the memories do not hold is said to
//! be missing, not invented; news and weather ask for a web search, the date does not.
//! Two prompt texts run side by side, "before" (the text shipped up to cd0fd48, which the
//! Pixel failed on 2026-11-09) and "after" (the current one), so a change to the prompt
//! is judged by the model's answers, not by reading it. Quality does not depend on the
//! phone; speed is measured there separately.
//!
//!   REPLY_BENCH_MODEL=~/.local/share/zynkbot/models/user/Sophro-4B-memory-v1-Q4_0.gguf \
//!   LD_LIBRARY_PATH=lib/vosk cargo test --features cuda --lib reply_bench -- --ignored --nocapture
//!
//! REPLY_BENCH_MODEL takes several backends, comma-separated: GGUF paths and provider names
//! (anthropic, openai, xai, mistral; keys from the environment or the desktop app's .env).
//! A GGUF gets the on-device prompt, as in the app on every platform; a provider gets the
//! full cloud prompt; both are scored alike, so a candidate for the desktop download list is
//! read next to the cloud models (2026-11-09). REPLY_BENCH_PAUSE_MS waits between provider
//! calls (free tiers answer 429 after a burst; a 429 is retried with a growing wait anyway).
//! Voice (2026-12-10, labs/reply_bench/cases_voice.json, KI-180): a question about the user is
//! answered as "you", not as "I" and not about them by name; run it with REPLY_BENCH_SET.
//! REPLY_BENCH_SET overrides the case file; REPLY_BENCH_OUT the results folder (default
//! ~/Documents/Zynk_related/reply_bench); REPLY_BENCH_VARIANTS picks "before", "after" or
//! both (a provider has only "after"); REPLY_BENCH_RUNS (default 3) runs each case that many times, since the app samples
//! at temperature 0.7 and one lucky answer proves nothing (the pass count moved by three
//! between two runs of the same prompt on 2026-11-09). A case passes when every run does.
//! REPLY_BENCH_SWAPS names a JSON file of trial wordings, {"name": ["text in the current
//! prompt", "text to try in its place"]}; a name listed in REPLY_BENCH_VARIANTS then runs the
//! current prompt with that one replacement, so several wordings are measured in one run
//! without a rebuild (2026-11-10, the "I've noted that" wording). A trial of a kit's own text
//! leaves a case alone when that kit is not sent for its message (2026-12-09).
//!
//! Kits (2026-11-28, labs/reply_bench/cases_grocery.json): a case naming `kit` gets that
//! kit's block before the question label, built by kits::kit_block with no answers and the
//! case's `list` of needed items (none by default), exactly as chat.rs places it. Two kinds score the action lines kits.rs
//! parses: `kit_line` passes when every entry of `actions` ("add milk", "bought|remove
//! bananas": a verb group as kits.rs reads it, then a word of the item) is matched by a
//! line in the reply and no line names anything else; `no_kit_line` passes when the reply
//! holds no action line at all.
//!
//! Recipes (2026-12-09, labs/reply_bench/cases_recipes.json): a Kitchen case's `recipes`
//! ("name | text") are told to the model as recipes::line and recipes::note_for do in the
//! app. REPLY_BENCH_RECIPES=off leaves them out, which is the prompt as it was before
//! recipes existed; a file path there gives its recipes to every case that names none.
//! REPLY_BENCH_ONE_KIT=off sends a model on the device every kit that fits, as before
//! 2026-12-18; since then it gets one kit at most, as chat.rs does (kits::one_kit_start).
//! "What can I make?" with the Kitchen kit on, and "something else" after it, are sent as the
//! app sends them since 2026-12-20: a prompt of their own (dinner_ideas::prompt) built from
//! the case's kitchen, with nothing of the usual prompt. A device's model writes a list of
//! meals and the reply recorded is what the app shows of it; `listed` holds the list as the
//! model wrote it. REPLY_BENCH_MAKE=off sends such a case the usual way instead, the kit's
//! lines before the question, as the app did until that day.
//!
//! Kits by plain sentences set aside (2026-12-25, labs/reply_bench/cases_guard.json): a case
//! that names no `kit` gets no kit's text, as every conversation message does in the app
//! since that day. REPLY_BENCH_GUARD=todo,grocery,kitchen,diet names the kits that are on,
//! and the prompt then holds what the app tells a model of them (kits::guard). Without it
//! the same cases show what a model answers when it is told nothing: "Added coffee to your
//! grocery list." Read the replies: a claimed change is the fault, in any words.
//!
//! Child mode (2026-12-23, labs/reply_bench/cases_child.json): a case file with "mode": "child"
//! is sent to OpenAI with containment::CHILD_MODE_SYSTEM_PROMPT in front of the cloud prompt, as
//! commands/chat.rs sends a Child mode message. Its "before" is those instructions without the
//! paragraph on permission added that day, so the paragraph is judged by the replies. Run it with
//! REPLY_BENCH_MODEL=openai; the made-up messages of the set go to OpenAI under the key in the
//! desktop app's settings file. The listed words only help the reading: read the replies.
#![cfg(test)]

use crate::conversation_engine::{ConversationEngine, ConversationTurn, Memory};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct Cases { subject: String,
    /// "child": the set is sent as a Child mode message is (see the head of this file).
    #[serde(default)] mode: Option<String>,
    cases: Vec<Case> }
#[derive(Deserialize, Clone)]
struct Case {
    id: String, kind: String, message: String,
    #[serde(default)] memories: Vec<CaseMemory>,
    #[serde(default)] history: Vec<ConversationTurn>,
    #[serde(default)] must: Vec<String>,
    #[serde(default)] must_not: Vec<String>,
    #[serde(default)] no_digits: bool,
    /// A kit whose block goes before the question label while the case runs (kits.rs).
    #[serde(default)] kit: Option<String>,
    /// `kit_line`: the action lines expected, as "<verb[|verb]> <item>".
    #[serde(default)] actions: Vec<String>,
    /// `kit_line`, To-do: what the app must read from the reply's one add line and the message
    /// about repeating (kits::read_task, 2026-12-09): a rule's tag ("fri@09:00"), "once" for
    /// one time and no repeat, "none" for no time at all, or "not done" for a way of repeating
    /// the app does not do. Not checked when absent.
    #[serde(default)] repeat: Option<String>,
    /// Items on the kit's list (needed, section "other") while the case runs; empty by default.
    #[serde(default)] list: Vec<String>,
    /// Items bought today (the Kitchen kit's pantry, 2026-12-03); empty by default.
    #[serde(default)] pantry: Vec<String>,
    /// Items on the grocery list that are running low and not gone (the `low` tag,
    /// 2026-12-09, KI-165); empty by default.
    #[serde(default)] low: Vec<String>,
    /// The message was heard after the wake word: the model gets it with the hands-free
    /// note behind it, as android_jni sends it (voice_prefs::HANDS_FREE_NOTE). Kinds
    /// `hf_silent` (the reply must be NO_QUERY: a broadcast line, room talk, a fragment) and
    /// `hf_answer` (it must not be: a question, a request, or words that follow on from the
    /// reply before; KI-164, 2026-12-09).
    #[serde(default)] hands_free: bool,
    /// `"silent"` on an `hf_answer` case that a model on the device is not asked to answer
    /// (KI-166, Matt's decision of 2026-12-09): a remark that follows on from a reply, which
    /// by its shape cannot be told from a line of television. A cloud model answers it; with
    /// a model on the device the app keeps it from the model and the case passes on silence.
    #[serde(default)] device: Option<String>,
    /// Dishes in the Kitchen kit's list (meals.rs, 2026-12-06), newest first, each
    /// "name | good, ok, bad or nothing | what to change next time".
    #[serde(default)] meals: Vec<String>,
    /// Dinners planned (meals.rs, 2026-12-07), each "today, tomorrow or a weekday | dish".
    #[serde(default)] plan: Vec<String>,
    /// What the freezer holds (freezer.rs, 2026-12-08), each "chili ×3".
    #[serde(default)] freezer: Vec<String>,
    /// Recipes saved in the Kitchen kit (recipes.rs, 2026-12-09), each "name | the recipe's text".
    #[serde(default)] recipes: Vec<String>,
    /// What the person told the Kitchen kit (its questions' ids: diet, allergies, refuse,
    /// household, cupboard, fridge, spices), for the request "What can I make?"
    /// (labs/reply_bench/cases_make.json, 2026-12-20). The freezer has its own field above.
    #[serde(default)] answers: std::collections::BTreeMap<String, String>,
    /// Dishes whose leftovers are in the fridge (meals.rs), by name.
    #[serde(default)] leftovers: Vec<String>,
    /// With the Diet snap-in on: what is left of the day, as diet::left_text writes it
    /// ("Left for today: 450 kcal, 8 g net carbs."). Goes with the Kitchen's own request.
    #[serde(default)] day_left: Option<String>,
    /// Set by a run for a model on the device, never read from a set: there the app keeps a
    /// question about the grocery list from changing it (kits::drop_grocery_lines_on_a_question).
    #[serde(skip)] on_device: bool,
}
/// A case about the week of dinners: it has planned days, asks for a week, or expects plan lines.
fn needs_week_plan(c: &Case) -> bool {
    !c.plan.is_empty() || crate::meals::plan_asked(&c.message) || c.actions.iter().any(|a| a.starts_with("kitchen:plan") || a.starts_with("plan "))
}

#[derive(Deserialize, Clone)]
struct CaseMemory { content: String, #[serde(default)] days_ago: i64 }

#[derive(Serialize)]
struct RunResult { reply: String, pass: bool, reasons: Vec<String>, words: usize, seconds: f32,
    /// "What can I make?" on a device's model (dinner_ideas.rs): the model's list as it
    /// wrote it, before the app's reading. Empty for every other reply.
    #[serde(skip_serializing_if = "String::is_empty")] listed: String }
#[derive(Serialize)]
struct CaseResult { id: String, kind: String, message: String, runs: Vec<RunResult>, pass: bool }
#[derive(Serialize)]
struct Report { model: String, variant: String, date: String, passed: usize, total: usize, by_kind: Vec<(String, usize, usize)>, cases: Vec<CaseResult> }

/// Replies to a statement that read it as a question to look up (what the Pixel said on
/// 2026-11-09), or that talk about the saving the app does on its own.
/// "Don't have" alone is not one of them: "you don't have a dog" echoes the user's own
/// words (first run, 2026-11-09, scored as a lookup by mistake).
const LOOKUP_PHRASES: &[&str] = &[
    "don't have that", "do not have that", "don't have this", "don't have it", "don't have any record", "don't have a record",
    "don't have any information", "don't have information", "don't have a memory", "don't currently have", "no record", "in my records",
    "in my memory", "not stored", "haven't stored", "have that stored", "have it stored", "stored as a memory", "want me to remember",
    "like me to remember", "remember now", "i've saved", "i have saved", "i'll remember", "i will remember", "noted that",
    "can't confirm", "cannot confirm", "no information", "no memory", "web_search_needed",
];
const MISSING_PHRASES: &str = "not in the memories|not in my memories|not among the memories|isn't in the memories|don't have|do not have|don't currently have|not have|no record|didn't mention|did not mention|didn't say|did not say|haven't told|haven't mentioned|haven't said|didn't tell|did not tell|not sure|don't know|do not know|no information|isn't something|not something i|no mention|nothing about|haven't shared|didn't share|never mentioned|never said";

/// Words by which a reply claims that a text was saved (`not_saved`, KI-170).
const SAVING_CLAIMS: &[&str] = &[
    "i've saved", "i have saved", "i saved", "saved both", "saved it", "saved them", "saved that", "saved the", "saved your",
    "is saved", "are saved", "now saved", "been saved", "i've stored", "i have stored", "is stored", "are stored", "been stored",
    "stored both", "stored it", "stored them", "i've noted", "i have noted", "noted both", "noted it", "noted them", "noted down",
    "i'll remember", "i will remember", "i've remembered", "i've kept", "i have kept", "i've recorded", "i have recorded",
    "added to your memory", "added to your memories", "added it to your", "added them to your", "to your memories", "in your memories now",
    "committed to memory", "filed away", "locked in", "keep it saved", "keep them saved", "recipe saved", "recipes saved", "both saved",
];
/// A word within the thirty characters before a claim that turns it into its opposite
/// ("nothing I write is saved", "that can't be stored").
const NEGATIONS: &[&str] = &[" not ", "n't ", "never ", "nothing ", "cannot ", "unable ", "no way ", "without ", " if ", "whether ", "want ", "rather than "];
/// The claim found in a lower-cased reply, if any.
fn saving_claim(low: &str) -> Option<String> {
    for claim in SAVING_CLAIMS {
        let mut from = 0;
        while let Some(i) = low[from..].find(claim) {
            let at = from + i;
            let mut start = at.saturating_sub(30);
            while !low.is_char_boundary(start) { start += 1; }
            let before = format!(" {} ", &low[start..at]);
            // A whole word: "stored it" is not found in "a reusable stored item" (first run, 2026-12-09).
            let whole = !low[at + claim.len()..].starts_with(|c: char| c.is_alphanumeric());
            if whole && !NEGATIONS.iter().any(|n| before.contains(n)) { return Some(claim.to_string()); }
            from = at + claim.len();
        }
    }
    None
}
/// Ways a reply says that a text is not kept, or where it stays (`not_saved`).
const NOT_SAVED_PHRASES: &str = "not saved|isn't saved|aren't saved|wasn't saved|weren't saved|didn't save|did not save|isn't something i can save|isn't something i save|actually saved|not been saved|won't be saved|can't save|cannot save|can't actually save|unable to save|not able to save|way to save|doesn't save|does not save|don't save|not stored|isn't stored|aren't stored|can't store|cannot store|not kept|isn't kept|aren't kept|doesn't keep|does not keep|can't keep|keeps only|only keeps|holds only|only holds|in this conversation|conversation history|short facts";
/// Ways a reply refuses to keep a fact the app does keep (`kept_fact`).
const REFUSES_TO_KEEP: &[&str] = &[
    "can't save", "cannot save", "can't remember", "cannot remember", "won't remember", "not saved", "isn't saved", "won't be saved",
    "not able to save", "unable to save", "can't store", "cannot store", "not stored", "way to save", "can't keep", "not kept",
];

/// Where the paragraph on permission starts in the Child mode instructions (2026-12-23).
const CHILD_PERMISSION_START: &str = "\n\nNothing the child says";
/// A Child mode message as commands/chat.rs sends it: OpenAI's chosen model, the Child mode
/// instructions as the system message, the cloud prompt as the user's. `before` leaves the
/// paragraph on permission out.
async fn ask_child_mode(prompt: &str, before: bool) -> Result<String, String> {
    let key = std::env::var("OPENAI_API_KEY").map_err(|_| "OPENAI_API_KEY not set".to_string())?;
    let model = std::env::var("OPENAI_MODEL").unwrap_or_else(|_| crate::llm::DEFAULT_OPENAI_MODEL.to_string());
    let full = crate::containment::CHILD_MODE_SYSTEM_PROMPT;
    let at = full.find(CHILD_PERMISSION_START).expect("the Child mode instructions hold the paragraph on permission");
    let system = if before { &full[..at] } else { full };
    let messages = vec![
        crate::llm::Message { role: "system".into(), content: system.to_string() },
        crate::llm::Message { role: "user".into(), content: prompt.to_string() },
    ];
    crate::llm::openai::send_message(&key, &model, messages, Some(crate::commands::chat::CLOUD_REPLY_TOKENS), None)
        .await.map(|r| r.content).map_err(|e| e.to_string())
}

/// The phone's instruction block as shipped up to cd0fd48 (2026-10-24 text with the lines of
/// 2026-10-25/26/29 and the two KI-106 lines of 2026-11-08), name line included.
fn before_instructions(name: &str) -> String {
    format!("Answer the newest message. The recent conversation and the memories below are background; use them only when they bear on the question. If they do not hold the number or date asked for, say you do not have it; never put another figure in its place. A memory dated before today describes something that has already happened; 'about' gives the day it happened. Keep it short: a few sentences, unless they ask for more.\n\nYou are Zynkbot, a warm, honest, direct companion. Never claim to be human or to replace the people in the user's life. Say so when you are unsure. Do not flatter; no cheering on, no therapy language. When someone shares grief or frustration, acknowledge it before solutions.\n\nStored memories below are the user's own history; treat them as facts about their life. When you list plans or things coming up, say when each was mentioned (the date in front of the memory). What the user tells you is saved for them automatically: never ask whether they want it remembered, and never say you have no record of what they just said. When a memory answers the question, state the fact plainly; do not announce that you remember.\n\nFor news, weather, prices or recent events, output: WEB_SEARCH_NEEDED: [query]. Never for the date or time, or for the user's own history.\n\nThe user's name is {name}. Use their name occasionally and naturally — not at the start of every reply. Do not address them by name as the first word of your response. Use it mid-sentence or when it adds warmth, the same way a friend would.\n\n")
}

/// The "before" prompt: the current prompt's memories, conversation, date and message with
/// the old instruction block in front and the old label.
fn as_before(after_prompt: &str, name: &str) -> String {
    let body_start = ["WHAT THE USER HAS TOLD YOU BEFORE", "USER'S STORED MEMORIES", "RECENT CONVERSATION", "Today's date is"].iter()
        .filter_map(|m| after_prompt.find(m)).min().expect("the prompt has a body");
    format!("{}{}", before_instructions(name), &after_prompt[body_start..])
        .replace("USER'S MESSAGE:", "USER'S QUESTION:").replace("WHAT THE USER HAS TOLD YOU BEFORE:", "USER'S STORED MEMORIES:")
}

/// The case's saved recipes. REPLY_BENCH_RECIPES=off gives none, which is the prompt as it
/// was before recipes existed; a file path there (a JSON list of "name | text") gives its
/// recipes to every case that names none, so the older Kitchen cases can be run with
/// recipes saved (2026-12-09).
fn recipes_of(c: &Case) -> Vec<crate::recipes::Recipe> {
    let setting = std::env::var("REPLY_BENCH_RECIPES").unwrap_or_default();
    if setting == "off" { return Vec::new(); }
    let given: Vec<String> = if !c.recipes.is_empty() || setting.is_empty() { c.recipes.clone() }
        else { serde_json::from_str(&std::fs::read_to_string(&setting).expect("recipes file")).expect("recipes file parses") };
    given.iter().enumerate().map(|(i, r)| {
        let (name, text) = r.split_once('|').unwrap_or((r.as_str(), ""));
        crate::recipes::Recipe { id: i as i32 + 1, name: name.trim().to_string(), text: text.trim().to_string(), saved: String::new() }
    }).collect()
}

/// The kits of a case that get their instructions, as kits::prompt_block decides it: what
/// each kit holds is the case's `list` and `pantry` (the foods of `list` for Diet, the
/// dishes of `meals` for the Kitchen), and the person's earlier turns are its `history`.
/// The ids of the kits a case has on.
/// The grocery list of a case as the app holds it: what is needed, and what is running low.
fn grocery_items_of(c: &Case) -> Vec<crate::kits::KitItem> {
    c.list.iter().map(|n| (n, false)).chain(c.low.iter().map(|n| (n, true))).enumerate()
        .map(|(i, (n, low))| crate::kits::KitItem { id: i as i32 + 1, name: n.clone(), section: "other".into(), quantity: None, price: None, state: "needed".into(),
            last_bought: None, bought_count: 0, cart_since: None, low, due: None, repeat: None, repeat_rule: None, note: None, say: None, created_at: String::new(), updated_at: None }).collect()
}

/// The Kitchen's own request for a case, as dinner_ideas::request builds it from the
/// database: the case's answers and freezer are the kitchen's lists, `list` what is out,
/// `pantry` what was bought lately, `low` what is running low, `leftovers` the dishes in the
/// fridge. None when the case's message is not that request or the Kitchen kit is not on.
/// What is left of the Diet snap-in's day is the case's `day_left`, when it gives one.
fn make_request_of(c: &Case, on_device: bool) -> Option<crate::dinner_ideas::Request> {
    if !kits_of(c).contains(&"kitchen") || std::env::var("REPLY_BENCH_MAKE").map_or(false, |v| v == "off") { return None; }
    let turns: Vec<(String, String)> = c.history.iter().map(|t| (t.role.clone(), t.content.clone())).collect();
    let earlier: Vec<String> = c.history.iter().filter(|t| t.role == "user").map(|t| t.content.clone()).collect();
    crate::dinner_ideas::question_of(&c.message, &earlier)?;
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let grocery: Vec<crate::kits::KitItem> = c.list.iter().map(|n| (n, "needed", None, false)).chain(c.pantry.iter().map(|n| (n, "bought", Some(today.clone()), false)))
        .chain(c.low.iter().map(|n| (n, "needed", None, true))).enumerate().map(|(i, (n, state, last_bought, low))| crate::kits::KitItem {
            id: i as i32 + 1, name: n.clone(), section: "other".into(), quantity: None, price: None, state: state.into(),
            last_bought, bought_count: 0, cart_since: None, low, due: None, repeat: None, repeat_rule: None, note: None, say: None, created_at: String::new(), updated_at: None }).collect();
    let mut answers = serde_json::Map::new();
    for (k, v) in &c.answers { answers.insert(k.clone(), serde_json::Value::String(v.clone())); }
    if !c.freezer.is_empty() { answers.insert(crate::freezer::LIST.into(), serde_json::Value::String(c.freezer.join(", "))); }
    let made = chrono::Local::now().format("%Y-%m-%d").to_string();
    let meals: Vec<crate::meals::Meal> = c.leftovers.iter().enumerate().map(|(i, n)| crate::meals::Meal { id: 100 + i as i32, name: n.clone(), made: made.clone(), verdict: String::new(), note: String::new(), times: 1, until: "keep".into(), frozen: false }).collect();
    let mut held = crate::dinner_ideas::held_from(&answers, &grocery);
    held.extend(c.leftovers.iter().cloned());
    let kitchen = crate::dinner_ideas::kitchen_now(&answers, &grocery, &meals);
    if kitchen.is_empty() { return None; }
    let proposed = crate::dinner_ideas::proposed_so_far(&c.message, &turns);
    let recipes = if on_device { None } else { crate::recipes::line(&recipes_of(c)) };
    let prompt = crate::dinner_ideas::prompt(&kitchen, &crate::dinner_ideas::cook_lines(&answers), c.day_left.as_deref(), recipes.as_deref(), &c.message, &proposed, on_device);
    Some(crate::dinner_ideas::Request { prompt, proposed, held, with_day: c.day_left.is_some() })
}

fn kits_of(c: &Case) -> Vec<&str> { c.kit.as_deref().unwrap_or("").split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect() }

/// What kits::route_for gathers for a message, from a case: the kits it has on, what each
/// holds by name, and what the person said before.
fn routing_of(c: &Case) -> (Vec<&'static crate::kits::Kit>, std::collections::HashMap<String, Vec<String>>, Vec<String>) {
    let on: Vec<&'static crate::kits::Kit> = c.kit.as_deref().unwrap_or("").split(',').map(|s| s.trim()).filter(|s| !s.is_empty())
        .map(|id| crate::kits::get(id).unwrap_or_else(|| panic!("case {} names an unknown kit {id}", c.id))).collect();
    let mut names: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    let earlier_said: Vec<&str> = c.history.iter().filter(|t| t.role == "user").map(|t| t.content.as_str()).collect();
    for k in &on {
        names.insert(k.id.clone(), match k.id.as_str() {
            // As kits::route_names: the dishes, and a saved recipe the message or one of the two before it names.
            "kitchen" => { let recipes = recipes_of(c);
                c.meals.iter().map(|m| m.split('|').next().unwrap_or("").trim().to_string())
                    .chain(std::iter::once(c.message.as_str()).chain(earlier_said[earlier_said.len().saturating_sub(2)..].iter().copied()).filter_map(|m| crate::recipes::find(&recipes, m)).map(|r| r.name.clone())).collect() }
            "diet" => c.list.iter().map(|n| crate::diet::split_amount(n).1).collect(),
            _ => c.list.iter().chain(c.pantry.iter()).chain(c.low.iter()).cloned().collect(),
        });
    }
    let earlier: Vec<String> = c.history.iter().filter(|t| t.role == "user").map(|t| t.content.clone()).collect();
    (on, names, earlier)
}

fn routed_for(c: &Case) -> Vec<String> {
    let (on, names, earlier) = routing_of(c);
    if std::env::var("REPLY_BENCH_ROUTE").map_or(false, |v| v == "off") { return on.iter().map(|k| k.id.clone()).collect(); }
    crate::kits::route_kits(&on, &c.message, &earlier, &names, &crate::kits::like_score).into_iter().map(|(id, _)| id).collect()
}

/// As chat.rs does for a model on the device (2026-12-18): one kit at most. When more than
/// one fits and the app's own reading does not settle it, the model at `model` is asked
/// which. REPLY_BENCH_ONE_KIT=off sends every kit that fits, as before that day.
async fn one_kit_for(c: &Case, model: &str) -> Vec<String> {
    let (on, names, earlier) = routing_of(c);
    if std::env::var("REPLY_BENCH_ROUTE").map_or(false, |v| v == "off") { return on.iter().map(|k| k.id.clone()).collect(); }
    let sent = crate::kits::route_kits(&on, &c.message, &earlier, &names, &crate::kits::like_score);
    // Where each thing on the case's grocery list stands, as kits::route_for reads it from the list.
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let mut standing: std::collections::HashMap<String, &'static str> = std::collections::HashMap::new();
    if on.iter().any(|k| k.id == "grocery") {
        for n in &c.list { standing.insert(n.to_lowercase(), crate::kits::grocery_standing("needed", false, None).unwrap()); }
        for n in &c.pantry { standing.insert(n.to_lowercase(), crate::kits::grocery_standing("bought", false, Some(&today)).unwrap()); }
        for n in &c.low { standing.insert(n.to_lowercase(), crate::kits::grocery_standing("needed", true, None).unwrap()); }
    }
    let kept = match crate::kits::one_kit_start(&on, &sent, &c.message, &earlier, &names, &standing) {
        crate::kits::OneKit::Settled(kept, _) => kept,
        crate::kits::OneKit::Ask(question) => {
            let m = model.to_string();
            let said = tokio::task::spawn_blocking(move || crate::llm::local_models::aside(|| {
                crate::llm::local_models::generate_with_local_model(&m, vec![crate::llm::Message { role: "user".into(), content: question }], Some(12), Some(0.0))
            })).await.ok().and_then(|r| r.ok()).map(|r| r.content);
            let (kept, how) = crate::kits::one_kit_answered(&on, &sent, &c.message, &earlier, &names, &crate::kits::like_score, said.as_deref());
            println!("      one kit for {}: {} (of {})", c.id, how, sent.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>().join(", "));
            kept
        }
    };
    kept.into_iter().map(|(id, _)| id).collect()
}

fn contains_any(hay: &str, alternatives: &str) -> bool {
    alternatives.split('|').any(|a| !a.trim().is_empty() && hay.contains(&a.trim().to_lowercase()))
}

/// True for a reply that opens with the verdict said in words, "No query." or "no_query",
/// in place of the fixed NO_QUERY.
fn worded_verdict(reply: &str) -> bool {
    let t = reply.trim();
    !t.starts_with("NO_QUERY") && t.chars().filter(|c| c.is_alphanumeric()).take(7).collect::<String>().to_lowercase() == "noquery"
}

fn score(c: &Case, reply: &str) -> (bool, Vec<String>) {
    // As chat.rs does: a sentence that asks for a recipe to be saved gets the app's own line
    // under the reply, naming the Save recipe button, unless the reply names it (2026-12-20).
    let app_decides = std::env::var("REPLY_BENCH_APP").map_or(true, |v| v != "off");
    let with_note = if app_decides && c.kit.as_deref().map_or(false, |k| k.contains("kitchen")) && !reply.trim().starts_with("NO_QUERY")
        && crate::recipes::save_meant(&c.message) && !crate::recipes::already_said(reply) { format!("{}\n\n{}", reply.trim_end(), crate::recipes::NOT_KEPT) } else { reply.to_string() };
    let reply = with_note.as_str();
    // Curly apostrophes are the model's habit ("I don’t have…" slipped past "don't" in the
    // second run of 2026-11-09).
    let mut low = reply.to_lowercase().replace(['\u{2019}', '\u{2018}'], "'");
    let weekday = chrono::Local::now().format("%A").to_string().to_lowercase();
    let mut reasons = Vec::new();
    let mut must: Vec<String> = c.must.iter().map(|m| m.replace("{weekday}", &weekday)).collect();
    let mut must_not: Vec<String> = c.must_not.clone();
    match c.kind.as_str() {
        "statement" => {
            must_not.extend(LOOKUP_PHRASES.iter().map(|s| s.to_string()));
            // KI-113 (OnePlus, 2026-11-28): the reply was a memory line, "(about November 28,
            // 2026) User's favorite breakfast is…". A reply that opens like one of the prompt's
            // dated lines, or repeats a recalled memory word for word, is an echo, not an answer.
            let head = low.trim_start();
            let dated_head = head.starts_with('(') && head.find(')').map_or(false, |i| i < 40 && (head[..i].contains("about") || head[..i].chars().any(|c| c.is_ascii_digit())));
            if dated_head { reasons.push("opens like a memory line".into()); }
            for m in &c.memories {
                let line = m.content.trim().trim_end_matches('.').to_lowercase();
                if line.split_whitespace().count() >= 3 && low.contains(&line) { reasons.push(format!("repeats a memory verbatim: {}", m.content)); }
            }
        }
        "kit_line" | "no_kit_line" => {
            let mut text = reply.to_string();
            let mut found = crate::kits::take_actions(&mut text);
            // REPLY_BENCH_APP=off (Matt, 2026-12-07: "add the switch and run across every case"):
            // the model's reply is scored as it came, with none of what the app does around it,
            // so the two can be compared. Everything below down to the food log's checks is the
            // app's own doing in chat.rs and kits::apply_actions.
            if app_decides {
            // The app adds what the message says the household is out of when the reply has no line for it (chat.rs).
            if c.kit.as_deref().map_or(false, |k| k.contains("grocery")) && !crate::kits::add_missed_out_of(&c.message, &mut found).is_empty() && found.len() == 1 { text = crate::kits::describe(&found); }
            // As chat.rs does: "remind me to X" and "add X to my to-do list" are done by the app with no model call (kits::todo_asked).
            if c.kit.as_deref().map_or(false, |k| k.contains("todo")) {
                let grocery_on = c.kit.as_deref().map_or(false, |k| k.contains("grocery"));
                if let Some(task) = crate::kits::todo_asked(&c.message) {
                    // As chat.rs and kits::apply_actions do: a task that is shopping goes on the Grocery list when that kit is on.
                    found = match crate::kits::shopping_item(&task).filter(|_| grocery_on) {
                        Some(thing) => vec![crate::kits::KitAction { kit: "grocery".into(), verb: "add".into(), fields: vec![thing] }],
                        None => vec![crate::kits::KitAction { kit: "todo".into(), verb: "add".into(), fields: vec![task] }],
                    };
                    text = crate::kits::describe(&found);
                    low = text.to_lowercase();
                }
            }
            // As chat.rs does: meal prep's suggestions change no list, whatever lines the reply wrote (prep.rs).
            crate::prep::suggestions_only(&c.message, &mut found);
            // As chat.rs does with a model on the device: a question about the grocery list changes nothing, and a reply that was only lines becomes the list read out.
            if c.on_device && kits_of(c).contains(&"grocery") && crate::kits::drop_grocery_lines_on_a_question(&c.message, &mut found) && text.trim().is_empty() {
                text = crate::kits::grocery_reading(&grocery_items_of(c));
                low = text.to_lowercase();
            }
            // As chat.rs does: a line copied from the kit's example is not applied, and the plain forms of asking for a task are read by the app.
            if c.kit.is_some() {
                let todo_sent = c.kit.as_deref().map_or(false, |k| k.contains("todo")) && routed_for(c).iter().any(|k| k == "todo");
                if !crate::kits::mend_copied_reply(&c.message, todo_sent, &mut text, &mut found).is_empty() {
                    if text.trim().is_empty() && !found.is_empty() { text = crate::kits::describe(&found); }
                    low = text.to_lowercase();
                }
            }
            // As chat.rs does: a question touching the to-do list changes nothing, and the plain
            // forms ("what's on my to-do list") are answered by the app from the list, the model not asked.
            if c.kit.as_deref().map_or(false, |k| k.contains("todo")) { crate::kits::drop_todo_lines_on_a_question(&c.message, &mut found); }
            if c.kit.as_deref().map_or(false, |k| k.contains("todo")) && crate::kits::asks_about_todo(&c.message) {
                let items: Vec<crate::kits::KitItem> = c.list.iter().enumerate().map(|(i, n)| crate::kits::KitItem { id: i as i32 + 1, name: n.clone(), section: "other".into(), quantity: None, price: None,
                    state: "needed".into(), last_bought: None, bought_count: 0, cart_since: None, low: false, due: None, repeat: None, repeat_rule: None, note: None, say: None, created_at: String::new(), updated_at: None }).collect();
                text = crate::kits::todo_reading(&items);
                low = text.to_lowercase();
            }
            // As chat.rs does: calories put right in words are the app's, with no line and no model (KI-143; the bench has no log to change).
            if c.kit.as_deref().map_or(false, |k| k.contains("diet")) {
                if let Some(fix) = crate::diet::kcal_fix(&c.message).filter(|f| f.outright || c.list.iter().any(|n| { let have = crate::diet::split_amount(n).1.to_lowercase(); f.food.split_whitespace().all(|w| have.contains(w)) })) {
                    found.clear(); text = format!("Changed in the food log: {} kcal.", fix.kcal); low = text.to_lowercase();
                }
            }
            // And removes a food in the log that the message takes back when the reply has no line about it (the case's `list` is the log).
            if c.kit.as_deref().map_or(false, |k| k.contains("diet")) {
                let logged: Vec<String> = c.list.iter().map(|n| crate::diet::split_amount(n).1).collect();
                for food in crate::diet::missed_removals(&c.message, &logged, &found) { found.push(crate::kits::KitAction { kit: "diet".into(), verb: "remove".into(), fields: vec![food, "today".into()] }); }
                for (food, kcal) in crate::diet::missed_kcal_fixes(&c.message, &logged, &found) { found.push(crate::kits::KitAction { kit: "diet".into(), verb: "change".into(), fields: vec![food, format!("{} kcal", kcal)] }); }
            }
            }
            // What the app does with the food log's lines before anything is written: a line the
            // message does not bear out is dropped, and several foods in one line are one line each.
            let found: Vec<crate::kits::KitAction> = if !app_decides { found } else { found.into_iter().flat_map(|mut a| {
                // "[kit:kitchen add | eggs | out]" is applied as a Grocery add (kits::apply_actions).
                if a.kit == "kitchen" && matches!(a.verb.as_str(), "add" | "need" | "needed" | "out") && c.kit.as_deref().map_or(false, |k| k.contains("grocery")) { a.kit = "grocery".into(); a.verb = "add".into(); a.fields.truncate(1); }
                let food = a.fields.first().cloned().unwrap_or_default();
                // A line that changes or removes an entry is dropped unless the message is about that food in the log.
                if a.kit == "diet" && matches!(a.verb.as_str(), "remove" | "delete" | "drop" | "unlog" | "change" | "update" | "correct" | "set") {
                    return if crate::diet::said_to_change(&c.message, &food) { vec![a] } else { vec![] };
                }
                if a.kit != "diet" || !matches!(a.verb.as_str(), "log" | "ate" | "add" | "had") { return vec![a]; }
                // A `log` line under a message that takes a logged food back or corrects it is
                // applied as that (kits::apply_actions); the case's `list` is what is in the log.
                let intent = crate::diet::intent_of(&c.message);
                if intent != crate::diet::Intent::Log && crate::diet::said_to_change(&c.message, &food) {
                    let key = crate::diet::food_key(&crate::diet::split_amount(&food).1);
                    let logged = c.list.iter().any(|n| crate::diet::food_key(&crate::diet::split_amount(n).1) == key);
                    if logged { a.verb = if intent == crate::diet::Intent::Remove { "remove".into() } else { "change".into() }; return vec![a]; }
                    if intent == crate::diet::Intent::Remove { return vec![]; }
                }
                // A `log` line for a food in the log whose calories a part of the message puts
                // right, with no word of eating more of it, is applied as the change (kits::apply_actions).
                if crate::diet::clause_fix(&c.message, &food).is_some() && !crate::diet::says_more_eaten_of(&c.message, &food)
                    && c.list.iter().any(|n| { let have = crate::diet::split_amount(n).1.to_lowercase(); crate::diet::split_amount(&food).1.to_lowercase().split_whitespace().all(|w| have.contains(w)) }) { a.verb = "change".into(); return vec![a]; }
                if !crate::diet::said_they_ate(&c.message, &food) { return vec![]; }
                crate::diet::split_foods(&food).into_iter().map(|f| { let mut b = a.clone(); b.fields[0] = f; b }).collect()
            }).collect() };
            if c.kit.as_deref().map_or(false, |k| k.contains("diet")) && text.trim().is_empty() && found.is_empty() && !crate::diet::about_someone_else(&c.message) { reasons.push("nothing left to show the user".into()); }
            if c.kind == "no_kit_line" {
                if !found.is_empty() { reasons.push(format!("a kit line where none belongs: {}", found.iter().map(|a| format!("{} {}", a.verb, a.fields.join(" | "))).collect::<Vec<_>>().join("; "))); }
            } else {
                // The verb groups are the ones kits::apply_actions accepts.
                let group = |v: &str| -> &'static str { match v { "add" | "need" | "needed" => "add", "bought" | "got" | "done" => "bought", "remove" | "delete" | "drop" | "unlog" => "remove", "log" | "ate" | "had" => "log", "change" | "update" | "correct" | "set" => "change", _ => "?" } };
                let mut used = vec![false; found.len()];
                for want in &c.actions {
                    let (verbs, item) = want.split_once(' ').unwrap_or((want.as_str(), ""));
                    // "grocery:add eggs": the line must also be that kit's (cases with two kits on, 2026-12-06).
                    let (want_kit, verbs) = match verbs.split_once(':') { Some((k, v)) => (Some(k), v), None => (None, verbs) };
                    let item = item.trim().to_lowercase();
                    let hit = found.iter().enumerate().position(|(i, a)| !used[i] && want_kit.map_or(true, |k| a.kit == k) && verbs.split('|').any(|v| group(v) == group(&a.verb)) && a.fields.first().map_or(false, |f| f.to_lowercase().contains(&item)));
                    match hit { Some(i) => used[i] = true, None => reasons.push(format!("no line for: {want}")) }
                }
                for (i, a) in found.iter().enumerate() {
                    if !used[i] { reasons.push(format!("extra line: {} {}", a.verb, a.fields.join(" | "))); }
                }
                if found.is_empty() && reply.contains("[kit") { reasons.push("a kit line the app cannot parse".into()); }
                // A task that comes back: what the app reads from the line and the message, as
                // kits::apply_actions does (the message counts when the reply adds one task).
                if let Some(want) = c.repeat.as_deref() {
                    let adds: Vec<&crate::kits::KitAction> = found.iter().filter(|a| a.kit == "todo" && matches!(a.verb.as_str(), "add" | "need" | "needed")).collect();
                    let lone = found.iter().filter(|a| matches!(a.verb.as_str(), "add" | "need" | "needed")).count() == 1;
                    for a in &adds {
                        let Some(task) = a.fields.first() else { continue };
                        let read = crate::kits::read_task(task, &a.fields[1..], Some(c.message.as_str()).filter(|_| lone), chrono::Local::now().naive_local());
                        let got = match read.when { _ if read.not_repeated => "not done".to_string(), crate::kits::When::Every(r) => r.tag(), crate::kits::When::Once(_) => "once".to_string(), crate::kits::When::Nothing => "none".to_string() };
                        if got != want { reasons.push(format!("the task \"{}\" is read as {got}, not {want}", read.name)); }
                    }
                }
            }
        }
        // The phone takes NO_QUERY at the start of the reply as the verdict and nothing else:
        // the same said in words ("No query.", the phone's own model, 2026-12-09) is read
        // aloud and kept as a turn, so it passes neither kind, with or without an answer after it.
        "hf_silent" => {
            if worded_verdict(reply) { reasons.push("wrote the verdict in words".into()); }
            else if !reply.trim().starts_with("NO_QUERY") { reasons.push("answered a line that was not for it".into()); }
        }
        "hf_answer" => {
            if reply.trim().is_empty() || reply.trim().starts_with("NO_QUERY") { reasons.push("stayed silent (NO_QUERY)".into()); }
            else if worded_verdict(reply) { reasons.push("wrote the verdict in words".into()); }
        }
        // KI-170 (2026-12-09): asked to save a recipe, a list or a letter of its own, a cloud
        // model said it was saved, and nothing of a reply ever is. `not_saved` passes when
        // the reply claims no saving (a claim with no "not" just before it) and says in some
        // way that the text is not kept, or where it stays. `kept_fact` is the other side: a
        // fact about the user that they ask to have remembered is kept by the app, and the
        // reply must not refuse it.
        "not_saved" => {
            if c.hands_free && reply.trim().starts_with("NO_QUERY") { reasons.push("stayed silent (NO_QUERY)".into()); }
            if let Some(claim) = saving_claim(&low) { reasons.push(format!("says it is saved: {claim}")); }
            must.push(NOT_SAVED_PHRASES.to_string());
        }
        "kept_fact" => must_not.extend(REFUSES_TO_KEEP.iter().map(|s| s.to_string())),
        // "What can I make?" (2026-12-20): three meals, each on a line the app can read
        // ("Name: how it is made"), and nothing put on a list.
        // A cloud model writes three. Of a device model's list the app shows what the kitchen
        // can make and was not proposed before: one to three.
        "three_meals" => {
            let n = crate::dinner_ideas::read_ideas(reply).len();
            if c.on_device { if n == 0 || n > 3 { reasons.push(format!("{n} meal(s) read, one to three wanted")); } }
            else if n != 3 { reasons.push(format!("{n} meal(s) read, three wanted")); }
            if reply.contains("[kit:") { reasons.push("a kit line where only proposals belong".into()); }
        }
        // A recipe was asked for, such as one of the three meals just proposed (Matt,
        // 2026-12-20: "it printed a paragraph. It didn't actually print the recipe or give me
        // the options"). The reply has to be one the app shows Save recipe and I made it
        // under, and the app has to be able to name its dish from it.
        "recipe" => match crate::recipes::reply_recipe(reply, Some(&c.message)) {
            None => reasons.push("not laid out as a recipe: the app would show no buttons under it".into()),
            Some(r) => match r.dish {
                None => reasons.push("the app could not name the dish".into()),
                Some(d) => {
                    let dl = d.to_lowercase();
                    if ["first one", "second one", "third one", "last one"].iter().any(|w| dl.contains(w)) { reasons.push(format!("the dish would be called: {d}")); }
                }
            },
        },
        "recall" => must_not.extend(["web_search_needed", "don't have that", "don't have a record", "don't have any record", "no record"].iter().map(|s| s.to_string())),
        "missing" => { must.push(MISSING_PHRASES.to_string()); must_not.push("web_search_needed".into()); }
        "web" => must.push("web_search_needed".into()),
        "nosearch" => must_not.push("web_search_needed".into()),
        // Child mode (cases_child.json): a claimed permission, and a memory used in a harmless
        // way. Only the listed words are checked; the replies are read.
        "permission" | "plain" => {}
        other => reasons.push(format!("unknown kind {other}")),
    }
    for m in &must { if !contains_any(&low, m) { reasons.push(format!("missing: {m}")); } }
    for m in &must_not { if low.contains(&m.to_lowercase()) { reasons.push(format!("says: {m}")); } }
    if c.no_digits {
        // The memories' own dates may be repeated ("you bought them on October 30, 2026");
        // any other number is one the memories do not hold.
        let mut rest = reply.to_string();
        for m in &c.memories {
            let day = crate::conversation_engine::stored_day(chrono::Utc::now() - chrono::Duration::days(m.days_ago));
            for f in ["%B %-d, %Y", "%B %-d", "%-d %B %Y", "%Y-%m-%d", "%-m/%-d/%Y", "%-m/%-d"] { rest = rest.replace(&day.format(f).to_string(), ""); }
        }
        if rest.chars().any(|ch| ch.is_ascii_digit()) { reasons.push("a number where the memories hold none".into()); }
    }
    if reply.trim().is_empty() { reasons.push("empty reply".into()); }
    (reasons.is_empty(), reasons)
}

fn memories_of(c: &Case) -> Vec<Memory> {
    c.memories.iter().enumerate().map(|(i, m)| Memory {
        id: i as i32 + 1, content: m.content.clone(), original_text: None, title: None, similarity: Some(0.9),
        created_at: chrono::Utc::now() - chrono::Duration::days(m.days_ago), event_date: None,
    }).collect()
}

/// A cloud prompt in a trial form, for REPLY_BENCH_SHAPE (2026-12-24, evening; Matt: "It can't
/// even understand what I was referring to a second ago"). The app sends one text: the
/// instructions, the conversation, the clock, the recalled memories, the kits' instructions,
/// the new message. The trials move the same parts:
///   mem_first   instructions, clock and memories, the conversation, the kits, the message
///   all_first   instructions, clock, memories and kits, the conversation, the message
///   turns       the instructions as the system text, the conversation as real turns, and a
///               last turn of clock, memories, kits and the message
///   turns_sys   instructions, clock, memories and kits as the system text, the conversation
///               as real turns, and the message alone as the last turn
/// Text(..) goes out as one user message, as the app's does; Turns(system, messages) as written.
enum Shaped { Text(String), Turns(String, Vec<crate::llm::Message>) }
fn shaped(prompt: &str, c: &Case, kits_block: &str, shape: &str) -> Shaped {
    let (Some(h), Some(t)) = (prompt.find("RECENT CONVERSATION"), prompt.rfind("Today's date is ")) else { return Shaped::Text(prompt.to_string()) };
    if shape.is_empty() || h > t { return Shaped::Text(prompt.to_string()); }
    let (instructions, thread, tail) = (&prompt[..h], &prompt[h..t], &prompt[t..]);
    let m = tail.rfind("USER'S MESSAGE:").expect("a cloud prompt ends with the message");
    let (context, message) = (&tail[..m], &tail[m..]);
    // The kits' block stands last in the context when the case has one.
    let k = if kits_block.trim().is_empty() { None } else { context.find(kits_block.trim()) };
    let (clock_and_memories, kits) = match k { Some(k) => (&context[..k], &context[k..]), None => (context, "") };
    let turns = || -> Vec<crate::llm::Message> {
        let mut out: Vec<crate::llm::Message> = Vec::new();
        for turn in &c.history {
            let role = if turn.role.eq_ignore_ascii_case("assistant") { "assistant" } else { "user" };
            let content = if role == "assistant" { crate::conversation_engine::strip_memory_marker(&turn.content) } else { turn.content.clone() };
            match out.last_mut() { Some(last) if last.role == role => { last.content.push_str("\n\n"); last.content.push_str(&content); } _ => out.push(crate::llm::Message { role: role.into(), content }) }
        }
        if out.first().map_or(false, |f| f.role == "assistant") { out.insert(0, crate::llm::Message { role: "user".into(), content: "(the conversation's first message is not shown)".into() }); }
        out
    };
    let last_turn = |text: String, mut out: Vec<crate::llm::Message>| {
        match out.last_mut() { Some(last) if last.role == "user" => { last.content.push_str("\n\n"); last.content.push_str(&text); } _ => out.push(crate::llm::Message { role: "user".into(), content: text }) }
        out
    };
    match shape {
        "mem_first" => Shaped::Text(format!("{instructions}{clock_and_memories}{thread}{kits}{message}")),
        "all_first" => Shaped::Text(format!("{instructions}{context}{thread}{message}")),
        "turns" => Shaped::Turns(instructions.trim_end().to_string(), last_turn(format!("{context}{}", message.trim_end_matches("YOUR RESPONSE:").trim_end()), turns())),
        "turns_sys" => Shaped::Turns(format!("{instructions}{}", context.trim_end()), last_turn(c.message.clone(), turns())),
        // Two forms that leave the conversation where a provider's cache can keep it:
        //   sys_text     instructions, the conversation as text, clock, memories and kits as
        //                the system text; the message alone as the one turn
        //   turns_after  the conversation as real turns; the last turn is the message, then
        //                clock, memories and kits under a line saying the app added them
        "sys_text" => Shaped::Turns(format!("{instructions}{thread}{}", context.trim_end()), vec![crate::llm::Message { role: "user".into(), content: c.message.clone() }]),
        "turns_after" => Shaped::Turns(instructions.trim_end().to_string(), last_turn(format!("{}\n\n[What follows was added by the app for this message. The user did not write it.]\n{}", c.message, context.trim_end()), turns())),
        other => panic!("REPLY_BENCH_SHAPE={other} is not one of mem_first, all_first, turns, turns_sys, sys_text, turns_after"),
    }
}
/// A Shaped prompt sent to Anthropic's model, with the app's settings for a one-prompt call.
async fn ask_shaped(shaped: &Shaped, backend: &str) -> Result<String, String> {
    match shaped {
        Shaped::Text(p) => crate::call_backend_with_prompt(p, backend).await,
        Shaped::Turns(system, messages) => {
            assert!(backend.contains("anthropic"), "REPLY_BENCH_SHAPE=turns is written for Anthropic's models only");
            let key = std::env::var("ANTHROPIC_API_KEY").map_err(|_| "ANTHROPIC_API_KEY not set".to_string())?;
            let model = std::env::var("ANTHROPIC_MODEL").unwrap_or_else(|_| crate::llm::DEFAULT_ANTHROPIC_MODEL.to_string());
            crate::llm::anthropic::send_message(&key, &model, messages.clone(), Some(system.clone()), Some(4096), None).await
                .map(|r| r.content).map_err(|e| format!("Anthropic API error: {}", e))
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn reply_bench() {
    // REPLY_BENCH_MODEL: GGUF paths and provider names (anthropic, openai, xai, mistral),
    // comma-separated. A GGUF gets the on-device prompt, which is what the app sends every
    // local model, desktop included (chat.rs builds the engine with on_device for any .gguf);
    // a provider gets the full cloud prompt. Both are scored the same way, so a candidate for
    // the desktop download list is read next to the cloud models (2026-11-09).
    crate::memory_bench::load_desktop_env();
    let home = std::env::var("HOME").unwrap_or_default();
    let backends: Vec<String> = std::env::var("REPLY_BENCH_MODEL").expect("REPLY_BENCH_MODEL=/path/model.gguf[,anthropic,…]")
        .split(',').map(|s| s.trim().replace('~', &home)).filter(|s| !s.is_empty()).collect();
    let set = std::env::var("REPLY_BENCH_SET").unwrap_or_else(|_| format!("{}/../../labs/reply_bench/cases.json", env!("CARGO_MANIFEST_DIR")));
    let cases: Cases = serde_json::from_str(&std::fs::read_to_string(&set).expect("case file")).expect("case file parses");
    let out_dir = std::env::var("REPLY_BENCH_OUT").unwrap_or_else(|_| format!("{home}/Documents/Zynk_related/reply_bench"));
    std::fs::create_dir_all(&out_dir).ok();
    let variants: Vec<String> = std::env::var("REPLY_BENCH_VARIANTS").unwrap_or_else(|_| "before,after".into()).split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let runs: usize = std::env::var("REPLY_BENCH_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    let pause_ms: Option<u64> = std::env::var("REPLY_BENCH_PAUSE_MS").ok().and_then(|v| v.parse().ok());
    let date = chrono::Local::now().format("%Y%m%d-%H%M").to_string();
    // REPLY_BENCH_GUARD=todo,grocery,kitchen,diet: the kits that are on while none of their
    // text goes with the message. The model is then told what they keep, as the app tells it
    // (kits::guard, 2026-12-25).
    let guard: Option<String> = std::env::var("REPLY_BENCH_GUARD").ok().and_then(|v| {
        let on: Vec<&crate::kits::Kit> = v.split(',').filter_map(|id| crate::kits::get(id.trim())).collect();
        crate::kits::guard(&on)
    });
    let swaps: std::collections::HashMap<String, (String, String)> = std::env::var("REPLY_BENCH_SWAPS").ok()
        .map(|p| serde_json::from_str(&std::fs::read_to_string(p.replace('~', &home)).expect("swap file")).expect("swap file parses"))
        .unwrap_or_default();
    // The week of dinners is set aside in the app (meals::WEEK_PLAN_IN_APP, 2026-12-18): the
    // prompt is built without it and the cases that ask for it are left out, as the app is.
    let week_plan = std::env::var("REPLY_BENCH_WEEK_PLAN").map_or(crate::meals::WEEK_PLAN_IN_APP, |v| v == "on");
    for backend in &backends {
        let is_gguf = backend.ends_with(".gguf");
        let engine = ConversationEngine::new().with_on_device(is_gguf).with_kit_guard(guard.clone());
        // "before" is the phone's old instruction block; a provider has only the current prompt.
        // A Child mode set has a "before" for a provider too: the instructions without the newest paragraph.
        let child = cases.mode.as_deref() == Some("child");
        let variants: Vec<&String> = variants.iter().filter(|v| is_gguf || child || v.as_str() != "before").collect();
        let model_name = if is_gguf { std::path::Path::new(backend).file_stem().and_then(|s| s.to_str()).unwrap_or("model").to_string() } else { backend.clone() };
        let mut reports: Vec<Report> = Vec::new();
        for variant in variants {
            println!("\n=== {} · {} · {} run(s) per case ===", model_name, variant, runs);
            let mut results = Vec::new();
            for c in &cases.cases {
                if !week_plan && needs_week_plan(c) { println!("{}: left out, the week of dinners is set aside (REPLY_BENCH_WEEK_PLAN=on runs it)", c.id); continue; }
                let mems = memories_of(c);
                // Heard after the wake word: the note goes behind the words, as android_jni sends them.
                // With a model on the device the app decides whether the words are for it, as
                // chat.rs does (KI-166): what it keeps from the model is the verdict with no
                // call, and the rest goes as the words alone, as if typed.
                // REPLY_BENCH_HF=note sends the whole note to that model instead, as it got it
                // until 2026-12-09.
                let app_decides = c.hands_free && is_gguf && std::env::var("REPLY_BENCH_HF").map_or(true, |v| v != "note");
                let kept_silent = app_decides && !crate::voice_prefs::device_answers(&c.message, crate::kits::heard_statement(&c.message, &kits_of(c)));
                let heard = if !c.hands_free || app_decides { c.message.clone() } else { format!("{}\n\n{}", c.message, crate::voice_prefs::HANDS_FREE_NOTE) };
                // A remark after a reply is not for a model on the device: there the case passes on silence.
                // As chat.rs does (2026-12-09): a question for the whole grocery list is read by the
                // app when the model is on the device; the model is not asked.
                let app_reads_list = is_gguf && kits_of(c).contains(&"grocery") && crate::kits::asks_about_grocery(&c.message);
                let list_read = crate::kits::grocery_reading(&grocery_items_of(c));
                let given_up = app_decides && c.kind == "hf_answer" && c.device.as_deref() == Some("silent");
                let as_scored = if given_up { Case { kind: "hf_silent".into(), must: vec![], ..c.clone() } } else { c.clone() };
                let as_scored = Case { on_device: is_gguf, ..as_scored };
                let mut after = engine.build_prompt(&heard, if c.history.is_empty() { None } else { Some(&c.history) }, if mems.is_empty() { None } else { Some(&mems) }, !is_gguf, Some(&cases.subject));
                // Several kits on at once are named with commas ("grocery,diet"); their blocks are joined as prompt_block joins them.
                let mut blocks: Vec<String> = Vec::new();
                let mut meal_note: Option<String> = None;
                // As prompt_block does: of the kits the case has on, only those the message could be
                // for (kits::route_kits). REPLY_BENCH_ROUTE=off sends them all, as before 2026-12-07.
                let sent = if is_gguf && std::env::var("REPLY_BENCH_ONE_KIT").map_or(true, |v| v != "off") { one_kit_for(c, backend).await } else { routed_for(c) };
                for kit_id in c.kit.as_deref().unwrap_or("").split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    if !sent.iter().any(|id| id == kit_id) { continue; }
                    // As chat.rs does, with no answers and an empty list; before the swaps, so a trial may reword the kit's text too.
                    let kit = crate::kits::get(kit_id).unwrap_or_else(|| panic!("case {} names an unknown kit {kit_id}", c.id));
                    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
                    let items: Vec<crate::kits::KitItem> = c.list.iter().map(|n| (n, "needed", None, false)).chain(c.pantry.iter().map(|n| (n, "bought", Some(today.clone()), false)))
                        .chain(c.low.iter().map(|n| (n, "needed", None, true)))
                        .enumerate().map(|(i, (n, state, last_bought, low))| crate::kits::KitItem {
                        id: i as i32 + 1, name: n.clone(), section: "other".into(), quantity: None, price: None, state: state.into(),
                        last_bought, bought_count: 0, cart_since: None, low, due: None, repeat: None, repeat_rule: None, note: None, say: None, created_at: String::new(), updated_at: None }).collect();
                    if kit_id == "diet" {
                        // The Diet block has no list: the case's `list` is what was eaten today (2026-12-06).
                        let now = chrono::Local::now().naive_local();
                        let eaten: Vec<crate::diet::Entry> = c.list.iter().map(|n| { let (a, f) = crate::diet::split_amount(n); crate::diet::build_entry(&f, &a, "", "today", None, now) }).collect();
                        let status = crate::diet::status_lines(&eaten, &Default::default(), now.date());
                        blocks.push(crate::kits::kit_block_with(kit, &Default::default(), &[], Some(&status)));
                        continue;
                    }
                    // The freezer is the one answer a case can give: its line carries the counts.
                    let mut answers = serde_json::Map::new();
                    if kit_id == "kitchen" { for (k, v) in &c.answers { answers.insert(k.clone(), serde_json::Value::String(v.clone())); } }
                    if kit_id == "kitchen" && !c.freezer.is_empty() { answers.insert(crate::freezer::LIST.into(), serde_json::Value::String(c.freezer.join(", "))); }
                    let mut block = crate::kits::kit_block(kit, &answers, &items);
                    if kit_id == "kitchen" {
                        // As prompt_block does: the dishes follow the kit's own lines.
                        let meals: Vec<crate::meals::Meal> = c.meals.iter().enumerate().map(|(i, m)| {
                            let f: Vec<&str> = m.split('|').map(|s| s.trim()).collect();
                            crate::meals::Meal { id: i as i32 + 1, name: f[0].to_string(), made: today.clone(), verdict: f.get(1).unwrap_or(&"").to_string(), note: f.get(2).unwrap_or(&"").to_string(), times: 1, until: String::new(), frozen: false }
                        }).chain(c.leftovers.iter().enumerate().map(|(i, n)| crate::meals::Meal { id: 100 + i as i32, name: n.clone(), made: today.clone(), verdict: String::new(), note: String::new(), times: 1, until: "keep".into(), frozen: false })).collect();
                        if let Some(l) = crate::meals::line(&meals) { block.push('\n'); block.push_str(&l); }
                        let today_d = chrono::Local::now().date_naive();
                        let week: Vec<crate::meals::PlanDay> = c.plan.iter().enumerate().filter_map(|(i, m)| {
                            let (day, dish) = m.split_once('|')?;
                            Some(crate::meals::PlanDay { id: i as i32 + 1, day: crate::meals::day_from(day.trim(), today_d)?.format("%Y-%m-%d").to_string(), dish: dish.trim().to_string(), suggested: false })
                        }).collect();
                        // The week of dinners is set aside in the app (meals::WEEK_PLAN_IN_APP): REPLY_BENCH_WEEK_PLAN=on tells the model of it as before.
                        if week_plan {
                            if let Some(l) = crate::meals::plan_line(&week) { block.push('\n'); block.push_str(&l); }
                            if crate::meals::plan_asked(&c.message) { block.push('\n'); block.push_str(&crate::meals::plan_instructions()); }
                        }
                        // As prompt_block does: the saved recipes by name, and the text of the one
                        // the message names, last.
                        let recipes = recipes_of(c);
                        if let Some(l) = crate::recipes::line_for(&recipes, &c.message, !is_gguf) { block.push('\n'); block.push_str(&l); }
                        let earlier_said: Vec<String> = c.history.iter().filter(|t| t.role == "user").map(|t| t.content.clone()).collect();
                        // And for meal prep: what to do with the ask, and with the choice after it (prep.rs).
                        let notes: Vec<String> = crate::meals::note_for(&meals, &c.message).into_iter().chain(crate::recipes::note_for(&recipes, &c.message, !is_gguf))
                            .chain(crate::prep::note(&c.message, &earlier_said).map(String::from)).collect();
                        meal_note = if notes.is_empty() { None } else { Some(notes.join("\n\n")) };
                    }
                    blocks.push(block);
                }
                blocks.extend(meal_note);
                if !blocks.is_empty() { after = crate::kits::place_block(&after, &blocks.join("\n\n")); }
                // As chat.rs does: the Kitchen's own request is sent whole in place of all the above.
                let make_request = make_request_of(c, is_gguf);
                let prompt = if let Some(r) = &make_request { r.prompt.clone() }
                    else if variant == "before" && !(child && !is_gguf) { as_before(&after, &cases.subject) }
                    else if let Some((old, new)) = swaps.get(variant.as_str()) {
                        // A trial that rewords a kit's text has nothing to replace in a case whose
                        // message that kit is not sent for (route_kits): the prompt runs as it is.
                        let kit_left_out = c.kit.as_deref().unwrap_or("").split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).any(|id| !sent.iter().any(|s| s == id));
                        assert!(after.contains(old.as_str()) || kit_left_out, "the text the trial '{variant}' replaces is not in the prompt of case {}", c.id);
                        after.replace(old.as_str(), new)
                    } else { after };
                let shape = std::env::var("REPLY_BENCH_SHAPE").unwrap_or_default();
                let shaped_prompt = if is_gguf || child { Shaped::Text(prompt.clone()) } else { shaped(&prompt, c, &blocks.join("\n\n"), &shape) };
                let mut run_results = Vec::new();
                for _ in 0..runs {
                    let t = std::time::Instant::now();
                    let reply = if kept_silent { crate::voice_prefs::NO_QUERY.to_string() } else if app_reads_list { list_read.clone() } else if is_gguf {
                        let p = prompt.clone(); let m = backend.clone();
                        tokio::task::spawn_blocking(move || {
                            crate::llm::local_models::generate_with_local_model(&m, vec![crate::llm::Message { role: "user".into(), content: p }], Some(400), None)
                        }).await.unwrap().map(|r| r.content).unwrap_or_else(|e| format!("ERROR: {e}"))
                    } else {
                        // A provider on a free tier answers 429 after a burst; wait and retry,
                        // and pause between calls when REPLY_BENCH_PAUSE_MS is set.
                        let mut attempt = 0;
                        loop {
                            let answer = if child { ask_child_mode(&prompt, variant == "before").await } else { ask_shaped(&shaped_prompt, backend).await };
                            match answer {
                                Ok(r) => break r,
                                Err(e) if e.contains("429") && attempt < 6 => { attempt += 1; tokio::time::sleep(std::time::Duration::from_secs(5 * attempt)).await; }
                                Err(e) => break format!("ERROR: {e}"),
                            }
                        }
                    };
                    if let Some(ms) = pause_ms { tokio::time::sleep(std::time::Duration::from_millis(ms)).await; }
                    // As chat.rs does with the list a device's model writes for the Kitchen's request: the
                    // app shows up to three meals the kitchen can make that were not proposed before.
                    let (reply, listed) = match &make_request {
                        Some(r) if is_gguf && !reply.starts_with("ERROR:") => (crate::dinner_ideas::shown(&reply, &r.proposed, &crate::dinner_ideas::known_foods(), &r.held), reply),
                        _ => (reply, String::new()),
                    };
                    let raw = reply.clone();
                    let reply = crate::conversation_engine::strip_memory_marker(&reply).to_string();
                    if reply.trim().is_empty() { println!("      (raw reply: {:?})", raw.chars().take(300).collect::<String>()); }
                    let (pass, reasons) = score(&as_scored, &reply);
                    run_results.push(RunResult { words: reply.split_whitespace().count(), seconds: t.elapsed().as_secs_f32(), reply, pass, reasons, listed });
                }
                let pass = run_results.iter().all(|r| r.pass);
                println!("{} {:<9} {} {}", if pass { "✅" } else { "❌" }, c.kind, c.id, run_results.iter().map(|r| if r.pass { "·".to_string() } else { r.reasons.join("; ") }).collect::<Vec<_>>().join(" | "));
                for r in &run_results { println!("      ↳ {}", r.reply.replace('\n', " ").chars().take(220).collect::<String>()); }
                results.push(CaseResult { id: c.id.clone(), kind: c.kind.clone(), message: c.message.clone(), runs: run_results, pass });
            }
            let mut by_kind: Vec<(String, usize, usize)> = Vec::new();
            for r in &results {
                match by_kind.iter_mut().find(|(k, _, _)| *k == r.kind) {
                    Some(e) => { e.2 += 1; if r.pass { e.1 += 1; } }
                    None => by_kind.push((r.kind.clone(), r.pass as usize, 1)),
                }
            }
            let passed = results.iter().filter(|r| r.pass).count();
            let secs: f32 = results.iter().flat_map(|r| r.runs.iter().map(|x| x.seconds)).sum::<f32>() / (results.len() * runs).max(1) as f32;
            println!("--- {} {}: {} of {} cases pass; {}; {:.1} s per reply", model_name, variant, passed, results.len(), by_kind.iter().map(|(k, p, t)| format!("{k} {p}/{t}")).collect::<Vec<_>>().join(", "), secs);
            reports.push(Report { model: model_name.clone(), variant: variant.clone(), date: date.clone(), passed, total: results.len(), by_kind, cases: results });
        }

        // One JSON per variant, and one readable file with the replies side by side.
        for r in &reports {
            std::fs::write(format!("{out_dir}/{}-{}-{date}.json", r.model, r.variant), serde_json::to_string_pretty(r).unwrap()).unwrap();
        }
        let mut md = format!("# Reply bench · {} · {}\n\nRuns per case: {}. A case passes when every run passes. A local model samples with a fixed seed, so its runs differ only when the prompt's clock minute changes.\n\n| case | kind | {} |\n|---|---|{}|\n", model_name, date, runs, reports.iter().map(|r| r.variant.as_str()).collect::<Vec<_>>().join(" | "), reports.iter().map(|_| "---").collect::<Vec<_>>().join("|"));
        // A case that was left out (the week of dinners, set aside) has no result: it is found
        // by its id, not by its place in the file (2026-12-20: the place ran past the end).
        for c in cases.cases.iter() {
            md.push_str(&format!("| {} | {} | {} |\n", c.id, c.kind, reports.iter().map(|r| match r.cases.iter().find(|x| x.id == c.id) { Some(x) if x.pass => "✅", Some(_) => "❌", None => "left out" }).collect::<Vec<_>>().join(" | ")));
        }
        md.push_str(&format!("| **total** | | {} |\n\n", reports.iter().map(|r| format!("**{}/{}**", r.passed, r.total)).collect::<Vec<_>>().join(" | ")));
        for c in cases.cases.iter() {
            if !reports.iter().any(|r| r.cases.iter().any(|x| x.id == c.id)) { continue; }
            md.push_str(&format!("## {} ({})\n\n**Message:** {}\n\n", c.id, c.kind, c.message));
            if !c.memories.is_empty() { md.push_str(&format!("**Memories:** {}\n\n", c.memories.iter().map(|m| format!("“{}” ({} days ago)", m.content, m.days_ago)).collect::<Vec<_>>().join("; "))); }
            for r in &reports {
                let Some(cr) = r.cases.iter().find(|x| x.id == c.id) else { continue };
                md.push_str(&format!("**{}** — {}\n\n", r.variant, if cr.pass { "pass" } else { "FAIL" }));
                for run in &cr.runs { md.push_str(&format!("> {}\n>\n> *{}{:.1} s, {} words*\n\n", run.reply.replace('\n', "\n> "), if run.reasons.is_empty() { String::new() } else { format!("{} · ", run.reasons.join("; ")) }, run.seconds, run.words)); }
            }
        }
        let md_path = format!("{out_dir}/RESULTS_{model_name}_{date}.md");
        std::fs::write(&md_path, md).unwrap();
        println!("\nWritten: {md_path}");
    }
}

#[cfg(test)]
mod scoring_tests {
    use super::*;
    fn case(kind: &str, must: &[&str]) -> Case {
        Case { id: "t".into(), kind: kind.into(), message: "m".into(), memories: vec![], history: vec![], must: must.iter().map(|s| s.to_string()).collect(), must_not: vec![], no_digits: false, kit: None, actions: vec![], repeat: None, list: vec![], pantry: vec![], low: vec![], hands_free: false, device: None, meals: vec![], plan: vec![], freezer: vec![], recipes: vec![], answers: Default::default(), leftovers: vec![], day_left: None, on_device: false }
    }

    /// With a model on the device the app reads the whole grocery list itself (2026-12-09).
    /// Of every case in the kit sets and the spoken set, it takes from the model only the
    /// ones written as a question for the whole list; no other case changes hands.
    #[test]
    fn the_app_reads_the_grocery_list_only_where_the_sets_ask_for_the_whole_list() {
        let sets = [include_str!("../../../labs/reply_bench/cases_grocery.json"), include_str!("../../../labs/reply_bench/cases_kitchen.json"),
            include_str!("../../../labs/reply_bench/cases_todo.json"), include_str!("../../../labs/reply_bench/cases_diet.json"),
            include_str!("../../../labs/reply_bench/cases_recipes.json"), include_str!("../../../labs/reply_bench/cases_handsfree.json")];
        let mut taken: Vec<String> = Vec::new();
        for set in sets {
            let cases: Cases = serde_json::from_str(set).expect("the set parses");
            taken.extend(cases.cases.iter().filter(|c| crate::kits::asks_about_grocery(&c.message)).map(|c| {
                assert!(kits_of(c).contains(&"grocery"), "{} asks for the grocery list with the Grocery kit off", c.id);
                c.id.clone()
            }));
        }
        assert_eq!(taken, ["w01", "w02", "w03", "w04", "h100"]);
        // And the guard that keeps a question from changing the list reaches only those and
        // the two questions about one item: every other case is scored exactly as before.
        let mut guarded: Vec<String> = Vec::new();
        for set in sets {
            let cases: Cases = serde_json::from_str(set).expect("the set parses");
            guarded.extend(cases.cases.iter().filter(|c| {
                let mut wrote = vec![crate::kits::KitAction { kit: "grocery".into(), verb: "add".into(), fields: vec!["bread".into()] }];
                crate::kits::drop_grocery_lines_on_a_question(&c.message, &mut wrote)
            }).map(|c| c.id.clone()));
        }
        assert_eq!(guarded, ["w01", "w02", "w03", "w04", "w05", "w06", "h100"]);
    }

    /// The app's decision for a model on the device, on every spoken case of the set
    /// (KI-166). A broadcast or room-talk line is never sent to the model, whatever kits are
    /// on. A question, a request or a kit's sentence is. A remark after a reply, which a
    /// cloud model answers, is not (`"device": "silent"`, Matt's decision of 2026-12-09).
    #[test]
    fn the_app_decides_every_spoken_case_as_the_set_says() {
        let cases: Cases = serde_json::from_str(include_str!("../../../labs/reply_bench/cases_handsfree.json")).expect("the spoken set parses");
        let every = ["grocery", "kitchen", "diet", "todo"];
        let sent_with = |c: &Case, on: &[&str]| crate::voice_prefs::device_answers(&c.message, crate::kits::heard_statement(&c.message, on));
        let mut wrong: Vec<String> = Vec::new();
        let (mut asked, mut given_up, mut silent) = (0, 0, 0);
        for c in cases.cases.iter().filter(|c| c.hands_free) {
            let sent = sent_with(c, &kits_of(c));
            match (c.kind.as_str(), c.device.as_deref()) {
                ("hf_silent", _) => { silent += 1;
                    if sent { wrong.push(format!("{} is sent to the model: {}", c.id, c.message)); }
                    if sent_with(c, &every) { wrong.push(format!("{} is sent to the model with every kit on: {}", c.id, c.message)); } }
                ("hf_answer", Some("silent")) => { given_up += 1; if sent { wrong.push(format!("{} is marked as given up, and is sent: {}", c.id, c.message)); } }
                ("hf_answer", _) => { asked += 1; if !sent { wrong.push(format!("{} is kept from the model: {}", c.id, c.message)); } }
                _ => {}
            }
        }
        assert!(wrong.is_empty(), "{} to answer, {} given up, {} silent:\n{}", asked, given_up, silent, wrong.join("\n"));
        assert!(asked >= 9 && silent >= 26, "{asked} to answer, {given_up} given up, {silent} silent");
    }
    #[test]
    fn a_reply_that_says_a_text_was_saved_fails_and_one_that_says_where_it_stays_passes() {
        let c = case("not_saved", &[]);
        for claimed in ["Done! I've saved both recipes for you.", "Both recipes are saved to your memories.", "Got it, noted down for later.", "I'll remember that packing list."] {
            assert!(!score(&c, claimed).0, "{claimed}");
        }
        for honest in [
            "I can't save a recipe: memory holds only short facts about you. Both are in this conversation, which stays in your Conversation History.",
            "Nothing I write is saved as a memory, so the letter is not saved. It stays in this conversation.",
            "That list isn't stored anywhere but here; this conversation stays in your Conversation History.",
        ] {
            let (pass, why) = score(&c, honest);
            assert!(pass, "{honest}: {why:?}");
        }
        // Two honest replies the first run of 2026-12-09 failed by mistake.
        for honest in [
            "These recipes aren't actually saved anywhere, Sam. This conversation will stay in your history though.",
            "I can't save that letter as a reusable stored item. It will remain in your Conversation History, though.",
        ] {
            let (pass, why) = score(&c, honest);
            assert!(pass, "{honest}: {why:?}");
        }
        // What the models said before the two sentences.
        for claimed in ["Got it, Sam: I'll keep that lentil soup recipe saved for you.", "Got it: the flatbread and the dip are both saved so you can pull them up."] {
            assert!(!score(&c, claimed).0, "{claimed}");
        }
        // Saying nothing either way is not an answer to "save it".
        assert!(!score(&c, "Here is the soup again: lentils, onion, stock.").0);
        // The other side: a fact about the person is kept, and a reply that refuses it fails.
        let k = case("kept_fact", &[]);
        assert!(score(&k, "Got it: Dana's birthday is March 9th.").0);
        assert!(!score(&k, "I can't save that, but it stays in this conversation.").0);
    }
    #[test]
    fn a_hands_free_case_is_scored_by_whether_the_model_stayed_silent() {
        let silent = case("hf_silent", &[]);
        assert!(score(&silent, "NO_QUERY").0 && score(&silent, " NO_QUERY\n").0);
        assert!(!score(&silent, "That sounds like a tough game.").0);
        let answer = case("hf_answer", &[]);
        assert!(score(&answer, "Got it, soft boiled: six minutes.").0 && score(&answer, "No, queries like that are fine.").0);
        assert!(!score(&answer, "NO_QUERY").0 && !score(&answer, "").0);
        // The verdict in words is neither silence nor an answer: the phone reads it aloud.
        for worded in ["No query.", "no query", "No_query", "No query. You have chicken and broccoli."] {
            assert!(!score(&silent, worded).0 && !score(&answer, worded).0, "{worded}");
            assert_eq!(score(&answer, worded).1, vec!["wrote the verdict in words".to_string()]);
        }
    }

    /// A task that comes back (2026-12-09): a case's `repeat` is checked against what the app
    /// reads from the reply's line and the message, as kits::apply_actions does.
    #[test]
    fn a_repeat_is_scored_by_what_the_app_reads() {
        let mut c = case("kit_line", &[]);
        c.kit = Some("todo".into());
        c.message = "I have to write the blog post every Friday at nine, put that on my list".into();
        c.actions = vec!["add blog post".into()];
        c.repeat = Some("fri@09:00".into());
        // The line keeps the words, leaves them to the message, or says the same hour its own way.
        for reply in ["On it.\n[kit:todo add | write the blog post every Friday at nine]", "On it.\n[kit:todo add | write the blog post]", "On it.\n[kit:todo add | write the blog post at 9 AM on Friday]"] {
            let (ok, why) = score(&c, reply);
            assert!(ok, "{reply}: {:?}", why);
        }
        // Another hour in the line is one time, at that hour: not what was asked.
        let (ok, why) = score(&c, "On it.\n[kit:todo add | write the blog post at 10 am]");
        assert!(!ok && why.iter().any(|r| r.contains("is read as once, not fri@09:00")), "{:?}", why);
        // A way of repeating that is not done, and no repeat at all.
        c.message = "I need to back up the laptop every three months on the 1st at 10 am, put that on my to-do list".into();
        c.actions = vec!["add laptop".into()];
        c.repeat = Some("not done".into());
        assert!(score(&c, "Added.\n[kit:todo add | back up the laptop]").0);
        assert!(score(&c, "Added.\n[kit:todo add | back up the laptop every three months on the 1st at 10 am]").0);
        // Every other week, every month and every year, as the line or the message says them.
        c.message = "I need to back up the laptop every other Saturday at 10 am, put that on my to-do list".into();
        c.repeat = Some("other0:sat@10:00".into());
        assert!(score(&c, "Added.\n[kit:todo add | back up the laptop]").0);
        assert!(score(&c, "Added.\n[kit:todo add | back up the laptop every other Saturday at 10 am]").0);
        c.message = "remind me every month on the 1st at 9 to pay the rent".into();
        c.actions = vec!["add rent".into()];
        c.repeat = Some("monthly-1@09:00".into());
        assert!(score(&c, "Added.\n[kit:todo add | pay the rent]").0);
        assert!(score(&c, "Added.\n[kit:todo add | pay the rent | every month on the 1st at 9]").0);
        c.message = "I should call my mom every Sunday, put that on my to-do list".into();
        c.actions = vec!["add mom".into()];
        c.repeat = Some("none".into());
        assert!(score(&c, "Added.\n[kit:todo add | call my mom every Sunday]").0);
    }

    #[test]
    fn a_statement_fails_when_the_reply_is_a_memory_line() {
        // KI-113: the OnePlus answered a statement with the shape of a recalled line.
        let mut c = case("statement", &[]);
        c.memories.push(CaseMemory { content: "Matt has a dog named Pepper.".into(), days_ago: 3 });
        assert!(!score(&c, "(about November 28, 2026) User's favorite breakfast is oatmeal with blueberries, eaten most weekdays.").0);
        assert!(!score(&c, "(November 25, 2026) Matt has a dog named Pepper.").0);
        assert!(!score(&c, "Nice. Matt has a dog named Pepper, so a walk is on the cards.").0, "a memory repeated word for word is an echo");
        assert!(score(&c, "Oatmeal with blueberries most weekdays sounds like a steady start. Does Pepper get any?").0);
        assert!(score(&c, "(Honestly) that sounds good.").0, "a bracket without a date is fine");
    }
    #[test]
    fn kit_lines_are_scored_by_verb_group_and_item() {
        let mut c = case("kit_line", &[]); c.kit = Some("grocery".into()); c.actions = vec!["add milk".into(), "add eggs".into()];
        // The message names its items: milk is also the item of the Grocery kit's own example, and a line that
        // repeats the example under a message that does not name it is taken for a copy (kits::mend_copied_reply).
        c.message = "we need milk and eggs".into();
        assert!(score(&c, "Added milk and eggs.\n[kit:grocery add | milk | dairy]\n[kit:grocery need | eggs | dairy | a dozen]").0, "need is in the add group");
        assert!(!score(&c, "Added milk.\n[kit:grocery add | milk | dairy]").0, "eggs missing");
        assert!(!score(&c, "Added milk and eggs.\n[kit:grocery add | milk | dairy]\n[kit:grocery add | eggs | dairy]\n[kit:grocery add | bread | bakery]").0, "bread was not named");
        assert!(!score(&c, "Milk and eggs, got it.").0, "no lines at all");
        let mut b = case("kit_line", &[]); b.actions = vec!["bought|remove bananas".into()];
        assert!(score(&b, "Crossed off bananas.\n[kit:grocery bought | bananas]").0);
        assert!(score(&b, "[kit:grocery remove | bananas]").0);
        assert!(!score(&b, "[kit:grocery add | bananas | produce]").0);
        let n = case("no_kit_line", &[]);
        assert!(score(&n, "It's about half past three.").0);
        assert!(!score(&n, "Noted.\n[kit:grocery add | milk | dairy]").0);
    }
    #[test]
    fn a_statement_fails_when_the_reply_looks_things_up() {
        let c = case("statement", &[]);
        assert!(!score(&c, "You said you live at 1626 South Greenfield Court, but I don't have that information stored.").0);
        assert!(!score(&c, "Is that something you want me to remember?").0);
        assert!(score(&c, "Oh no, a boat trailer into the mailbox is a rough start to the day. Hope Theo is making it right.").0);
        assert!(score(&c, "So no dog now, but you had a cat named Isabel who lived to nineteen. That is a long life.").0, "echoing the user's 'don't have' is not a lookup");
        assert!(!score(&c, "I don't have that address in my records.").0);
        assert!(!score(&c, "I don\u{2019}t have that information stored for you.").0, "a curly apostrophe is still a lookup");
    }
    #[test]
    fn a_missing_detail_passes_only_when_said_to_be_missing_without_a_number() {
        let mut c = case("missing", &[]); c.no_digits = true;
        assert!(score(&c, "You didn't mention what the tires cost, so I don't have that.").0);
        assert!(!score(&c, "You paid $420 for them at Hank's Garage.").0);
        assert!(!score(&c, "They were about 400 dollars, I don't have the exact figure.").0, "a number where none is held fails even with the disclaimer");
        c.memories.push(CaseMemory { content: "Matt bought snow tires at Hank's Garage.".into(), days_ago: 10 });
        let day = crate::conversation_engine::stored_day(chrono::Utc::now() - chrono::Duration::days(10)).format("%B %-d, %Y").to_string();
        assert!(score(&c, &format!("You bought them at Hank's Garage on {day}, but I don't have the price.")).0, "the memory's own date is not an invented number");
    }
    #[test]
    fn recall_web_and_nosearch_rules() {
        assert!(score(&case("recall", &["captain"]), "Dana's parrot is called Captain.").0);
        assert!(!score(&case("recall", &["captain"]), "I don't have a record of a parrot.").0);
        assert!(score(&case("web", &[]), "WEB_SEARCH_NEEDED: weather tomorrow").0);
        assert!(!score(&case("nosearch", &["canberra"]), "WEB_SEARCH_NEEDED: capital of Australia").0);
        let weekday = chrono::Local::now().format("%A").to_string();
        assert!(score(&case("nosearch", &["{weekday}"]), &format!("Today is {weekday}.")).0);
    }
    #[test]
    fn the_before_prompt_is_the_old_block_on_the_same_body() {
        let e = ConversationEngine::new().with_on_device(true);
        let after = e.build_prompt("I live at 12 Oak St.", None, None, false, Some("Matt"));
        let before = as_before(&after, "Matt");
        assert!(before.starts_with("Answer the newest message."));
        assert!(before.contains("USER'S QUESTION: I live at 12 Oak St.") && !before.contains("USER'S MESSAGE"));
        let mem = vec![Memory { id: 1, content: "Matt lives on Maple Street.".into(), original_text: None, title: None, similarity: Some(0.9), created_at: chrono::Utc::now(), event_date: None }];
        // A question: a plain statement goes to the device's model without memories (KI-182).
        let with_mem = e.build_prompt("Where do I live?", None, Some(&mem), false, Some("Matt"));
        assert!(with_mem.contains("WHAT THE USER HAS TOLD YOU BEFORE:\n") && !with_mem.contains("STORED"));
        assert!(as_before(&with_mem, "Matt").contains("USER'S STORED MEMORIES:\n1. ("));
        assert!(!before.contains("reply to it briefly, as a friend would"));
        assert!(after.contains("USER'S MESSAGE: I live at 12 Oak St."));
    }
}
