//! A to-do task with a time (Matt, 2026-12-07: "I set a note in the to-do list, walk at
//! 1 p.m. today. It would be nice if you could get a reminder for that with a pop-up that
//! says what the alarm is for").
//!
//! The time is read here, by the app, from the task's own words ("walk at 1 pm today") or
//! from the message that added it: the phone's model has no clock and is not asked. A task
//! with a time carries the tag `due:<seconds since 1970>` on its memory row, so the time
//! travels with the task to the other devices, and each device sets its own reminder from
//! its own copy of the list (`due_tasks`): the phone as an exact alarm of Zynkbot's own
//! (ZynkTimer.kt, pushed through `android_jni::sync_reminders`), the desktop while the app
//! is open (zynkTimer.js). Ticking the task, taking it off or clearing its time takes the
//! reminder away, because the reminder is always worked out again from the list.
//!
//! A day with no clock time ("on Friday") sets nothing: there is no moment to ring at.

use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Weekday};

/// A task's words with the time taken out, and the time.
#[derive(Debug, PartialEq, Clone)]
pub struct Timed { pub name: String, pub at: NaiveDateTime }

struct Tok { raw: String, n: String }

fn number_word(w: &str) -> Option<&'static str> {
    Some(match w {
        "one" => "1", "two" => "2", "three" => "3", "four" => "4", "five" => "5", "six" => "6", "seven" => "7", "eight" => "8",
        "nine" => "9", "ten" => "10", "eleven" => "11", "twelve" => "12", "fifteen" => "15", "twenty" => "20", "thirty" => "30",
        "forty" => "40", "forty-five" => "45", "fifty" => "50",
        _ => return None,
    })
}

/// The words, each beside the form the reading works on: lower case, plain apostrophes, no
/// dots ("p.m." is "pm"), no punctuation at the ends, a number word as its digits. Dictation
/// that spells numbers out ("at one thirty p m") reads the same as "at 1:30 pm".
fn toks(text: &str) -> Vec<Tok> {
    text.split_whitespace().map(|raw| {
        let low = raw.to_lowercase().replace(['\u{2019}', '\u{2018}'], "'").replace('.', "");
        let n = low.trim_matches(|c: char| !(c.is_alphanumeric() || c == '@')).replace("o'clock", "oclock");
        let n = number_word(&n).map(str::to_string).unwrap_or(n);
        Tok { raw: raw.to_string(), n }
    }).collect()
}

fn num(s: &str, max: u32) -> Option<u32> { if !s.is_empty() && s.len() <= 2 && s.chars().all(|c| c.is_ascii_digit()) { s.parse().ok().filter(|v| *v <= max) } else { None } }

fn period(w: &str) -> Option<bool> { match w { "morning" => Some(false), "afternoon" | "evening" | "night" | "tonight" => Some(true), _ => None } }

fn weekday(w: &str) -> Option<Weekday> {
    Some(match w { "monday" => Weekday::Mon, "tuesday" => Weekday::Tue, "wednesday" => Weekday::Wed, "thursday" => Weekday::Thu, "friday" => Weekday::Fri, "saturday" => Weekday::Sat, "sunday" => Weekday::Sun, _ => return None })
}

fn month(w: &str) -> Option<u32> {
    ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"].iter().position(|m| *m == w).map(|i| i as u32 + 1)
}

fn day_number(w: &str) -> Option<u32> {
    let d = w.trim_end_matches("st").trim_end_matches("nd").trim_end_matches("rd").trim_end_matches("th");
    num(d, 31).filter(|v| *v >= 1)
}

