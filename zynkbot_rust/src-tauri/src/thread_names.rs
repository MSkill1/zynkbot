//! A thread names itself (Matt, 2026-12-07: "every once in a while maybe change the title of
//! a thread to a summary that the AI generates? Because even if you go back 2 or 3 threads,
//! you're just looking everywhere ... I can't remember what the first question in the thread
//! was"; and "for security reasons, naming the thread could always be done by the local
//! model. That way, a user doesn't have to worry about the conversation going out somewhere
//! as a whole to be assessed").
//!
//! Until now a thread's title was the first sixty characters of its first message. Now, once
//! a thread has three exchanges, the local model, never a cloud one, writes a title of a few
//! words from the first turns, and rewrites it every six exchanges after that from the last
//! few turns, so the title follows the subject. "Name this thread" in the conversation header
//! does it on demand. A title the person typed is never written over (title_by_user). With no
//! local model on the device nothing happens, and the first-message title stays.
//! Since 2026-12-10 a title that is due waits until the memory jobs are done (at most two
//! minutes): both use the device's processor, and the memory matters more.

use sqlx::SqlitePool;

/// Exchanges after which the thread is named: the third, then every sixth.
pub fn due(user_turns: usize) -> bool {
    user_turns == 3 || (user_turns > 3 && (user_turns - 3) % 6 == 0)
}

/// How many turns are read: the first six messages for the first title, the last six after.
const TURNS: usize = 12;
/// How much of one turn the model is given.
const TURN_CHARS: usize = 500;
/// Of a long thread, how many of the turns given come from its start.
const OPENING: usize = 4;
const MAX_CHARS: usize = 80;
/// How long a title that is due waits for the memory jobs to end before it is written anyway.
const MEMORY_WAIT: std::time::Duration = std::time::Duration::from_secs(120);

/// The first way of asking, and Matt's own (2026-12-08: "it sends a prompt with the thread, or
/// as much as it can hold, and says, summarize and give a title for this thread in 10 words or
/// less"): the turns as they were said, then that one request. Measured with `title_trial` on
/// the 4B on-device model: six threads of six, where the wording before it named one.
pub fn prompt(turns: &[(String, String)]) -> String {
    let mut s = String::new();
    for (role, content) in turns {
        let who = if role == "user" { "Person" } else { "Assistant" };
        let text: String = content.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TURN_CHARS).collect();
        s.push_str(&format!("{}: {}\n", who, text));
    }
    s.push_str("\nSummarize this thread and give it a title in ten words or less. Reply with the title only.");
    s
}

/// The first way of asking since 2026-12-12 (Matt: a thread "that has various topics" got a
/// poor name; "maybe the name of the thread should just be a list of topics discussed"): the
/// turns as they were said, then a request for the topics, a few words each. A thread about
/// one thing comes back as its parts. Read with `clean_topics`. Measured with `title_trial` on
/// the 4B on-device model: nine made-up threads of nine named at this first asking, the three
/// that wander each by three of their subjects (of three, four and three), latest first
/// whatever the request says about order. A shorter wording that added "if it is all about
/// one thing, give that one topic" named one wandering thread "Cuisine, health, repair,
/// storage" and still listed the parts of a one-subject thread, so it was not kept.
pub fn prompt_topics(turns: &[(String, String)]) -> String {
    let mut s = String::new();
    for (role, content) in turns {
        let who = if role == "user" { "Person" } else { "Assistant" };
        let text: String = content.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TURN_CHARS).collect();
        s.push_str(&format!("{}: {}\n", who, text));
    }
    s.push_str("\nList the topics discussed in this thread, in the order they came up: two or three words for each topic, separated by commas, four topics at most. Reply with the list only.");
    s
}