/// A clock time that starts at word `i`: the hour, the minute, morning or afternoon when
/// said, whether the words leave no doubt that it is a time, and the word after it.
fn clock_at(t: &[Tok], i: usize) -> Option<(u32, u32, Option<bool>, bool, usize)> {
    let w = t.get(i)?.n.as_str();
    if w == "noon" { return Some((12, 0, Some(true), true, i + 1)); }
    if w == "midnight" { return Some((0, 0, Some(false), true, i + 1)); }
    // "half past 3", "quarter to 4".
    if (w == "half" || w == "quarter") && matches!(t.get(i + 1).map(|x| x.n.as_str()), Some("past" | "after" | "to" | "till")) {
        let h = num(&t.get(i + 2)?.n, 12).filter(|h| *h >= 1)?;
        let to = matches!(t[i + 1].n.as_str(), "to" | "till");
        let (h, m) = match (w, to) { ("half", false) => (h, 30), ("quarter", false) => (h, 15), ("quarter", true) => (if h == 1 { 12 } else { h - 1 }, 45), _ => return None };
        let (pm, end) = meridiem(t, i + 3);
        return Some((h, m, pm, true, end));
    }
    // "1", "1:30", "1pm", "1:30pm", "13:00".
    let (body, mut pm) = if let Some(b) = w.strip_suffix("pm") { (b, Some(true)) } else if let Some(b) = w.strip_suffix("am") { (b, Some(false)) } else { (w, None) };
    let (h, mut m, colon) = match body.split_once(':') {
        Some((h, m)) => (num(h, 23)?, Some(num(m, 59).filter(|_| m.len() == 2)?), true),
        None => (num(body, 23)?, None, false),
    };
    let mut end = i + 1;
    // "1 30 pm", "1 oh 5", "1 forty five".
    if m.is_none() && pm.is_none() {
        let next = t.get(end).map(|x| x.n.as_str()).unwrap_or("");
        let after = t.get(end + 1).map(|x| x.n.as_str()).unwrap_or("");
        if next == "oh" && num(after, 9).is_some() { m = num(after, 9); end += 2; }
        else if next.len() == 2 && num(next, 59).is_some() {
            let tens = num(next, 59).unwrap();
            if matches!(tens, 20 | 30 | 40 | 50) && after.len() == 1 && num(after, 9).map_or(false, |v| v >= 1) { m = Some(tens + num(after, 9).unwrap()); end += 2; }
            else { m = Some(tens); end += 1; }
        }
    }
    let oclock = t.get(end).map_or(false, |x| x.n == "oclock");
    if oclock { end += 1; }
    if pm.is_none() { let (p, e) = meridiem(t, end); pm = p; end = e; }
    if pm.is_some() && !(1..=12).contains(&h) { return None; }
    Some((h, m.unwrap_or(0), pm, colon || oclock || pm.is_some(), end))
}

/// "pm", "p m", "in the morning", "at night" after a clock time.
fn meridiem(t: &[Tok], i: usize) -> (Option<bool>, usize) {
    let w = |k: usize| t.get(i + k).map(|x| x.n.as_str()).unwrap_or("");
    match (w(0), w(1), w(2)) {
        ("am", _, _) => (Some(false), i + 1),
        ("pm", _, _) => (Some(true), i + 1),
        ("a", "m", _) => (Some(false), i + 2),
        ("p", "m", _) => (Some(true), i + 2),
        ("in", "the", p) if period(p).is_some() => (period(p), i + 3),
        ("at", "night", _) => (Some(true), i + 2),
        _ => (None, i),
    }
}

/// What a task's words say about when: the task without those words, and the moment.
/// None when there is no clock time in them, when the time said for today has passed, or
/// when nothing but the time is there.
pub fn task_time(text: &str, now: NaiveDateTime) -> Option<Timed> {
    let t = toks(text);
    let mut used = vec![false; t.len()];
    let at = read_time(&t, &mut used, now)?;
    // The task is what is left, without a joining word left hanging at either end.
    let mut kept: Vec<&str> = t.iter().zip(&used).filter(|(_, u)| !**u).map(|(x, _)| x.raw.as_str()).collect();
    let hanging = |w: &str| matches!(w.to_lowercase().trim_matches(|c: char| !c.is_alphanumeric()), "at" | "on" | "by" | "and" | "for" | "around" | "");
    while kept.last().map_or(false, |w| hanging(w)) { kept.pop(); }
    while kept.first().map_or(false, |w| hanging(w)) { kept.remove(0); }
    let name = kept.join(" ").trim_matches(|c: char| c == ',' || c == '.' || c == ';' || c == ':' || c == '!' || c.is_whitespace()).to_string();
    if name.is_empty() { return None; }
    Some(Timed { name, at })
}

/// The moment a message names, whatever else it says ("remind me to walk at 1 pm").
pub fn time_in(text: &str, now: NaiveDateTime) -> Option<NaiveDateTime> {
    let t = toks(text);
    read_time(&t, &mut vec![false; t.len()], now)
}