/// The model's answer to `prompt_topics` as a title: its topics, in order, joined by commas,
/// as many as fit in the title's length. A list written one topic to a line, numbered or with
/// dashes, is read the same way. A topic of more than five words is a sentence, not a topic,
/// and is left out; so is one said twice. None when nothing is left, or one word is.
pub fn clean_topics(raw: &str) -> Option<String> {
    if raw.contains("</") { return None; }
    let mut topics: Vec<String> = Vec::new();
    for part in raw.split(|c: char| c == ',' || c == ';' || c == '\n' || c == '•') {
        let t = part.trim().trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ')' || c == '-' || c == '*' || c == '#' || c == ' ');
        let low = t.to_lowercase();
        let t = if low.starts_with("topics:") { &t[7..] } else if low.starts_with("title:") { &t[6..] } else { t };
        let t = t.trim().trim_matches(|c: char| c == '"' || c == '\'' || c == '“' || c == '”' || c == '*').trim().trim_end_matches('.').trim();
        let words = t.split_whitespace().count();
        if words == 0 || words > 5 { continue; }
        if topics.iter().any(|have| have.to_lowercase() == t.to_lowercase()) { continue; }
        topics.push(t.to_string());
    }
    let mut title = String::new();
    for (n, t) in topics.iter().take(4).enumerate() {
        // The first begins with a capital; the rest are written small, as in a list: "Brake
        // pads, dinner for six".
        let t = if n == 0 { upper_first(t) } else { lower_first(t) };
        let next = if title.is_empty() { t } else { format!("{}, {}", title, t) };
        if next.chars().count() > MAX_CHARS { break; }
        title = next;
    }
    if title.split_whitespace().count() < 2 { return None; }
    Some(title)
}

fn upper_first(t: &str) -> String {
    let mut c = t.chars();
    match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() }
}

/// The first letter small, unless the word is written in capitals or is "I" (USDA, I-9).
fn lower_first(t: &str) -> String {
    let first_word = t.split_whitespace().next().unwrap_or("");
    let shouting = first_word.chars().filter(|c| c.is_alphabetic()).count() >= 2 && first_word.chars().filter(|c| c.is_alphabetic()).all(|c| c.is_uppercase());
    if shouting || first_word == "I" || first_word.starts_with("I'") || first_word.starts_with("I-") { return t.to_string(); }
    let mut c = t.chars();
    match c.next() { Some(f) => f.to_lowercase().collect::<String>() + c.as_str(), None => String::new() }
}

/// A second way, tried when the first gives nothing usable: the conversation fenced.
pub fn prompt_fenced(turns: &[(String, String)]) -> String {
    // The task comes after the conversation and the conversation is fenced, each turn cut
    // short: with the task first and whole turns, the 4B on-device model carried the
    // conversation on instead of naming it (KI-136, 2026-12-08; measured with `title_trial`).
    let mut s = String::from("Below, between the lines of dashes, is a conversation between a person and an assistant. Do not answer it and do not continue it.\n-----\n");
    // Turns of a word or two ("thanks", "You're welcome.") say nothing about the subject, and
    // a conversation that ended on them was answered with nothing at all.
    let said: Vec<&(String, String)> = turns.iter().filter(|(_, c)| c.split_whitespace().count() >= 3).collect();
    let said: Vec<&(String, String)> = if said.len() >= 2 { said } else { turns.iter().collect() };
    for (role, content) in said {
        let who = if role == "user" { "Person" } else { "Assistant" };
        let text: String = content.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect();
        s.push_str(&format!("{}: {}\n", who, text));
    }
    s.push_str("-----\nWhat is that conversation about? Answer with a title of three to six words, plain, with no quotes and no full stop, and nothing else.\n\nTitle: The title is:");
    s
}

/// A third way: only what the person said, as a list.
pub fn prompt_again(turns: &[(String, String)]) -> String {
    let mut s = String::from("These are the things one person asked or said in a conversation:\n");
    for (_, content) in turns.iter().filter(|(r, c)| r == "user" && c.split_whitespace().count() >= 3) {
        let text: String = content.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect();
        s.push_str(&format!("- {}\n", text));
    }
    s.push_str("\nName the subject in three to six plain words, with no quotes and no full stop, and nothing else.");
    s
}

/// The wordings in the order they are tried. The 4B on-device model answers some threads
/// with nothing at all under one wording and with a good title under another (KI-136,
/// measured with `title_trial`), so the first usable title of the three is taken.
/// How many times the model is asked at most.
pub const STEPS: usize = 3;

/// What to ask at each step: the list of topics, the fenced wording, the list of what the
/// person said. (A fourth idea, handing the model its own long sentence to shorten, was tried
/// on Matt's thread of KI-141 and gave the same sentence back. The one-title request `prompt`
/// was the first step until 2026-12-12.)
pub fn next_prompt(turns: &[(String, String)], step: usize) -> Option<String> {
    match step { 0 => Some(prompt_topics(turns)), 1 => Some(prompt_fenced(turns)), 2 => Some(prompt_again(turns)), _ => None }
}

/// The answer at a step read as a title: the first step's answer is a list of topics.
pub fn clean_at(raw: &str, step: usize) -> Option<String> {
    if step == 0 { clean_topics(raw) } else { clean(raw) }
}

/// The model's answer as a title, or None when it is not one: the first line, quotes and
/// a trailing full stop taken off, "Title:" taken off, two to ten words, at most 80 characters.
pub fn clean(raw: &str) -> Option<String> {
    let line = line_of(raw)?;
    if fits(&line) { return Some(line); }
    // A word or two over (KI-141: the same thread gave ten words on the desktop and no name on
    // the phone): "Subject: the longer telling of it" keeps its subject. A plain long sentence
    // is not a title here; see `cut`.
    let head = [": ", " - ", " – ", " — "].iter().filter_map(|sep| line.find(sep)).min().map(|at| line[..at].trim());
    match head { Some(h) if fits(h) => Some(h.to_string()), _ => None }
}

fn fits(t: &str) -> bool { let w = t.split_whitespace().count(); (2..=10).contains(&w) && t.chars().count() <= MAX_CHARS }

/// The line of the model's answer that would be the title, labels and quotes taken off. Asked
/// to "summarize and give a title", the model may write a summary line and then "Title: ..."
/// under it: a line that is labelled as the title wins over the first line.
fn line_of(raw: &str) -> Option<String> {
    let bare = |l: &str| l.trim().trim_matches(|c: char| c == '*' || c == '#' || c == '-').trim().to_string();
    let lines: Vec<String> = raw.lines().map(bare).filter(|l| !l.is_empty()).collect();
    let labelled = lines.iter().find(|l| { let low = l.to_lowercase(); low.starts_with("title:") || low.starts_with("the title is:") });
    let line = labelled.or_else(|| lines.iter().find(|l| !l.to_lowercase().starts_with("summary:")))?;
    let low = line.to_lowercase();
    let line = if low.starts_with("title:") { &line[6..] } else if low.starts_with("the title is:") { &line[13..] } else { &line[..] };
    let line = line.trim().trim_matches(|c: char| c == '"' || c == '\'' || c == '“' || c == '”' || c == '*' || c == '#').trim();
    let line = line.trim_end_matches('.').trim();
    if line.is_empty() || line.contains("</") { return None; }
    Some(line.to_string())
}

/// The last resort, when no wording gave a title but the model did say something: its first
/// answer cut at the last comma or full stop that fits, or to its first eight words. A thread
/// named a little long-windedly is better than the button doing nothing (Matt, 2026-12-08,
/// twice: "it didn't name it").
pub fn cut(raw: &str) -> Option<String> {
    let line = line_of(raw)?;
    if fits(&line) { return Some(line); }
    let mut best: Option<&str> = None;
    for (at, _) in line.match_indices(", ").chain(line.match_indices(". ")).chain(line.match_indices("; ")) {
        let h = line[..at].trim();
        if fits(h) && best.map_or(true, |b| h.len() > b.len()) { best = Some(h); }
    }
    let cut = match best { Some(b) => b.to_string(), None => line.split_whitespace().take(8).collect::<Vec<_>>().join(" ") };
    let cut = cut.trim_end_matches(|c: char| c == ',' || c == ':' || c == ';' || c == '.').to_string();
    if fits(&cut) { Some(cut) } else { None }
}

/// Names the thread from its turns, by the local model. `force` is the button: it names
/// even when not due, but still never over a title the person typed. Returns the new title.
/// The turns the model is given: the whole of a short thread; of a long one its opening, which
/// is where the subject was set, and its latest turns (KI-141: the last twelve turns alone of a
/// 43-turn thread were small talk, and the model had nothing to name).
pub fn picked(all: &[(String, String)]) -> Vec<(String, String)> {
    if all.len() <= TURNS { return all.to_vec(); }
    let mut v: Vec<(String, String)> = all.iter().take(OPENING).cloned().collect();
    v.extend(all.iter().skip(all.len() - (TURNS - OPENING)).cloned());
    v
}