fn read_time(t: &[Tok], used: &mut [bool], now: NaiveDateTime) -> Option<NaiveDateTime> {
    let n = |i: usize| t.get(i).map(|x| x.n.as_str()).unwrap_or("");
    let mark = |used: &mut [bool], a: usize, b: usize| { for u in used.iter_mut().take(b).skip(a) { *u = true; } };

    // "in 20 minutes", "in an hour", "in half an hour".
    for i in 0..t.len() {
        if n(i) != "in" { continue; }
        let (qty, at): (Option<f32>, usize) = match (n(i + 1), n(i + 2)) {
            ("half", "an" | "a") => (Some(0.5), i + 3),
            ("a" | "an", _) => (Some(1.0), i + 2),
            (q, _) => (q.parse::<u32>().ok().filter(|v| *v >= 1 && *v <= 600 && q.len() <= 3).map(|v| v as f32), i + 2),
        };
        let unit = match n(at) { "minute" | "minutes" | "min" | "mins" => 60.0, "hour" | "hours" | "hr" | "hrs" => 3600.0, _ => continue };
        let Some(qty) = qty else { continue };
        mark(used, i, at + 1);
        return Some(now + Duration::seconds((qty * unit) as i64));
    }

    // The clock time: after "at", "by", "around" or "@", or one that cannot be anything else ("1 pm", "1:30", "noon").
    let mut clock: Option<(u32, u32, Option<bool>)> = None;
    for i in 0..t.len() {
        let led = matches!(n(i), "at" | "by" | "around" | "@");
        let start = if led { i + 1 } else { i };
        let Some((h, m, pm, sure, end)) = clock_at(t, start) else { continue };
        if !(sure || (led && n(i) != "by" && (1..=23).contains(&h))) { continue; }
        // "by 5" with nothing after is a time; "by 3 friends" is not.
        mark(used, i, end);
        clock = Some((h, m, pm));
        break;
    }

    // The day: today, tonight, tomorrow, a weekday, a date; and the part of the day.
    let mut day: Option<NaiveDate> = None;
    let mut part: Option<bool> = None;
    let today = now.date();
    for i in 0..t.len() {
        if used[i] { continue; }
        let lead = |used: &mut [bool], i: usize, words: &[&str]| { let mut a = i; while a > 0 && !used[a - 1] && words.contains(&t[a - 1].n.as_str()) { a -= 1; } for u in used.iter_mut().take(i).skip(a) { *u = true; } };
        match n(i) {
            "today" => { day = Some(today); used[i] = true; }
            "tonight" => { day = Some(today); part = Some(true); used[i] = true; }
            "tomorrow" => {
                day = Some(today + Duration::days(1)); used[i] = true;
                if let Some(p) = period(n(i + 1)) { part = Some(p); used[i + 1] = true; }
            }
            "this" if period(n(i + 1)).is_some() => { day = Some(today); part = period(n(i + 1)); mark(used, i, i + 2); }
            w if weekday(w).is_some() => {
                let want = weekday(w).unwrap().num_days_from_monday() as i64;
                let have = today.weekday().num_days_from_monday() as i64;
                let ahead = (want - have + 7) % 7;
                // The day's own name said on that day means a week from now.
                day = Some(today + Duration::days(if ahead == 0 { 7 } else { ahead }));
                used[i] = true;
                lead(used, i, &["on", "next", "this"]);
                if let Some(p) = period(n(i + 1)) { part = Some(p); used[i + 1] = true; }
            }
            w if month(w).is_some() && day_number(n(i + 1)).is_some() => {
                day = date_ahead(today, month(w).unwrap(), day_number(n(i + 1)).unwrap());
                mark(used, i, i + 2);
                lead(used, i, &["on"]);
            }
            w if day_number(w).is_some() && w.ends_with(|c: char| c.is_alphabetic()) && n(i + 1) == "of" && month(n(i + 2)).is_some() => {
                day = date_ahead(today, month(n(i + 2)).unwrap(), day_number(w).unwrap());
                mark(used, i, i + 3);
                lead(used, i, &["on", "the"]);
            }
            _ => {}
        }
    }

    let (h, m, pm) = clock?;
    let pm = pm.or(part);
    let at = |d: NaiveDate, h24: u32| d.and_hms_opt(h24, m, 0);
    let h24 = |h: u32, pm: bool| match (h, pm) { (12, false) => 0, (12, true) => 12, (h, true) => h + 12, (h, false) => h };
    match (pm, day) {
        _ if h == 0 || h > 12 => {
            // A 24-hour time, or midnight.
            let d = day.unwrap_or(today);
            let when = at(d, h)?;
            if when > now { Some(when) } else if day.is_none() { at(d + Duration::days(1), h) } else { None }
        }
        (Some(pm), Some(d)) => at(d, h24(h, pm)).filter(|w| *w > now),
        (Some(pm), None) => { let w = at(today, h24(h, pm))?; if w > now { Some(w) } else { at(today + Duration::days(1), h24(h, pm)) } }
        // Morning or afternoon not said. One to six is the afternoon; seven to twelve is whichever comes next.
        (None, d) => {
            let days: Vec<NaiveDate> = match d { Some(d) => vec![d], None => vec![today, today + Duration::days(1)] };
            let halves: &[bool] = if (1..=6).contains(&h) { &[true] } else if h == 12 { &[true, false] } else { &[false, true] };
            days.iter().flat_map(|d| halves.iter().filter_map(move |pm| at(*d, h24(h, *pm)))).filter(|w| *w > now).min()
        }
    }
}