pub async fn name_thread(pool: &SqlitePool, session_id: &str, user_id: &str, force: bool) -> Result<Option<String>, String> {
    // The button (`force`) is told why nothing happened; the naming after an exchange is silent.
    let why = |text: &str| if force { Err(text.to_string()) } else { Ok(None) };
    let by_user: Option<i64> = sqlx::query_scalar("SELECT title_by_user FROM conversation_sessions WHERE session_id = ? AND user_id = ?")
        .bind(session_id).bind(user_id).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    if by_user.unwrap_or(0) != 0 { return why("you gave this thread its name yourself, and Zynkbot does not write over that. Clear the name to let it."); }
    let messages = crate::conversation_history::get_messages(pool, session_id).await.map_err(|e| e.to_string())?;
    let user_turns = messages.iter().filter(|m| m.role == "user").count();
    if !force && !due(user_turns) { return Ok(None); }
    if messages.len() < 2 { return why("nothing has been said in this thread yet."); }
    let all: Vec<(String, String)> = messages.iter().map(|m| (m.role.clone(), m.content.clone())).collect();
    let slice = picked(&all);
    let mut title = None;
    let mut first_said: Option<String> = None;
    for step in 0..STEPS {
        let Some(p) = next_prompt(&slice, step) else { break };
        let raw = crate::ask_local_model(&p).await?;
        match clean_at(&raw, step) {
            Some(t) => { if step > 0 { println!("[Thread names] asking {} gave the title", step + 1); } title = Some(t); break; }
            None => println!("[Thread names] asking {}: the model's answer was not a title ({} characters)", step + 1, raw.chars().count()),
        }
        if first_said.is_none() && !raw.trim().is_empty() { first_said = Some(raw); }
    }
    if title.is_none() { title = first_said.as_deref().and_then(cut); if title.is_some() { println!("[Thread names] no wording gave a title; the first answer was cut to one"); } }
    let Some(title) = title else { return why("the model on this device gave no usable title for it. Try again after another message or two.") };
    let wrote = crate::conversation_history::set_session_title_auto(pool, session_id, user_id, &title).await.map_err(|e| e.to_string())?;
    if !wrote { return Ok(None); }
    println!("[Thread names] named by the local model after {} exchanges", user_turns);
    Ok(Some(title))
}

/// After an exchange is logged: name the thread when due, in the background, and tell the
/// page. Nothing is sent anywhere; a device without a local model does nothing.
pub fn after_exchange(session_id: String, user_id: String) {
    tokio::spawn(async move {
        let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await else { return };
        // The memory first (Matt, 2026-12-10: "make the change so the title waits until the
        // memory is stored"). A title written in the same moment took the phone's processor
        // and a memory that was ready in 3 seconds showed after 29. The job is queued just
        // before the exchange is logged; a title that is not due waits for nothing.
        let turns = crate::conversation_history::get_messages(&pool, &session_id).await.map(|m| m.iter().filter(|m| m.role == "user").count()).unwrap_or(0);
        if due(turns) {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            if !crate::memory_jobs::wait_until_clear(&pool, MEMORY_WAIT).await { println!("[Thread names] memory jobs still running after {} s; naming now", MEMORY_WAIT.as_secs()); }
        }
        match name_thread(&pool, &session_id, &user_id, false).await {
            Ok(Some(title)) => tell_page(&session_id, &title),
            Ok(None) => {}
            Err(e) => eprintln!("[Thread names] not named: {}", e),
        }
        pool.close().await;
    });
}

pub fn tell_page(session_id: &str, title: &str) {
    use tauri::Emitter;
    if let Ok(guard) = crate::APP_HANDLE.lock() {
        if let Some(app) = guard.as_ref() {
            let _ = app.emit("thread-named", serde_json::json!({ "sessionId": session_id, "title": title }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// THREAD_NAME_MODEL=/path/model.gguf: the title prompt against a real model, five times
    /// over three made-up threads, printing what came back and what `clean` made of it.
    /// One real thread that would not take a name, tried against the model without showing what
    /// was said in it: THREAD_NAME_TURNS is a JSON list of [role, text] pairs. Only the shape of
    /// each answer is printed (letters as x), with its length and whether it passed as a title.
    #[test]
    #[ignore]
    fn title_trial_thread() {
        let Ok(model) = std::env::var("THREAD_NAME_MODEL") else { return };
        let Ok(file) = std::env::var("THREAD_NAME_TURNS") else { return };
        let all: Vec<(String, String)> = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let slice = picked(&all);
        println!("THREAD {} turns, {} given to the model", all.len(), slice.len());
        for n in 0..STEPS {
            let Some(p) = next_prompt(&slice, n) else { break };
            let r = crate::llm::local_models::generate_with_local_model(&model, vec![crate::llm::Message { role: "user".into(), content: p.clone() }], Some(4096), Some(0.3));
            let named = r.as_ref().map(|r| clean_at(&r.content, n).is_some()).unwrap_or(false);
            match r {
                Ok(r) => {
                    let first = r.content.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
                    let shape: String = first.chars().take(140).map(|c| if c.is_alphabetic() { 'x' } else if c.is_numeric() { '9' } else { c }).collect();
                    // A made-up thread may show its title: THREAD_NAME_SHOW=1.
                    if std::env::var("THREAD_NAME_SHOW").is_ok() { println!("THREAD wording {} said: {}", n + 1, first); }
                    println!("THREAD wording {}: prompt {} chars, answer {} chars in {} lines, first line {} words; a title: {}; cut to {:?} words; shape: {}", n + 1, p.chars().count(), r.content.chars().count(), r.content.lines().count(), first.split_whitespace().count(), clean(&r.content).is_some(), cut(&r.content).map(|c| c.split_whitespace().count()), shape);
                }
                Err(e) => println!("THREAD wording {}: error {}", n + 1, e),
            }
            if named { break; }
        }
    }

    #[test]
    #[ignore]
    fn title_trial() {
        let Ok(model) = std::env::var("THREAD_NAME_MODEL") else { return };
        let long = |t: &str| format!("{} {}", t, "and there is more to say about it than fits in one line, with a few details that matter and some that do not, ".repeat(3));
        let threads: Vec<Vec<(String, String)>> = vec![
            vec![("user".into(), long("My car is making a grinding noise when I brake")), ("assistant".into(), long("That usually means the brake pads are worn")), ("user".into(), long("How much should new pads and rotors cost")), ("assistant".into(), long("Between 300 and 600 dollars at an independent shop")), ("user".into(), "ok and how long can I wait".into()), ("assistant".into(), long("Not long: grinding means metal on metal"))],
            vec![("user".into(), "what should I plant in a shady corner of the garden".into()), ("assistant".into(), long("Hostas, ferns and astilbe do well in shade")), ("user".into(), "the soil is clay".into()), ("assistant".into(), long("Then add compost first and choose hostas"))],
            vec![("user".into(), long("I'm gonna apply for a business number and they refused me the first time")), ("assistant".into(), long("Call them and have the registered name and address ready")), ("user".into(), "what else do they ask".into()), ("assistant".into(), long("A phone number, a website and the line of business")), ("user".into(), "thanks".into()), ("assistant".into(), "You're welcome.".into())],
        ];
        // A few short ones as well: the model answered these with nothing under the first wording.
        let short = |a: &str, b: &str| vec![("user".to_string(), a.to_string()), ("assistant".to_string(), "Call them and have the registered name and address ready".to_string()), ("user".to_string(), b.to_string()), ("assistant".to_string(), "A phone number, a website and the line of business".to_string())];
        let mut threads = threads;
        threads.push(short("How do I apply for a business number", "what else do they ask"));
        threads.push(short("what is a good way to learn to juggle", "how long does it take"));
        threads.push(short("my knee hurts when I run downhill", "should I see a doctor about it"));
        // Threads that wander (2026-12-12): three and four subjects, none related to the last.
        let say = |pairs: &[(&str, &str)]| -> Vec<(String, String)> { pairs.iter().flat_map(|(q, a)| [("user".to_string(), q.to_string()), ("assistant".to_string(), a.to_string())]).collect() };
        threads.push(say(&[
            ("My car is making a grinding noise when I brake", "That usually means the brake pads are worn down to the metal. Have them looked at this week."),
            ("how much should pads and rotors cost", "Between 300 and 600 dollars at an independent shop for one axle."),
            ("Different thing. I have six people coming for dinner Saturday, what can I make ahead", "A lasagna or a braised chicken both hold well. Make it Friday and reheat it covered."),
            ("ok lasagna. how much pasta for six", "About twelve sheets, with a pound and a half of meat sauce."),
            ("also my passport expires in March, how do I renew it", "If it is an adult passport issued in the last fifteen years you can renew by mail with form DS-82, a new photo and the fee."),
            ("how long does that take", "Routine service is running six to eight weeks, so send it in January."),
        ]));
        threads.push(say(&[
            ("what should I plant in a shady corner of the garden", "Hostas, ferns and astilbe do well in shade. Add compost first if the soil is clay."),
            ("my phone bill went up again, is a prepaid plan worth it", "Often yes: the same network for about half the price, if you do not need a new phone on installments."),
            ("what do I get my dad for his 70th birthday, he likes fishing", "A good fillet knife, a guided morning on a lake, or a framed chart of the lake he fishes."),
            ("my knee hurts when I run downhill", "That is commonly the tendon below the kneecap. Shorten your stride downhill and see someone if it lasts two weeks."),
        ]));
        threads.push(say(&[
            ("can you help me write a note to my landlord about the broken dishwasher", "Yes. Say when it stopped working, what you have tried, and ask for a repair date in writing."),
            ("it stopped monday, it fills but does not drain", "Then write: The dishwasher stopped draining on Monday. It fills and runs but the water stays in the bottom. Please let me know by Friday when it can be repaired."),
            ("thanks. unrelated, what is a good stretch for a stiff neck", "Tilt your ear toward your shoulder and hold twenty seconds each side, then slow chin tucks, ten times."),
            ("and how many days does cooked rice keep in the fridge", "Three to four days in a closed container. Cool it within an hour of cooking."),
        ]));
        let mut named = 0;
        for (i, t) in threads.iter().enumerate() {
            let mut got = None;
            for n in 0..STEPS {
                let Some(p) = next_prompt(t, n) else { break };
                let r = crate::llm::local_models::generate_with_local_model(&model, vec![crate::llm::Message { role: "user".into(), content: p }], Some(4096), Some(0.3));
                if std::env::var("THREAD_NAME_SHOW").is_ok() { if let Ok(r) = &r { println!("TRIAL thread {i} wording {} said: {}", n + 1, r.content.trim().replace('\n', " / ").chars().take(200).collect::<String>()); } }
                if let Some(title) = r.ok().and_then(|r| clean_at(&r.content, n)) { got = Some((n + 1, title)); break; }
            }
            if got.is_some() { named += 1; }
            println!("TRIAL thread {i}: {:?}", got);
        }
        println!("TRIAL named {named} of {}", threads.len());
    }

    #[test]
    fn a_thread_is_named_at_the_third_exchange_and_every_sixth_after() {
        assert!(!due(1) && !due(2) && due(3) && !due(4) && !due(8) && due(9) && due(15) && !due(16) && due(21));
    }

    #[test]
    fn the_answer_is_cleaned_into_a_title_or_refused() {
        assert_eq!(clean("Title: \"Planning the week's dinners.\"").as_deref(), Some("Planning the week's dinners"));
        assert_eq!(clean("  **Grocery list and chili**\nMore text").as_deref(), Some("Grocery list and chili"));
        assert_eq!(clean("Dinners"), None, "one word is not a title");
        assert_eq!(clean(""), None);
        assert_eq!(clean("this is a very long title that goes on and on and on and on and on and on"), None);
    }

    #[test]
    fn a_list_of_topics_is_read_into_a_title() {
        assert_eq!(clean_topics("Brake repair, Dinner for six, Passport renewal").as_deref(), Some("Brake repair, dinner for six, passport renewal"));
        assert_eq!(clean_topics("Topics: \"Shade garden\", prepaid phone plan; Dad's birthday gift.\n").as_deref(), Some("Shade garden, prepaid phone plan, Dad's birthday gift").map(|_| "Shade garden, prepaid phone plan, dad's birthday gift"));
        // One to a line, numbered or with dashes.
        assert_eq!(clean_topics("1. Broken dishwasher\n2. Neck stretch\n3. Cooked rice").as_deref(), Some("Broken dishwasher, neck stretch, cooked rice"));
        assert_eq!(clean_topics("- **Brake noise**\n- Brake noise\n- USDA food table\n- I-9 form").as_deref(), Some("Brake noise, USDA food table, I-9 form"));
        // A thread about one thing is that one thing; one word alone is not a title.
        assert_eq!(clean_topics("Learning to juggle").as_deref(), Some("Learning to juggle"));
        assert_eq!(clean_topics("Juggling"), None);
        assert_eq!(clean_topics(""), None);
        // A sentence is not a topic, four topics at most, and the title keeps to its length.
        assert_eq!(clean_topics("The person asked about juggling and the assistant answered it"), None);
        assert_eq!(clean_topics("One thing, two things, three things, four things, five things").as_deref(), Some("One thing, two things, three things, four things"));
        assert_eq!(clean_topics("Replacing the dishwasher drain hose, Renewing a passport by mail, Planting a shady clay corner").as_deref(), Some("Replacing the dishwasher drain hose, renewing a passport by mail"));
        assert_eq!(clean_topics("Replacing the kitchen dishwasher drain hose today, brake pads").as_deref(), Some("Brake pads"), "six words are a sentence; the title begins with a capital");
        assert_eq!(clean_at("Brake repair, Dinner", 0).as_deref(), Some("Brake repair, dinner"));
        assert_eq!(clean_at("Title: Brake repair and dinner", 1).as_deref(), Some("Brake repair and dinner"));
        assert!(prompt_topics(&[("user".to_string(), "what   can I make tonight".to_string())]).starts_with("Person: what can I make tonight\n\nList the topics discussed in this thread"));
        assert!(next_prompt(&[("user".to_string(), "a b c".to_string())], 0).unwrap().ends_with("Reply with the list only."));
    }

    #[test]
    fn the_prompt_names_the_speakers_and_keeps_each_turn_short() {
        let turns = [("user".to_string(), "what   can I make tonight".to_string()), ("assistant".to_string(), "x ".repeat(500)), ("user".to_string(), "thanks".to_string())];
        let p = prompt(&turns);
        assert!(p.starts_with("Person: what can I make tonight\nAssistant: x x x"));
        assert!(p.ends_with("Summarize this thread and give it a title in ten words or less. Reply with the title only."));
        assert!(p.len() < 700);
        let f = prompt_fenced(&turns);
        assert!(f.starts_with("Below, between the lines of dashes") && !f.contains("thanks") && f.ends_with("The title is:"));
        // The chain: the list of topics, the fenced wording, the list of what the person said.
        assert_eq!(next_prompt(&turns, 0), Some(prompt_topics(&turns)));
        assert_eq!(next_prompt(&turns, 1).as_deref(), Some(f.as_str()));
        assert!(next_prompt(&turns, 2).unwrap().starts_with("These are the things one person asked"));
        assert_eq!(next_prompt(&turns, STEPS), None);
        // The last resort: a long answer cut at a comma that fits, or to eight words.
        assert_eq!(cut("The person asked about juggling, but the assistant gave irrelevant information about phone numbers").as_deref(), Some("The person asked about juggling"));
        assert_eq!(cut("Title: Brakes and rotors, garden shade, clay soil, business numbers, juggling, knee pain when running").as_deref(), Some("Brakes and rotors, garden shade, clay soil, business numbers, juggling"));
        assert_eq!(cut("one two three four five six seven eight nine ten eleven twelve").as_deref(), Some("one two three four five six seven eight"));
        assert_eq!(cut("   "), None);
        // A long thread gives its opening and its latest turns.
        let long: Vec<(String, String)> = (0..43).map(|i| (if i % 2 == 0 { "user" } else { "assistant" }.to_string(), format!("turn {i}"))).collect();
        let given = picked(&long);
        assert_eq!(given.len(), 12);
        assert_eq!((given[0].1.as_str(), given[3].1.as_str(), given[4].1.as_str(), given[11].1.as_str()), ("turn 0", "turn 3", "turn 35", "turn 42"));
        assert_eq!(picked(&long[..5]).len(), 5);
        assert_eq!(clean("The title is: Business number application refusal").as_deref(), Some("Business number application refusal"));
        assert_eq!(clean("Title: Apply for business number: steps and info").as_deref(), Some("Apply for business number: steps and info"));
        assert_eq!(clean("The person asked about juggling, but the assistant gave irrelevant information about phone numbers"), None);
        // A title line under a summary line, and a title a few words too long (KI-141).
        assert_eq!(clean("Summary: they talked about brakes and what a repair costs.\n**Title:** Grinding brakes and repair cost").as_deref(), Some("Grinding brakes and repair cost"));
        assert_eq!(clean("Shade garden in clay: hostas, ferns and astilbe do well there and compost helps them along").as_deref(), Some("Shade garden in clay"));
        assert_eq!(clean("Knee pain - what to do about it when walking downhill hurts more than uphill does").as_deref(), Some("Knee pain"));
    }
}