/// The next time that month and day come round.
fn date_ahead(today: NaiveDate, month: u32, day: u32) -> Option<NaiveDate> {
    let this = NaiveDate::from_ymd_opt(today.year(), month, day)?;
    if this >= today { Some(this) } else { NaiveDate::from_ymd_opt(today.year() + 1, month, day) }
}

/// The local moment as seconds since 1970, the form the `due:` tag holds.
pub fn epoch(local: NaiveDateTime) -> Option<i64> { Local.from_local_datetime(&local).earliest().map(|d| d.timestamp()) }

/// The moment of a `due:` tag, on this device's clock.
pub fn local(epoch: i64) -> Option<NaiveDateTime> { Local.timestamp_opt(epoch, 0).single().map(|d| d.naive_local()) }

/// "1:00 PM today", "9:30 AM tomorrow", "3:00 PM on Friday", "3:00 PM on December 12".
pub fn when_words(at: NaiveDateTime, now: NaiveDateTime) -> String {
    let clock = at.format("%-I:%M %p").to_string();
    let days = (at.date() - now.date()).num_days();
    match days {
        0 => format!("{clock} today"),
        1 => format!("{clock} tomorrow"),
        -1 => format!("{clock} yesterday"),
        2..=6 => format!("{clock} on {}", at.format("%A")),
        _ => format!("{clock} on {}", at.format("%B %-d")),
    }
}

/// A task that will ring: its row on this device, its words, when.
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
pub struct DueTask { pub id: i32, pub name: String, pub at: i64 }

/// The tasks still to do whose time is ahead, soonest first. Not by person: a device's
/// reminders are for whoever holds it, and the list on it is theirs.
pub async fn due_tasks(pool: &sqlx::SqlitePool) -> Vec<DueTask> {
    let rows: Vec<(i32, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, title, tags FROM memories WHERE namespace = 'todo' AND tags LIKE '%\"due:%'")
        .fetch_all(pool).await.unwrap_or_default();
    let now = chrono::Utc::now().timestamp();
    let mut out: Vec<DueTask> = rows.into_iter().filter_map(|(id, title, tags)| {
        let tags: Vec<String> = serde_json::from_str(tags.as_deref().unwrap_or("[]")).unwrap_or_default();
        if !tags.iter().any(|t| t == "kit:todo") || !tags.iter().any(|t| t == "needed") { return None; }
        let at: i64 = tags.iter().find_map(|t| t.strip_prefix("due:"))?.parse().ok()?;
        (at > now).then(|| DueTask { id, name: title.unwrap_or_default(), at })
    }).collect();
    out.sort_by_key(|d| d.at);
    out
}

/// The task a ring is for, on this device: its moment and its words are the same on every
/// device, the row's number is not. With one task at that moment the words need not fit.
pub async fn task_at(pool: &sqlx::SqlitePool, at: i64, name: &str) -> Option<i32> {
    let rows: Vec<(i32, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, title, tags FROM memories WHERE namespace = 'todo' AND tags LIKE ?")
        .bind(format!("%\"due:{}\"%", at)).fetch_all(pool).await.unwrap_or_default();
    let rows: Vec<(i32, String)> = rows.into_iter().filter(|(_, _, tags)| {
        let tags: Vec<String> = serde_json::from_str(tags.as_deref().unwrap_or("[]")).unwrap_or_default();
        tags.iter().any(|t| t == "kit:todo")
    }).map(|(id, title, _)| (id, title.unwrap_or_default())).collect();
    let same = |a: &str, b: &str| a.trim().trim_end_matches('.').eq_ignore_ascii_case(b.trim().trim_end_matches('.'));
    rows.iter().find(|(_, t)| same(t, name)).or(if rows.len() == 1 { rows.first() } else { None }).map(|(id, _)| *id)
}

/// A reminder's ring was stopped by hand on this device: the other devices stop theirs
/// (KI-151, Matt, 2026-12-08: "I stopped it on one phone, but it kept going off on the
/// other"). Each device rings by its own alarm, so nothing but a message at that moment
/// reaches a ring already going; the sync of rows is minutes too slow for a 30-second ring.
/// Returns how many devices took it.
pub async fn tell_peers_ring_stopped(at: i64, name: &str) -> usize {
    let service = crate::ZYNKSYNC_SERVICE.lock().await.as_ref().cloned();
    match service { Some(s) => s.broadcast_ring_stopped(at, name).await, None => 0 }
}

/// The same, arriving: another device says the ring for this task was stopped there.
pub async fn ring_stopped_elsewhere(pool: &sqlx::SqlitePool, at: i64, name: &str) {
    let id = task_at(pool, at, name).await;
    println!("[To-do] a reminder's ring was stopped on another device: {}", if id.is_some() { "stopping it here" } else { "no such task here" });
    #[cfg(target_os = "android")]
    if let Some(id) = id { crate::android_jni::stop_reminder(id); }
    // A computer's ring is the page's (zynkTimer.js).
    if let Ok(guard) = crate::APP_HANDLE.lock() {
        if let Some(app) = guard.as_ref() { use tauri::Emitter; let _ = app.emit("todo-ring-stopped", serde_json::json!({ "at": at, "name": name })); }
    }
}

/// Hand this device its reminders again, after anything that may have changed the list.
/// On the phone they become exact alarms (ZynkTimer.syncReminders); on a computer the page
/// asks for `todo_due` itself, so there is nothing to do here.
pub async fn push_reminders(pool: &sqlx::SqlitePool) {
    #[cfg(target_os = "android")]
    {
        static LAST: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
        let json = serde_json::to_string(&due_tasks(pool).await).unwrap_or_else(|_| "[]".into());
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if last.as_deref() == Some(json.as_str()) { return; }
        if crate::android_jni::sync_reminders(&json) { *last = Some(json); }
    }
    #[cfg(not(target_os = "android"))]
    { let _ = pool; }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime { NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap() }

    /// Kotlin finds a native method by its exact name: a `Java_...` function without
    /// `#[no_mangle]` directly above it is not in the phone's library, and the call fails at
    /// run time with nothing said. `nativeInit` was so from 2026-11-03 to 2026-12-08, and no
    /// to-do reminder ever reached a phone's alarms (KI-147). The file is the phone's alone,
    /// so it is read here as text.
    #[test]
    fn every_jni_entry_point_is_exported() {
        let src = include_str!("android_jni.rs");
        let lines: Vec<&str> = src.lines().collect();
        let mut found = 0;
        for (i, l) in lines.iter().enumerate() {
            if !(l.starts_with("pub extern") && l.contains("fn Java_")) { continue; }
            found += 1;
            let above = lines[..i].iter().rev().find(|p| { let t = p.trim(); !t.is_empty() && !t.starts_with("//") }).copied().unwrap_or("");
            assert_eq!(above.trim(), "#[no_mangle]", "not exported: {}", l);
        }
        assert!(found >= 3, "nativeInit, nativeReminderStopped and nativeSendMessage are all here");
    }

    /// KI-151: the device told of a stopped ring finds its own row for that task.
    #[tokio::test]
    async fn the_task_a_ring_is_for_is_found_by_its_moment_and_words() {
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::query("CREATE TABLE memories (id INTEGER PRIMARY KEY, title TEXT, tags TEXT, namespace TEXT)").execute(&pool).await.unwrap();
        for (id, title, tags, ns) in [
            (3, "Clean up the kitchen", r#"["kit:todo","needed","due:1796666400"]"#, "todo"),
            (4, "Walk", r#"["kit:todo","needed","due:1796670000"]"#, "todo"),
            (5, "Stretch", r#"["kit:todo","needed","due:1796670000"]"#, "todo"),
            (6, "Not a task", r#"["due:1796666400"]"#, "personal"),
        ] { sqlx::query("INSERT INTO memories (id, title, tags, namespace) VALUES (?, ?, ?, ?)").bind(id).bind(title).bind(tags).bind(ns).execute(&pool).await.unwrap(); }
        // One task at that moment: it is the one, however the other device words it.
        assert_eq!(task_at(&pool, 1796666400, "clean up the kitchen.").await, Some(3));
        assert_eq!(task_at(&pool, 1796666400, "").await, Some(3));
        // Two at the same moment: the words decide, and words that fit neither stop neither.
        assert_eq!(task_at(&pool, 1796670000, "Stretch").await, Some(5));
        assert_eq!(task_at(&pool, 1796670000, "Something else").await, None);
        assert_eq!(task_at(&pool, 1790000000, "Walk").await, None);
    }

    #[test]
    fn a_task_says_when() {
        // Monday 7 December 2026, half past nine in the morning.
        let now = at("2026-12-07 09:30");
        let cases: &[(&str, &str, &str)] = &[
            ("walk at 1 p.m. today", "walk", "2026-12-07 13:00"),
            ("Walk at 1 PM today.", "Walk", "2026-12-07 13:00"),
            ("walk at 1pm", "walk", "2026-12-07 13:00"),
            ("walk 1:30 pm", "walk", "2026-12-07 13:30"),
            ("call the dentist tomorrow at 9", "call the dentist", "2026-12-08 09:00"),
            ("call the dentist at 9 tomorrow morning", "call the dentist", "2026-12-08 09:00"),
            ("take the bins out tonight at 8", "take the bins out", "2026-12-07 20:00"),
            ("pick up Sam at 3", "pick up Sam", "2026-12-07 15:00"),
            ("call mom at 10", "call mom", "2026-12-07 10:00"),
            ("stretch at 9", "stretch", "2026-12-07 21:00"),
            ("meeting at 13:45", "meeting", "2026-12-07 13:45"),
            ("lunch with Ana at noon on Friday", "lunch with Ana", "2026-12-11 12:00"),
            ("dentist on December 12 at 2:15 pm", "dentist", "2026-12-12 14:15"),
            ("dentist at 2 pm on the 3rd of January", "dentist", "2027-01-03 14:00"),
            ("check the oven in 20 minutes", "check the oven", "2026-12-07 09:50"),
            ("move the car in an hour", "move the car", "2026-12-07 10:30"),
            ("call Bob in half an hour", "call Bob", "2026-12-07 10:00"),
            // Dictation that spells the numbers out.
            ("walk at one thirty p m today", "walk", "2026-12-07 13:30"),
            ("feed the cat at six o'clock", "feed the cat", "2026-12-07 18:00"),
            ("leave at quarter to four", "leave", "2026-12-07 15:45"),
            ("leave at half past 3", "leave", "2026-12-07 15:30"),
            // A time already gone today, with no day said, is tomorrow's.
            ("water the plants at 8 am", "water the plants", "2026-12-08 08:00"),
            // The day's own name means next week's.
            ("put the bins out monday at 7 am", "put the bins out", "2026-12-14 07:00"),
            // A number that belongs to the task stays in it.
            ("buy two tickets at 5 pm", "buy two tickets", "2026-12-07 17:00"),
            ("call 3 clients by 4 pm", "call 3 clients", "2026-12-07 16:00"),
        ];
        for (text, name, when) in cases {
            assert_eq!(task_time(text, now), Some(Timed { name: name.to_string(), at: at(when) }), "{text}");
        }
        // No clock time, no reminder: the task keeps all its words.
        for text in ["call the dentist", "call the dentist on Friday", "renew my passport tomorrow", "buy 2 tickets", "read chapter 4", "pay the 12 dollar fee", "walk for 30 minutes", "be home by dinner", "email the top 10 customers"] {
            assert_eq!(task_time(text, now), None, "{text}");
        }
        // Said for today and already past: nothing is set.
        assert_eq!(task_time("walk at 8 am today", now), None);
        // Nothing but a time is not a task.
        assert_eq!(task_time("at 1 pm today", now), None);
        // The time alone, out of a whole message.
        assert_eq!(time_in("remind me to walk at 1 p.m. today", now), Some(at("2026-12-07 13:00")));
        assert_eq!(time_in("add call the dentist to my to-do list", now), None);
    }

    #[test]
    fn a_time_is_said_back_in_plain_words() {
        let now = at("2026-12-07 09:30");
        assert_eq!(when_words(at("2026-12-07 13:00"), now), "1:00 PM today");
        assert_eq!(when_words(at("2026-12-08 09:05"), now), "9:05 AM tomorrow");
        assert_eq!(when_words(at("2026-12-11 12:00"), now), "12:00 PM on Friday");
        assert_eq!(when_words(at("2027-01-03 14:00"), now), "2:00 PM on January 3");
        assert_eq!(when_words(at("2026-12-06 14:00"), now), "2:00 PM yesterday");
    }
}
