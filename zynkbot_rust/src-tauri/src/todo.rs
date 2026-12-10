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
//!
//! A task that comes back ("remind me every Friday at nine to write the blog post", approved
//! by Matt on 2026-12-09: the kit had no repeats, and nothing reminded him of a weekly job).
//! How often is read here from the same words as the time, and kept on the task's row as the
//! tag `repeat:<days>@<HH:MM>`: days of the week and a local clock time, so nine o'clock
//! stays nine o'clock when the clocks change. See `Repeat` and `next_ring` below.
//!
//! Since 2026-12-09 (Matt: "go ahead and add monthly, yearly, and every other week repeats")
//! a task can also come back every other week ("every other Friday at nine"), every month on
//! a day ("on the 1st of every month at nine") and every year on a date ("every year on
//! March 3 at nine"). See `Period`.

use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike, Weekday};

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
    // Words that say how often are never read as one time ("every month on the 1st at 9").
    if says_how_often(&t) { return None; }
    let mut used = vec![false; t.len()];
    let at = read_time(&t, &mut used, now)?;
    // The task is what is left, without a joining word left hanging at either end.
    let name = name_left(&t, &used);
    if name.is_empty() { return None; }
    Some(Timed { name, at })
}

/// The moment a message names, whatever else it says ("remind me to walk at 1 pm").
pub fn time_in(text: &str, now: NaiveDateTime) -> Option<NaiveDateTime> {
    let all = toks(text);
    // A sentence that says how often is left out: its clock time belongs to the repeat, read
    // or not ("Every morning I walk. Remind me to call the vet at 3 pm" is 3 pm, once).
    let often: Vec<bool> = sentences(&all).into_iter().flat_map(|(a, b)| { let o = says_how_often(&all[a..b]); std::iter::repeat(o).take(b - a) }).collect();
    let t: Vec<Tok> = all.into_iter().zip(often).filter(|(_, o)| !*o).map(|(x, _)| x).collect();
    read_time(&t, &mut vec![false; t.len()], now)
}

/// The clock time in the words: after "at", "by", "around" or "@", or one that cannot be
/// anything else ("1 pm", "1:30", "noon"). Its words are marked as used.
fn find_clock(t: &[Tok], used: &mut [bool]) -> Option<(u32, u32, Option<bool>)> {
    let n = |i: usize| t.get(i).map(|x| x.n.as_str()).unwrap_or("");
    for i in 0..t.len() {
        if used[i] { continue; }
        let led = matches!(n(i), "at" | "by" | "around" | "@");
        let start = if led { i + 1 } else { i };
        let Some((h, m, pm, sure, end)) = clock_at(t, start) else { continue };
        // "by 5" with nothing after is a time; "by 3 friends" is not.
        if !(sure || (led && n(i) != "by" && (1..=23).contains(&h))) { continue; }
        for u in used.iter_mut().take(end).skip(i) { *u = true; }
        return Some((h, m, pm));
    }
    None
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

    let before = used.to_vec();
    let clock = find_clock(t, used);
    // "At 12 at night": the clock's own "at night", as against "pm".
    let own_night = (0..t.len()).rev().find(|k| used[*k] && !before[*k]).map_or(false, |k| n(k) == "night");

    // The day: today, tonight, tomorrow, a weekday, a date; and the part of the day.
    let mut day: Option<NaiveDate> = None;
    let mut part: Option<bool> = None;
    // The night was named ("tonight", "tomorrow night", "at night"): its small hours belong
    // to the day after.
    let mut night = own_night;
    let today = now.date();
    for i in 0..t.len() {
        if used[i] { continue; }
        let lead = |used: &mut [bool], i: usize, words: &[&str]| { let mut a = i; while a > 0 && !used[a - 1] && words.contains(&t[a - 1].n.as_str()) { a -= 1; } for u in used.iter_mut().take(i).skip(a) { *u = true; } };
        match n(i) {
            "today" => { day = Some(today); used[i] = true; }
            "tonight" => { day = Some(today); part = Some(true); night = true; used[i] = true; }
            "tomorrow" => {
                day = Some(today + Duration::days(1)); used[i] = true;
                if let Some(p) = period(n(i + 1)) { part = Some(p); night |= n(i + 1) == "night"; used[i + 1] = true; }
            }
            "this" if period(n(i + 1)).is_some() => { day = Some(today); part = period(n(i + 1)); night |= n(i + 1) == "night"; mark(used, i, i + 2); }
            w if weekday(w).is_some() => {
                let want = weekday(w).unwrap().num_days_from_monday() as i64;
                let have = today.weekday().num_days_from_monday() as i64;
                let ahead = (want - have + 7) % 7;
                // The day's own name said on that day means a week from now.
                day = Some(today + Duration::days(if ahead == 0 { 7 } else { ahead }));
                used[i] = true;
                lead(used, i, &["on", "next", "this"]);
                if let Some(p) = period(n(i + 1)) { part = Some(p); night |= n(i + 1) == "night"; used[i + 1] = true; }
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
    let at = |d: NaiveDate, h24: u32| d.and_hms_opt(h24, m, 0);
    // The small hours of a night belong to the day after the one that names it: "tonight at
    // 12" is the midnight that ends today and "tonight at 2" is two tomorrow morning. Until
    // 2026-12-09 the night counted as "pm", which made twelve noon and two the afternoon:
    // said in the morning, "tonight at 12" rang at noon, and said after noon it set no
    // reminder at all, as "tonight at midnight" did. (The repeat reader does the same.)
    if night && (own_night || pm != Some(true)) && (h == 0 || h == 12 || (1..=5).contains(&h)) {
        let hour = if h == 12 { 0 } else { h };
        let coming = |d: NaiveDate| [at(d, hour), at(d + Duration::days(1), hour)].into_iter().flatten().filter(|w| *w > now).min();
        return match day {
            // Said in the small hours themselves, or with no day, it is the one that is coming.
            Some(d) if d == today && now.hour() < 6 => coming(today),
            None => coming(today),
            Some(d) => at(d + Duration::days(1), hour).filter(|w| *w > now),
        };
    }
    let pm = pm.or(part);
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

// ── A task that comes back ───────────────────────────────────────────────────
//
// Read: "every day", "daily", "every morning", "every night", "every Friday", "every Monday
// and Thursday", "every Monday to Friday", "Fridays", "every weekday", "every weekend",
// "every week on Friday", each with a clock time in the same sentence. The rule is the tag
// `repeat:<days>@<HH:MM>` ("repeat:fri@09:00", "repeat:mon+thu@18:30", "repeat:daily@07:00");
// the `due:` tag beside it is the first ring that still counts.
//
// Also read: every other week ("every other Friday", "every two weeks on Friday", "biweekly
// on Fridays"; tag "repeat:other0:fri@09:00"), every month on a day ("every month on the
// 1st", "on the 15th of every month", "monthly on the last day"; "repeat:monthly-1@09:00"),
// and every year on a date ("every year on March 3", "yearly on the 3rd of March", "every
// March 3rd"; "repeat:yearly-03-03@09:00"). A build from before these reads such a tag as no
// rule at all and keeps the task with the one time in `due:`.
//
// Nothing is written when a ring goes by. Every device works the next ring out from the row
// and its own clock (`next_ring`): the moment in `due:` while that is ahead, and once it has
// gone by, the next time the days and the hour come round. So two devices cannot roll a task
// forward against each other, a ring nobody answered leaves one task and not a pile, and a
// device that was off for two weeks rings next at the coming time, once. Only a person's own
// act writes: ticking the task moves `due:` to the ring after the one it was ticked for, and
// the row waits as done until then (kits::set_state); from that moment every device shows
// it on the list again (kits::item_from_row), with no write.
//
// A way of repeating the app does not do ("every three months on the 1st at 9", "the first
// Monday of every month at nine", "every week at 9" or "every month at 9" with no day,
// "every day at 9 am and 9 pm") is never read as a one-time reminder: the task is added
// with its words and no time, and the reply says so. How often with no clock time ("every Friday") is like a day with no time: there
// is nothing to ring at, and the task keeps its words.

/// How a task that repeats comes round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    /// Every week, on the days of `Repeat::days`.
    Week,
    /// Every other week, on the days of `Repeat::days`: in the weeks whose number, counted
    /// from the week of Monday 5 January 1970, is even (0) or odd (1). Which of the two is
    /// settled when the task is added (`starting`): the week of the first ring still ahead.
    /// A number of the week and not a date, so every device works the same weeks out from
    /// the row, whatever day it reads it on.
    OtherWeek(u8),
    /// Every month on this day, 1 to 31. A month too short for it rings on its last day, so
    /// 31 is the last day of every month.
    Month(u32),
    /// Every year on this month and day. 29 February rings on the 28th in a year without one.
    Year(u32, u32),
}

/// When a repeating task rings: how it comes round, the days of the week for the two ways
/// that go by the week (bit 0 Monday to bit 6 Sunday; none for the others), and the local
/// clock time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Repeat { pub days: u8, pub hour: u32, pub minute: u32, pub period: Period }

const MONTH_NAMES: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// How many days the month has.
fn days_in(year: i32, month: u32) -> u32 {
    let next = if month >= 12 { NaiveDate::from_ymd_opt(year + 1, 1, 1) } else { NaiveDate::from_ymd_opt(year, month + 1, 1) };
    next.and_then(|d| d.pred_opt()).map_or(28, |d| d.day())
}

/// A week's number, counted from the week of Monday 5 January 1970. Weeks start on Monday.
fn week_no(d: NaiveDate) -> i64 {
    NaiveDate::from_ymd_opt(1970, 1, 5).map_or(0, |first| (d - first).num_days().div_euclid(7))
}

/// "1st", "2nd", "3rd", "11th", "22nd".
fn nth(d: u32) -> String {
    let end = match (d % 100, d % 10) { (11..=13, _) => "th", (_, 1) => "st", (_, 2) => "nd", (_, 3) => "rd", _ => "th" };
    format!("{d}{end}")
}

const DAY_NAMES: [(&str, &str); 7] = [("mon", "Monday"), ("tue", "Tuesday"), ("wed", "Wednesday"), ("thu", "Thursday"), ("fri", "Friday"), ("sat", "Saturday"), ("sun", "Sunday")];
const EVERY_DAY: u8 = 0b111_1111;
const WEEKDAYS: u8 = 0b001_1111;
const WEEKEND: u8 = 0b110_0000;
/// How many rings after the next one a device is told of (`DueTask::then`): a month of a
/// daily task and more than half a year of a weekly one, which is how long a phone goes on
/// ringing it should the app's core not run at all in that time.
const RINGS_AHEAD: usize = 30;

impl Repeat {
    /// A rule that comes round every week: these days at this time.
    pub fn weekly(days: u8, hour: u32, minute: u32) -> Repeat { Repeat { days, hour, minute, period: Period::Week } }

    /// The tag's value: "daily@09:00", "fri@09:00", "mon+thu@18:30"; every other week
    /// "other0:fri@09:00"; every month "monthly-15@09:00"; every year "yearly-03-03@09:00".
    pub fn tag(&self) -> String {
        let days = || if self.days == EVERY_DAY { "daily".to_string() } else {
            DAY_NAMES.iter().enumerate().filter(|(i, _)| self.days & (1 << i) != 0).map(|(_, d)| d.0).collect::<Vec<_>>().join("+")
        };
        let when = match self.period {
            Period::Week => days(),
            Period::OtherWeek(p) => format!("other{}:{}", p & 1, days()),
            Period::Month(d) => format!("monthly-{d}"),
            Period::Year(m, d) => format!("yearly-{m:02}-{d:02}"),
        };
        format!("{}@{:02}:{:02}", when, self.hour, self.minute)
    }

    pub fn from_tag(v: &str) -> Option<Repeat> {
        let (when, clock) = v.trim().split_once('@')?;
        let (h, m) = clock.split_once(':')?;
        let (hour, minute): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
        if hour > 23 || minute > 59 { return None; }
        let week_days = |days: &str| -> Option<u8> {
            if days == "daily" { return Some(EVERY_DAY); }
            let mut bits = 0u8;
            for d in days.split('+') { bits |= 1 << DAY_NAMES.iter().position(|x| x.0 == d)?; }
            (bits != 0).then_some(bits)
        };
        let (days, period) = if let Some(d) = when.strip_prefix("monthly-") {
            (0, Period::Month(d.parse().ok().filter(|d| (1..=31).contains(d))?))
        } else if let Some(date) = when.strip_prefix("yearly-") {
            let (m, d) = date.split_once('-')?;
            let (m, d): (u32, u32) = (m.parse().ok()?, d.parse().ok()?);
            // A day some year has: 2024 has a 29 February.
            NaiveDate::from_ymd_opt(2024, m, d)?;
            (0, Period::Year(m, d))
        } else if let Some(rest) = when.strip_prefix("other") {
            let (weeks, days) = rest.split_once(':')?;
            (week_days(days)?, Period::OtherWeek(match weeks { "0" => 0, "1" => 1, _ => return None }))
        } else {
            (week_days(when)?, Period::Week)
        };
        Some(Repeat { days, hour, minute, period })
    }

    fn on(&self, d: NaiveDate) -> bool {
        let named = self.days & (1 << d.weekday().num_days_from_monday()) != 0;
        match self.period {
            Period::Week => named,
            Period::OtherWeek(p) => named && week_no(d).rem_euclid(2) == i64::from(p & 1),
            Period::Month(day) => d.day() == day.min(days_in(d.year(), d.month())),
            Period::Year(month, day) => d.month() == month && d.day() == day.min(days_in(d.year(), month)),
        }
    }

    /// The first time it comes round after `after`, on the local clock.
    pub fn next_after(&self, after: NaiveDateTime) -> Option<NaiveDateTime> {
        let from = after.date();
        let at = |d: NaiveDate| d.and_hms_opt(self.hour, self.minute, 0).filter(|w| *w > after);
        match self.period {
            Period::Week | Period::OtherWeek(_) => (0..15).map(|k| from + Duration::days(k)).filter(|d| self.on(*d)).find_map(at),
            // This month and the two after it; this year and the two after it.
            Period::Month(day) => (0..3).filter_map(|k| {
                let months = from.year() * 12 + from.month0() as i32 + k;
                let (y, m) = (months.div_euclid(12), months.rem_euclid(12) as u32 + 1);
                NaiveDate::from_ymd_opt(y, m, day.min(days_in(y, m)))
            }).find_map(at),
            Period::Year(month, day) => (0..3).filter_map(|k| NaiveDate::from_ymd_opt(from.year() + k, month, day.min(days_in(from.year() + k, month)))).find_map(at),
        }
    }

    /// Whether the two are the same rule but for which weeks an every-other-week one rings in.
    pub fn same_but_for_weeks(&self, other: &Repeat) -> bool {
        matches!((self.period, other.period), (Period::OtherWeek(_), Period::OtherWeek(_))) && (self.days, self.hour, self.minute) == (other.days, other.hour, other.minute)
    }

    /// Whether it rings at this local moment.
    pub fn hits(&self, at: NaiveDateTime) -> bool { self.on(at.date()) && at.hour() == self.hour && at.minute() == self.minute }

    /// "every day at 9:00 AM", "every Friday at 9:00 AM", "every weekday at 7:30 AM",
    /// "every Monday and Thursday at 6:30 PM", "every other Friday at 9:00 AM", "every month
    /// on the 1st at 9:00 AM", "on the last day of every month at 9:00 AM", "every year on
    /// March 3 at 9:00 AM": how the list and the reply say it.
    pub fn words(&self) -> String {
        let clock = NaiveTime::from_hms_opt(self.hour, self.minute, 0).map(|t| t.format("%-I:%M %p").to_string()).unwrap_or_default();
        let names: Vec<&str> = DAY_NAMES.iter().enumerate().filter(|(i, _)| self.days & (1 << i) != 0).map(|(_, n)| n.1).collect();
        let listed = match names.len() { 0 => String::new(), 1 => names[0].to_string(), n => format!("{} and {}", names[..n - 1].join(", "), names[n - 1]) };
        match self.period {
            Period::Week => format!("every {} at {clock}", match self.days { EVERY_DAY => "day".to_string(), WEEKDAYS => "weekday".to_string(), _ => listed }),
            Period::OtherWeek(_) if names.len() == 1 => format!("every other {listed} at {clock}"),
            Period::OtherWeek(_) => format!("every other week on {listed} at {clock}"),
            Period::Month(31) => format!("on the last day of every month at {clock}"),
            Period::Month(d) => format!("every month on the {} at {clock}", nth(d)),
            Period::Year(m, d) => format!("every year on {} {d} at {clock}", (m as usize).checked_sub(1).and_then(|i| MONTH_NAMES.get(i)).copied().unwrap_or("")),
        }
    }
}

/// A rule as the list and the reply say it: its words, and for every other week the day it
/// rings next ("every other Friday at 9:00 AM, next on December 11"), because the words
/// alone do not say which weeks.
pub fn rule_words(rule: &Repeat, next: Option<i64>) -> String {
    match (rule.period, next.and_then(local)) {
        (Period::OtherWeek(_), Some(at)) => format!("{}, next on {}", rule.words(), at.format("%B %-d")),
        _ => rule.words(),
    }
}

/// The rule as a task added at this moment keeps it. Every other week starts with the week
/// of the first of its days still ahead ("every other Friday", said on a Wednesday, is this
/// Friday and then the one two weeks after it); any other rule is the same whenever it starts.
pub fn starting(rule: &Repeat, now: i64) -> Repeat {
    if !matches!(rule.period, Period::OtherWeek(_)) { return *rule; }
    let first = ring_after(&Repeat { period: Period::Week, ..*rule }, now).and_then(local);
    Repeat { period: Period::OtherWeek(first.map_or(0, |at| week_no(at.date()).rem_euclid(2) as u8)), ..*rule }
}

/// The rule on a task's row, if it has one.
pub fn repeat_of(tags: &[String]) -> Option<Repeat> { tags.iter().find_map(|t| t.strip_prefix("repeat:")).and_then(Repeat::from_tag) }

/// The first time the rule comes round after this instant, as seconds since 1970. An hour
/// the clocks skip in spring rings when they land, an hour later; an hour they repeat in
/// autumn rings once.
pub fn ring_after(rule: &Repeat, after: i64) -> Option<i64> {
    let from = local(after)?;
    let ring = |at: NaiveDateTime| epoch(at).or_else(|| epoch(at + Duration::hours(1)));
    // Counted from this moment and from an hour before it, each with the time after: where
    // the clocks have just changed, the local clock has read this hour before or has jumped
    // over the ring, and the ring is whichever of these is the first still ahead.
    let firsts = [from - Duration::hours(1), from].into_iter().filter_map(|s| rule.next_after(s));
    firsts.flat_map(|a| [Some(a), rule.next_after(a)]).flatten().filter_map(ring).filter(|r| *r > after).min()
}

/// When a repeating task rings next: the moment its row keeps (`due`) while that is ahead,
/// and once it has gone by, the next time the days and the hour come round. Worked out, not
/// written, so every device has the same answer from the same row.
pub fn next_ring(rule: &Repeat, due: Option<i64>, now: i64) -> Option<i64> {
    match due { Some(d) if d > now => Some(d), _ => ring_after(rule, now) }
}

/// The rings after `at`, soonest first: what a phone sets one by one as each goes off, so
/// the task rings again even if the app's core has not run in between (ReminderPlan.kt).
pub fn rings_after(rule: &Repeat, at: i64) -> Vec<i64> {
    let mut out = Vec::new();
    let mut from = at;
    while out.len() < RINGS_AHEAD { match ring_after(rule, from) { Some(n) if n > from => { out.push(n); from = n; } _ => break } }
    out
}

/// A day's place in the week, Monday 0, said of one day or of all of them ("friday", "fridays").
fn day_index(w: &str) -> Option<u32> {
    let one = w.strip_suffix('s').filter(|s| weekday(s).is_some()).unwrap_or(w);
    weekday(one).map(|d| d.num_days_from_monday())
}

/// The part of the day said with how often: 0 morning, 1 afternoon or evening, 2 night.
fn part_of_day(w: &str) -> Option<u8> {
    match w { "morning" | "mornings" => Some(0), "afternoon" | "afternoons" | "evening" | "evenings" => Some(1), "night" | "nights" => Some(2), _ => None }
}

fn length_of_time(w: &str) -> bool {
    matches!(w, "day" | "days" | "week" | "weeks" | "month" | "months" | "year" | "years" | "hour" | "hours" | "minute" | "minutes" | "fortnight" | "quarter" | "weekday" | "weekdays" | "weekend" | "weekends")
        || day_index(w).is_some()
}

/// A word that says how often, standing where it says it of the task and not of a thing:
/// "daily at 9", "at 9 daily", not "the daily report" or "the weekly newsletter".
fn stands_alone(t: &[Tok], i: usize) -> bool {
    match t.get(i + 1).map(|x| x.n.as_str()) {
        None => true,
        Some(w) => matches!(w, "at" | "by" | "around" | "@" | "on" | "in" | "to" | "please" | "every" | "each" | "starting" | "from")
            || clock_at(t, i + 1).map_or(false, |c| c.3) || day_index(w).is_some() || part_of_day(w).is_some(),
    }
}

/// Day names one after another from word `i` ("monday", "wednesday and friday", "monday to
/// friday"), with the part of the day when it follows ("friday morning"): the days, the
/// part, the word after.
fn days_from(t: &[Tok], i: usize) -> Option<(u8, Option<u8>, usize)> {
    let n = |k: usize| t.get(k).map(|x| x.n.as_str()).unwrap_or("");
    let mut last = day_index(n(i))?;
    let mut days = 1u8 << last;
    let mut end = i + 1;
    loop {
        // "Monday to Friday", "Monday through Friday": every day from the one to the other.
        if matches!(n(end), "to" | "through" | "thru" | "till" | "until") {
            if let Some(b) = day_index(n(end + 1)) {
                let mut d = last;
                loop { days |= 1 << d; if d == b { break; } d = (d + 1) % 7; }
                last = b; end += 2;
                continue;
            }
        }
        let skip = usize::from(matches!(n(end), "and" | "or"));
        match day_index(n(end + skip)) { Some(b) => { days |= 1 << b; last = b; end += skip + 1; } None => break }
    }
    let part = part_of_day(n(end));
    Some((days, part, if part.is_some() { end + 1 } else { end }))
}

/// "first" to "thirty-first".
fn ordinal_word(w: &str) -> Option<u32> {
    const UNITS: [&str; 9] = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth"];
    const TEENS: [&str; 10] = ["tenth", "eleventh", "twelfth", "thirteenth", "fourteenth", "fifteenth", "sixteenth", "seventeenth", "eighteenth", "nineteenth"];
    if let Some(i) = UNITS.iter().position(|x| *x == w) { return Some(i as u32 + 1); }
    if let Some(i) = TEENS.iter().position(|x| *x == w) { return Some(i as u32 + 10); }
    match w { "twentieth" => return Some(20), "thirtieth" => return Some(30), "thirty-first" => return Some(31), _ => {} }
    w.strip_prefix("twenty-").and_then(|u| UNITS.iter().position(|x| *x == u)).map(|i| i as u32 + 21)
}

/// A day's number at word `k` as it is said of a date: "1st", "first", "twenty first"
/// (which the reading has as "20 first"), and a bare "3" where `bare` allows it ("March 3").
/// The number and the word after.
fn day_said_at(t: &[Tok], k: usize, bare: bool) -> Option<(u32, usize)> {
    let n = |x: usize| t.get(x).map(|v| v.n.as_str()).unwrap_or("");
    let w = n(k);
    if w.ends_with(|c: char| c.is_alphabetic()) && day_number(w).is_some() { return day_number(w).map(|d| (d, k + 1)); }
    if let Some(d) = ordinal_word(w) { return Some((d, k + 1)); }
    if let (Some(tens), Some(unit)) = (num(w, 30).filter(|v| *v == 20 || *v == 30), ordinal_word(n(k + 1)).filter(|u| *u <= 9)) {
        if tens + unit <= 31 { return Some((tens + unit, k + 2)); }
    }
    if bare { return num(w, 31).filter(|v| *v >= 1).map(|d| (d, k + 1)); }
    None
}

/// A day of the month at word `k`: "1st", "first", "last day" (which is 31: a shorter month
/// rings on its last day), with the "day" that may follow ("the first day"). The day and the
/// word after.
fn month_day_at(t: &[Tok], k: usize) -> Option<(u32, usize)> {
    let n = |x: usize| t.get(x).map(|v| v.n.as_str()).unwrap_or("");
    if n(k) == "last" && n(k + 1) == "day" { return Some((31, k + 2)); }
    let (d, end) = day_said_at(t, k, false)?;
    Some((d, if n(end) == "day" { end + 1 } else { end }))
}

/// Whether the word at `k` may follow a day of the month ("the 1st at 9", "the 1st of every
/// month", "the 1st to pay the rent", "the 1st every month") and not make it something
/// else ("the 2nd installment", "the first thing").
fn follows_a_day(t: &[Tok], k: usize) -> bool {
    let w = t.get(k).map(|x| x.n.as_str()).unwrap_or("");
    let stopped = k > 0 && t.get(k - 1).map_or(false, |x| x.raw.ends_with([',', ';', '.', '!', '?']));
    stopped || matches!(w, "" | "of" | "at" | "by" | "around" | "@" | "to" | "in" | "every" | "each" | "monthly" | "please") || clock_at(t, k).map_or(false, |c| c.3)
}

/// "of the month", "of each month", "of every month" at word `k`: the word after.
fn of_the_month(t: &[Tok], k: usize) -> Option<usize> {
    let n = |x: usize| t.get(x).map(|v| v.n.as_str()).unwrap_or("");
    (n(k) == "of" && matches!(n(k + 1), "the" | "each" | "every") && n(k + 2) == "month").then_some(k + 3)
}

/// A day of the year at word `k`: "March 3", "March 3rd", "March third", "3rd of March",
/// "third of March". The month, the day and the word after; None for a day no year has.
fn date_at(t: &[Tok], k: usize) -> Option<(u32, u32, usize)> {
    let n = |x: usize| t.get(x).map(|v| v.n.as_str()).unwrap_or("");
    let (m, d, end) = match month(n(k)) {
        Some(m) => { let (d, end) = day_said_at(t, k + 1, true)?; (m, d, end) }
        None => {
            let (d, end) = day_said_at(t, k, false)?;
            if n(end) != "of" { return None; }
            (month(n(end + 1))?, d, end + 2)
        }
    };
    // 2024 has a 29 February.
    NaiveDate::from_ymd_opt(2024, m, d)?;
    Some((m, d, end))
}

/// What words that say how often name.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Often {
    /// Days of the week, every week. None: the day is said elsewhere ("every week on Friday").
    Days(u8),
    /// The same every other week ("every other Friday", "every two weeks").
    OtherWeek(u8),
    /// Every month, with the day when it is said in the same breath ("every 1st of the month").
    Month(Option<u32>),
    /// Every year, with the date when it is said in the same breath ("every March 3rd").
    Year(Option<(u32, u32)>),
    /// A way the app does not do ("every three months", "every first Monday").
    NotDone,
}

/// Words that say how often, starting at word `i`: what they name, the part of the day when
/// said with them, and the word after. None when the word says nothing of the kind ("every
/// client").
fn how_often_at(t: &[Tok], i: usize) -> Option<(Often, Option<u8>, usize)> {
    let n = |k: usize| t.get(k).map(|x| x.n.as_str()).unwrap_or("");
    // The part of the day right after: "every weekday morning", "daily in the..." is not read.
    let with_part = |days: u8, end: usize| match part_of_day(n(end)) { Some(p) => Some((Often::Days(days), Some(p), end + 1)), None => Some((Often::Days(days), None, end)) };
    let w = n(i);
    if w == "every" || w == "each" {
        let j = if n(i + 1) == "single" { i + 2 } else { i + 1 };
        let u = n(j);
        // "Every other week", "every two weeks", "every second week"; "every other Friday".
        // ("Every second Friday" is left as not done: it is also said of the second Friday
        // of a month.)
        if matches!(u, "other" | "2" | "second" | "2nd") && matches!(n(j + 1), "week" | "weeks") { return Some((Often::OtherWeek(0), None, j + 2)); }
        if u == "other" && day_index(n(j + 1)).is_some() { return days_from(t, j + 1).map(|(d, part, end)| (Often::OtherWeek(d), part, end)); }
        return match u {
            "day" => with_part(EVERY_DAY, j + 1),
            "morning" | "afternoon" | "evening" | "night" => Some((Often::Days(EVERY_DAY), part_of_day(u), j + 1)),
            "weekday" | "weekdays" => with_part(WEEKDAYS, j + 1),
            "weekend" | "weekends" => with_part(WEEKEND, j + 1),
            "week" => Some((Often::Days(0), None, j + 1)),
            "fortnight" => Some((Often::OtherWeek(0), None, j + 1)),
            "month" => Some((Often::Month(None), None, j + 1)),
            "year" => Some((Often::Year(None), None, j + 1)),
            _ if day_index(u).is_some() => days_from(t, j).map(|(d, part, end)| (Often::Days(d), part, end)),
            // "Every March 3rd", "every 3rd of March".
            _ if date_at(t, j).is_some() => date_at(t, j).map(|(m, d, end)| (Often::Year(Some((m, d))), None, end)),
            // "Every 1st of the month", "every first of the month", "every last day of the month".
            _ if month_day_at(t, j).and_then(|(_, end)| of_the_month(t, end)).is_some() => month_day_at(t, j).and_then(|(d, end)| of_the_month(t, end).map(|after| (Often::Month(Some(d)), None, after))),
            // "Every 15th": the day of the month by its number. Not "every 1st Monday" or
            // "every 3rd day", which fall to the ways that are not done, below.
            _ if u.ends_with(|c: char| c.is_alphabetic()) && day_number(u).is_some() && !length_of_time(n(j + 1)) && follows_a_day(t, j + 1) => day_number(u).map(|d| (Often::Month(Some(d)), None, j + 1)),
            // "Every three months", "every other month", "every first Monday", "every couple
            // of days": a length of time, in a way that is not done.
            _ => {
                let between = |w: &str| matches!(w, "other" | "second" | "third" | "fourth" | "fifth" | "first" | "last" | "few" | "couple" | "of" | "alternate" | "working" | "business")
                    || (!w.is_empty() && w.len() <= 3 && w.chars().all(|c| c.is_ascii_digit())) || (day_number(w).is_some() && w.ends_with(|c: char| c.is_alphabetic()));
                (j..j + 3).find(|k| length_of_time(n(*k))).filter(|k| (j..*k).all(|m| between(n(m)))).map(|k| (Often::NotDone, None, k + 1))
            }
        };
    }
    match w {
        "daily" | "everyday" if stands_alone(t, i) => with_part(EVERY_DAY, i + 1),
        "nightly" if stands_alone(t, i) => Some((Often::Days(EVERY_DAY), Some(2), i + 1)),
        "weekly" if stands_alone(t, i) => Some((Often::Days(0), None, i + 1)),
        "fortnightly" | "biweekly" | "bi-weekly" if stands_alone(t, i) => Some((Often::OtherWeek(0), None, i + 1)),
        "monthly" if stands_alone(t, i) => Some((Often::Month(None), None, i + 1)),
        "yearly" | "annually" if stands_alone(t, i) => Some((Often::Year(None), None, i + 1)),
        "hourly" | "quarterly" if stands_alone(t, i) => Some((Often::NotDone, None, i + 1)),
        "weekdays" => with_part(WEEKDAYS, i + 1),
        "weekends" => with_part(WEEKEND, i + 1),
        // "Fridays at nine", "on Mondays and Thursdays"; not a place of that name ("dinner at Fridays").
        _ if w.ends_with('s') && day_index(w).is_some() && !(i > 0 && matches!(n(i - 1), "tgi" | "at" | "to")) => days_from(t, i).map(|(d, part, end)| (Often::Days(d), part, end)),
        _ => None,
    }
}

fn says_how_often(t: &[Tok]) -> bool { (0..t.len()).any(|i| how_often_at(t, i).is_some()) }

/// Whether the words say how often anywhere, with a clock time or without ("call mom every
/// Sunday", "on Mondays at 2 pm", "daily").
pub fn says_often(text: &str) -> bool { says_how_often(&toks(text)) }

/// Whether every word says how often and none says a time ("every Friday", "on weekdays", "daily").
fn only_how_often(t: &[Tok]) -> bool {
    let (mut i, mut any) = (0, false);
    while i < t.len() {
        if let Some((_, _, end)) = how_often_at(t, i) { any = true; i = end.max(i + 1); }
        else if matches!(t[i].n.as_str(), "on" | "") { i += 1; }
        else { return false; }
    }
    any
}

/// Where each sentence starts and ends, in words. "9 a.m." does not end one.
fn sentences(t: &[Tok]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut a = 0;
    for (i, x) in t.iter().enumerate() {
        let ends = x.raw.ends_with(['.', '!', '?', ';']) && !matches!(x.n.as_str(), "am" | "pm" | "a" | "p" | "m");
        if ends { out.push((a, i + 1)); a = i + 1; }
    }
    if a < t.len() { out.push((a, t.len())); }
    out
}

/// What one sentence says about repeating.
#[derive(Debug, PartialEq)]
enum HowOften {
    /// Nothing, or how often with no clock time: nothing to ring at.
    No,
    /// How often and at what time (the hour and the minute), in a way the app does not do.
    NotDone(u32, u32),
    Every(Repeat),
}

/// Read how often and at what time from one sentence, marking the words that say it.
fn read_repeat(t: &[Tok], used: &mut [bool]) -> HowOften {
    let n = |k: usize| t.get(k).map(|x| x.n.as_str()).unwrap_or("");
    let mut mine = vec![false; t.len()];
    let (mut days, mut part, mut said, mut not_done, mut week, mut other) = (0u8, None::<u8>, false, false, false, false);
    let (mut monthly, mut yearly, mut month_day, mut year_date) = (false, false, None::<u32>, None::<(u32, u32)>);
    let mut i = 0;
    while i < t.len() {
        let Some((what, p, end)) = how_often_at(t, i) else { i += 1; continue };
        said = true;
        // "Every Monday and every Thursday" is both days.
        match what {
            Often::NotDone => not_done = true,
            Often::Days(0) => week = true,
            Often::Days(b) => days |= b,
            Often::OtherWeek(b) => { other = true; days |= b; }
            Often::Month(d) => { monthly = true; month_day = month_day.or(d); }
            Often::Year(d) => { yearly = true; year_date = year_date.or(d); }
        }
        part = part.or(p);
        for u in mine.iter_mut().take(end).skip(i) { *u = true; }
        // "on Fridays", "on every weekday".
        if i > 0 && n(i - 1) == "on" { mine[i - 1] = true; }
        i = end.max(i + 1);
    }
    if !said { return HowOften::No; }
    // Two ways at once ("every month on Fridays", "every year on the 1st of every month") is
    // more than is read.
    if [week || other || days != 0, monthly, yearly].iter().filter(|x| **x).count() > 1 { not_done = true; }
    // The words before a day or a date that belong to it: "on the 1st", "on March 3".
    let lead = |mine: &mut [bool], k: usize| { let mut a = k; while a > 0 && !mine[a - 1] && matches!(n(a - 1), "on" | "the") { a -= 1; mine[a] = true; } };
    // "every week on Friday", "weekly on Fridays", "every two weeks on Friday": the day is said apart.
    if (week || other) && days == 0 && !not_done {
        let mut k = 0;
        while k < t.len() {
            if mine[k] { k += 1; continue; }
            let Some((d, p, e)) = days_from(t, k) else { k += 1; continue };
            days |= d;
            part = part.or(p);
            for u in mine.iter_mut().take(e).skip(k) { *u = true; }
            if k > 0 && n(k - 1) == "on" { mine[k - 1] = true; }
            k = e;
        }
    }
    // "every month on the 1st", "on the first of every month", "monthly on the last day":
    // the day of the month is said apart.
    if monthly && month_day.is_none() && !not_done {
        for k in 0..t.len() {
            if mine[k] { continue; }
            let led = k > 0 && matches!(n(k - 1), "the" | "on");
            // "on the 15": a bare number is a day only right after "on the".
            let bare = if k > 1 && n(k - 1) == "the" && n(k - 2) == "on" { num(n(k), 31).filter(|v| *v >= 1).map(|d| (d, k + 1)) } else { None };
            let Some((d, end)) = month_day_at(t, k).or(bare) else { continue };
            // A day by its number ("1st") is a day wherever it stands; a word ("first",
            // "second", "last day") only after "the" or "on".
            if !(led || day_number(n(k)).is_some()) { continue; }
            // "The first Monday of every month" and "the 1st and the 15th" are ways that are
            // not done.
            if day_index(n(end)).is_some() || (n(end) == "and" && (end + 1..end + 3).any(|x| month_day_at(t, x).is_some())) { not_done = true; break; }
            // "The 2nd installment" is not a day.
            if !(mine.get(end).copied().unwrap_or(false) || follows_a_day(t, end)) { continue; }
            month_day = Some(d);
            for u in mine.iter_mut().take(end).skip(k) { *u = true; }
            lead(&mut mine, k);
            // "the 1st of every month", "the 1st of the month".
            if n(end) == "of" {
                if let Some(after) = of_the_month(t, end) { for u in mine.iter_mut().take(after).skip(end) { *u = true; } }
                else if n(end + 1) == "month" { mine[end] = true; mine[end + 1] = true; }
            }
            break;
        }
    }
    // "every year on March 3", "yearly on the 3rd of March": the date is said apart.
    if yearly && year_date.is_none() && !not_done {
        for k in 0..t.len() {
            if mine[k] { continue; }
            let Some((m, d, end)) = date_at(t, k) else { continue };
            if (k..end).any(|x| mine[x]) { continue; }
            year_date = Some((m, d));
            for u in mine.iter_mut().take(end).skip(k) { *u = true; }
            lead(&mut mine, k);
            break;
        }
    }
    let before = mine.clone();
    let Some((h, m, pm)) = find_clock(t, &mut mine) else { return HowOften::No };
    // "At 12 at night", "at 2 at night": the clock's own "at night" is the night, where "pm"
    // would make twelve noon and two the afternoon.
    let own_night = (0..t.len()).rev().find(|k| mine[*k] && !before[*k]).map_or(false, |k| n(k) == "night");
    let (pm, part) = if own_night { (None, Some(2)) } else { (pm, part) };
    // A second clock time ("every day at 9 am and 9 pm") is more than is read.
    let second = find_clock(t, &mut mine.clone()).is_some();
    let hour = match (h, pm) {
        (0, _) => 0,
        (h, _) if h > 12 => h,
        (12, Some(false)) => 0,
        (12, Some(true)) => 12,
        (h, Some(true)) => h + 12,
        (h, Some(false)) => h,
        // Morning or afternoon not said with the time: the part of the day said with how
        // often decides ("every morning at 7", "every night at 9"). With neither, one to six
        // is the afternoon, seven to eleven the morning, twelve is noon. (A one-time reminder
        // takes whichever comes next; a repeat cannot depend on the hour it was asked at.)
        (h, None) => match part {
            Some(0) => h,
            Some(1) => if h == 12 { 12 } else { h + 12 },
            Some(_) => match h { 12 => 0, 1..=5 => h, _ => h + 12 },
            None => if (1..=6).contains(&h) { h + 12 } else { h },
        },
    };
    // The small hours of a night belong to the day after the one that names it: "every
    // Friday night at 12" is the midnight that ends Friday, "every Friday night at 2" is two
    // on Saturday morning.
    if part == Some(2) && hour < 6 { days = ((days << 1) | (days >> 6)) & EVERY_DAY; }
    for (u, mk) in used.iter_mut().zip(&mine) { *u |= *mk; }
    if not_done || second { return HowOften::NotDone(hour, m); }
    // Which way it comes round. A month with no day, a year with no date and a week with no
    // day ("every month at 9", "every week at 9") have nothing to ring on.
    let (days, period) = match (monthly, yearly) {
        (true, _) => match month_day { Some(d) => (0, Period::Month(d)), None => return HowOften::NotDone(hour, m) },
        (_, true) => match year_date { Some((mo, d)) => (0, Period::Year(mo, d)), None => return HowOften::NotDone(hour, m) },
        _ if days == 0 => return HowOften::NotDone(hour, m),
        // Which weeks an every-other-week task rings in is settled when it is added (`starting`).
        _ => (days, if other { Period::OtherWeek(0) } else { Period::Week }),
    };
    HowOften::Every(Repeat { days, hour, minute: m, period })
}

/// The first sentence that says how often with a clock time in a way that is done decides;
/// failing that, a sentence that says it in a way that is not. The words that say it are
/// marked as used.
fn repeat_said(t: &[Tok], used: &mut [bool]) -> HowOften {
    let mut not_done = None;
    for (a, b) in sentences(t) {
        match read_repeat(&t[a..b], &mut used[a..b]) {
            HowOften::Every(r) => return HowOften::Every(r),
            HowOften::NotDone(h, m) => { not_done.get_or_insert((h, m)); }
            HowOften::No => {}
        }
    }
    not_done.map_or(HowOften::No, |(h, m)| HowOften::NotDone(h, m))
}

/// What a task's own words say about repeating.
#[derive(Debug, PartialEq, Clone)]
pub enum Repeats {
    /// Nothing, or how often with no clock time.
    No,
    /// How often and when, in a way the app does not do: no time is to be read from them.
    NotDone,
    /// The task without those words, and the rule.
    Every(String, Repeat),
}

/// "Write the blog post every Friday at nine" is the task "write the blog post", every
/// Friday at 9:00 AM. When nothing but the time is there, the words are not a task.
pub fn task_repeat(text: &str) -> Repeats {
    let t = toks(text);
    let mut used = vec![false; t.len()];
    match repeat_said(&t, &mut used) {
        HowOften::No => Repeats::No,
        HowOften::NotDone(..) => Repeats::NotDone,
        HowOften::Every(rule) => {
            let name = name_left(&t, &used);
            if name.is_empty() { Repeats::No } else { Repeats::Every(name, rule) }
        }
    }
}

/// How often a message says, whatever else it says ("remind me every Friday at nine to
/// write the blog post"): the rule; or, for a way the app does not do, the clock time that
/// was said with it; or None.
pub fn repeat_in(text: &str) -> Option<Result<Repeat, (u32, u32)>> {
    let t = toks(text);
    match repeat_said(&t, &mut vec![false; t.len()]) { HowOften::No => None, HowOften::NotDone(h, m) => Some(Err((h, m))), HowOften::Every(r) => Some(Ok(r)) }
}

/// Whether the words say which half of the day their clock time is in: "3 pm", "9 in the
/// morning", "tonight at 8", "noon", "15:00". "At 7:30" does not.
pub fn half_of_day_said(text: &str) -> bool {
    let t = toks(text);
    (0..t.len()).any(|i| {
        let w = t[i].n.as_str();
        period(w).is_some() || part_of_day(w).is_some() || matches!(w, "am" | "pm" | "noon" | "midnight")
            || (matches!(w, "a" | "p") && t.get(i + 1).map_or(false, |x| x.n == "m"))
            || clock_at(&t, i).map_or(false, |(h, _, pm, _, _)| pm.is_some() || h == 0 || h > 12)
    })
}

/// A task's words without the words for its time, once or repeating; as they are when they
/// name no time.
pub fn name_without_time(text: &str, now: NaiveDateTime) -> String {
    match task_repeat(text) {
        Repeats::Every(name, _) => name,
        _ => task_time(text, now).map(|t| t.name).unwrap_or_else(|| text.to_string()),
    }
}

/// Whether the words say when and nothing else: a time ("at 3 pm", "tomorrow at 9", "in 20
/// minutes"), how often with a time ("every Friday at nine", "every month on the 1st at
/// 9"), or how often alone ("every Friday", the time then being with the task). What comes
/// between "remind me" and "to" when the time is said first (kits::todo_asked).
pub fn only_a_time(words: &str, now: NaiveDateTime) -> bool {
    let t = toks(words);
    if t.is_empty() { return false; }
    if only_how_often(&t) { return true; }
    let mut used = vec![false; t.len()];
    let joins = |w: &str| matches!(w, "at" | "on" | "by" | "");
    let rest = |used: &[bool], more: &dyn Fn(&str) -> bool| t.iter().zip(used).all(|(x, u)| *u || joins(&x.n) || more(&x.n));
    match repeat_said(&t, &mut used) {
        HowOften::Every(_) => rest(&used, &|_| false),
        // The day of the month or of the year that such a way names ("on the 1st", "on March 3").
        HowOften::NotDone(..) => rest(&used, &|w| matches!(w, "the" | "of" | "in" | "first" | "last" | "day" | "week" | "month" | "year") || day_number(w).is_some() || month(w).is_some() || day_index(w).is_some()),
        HowOften::No => !says_how_often(&t) && read_time(&t, &mut used, now).is_some() && rest(&used, &|_| false),
    }
}

/// The words not used for the time, without a joining word left hanging at either end.
fn name_left(t: &[Tok], used: &[bool]) -> String {
    let mut kept: Vec<usize> = (0..t.len()).filter(|i| !used[*i]).collect();
    let hanging = |i: usize| matches!(t[i].raw.to_lowercase().trim_matches(|c: char| !c.is_alphanumeric()), "at" | "on" | "by" | "and" | "for" | "around" | "");
    while kept.last().map_or(false, |i| hanging(*i)) { kept.pop(); }
    while kept.first().map_or(false, |i| hanging(*i)) { kept.remove(0); }
    // The time came first ("every Friday at nine to write the blog post", "at 3 pm to call
    // the vet"): the "to" that joined the two goes.
    if kept.len() > 1 && t[kept[0]].n == "to" && used[..kept[0]].iter().any(|u| *u) { kept.remove(0); }
    kept.iter().map(|i| t[*i].raw.as_str()).collect::<Vec<_>>().join(" ").trim_matches(|c: char| c == ',' || c == '.' || c == ';' || c == ':' || c == '!' || c.is_whitespace()).to_string()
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

/// A task that will ring: its row on this device, its words, when; and for a task that
/// repeats, the rings after that one (`then`, seconds, soonest first).
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
pub struct DueTask {
    pub id: i32, pub name: String, pub at: i64,
    #[serde(skip_serializing_if = "Vec::is_empty")] pub then: Vec<i64>,
    /// Notes kept with the task, shown on its alarm (the `note:` tag, 2026-12-10).
    #[serde(skip_serializing_if = "Option::is_none")] pub note: Option<String>,
    /// What is said when it rings, in place of "Reminder:" and the task's words (`say:`).
    #[serde(skip_serializing_if = "Option::is_none")] pub say: Option<String>,
}

/// The tasks still to do whose time is ahead, soonest first. Not by person: a device's
/// reminders are for whoever holds it, and the list on it is theirs.
pub async fn due_tasks(pool: &sqlx::SqlitePool) -> Vec<DueTask> {
    let rows: Vec<(i32, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, title, tags FROM memories WHERE namespace = 'todo' AND (tags LIKE '%\"due:%' OR tags LIKE '%\"repeat:%')")
        .fetch_all(pool).await.unwrap_or_default();
    let now = chrono::Utc::now().timestamp();
    let mut out: Vec<DueTask> = rows.into_iter().filter_map(|(id, title, tags)| {
        let tags: Vec<String> = serde_json::from_str(tags.as_deref().unwrap_or("[]")).unwrap_or_default();
        if !tags.iter().any(|t| t == "kit:todo") { return None; }
        let due: Option<i64> = tags.iter().find_map(|t| t.strip_prefix("due:")).and_then(|v| v.parse().ok());
        let name = title.unwrap_or_default();
        let kept = |prefix: &str| tags.iter().find_map(|t| t.strip_prefix(prefix)).map(str::to_string);
        let (note, say) = (kept("note:"), kept("say:"));
        // A task that repeats rings whether it is on the list or ticked and waiting to come
        // back; taken off the list, it does not.
        if let Some(rule) = repeat_of(&tags) {
            if tags.iter().any(|t| t == "removed") { return None; }
            let at = next_ring(&rule, due, now)?;
            return Some(DueTask { id, name, at, then: rings_after(&rule, at), note, say });
        }
        if !tags.iter().any(|t| t == "needed") { return None; }
        let at = due?;
        (at > now).then(|| DueTask { id, name, at, then: Vec::new(), note, say })
    }).collect();
    out.sort_by_key(|d| d.at);
    out
}

/// The task a ring is for, on this device: its moment and its words are the same on every
/// device, the row's number is not. With one task at that moment the words need not fit.
pub async fn task_at(pool: &sqlx::SqlitePool, at: i64, name: &str) -> Option<i32> {
    let rows: Vec<(i32, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, title, tags FROM memories WHERE namespace = 'todo' AND (tags LIKE ? OR tags LIKE '%\"repeat:%')")
        .bind(format!("%\"due:{}\"%", at)).fetch_all(pool).await.unwrap_or_default();
    // A task that repeats keeps the first ring that counts, not every ring: it is the task of
    // this ring when its days and its hour come round at this moment (and it is not one
    // taken off the list, which rings nowhere).
    let moment = local(at);
    let rows: Vec<(i32, String)> = rows.into_iter().filter(|(_, _, tags)| {
        let tags: Vec<String> = serde_json::from_str(tags.as_deref().unwrap_or("[]")).unwrap_or_default();
        let comes_round = || repeat_of(&tags).zip(moment).map_or(false, |(r, m)| r.hits(m)) && !tags.iter().any(|t| t == "removed");
        tags.iter().any(|t| t == "kit:todo") && (tags.iter().any(|t| t == &format!("due:{at}")) || comes_round())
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
            // The small hours of a night are the day after's: twelve is midnight, not noon.
            ("take the bins out tonight at 12", "take the bins out", "2026-12-08 00:00"),
            ("take the bins out tonight at midnight", "take the bins out", "2026-12-08 00:00"),
            ("take my pill at 12 at night", "take my pill", "2026-12-08 00:00"),
            ("check on the baby tonight at 2", "check on the baby", "2026-12-08 02:00"),
            ("call a cab tomorrow night at 12", "call a cab", "2026-12-09 00:00"),
            ("call a cab friday night at 12:30", "call a cab", "2026-12-12 00:30"),
            // Said with "pm" or in the evening hours, nothing changes.
            ("lock up at 11 at night", "lock up", "2026-12-07 23:00"),
            ("lock up tonight at 11", "lock up", "2026-12-07 23:00"),
            ("eat tonight at 12 pm", "eat", "2026-12-07 12:00"),
            ("call Ana tomorrow night at 9", "call Ana", "2026-12-08 21:00"),
            ("pick up Sam at 3", "pick up Sam", "2026-12-07 15:00"),
            ("call mom at 10", "call mom", "2026-12-07 10:00"),
            ("stretch at 9", "stretch", "2026-12-07 21:00"),
            ("meeting at 13:45", "meeting", "2026-12-07 13:45"),
            ("lunch with Ana at noon on Friday", "lunch with Ana", "2026-12-11 12:00"),
            ("dentist on December 12 at 2:15 pm", "dentist", "2026-12-12 14:15"),
            ("dentist at 2 pm on the 3rd of January", "dentist", "2027-01-03 14:00"),
            ("check the oven in 20 minutes", "check the oven", "2026-12-07 09:50"),
            // As dictation writes it. (Said at 7:58 AM on 2026-12-09, the reply "I'll remind
            // you at 8:00 AM today" was this, two minutes on, and not a wrong hour.)
            ("check the oven in two minutes", "check the oven", "2026-12-07 09:32"),
            ("Check the oven in two minutes.", "Check the oven", "2026-12-07 09:32"),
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

    // ── A task that comes back (2026-12-09) ─────────────────────────────────────

    /// What a task's words say about repeating, in one line: "name | rule", "not done", "no".
    fn rule(text: &str) -> String {
        match task_repeat(text) { Repeats::Every(name, r) => format!("{name} | {}", r.tag()), Repeats::NotDone => "not done".into(), Repeats::No => "no".into() }
    }

    #[test]
    fn a_task_says_how_often() {
        let cases: &[(&str, &str)] = &[
            // The sentence Matt approved, and its day-to-day forms.
            ("write the blog post every Friday at nine", "write the blog post | fri@09:00"),
            ("Write the newsletter every Monday at 2", "Write the newsletter | mon@14:00"),
            ("take my pills every day at 8", "take my pills | daily@08:00"),
            ("take my pills daily at 8 pm", "take my pills | daily@20:00"),
            ("take my pills at 8 pm daily", "take my pills | daily@20:00"),
            ("stretch every single day at 7 am", "stretch | daily@07:00"),
            ("feed the cat every day at noon", "feed the cat | daily@12:00"),
            ("back up the phone every day at midnight", "back up the phone | daily@00:00"),
            ("meds every day at 13:30", "meds | daily@13:30"),
            // The part of the day said with how often decides morning or afternoon.
            ("stretch every morning at 7", "stretch | daily@07:00"),
            ("walk every evening at 6:30", "walk | daily@18:30"),
            ("lock up every night at 9", "lock up | daily@21:00"),
            ("check the boiler every night at 2", "check the boiler | daily@02:00"),
            ("run the backup nightly at 11", "run the backup | daily@23:00"),
            ("nap every afternoon at 3", "nap | daily@15:00"),
            ("check the boiler every night at 12", "check the boiler | daily@00:00"),
            ("check the boiler every day at 12 at night", "check the boiler | daily@00:00"),
            ("lock up every day at 11 at night", "lock up | daily@23:00"),
            // The small hours of a night named by its day are the next day's.
            ("call a cab every Friday night at 12", "call a cab | sat@00:00"),
            ("call a cab every Friday night at 2", "call a cab | sat@02:00"),
            ("call a cab every Sunday night at 1 am", "call a cab | mon@01:00"),
            ("call a cab every Friday at midnight", "call a cab | fri@00:00"),
            ("write the blog post every Friday morning at 9", "write the blog post | fri@09:00"),
            ("call mom every Friday night at 9", "call mom | fri@21:00"),
            ("walk the dog every weekday morning at 6", "walk the dog | mon+tue+wed+thu+fri@06:00"),
            // Days of the week: one, several, a run of them, the working week, the weekend.
            ("go to the gym every Monday and Wednesday at 6 pm", "go to the gym | mon+wed@18:00"),
            ("go to the gym every Monday, Wednesday and Friday at 6 pm", "go to the gym | mon+wed+fri@18:00"),
            ("water the plants every Monday and every Thursday at 6", "water the plants | mon+thu@18:00"),
            ("open the shop every Monday to Friday at 8", "open the shop | mon+tue+wed+thu+fri@08:00"),
            ("open the shop every Saturday through Monday at 10 am", "open the shop | mon+sat+sun@10:00"),
            ("stand-up every weekday at 9:15", "stand-up | mon+tue+wed+thu+fri@09:15"),
            ("team sync weekdays at 9", "team sync | mon+tue+wed+thu+fri@09:00"),
            ("call mom every weekend at 10", "call mom | sat+sun@10:00"),
            ("take the bins out each Thursday at half past 7", "take the bins out | thu@07:30"),
            ("put the bins out Fridays at 7 am", "put the bins out | fri@07:00"),
            ("put the bins out on Thursdays at 8 pm", "put the bins out | thu@20:00"),
            // "Every week" with its day.
            ("write the blog post every week on Friday at 9", "write the blog post | fri@09:00"),
            ("write the blog post weekly on Fridays at 9", "write the blog post | fri@09:00"),
            // Dictation, and the time said first.
            ("write the blog post every friday at nine a m", "write the blog post | fri@09:00"),
            ("every Friday at nine to write the blog post", "write the blog post | fri@09:00"),
            ("Every Friday at 9, write the blog post.", "write the blog post | fri@09:00"),
        ];
        for (text, want) in cases { assert_eq!(rule(text), *want, "{text}"); }
    }

    #[test]
    fn a_way_of_repeating_that_is_not_done_is_never_one_time() {
        let now = at("2026-12-07 09:30");
        for text in [
            // A week, two weeks, a month or a year with no day to ring on.
            "back up the laptop every 2 weeks at 5 pm",
            "back up the laptop every two weeks at 5 pm",
            "water the plants every week at 9",
            "pay the rent every month at 9",
            "send the report monthly at 9 am",
            "call the accountant every year at 9",
            "send a card every year on February 30 at 9 am",
            "pay the 2nd installment every month at 9",
            // Lengths of time and days that are not read.
            "drink water every hour at 3 pm",
            "do the books every three months on the 1st at 9",
            "do the books every other month on the 1st at 9",
            "do the books quarterly at 9 am",
            "take my pills every day at 9 am and 9 pm",
            "take the bins out every other day at 7 am",
            "review goals every first Monday at 9",
            "review goals every second Friday at 9",
            "review goals on the first Monday of every month at 9",
            "do payroll every last Friday of the month at 3 pm",
            "pay the installments every month on the 1st and the 15th at 9",
            "water the plants every month on Fridays at 9",
            "check in every couple of days at 10 am",
        ] {
            assert_eq!(rule(text), "not done", "{text}");
            assert_eq!(task_time(text, now), None, "{text}");
            assert_eq!(time_in(text, now), None, "{text}");
            assert_eq!(name_without_time(text, now), text, "{text}");
        }
        // How often with no clock time: nothing to ring at, the words stay.
        for text in ["write the blog post every Friday", "take vitamins daily", "call mom on Sundays", "every Friday at nine"] {
            assert_eq!(rule(text), "no", "{text}");
            assert_eq!(task_time(text, now), None, "{text}");
        }
    }

    /// Every other week, every month on a day, every year on a date (Matt, 2026-12-09).
    #[test]
    fn a_task_says_every_other_week_every_month_or_every_year() {
        let cases: &[(&str, &str)] = &[
            // Every other week, with its day. Which weeks is settled when the task is added.
            ("write the blog post every other Friday at nine", "write the blog post | other0:fri@09:00"),
            ("put the recycling out every other Tuesday at 7 am", "put the recycling out | other0:tue@07:00"),
            ("back up the laptop every two weeks on Friday at 5 pm", "back up the laptop | other0:fri@17:00"),
            ("back up the laptop every 2 weeks on Fridays at 5 pm", "back up the laptop | other0:fri@17:00"),
            ("back up the laptop every other week on Friday at 5 pm", "back up the laptop | other0:fri@17:00"),
            ("do payroll biweekly on Fridays at 3 pm", "do payroll | other0:fri@15:00"),
            ("do payroll fortnightly on Friday at 3 pm", "do payroll | other0:fri@15:00"),
            ("do payroll every fortnight on Friday at 3 pm", "do payroll | other0:fri@15:00"),
            ("water the ferns every second week on Monday at 8", "water the ferns | other0:mon@08:00"),
            ("call mom every other Monday and Thursday at 6", "call mom | other0:mon+thu@18:00"),
            // Every month, on a day.
            ("pay the rent every month on the 1st at 9", "pay the rent | monthly-1@09:00"),
            ("pay the rent on the 1st of every month at 9", "pay the rent | monthly-1@09:00"),
            ("pay the rent on the first of each month at 9 am", "pay the rent | monthly-1@09:00"),
            ("pay the rent monthly on the 1st at 9", "pay the rent | monthly-1@09:00"),
            ("pay the rent each month on the 1st at 9", "pay the rent | monthly-1@09:00"),
            ("pay the card every month on the fifteenth at noon", "pay the card | monthly-15@12:00"),
            ("pay the card every month on the 15 at noon", "pay the card | monthly-15@12:00"),
            ("pay the card every 15th at 10 am", "pay the card | monthly-15@10:00"),
            ("pay the card every 15th of the month at 10 am", "pay the card | monthly-15@10:00"),
            ("check the smoke alarm on the first day of every month at 6 pm", "check the smoke alarm | monthly-1@18:00"),
            ("send the invoices on the last day of every month at 4 pm", "send the invoices | monthly-31@16:00"),
            ("send the invoices every month on the last day at 4 pm", "send the invoices | monthly-31@16:00"),
            ("send the invoices every month on the 31st at 4 pm", "send the invoices | monthly-31@16:00"),
            ("take the reading every month on the twenty first at 8 am", "take the reading | monthly-21@08:00"),
            ("take the reading every month on the twenty-second at 8 am", "take the reading | monthly-22@08:00"),
            ("take the reading every month on the 22nd at 8 am", "take the reading | monthly-22@08:00"),
            // Every year, on a date.
            ("file the taxes every year on April 1 at 10 am", "file the taxes | yearly-04-01@10:00"),
            ("file the taxes yearly on April 1st at 10 am", "file the taxes | yearly-04-01@10:00"),
            ("renew the domain annually on March 3 at 9", "renew the domain | yearly-03-03@09:00"),
            ("renew the domain every year on the 3rd of March at 9", "renew the domain | yearly-03-03@09:00"),
            ("renew the domain every year on March third at 9", "renew the domain | yearly-03-03@09:00"),
            ("renew the domain every March 3rd at 9", "renew the domain | yearly-03-03@09:00"),
            ("send a card every year on February 29 at 9 am", "send a card | yearly-02-29@09:00"),
            // The time said first.
            ("on the 1st of every month at nine to pay the rent", "pay the rent | monthly-1@09:00"),
            ("every other Friday at nine to write the blog post", "write the blog post | other0:fri@09:00"),
            ("every year on December 25th at 8 am to call grandma", "call grandma | yearly-12-25@08:00"),
        ];
        for (text, want) in cases { assert_eq!(rule(text), *want, "{text}"); }
    }

    #[test]
    fn the_new_rules_are_kept_as_tags_and_said_in_plain_words() {
        for (tag, words) in [
            ("other0:fri@09:00", "every other Friday at 9:00 AM"),
            ("other1:mon+thu@18:30", "every other week on Monday and Thursday at 6:30 PM"),
            ("monthly-1@09:00", "every month on the 1st at 9:00 AM"),
            ("monthly-2@09:00", "every month on the 2nd at 9:00 AM"),
            ("monthly-3@09:00", "every month on the 3rd at 9:00 AM"),
            ("monthly-11@09:00", "every month on the 11th at 9:00 AM"),
            ("monthly-12@09:00", "every month on the 12th at 9:00 AM"),
            ("monthly-13@09:00", "every month on the 13th at 9:00 AM"),
            ("monthly-21@09:00", "every month on the 21st at 9:00 AM"),
            ("monthly-22@09:00", "every month on the 22nd at 9:00 AM"),
            ("monthly-23@09:00", "every month on the 23rd at 9:00 AM"),
            ("monthly-30@09:00", "every month on the 30th at 9:00 AM"),
            ("monthly-31@16:00", "on the last day of every month at 4:00 PM"),
            ("yearly-03-03@09:00", "every year on March 3 at 9:00 AM"),
            ("yearly-12-25@08:00", "every year on December 25 at 8:00 AM"),
            ("yearly-02-29@09:00", "every year on February 29 at 9:00 AM"),
        ] {
            let r = Repeat::from_tag(tag).unwrap_or_else(|| panic!("{tag}"));
            assert_eq!(r.tag(), tag);
            assert_eq!(r.words(), words, "{tag}");
            assert_eq!(repeat_of(&[format!("repeat:{tag}")]), Some(r));
        }
        for bad in ["monthly-0@09:00", "monthly-32@09:00", "monthly-@09:00", "monthly-x@09:00", "yearly-02-30@09:00", "yearly-13-01@09:00", "yearly-00-10@09:00", "yearly-0301@09:00",
            "other2:fri@09:00", "other0:@09:00", "other0fri@09:00", "other:fri@09:00", "monthly-1@24:00", "yearly-03-03@09:60"] {
            assert_eq!(Repeat::from_tag(bad), None, "{bad}");
        }
    }

    /// The next rings of a rule, counted on the local clock from `from`.
    fn rings(r: &Repeat, from: &str, how_many: usize) -> Vec<NaiveDateTime> {
        let mut out = Vec::new();
        let mut after = at(from);
        while out.len() < how_many { let n = r.next_after(after).unwrap(); out.push(n); after = n; }
        out
    }

    #[test]
    fn every_other_week_rings_in_alternate_weeks() {
        // Asked on Wednesday 9 December 2026: this Friday, and every second Friday after it.
        let friday = Repeat::weekly(1 << 4, 9, 0);
        assert_eq!(friday.next_after(at("2026-12-09 10:00")), Some(at("2026-12-11 09:00")));
        let weeks = week_no(at("2026-12-11 09:00").date()).rem_euclid(2) as u8;
        let r = Repeat { period: Period::OtherWeek(weeks), ..friday };
        assert_eq!(rings(&r, "2026-12-09 10:00", 5), [at("2026-12-11 09:00"), at("2026-12-25 09:00"), at("2027-01-08 09:00"), at("2027-01-22 09:00"), at("2027-02-05 09:00")]);
        assert!(r.hits(at("2026-12-25 09:00")) && !r.hits(at("2026-12-18 09:00")) && !r.hits(at("2026-12-25 09:01")));
        // The weeks between are the other rule's.
        let between = Repeat { period: Period::OtherWeek(1 - weeks), ..friday };
        assert_eq!(rings(&between, "2026-12-09 10:00", 3), [at("2026-12-18 09:00"), at("2027-01-01 09:00"), at("2027-01-15 09:00")]);
        // Two days of the week: both in a week that counts, neither in the week between.
        let two = Repeat { days: 1 | (1 << 3), ..r };
        assert_eq!(rings(&two, "2026-12-09 10:00", 5), [at("2026-12-10 09:00"), at("2026-12-21 09:00"), at("2026-12-24 09:00"), at("2027-01-04 09:00"), at("2027-01-07 09:00")]);
        // A week is Monday to Sunday: the Sunday belongs to the Monday before it.
        assert_eq!(week_no(at("2026-12-07 00:00").date()), week_no(at("2026-12-13 23:59").date()));
        assert_eq!(week_no(at("2026-12-14 00:00").date()), week_no(at("2026-12-07 00:00").date()) + 1);
        assert_eq!((week_no(at("1970-01-05 00:00").date()), week_no(at("1970-01-04 00:00").date())), (0, -1));
    }

    #[test]
    fn every_other_week_starts_with_the_first_of_its_days_still_ahead() {
        let said = Repeat { days: 1 << 4, hour: 9, minute: 0, period: Period::OtherWeek(0) };
        let ring = |d: &str| epoch(at(d)).unwrap();
        // Said on Wednesday: this Friday, then the Friday two weeks on.
        let now = ring("2026-12-09 10:00");
        let r = starting(&said, now);
        assert_eq!(ring_after(&r, now), Some(ring("2026-12-11 09:00")));
        assert_eq!(ring_after(&r, ring("2026-12-11 09:00")), Some(ring("2026-12-25 09:00")));
        // Said on that Friday after nine: next Friday, then two weeks on. The other weeks.
        let later = ring("2026-12-11 10:00");
        let s = starting(&said, later);
        assert_eq!(ring_after(&s, later), Some(ring("2026-12-18 09:00")));
        assert_eq!(ring_after(&s, ring("2026-12-18 09:00")), Some(ring("2027-01-01 09:00")));
        assert!(r != s && r.same_but_for_weeks(&s) && r.tag() != s.tag());
        // The list and the reply say which Friday comes next; other rules need no such word.
        assert_eq!(rule_words(&r, ring_after(&r, now)), "every other Friday at 9:00 AM, next on December 11");
        assert_eq!(rule_words(&s, ring_after(&s, later)), "every other Friday at 9:00 AM, next on December 18");
        assert_eq!(rule_words(&r, None), "every other Friday at 9:00 AM");
        assert_eq!(rule_words(&Repeat::from_tag("monthly-1@09:00").unwrap(), Some(now)), "every month on the 1st at 9:00 AM");
        // Any other rule is the same whenever it starts.
        for tag in ["fri@09:00", "daily@07:00", "monthly-1@09:00", "yearly-03-03@09:00"] {
            let rule = Repeat::from_tag(tag).unwrap();
            assert_eq!(starting(&rule, now), rule);
            assert!(!rule.same_but_for_weeks(&rule));
        }
    }

    #[test]
    fn every_month_rings_on_its_day_and_on_the_last_day_of_a_shorter_month() {
        let first = Repeat::from_tag("monthly-1@09:00").unwrap();
        assert_eq!(rings(&first, "2026-12-09 10:00", 3), [at("2027-01-01 09:00"), at("2027-02-01 09:00"), at("2027-03-01 09:00")]);
        assert_eq!(first.next_after(at("2027-01-01 08:59")), Some(at("2027-01-01 09:00")));
        assert_eq!(first.next_after(at("2027-01-01 09:00")), Some(at("2027-02-01 09:00")));
        let mid = Repeat::from_tag("monthly-15@12:00").unwrap();
        assert_eq!(rings(&mid, "2026-12-09 10:00", 3), [at("2026-12-15 12:00"), at("2027-01-15 12:00"), at("2027-02-15 12:00")]);
        // The 31st is the last day of every month.
        let last = Repeat::from_tag("monthly-31@16:00").unwrap();
        assert_eq!(rings(&last, "2027-01-15 00:00", 5), [at("2027-01-31 16:00"), at("2027-02-28 16:00"), at("2027-03-31 16:00"), at("2027-04-30 16:00"), at("2027-05-31 16:00")]);
        assert!(last.hits(at("2027-02-28 16:00")) && last.hits(at("2027-04-30 16:00")) && !last.hits(at("2027-03-30 16:00")) && !last.hits(at("2027-02-27 16:00")));
        // The 30th in February is its last day: the 28th, and the 29th in a leap year.
        let thirtieth = Repeat::from_tag("monthly-30@08:00").unwrap();
        assert_eq!(rings(&thirtieth, "2027-01-31 00:00", 2), [at("2027-02-28 08:00"), at("2027-03-30 08:00")]);
        assert_eq!(rings(&thirtieth, "2028-01-31 00:00", 2), [at("2028-02-29 08:00"), at("2028-03-30 08:00")]);
        // The 29th has its own day in a leap year's February and the 28th in another's.
        let twenty_ninth = Repeat::from_tag("monthly-29@08:00").unwrap();
        assert_eq!(rings(&twenty_ninth, "2027-02-01 00:00", 2), [at("2027-02-28 08:00"), at("2027-03-29 08:00")]);
        assert_eq!(rings(&twenty_ninth, "2028-02-01 00:00", 2), [at("2028-02-29 08:00"), at("2028-03-29 08:00")]);
    }

    #[test]
    fn every_year_rings_on_its_date_and_the_29th_of_february_on_the_28th() {
        let r = Repeat::from_tag("yearly-03-03@09:00").unwrap();
        assert_eq!(rings(&r, "2026-12-09 10:00", 3), [at("2027-03-03 09:00"), at("2028-03-03 09:00"), at("2029-03-03 09:00")]);
        assert_eq!(r.next_after(at("2027-03-03 08:00")), Some(at("2027-03-03 09:00")));
        assert!(r.hits(at("2030-03-03 09:00")) && !r.hits(at("2030-04-03 09:00")) && !r.hits(at("2030-03-04 09:00")));
        let leap = Repeat::from_tag("yearly-02-29@09:00").unwrap();
        assert_eq!(rings(&leap, "2026-12-09 10:00", 4), [at("2027-02-28 09:00"), at("2028-02-29 09:00"), at("2029-02-28 09:00"), at("2030-02-28 09:00")]);
        assert!(leap.hits(at("2027-02-28 09:00")) && leap.hits(at("2028-02-29 09:00")) && !leap.hits(at("2028-02-28 09:00")));
        // Later today counts; a moment ago does not.
        let today = Repeat::from_tag("yearly-12-09@18:00").unwrap();
        assert_eq!(rings(&today, "2026-12-09 10:00", 2), [at("2026-12-09 18:00"), at("2027-12-09 18:00")]);
        assert_eq!(today.next_after(at("2026-12-09 18:00")), Some(at("2027-12-09 18:00")));
    }

    #[test]
    fn a_device_is_told_of_the_rings_ahead_for_every_way_of_repeating() {
        let now = epoch(at("2026-12-09 10:00")).unwrap();
        for tag in ["fri@09:00", "other1:fri@09:00", "other0:mon+thu@18:30", "monthly-31@16:00", "monthly-1@09:00", "yearly-02-29@09:00", "yearly-12-25@08:00"] {
            let r = Repeat::from_tag(tag).unwrap();
            let first = ring_after(&r, now).unwrap_or_else(|| panic!("{tag}"));
            let then = rings_after(&r, first);
            assert_eq!(then.len(), RINGS_AHEAD, "{tag}");
            assert!(first > now && then[0] > first && then.windows(2).all(|w| w[1] > w[0]), "{tag}");
            assert!(std::iter::once(&first).chain(&then).all(|x| local(*x).map_or(false, |l| r.hits(l))), "{tag}");
            // Nothing between two rings: the ring after one is the next in the list.
            assert_eq!(ring_after(&r, first), Some(then[0]), "{tag}");
            assert_eq!(next_ring(&r, Some(first), now), Some(first), "{tag}");
            assert_eq!(next_ring(&r, Some(now - 60), now), Some(first), "{tag}");
        }
    }

    #[test]
    fn a_word_that_only_looks_like_how_often_is_left_alone() {
        let now = at("2026-12-07 09:30");
        // The word belongs to a thing, a person or a place: the task has one time, and keeps the word.
        for (text, name, when) in [
            ("send the daily report at 5 pm", "send the daily report", "2026-12-07 17:00"),
            ("email the weekly newsletter at 3 pm", "email the weekly newsletter", "2026-12-07 15:00"),
            ("call every client at 3 pm", "call every client", "2026-12-07 15:00"),
            ("dinner at Fridays at 7 pm", "dinner at Fridays", "2026-12-07 19:00"),
            ("book TGI Fridays for 7 pm", "book TGI Fridays", "2026-12-07 19:00"),
        ] {
            assert_eq!(rule(text), "no", "{text}");
            assert_eq!(task_time(text, now), Some(Timed { name: name.to_string(), at: at(when) }), "{text}");
        }
        // The time said first, once: the "to" that joined the two goes with it.
        assert_eq!(task_time("at 3 pm to call the vet", now), Some(Timed { name: "call the vet".into(), at: at("2026-12-07 15:00") }));
    }

    #[test]
    fn how_often_is_found_in_a_message() {
        let now = at("2026-12-07 09:30");
        let fri9 = Repeat::weekly(1 << 4, 9, 0);
        assert_eq!(repeat_in("remind me every Friday at nine to write the blog post"), Some(Ok(fri9)));
        assert_eq!(repeat_in("Can you remind me to write the blog post? Every Friday at 9 a.m. please."), Some(Ok(fri9)));
        assert_eq!(repeat_in("Every month on the 1st at 9 I pay the rent."), Some(Ok(Repeat { days: 0, hour: 9, minute: 0, period: Period::Month(1) })));
        assert_eq!(repeat_in("remind me every other Friday at nine to write the blog post"), Some(Ok(Repeat { period: Period::OtherWeek(0), ..fri9 })));
        assert_eq!(repeat_in("Every three months on the 1st at 9 I do the books."), Some(Err((9, 0))));
        assert_eq!(repeat_in("add call the dentist to my to-do list"), None);
        assert_eq!(repeat_in("remind me to walk at 1 pm today"), None);
        // How often in one sentence and a time in another are not put together, either way.
        let two = "I walk every morning. Remind me to call the vet at 3 pm";
        assert_eq!(repeat_in(two), None);
        assert_eq!(time_in(two, now), Some(at("2026-12-07 15:00")));
        // A repeat's clock time is never a one-time reminder's.
        assert_eq!(time_in("remind me every Friday at nine to write the blog post", now), None);
    }

    #[test]
    fn words_that_say_when_and_nothing_else() {
        let now = at("2026-12-07 09:30");
        for words in ["every Friday at nine", "every Friday at nine,", "on Fridays at 9 am", "every Monday to Friday at 8", "at 3 pm", "tomorrow at 9", "in 20 minutes",
            "every day", "every Friday", "daily", "on weekdays", "every Monday to Friday", "every other Friday at nine", "every month on the 1st at 9", "every year on March 3 at 10 am"] {
            assert!(only_a_time(words, now), "{words}");
        }
        for words in ["", "about the meeting", "on Friday", "later", "every time", "every day at 9 that I need", "every Friday at nine for the team", "me"] {
            assert!(!only_a_time(words, now), "{words}");
        }
    }

    #[test]
    fn a_rule_is_kept_as_a_tag_and_said_in_plain_words() {
        for (days, hour, minute, tag, words) in [
            (1u8 << 4, 9, 0, "fri@09:00", "every Friday at 9:00 AM"),
            (EVERY_DAY, 7, 30, "daily@07:30", "every day at 7:30 AM"),
            (WEEKDAYS, 9, 15, "mon+tue+wed+thu+fri@09:15", "every weekday at 9:15 AM"),
            (WEEKEND, 10, 0, "sat+sun@10:00", "every Saturday and Sunday at 10:00 AM"),
            (0b000_1001, 18, 30, "mon+thu@18:30", "every Monday and Thursday at 6:30 PM"),
            (0b001_0101, 18, 0, "mon+wed+fri@18:00", "every Monday, Wednesday and Friday at 6:00 PM"),
            (1u8 << 6, 0, 0, "sun@00:00", "every Sunday at 12:00 AM"),
            (EVERY_DAY, 12, 0, "daily@12:00", "every day at 12:00 PM"),
        ] {
            let r = Repeat::weekly(days, hour, minute);
            assert_eq!(r.tag(), tag);
            assert_eq!(Repeat::from_tag(tag), Some(r));
            assert_eq!(r.words(), words);
            assert_eq!(repeat_of(&["kit:todo".to_string(), "needed".to_string(), format!("repeat:{tag}")]), Some(r));
        }
        for bad in ["", "fri", "fri@", "@09:00", "fri@25:00", "fri@09:61", "friday@09:00", "fri+@09:00", "fri@9"] {
            // "fri@9" has no minutes: not a rule this app wrote.
            assert_eq!(Repeat::from_tag(bad), None, "{bad}");
        }
        assert_eq!(repeat_of(&["kit:todo".to_string(), "due:1796666400".to_string()]), None);
    }

    #[test]
    fn the_next_time_a_rule_comes_round() {
        let fri9 = Repeat::weekly(1 << 4, 9, 0);
        // Monday 7 December 2026.
        assert_eq!(fri9.next_after(at("2026-12-07 09:30")), Some(at("2026-12-11 09:00")));
        assert_eq!(fri9.next_after(at("2026-12-11 08:59")), Some(at("2026-12-11 09:00")));
        // At the ring itself, and after it, the next is a week on.
        assert_eq!(fri9.next_after(at("2026-12-11 09:00")), Some(at("2026-12-18 09:00")));
        assert_eq!(fri9.next_after(at("2026-12-11 17:00")), Some(at("2026-12-18 09:00")));
        let daily7 = Repeat::weekly(EVERY_DAY, 7, 0);
        assert_eq!(daily7.next_after(at("2026-12-07 09:30")), Some(at("2026-12-08 07:00")));
        assert_eq!(daily7.next_after(at("2026-12-31 23:59")), Some(at("2027-01-01 07:00")));
        let weekdays = Repeat::weekly(WEEKDAYS, 9, 15);
        assert_eq!(weekdays.next_after(at("2026-12-11 10:00")), Some(at("2026-12-14 09:15")));
        assert!(fri9.hits(at("2026-12-11 09:00")) && !fri9.hits(at("2026-12-11 09:01")) && !fri9.hits(at("2026-12-10 09:00")));
    }

    #[test]
    fn the_next_ring_is_worked_out_and_a_missed_one_is_not_piled_up() {
        let fri9 = Repeat::weekly(1 << 4, 9, 0);
        let e = |s: &str| epoch(at(s)).unwrap();
        let monday = e("2026-12-07 09:30");
        assert_eq!(ring_after(&fri9, monday), Some(e("2026-12-11 09:00")));
        // The moment the row keeps counts while it is ahead: ticked early, this week's ring is skipped.
        assert_eq!(next_ring(&fri9, Some(e("2026-12-18 09:00")), monday), Some(e("2026-12-18 09:00")));
        // Gone by, or never written: the next time it comes round.
        assert_eq!(next_ring(&fri9, Some(e("2026-12-04 09:00")), monday), Some(e("2026-12-11 09:00")));
        assert_eq!(next_ring(&fri9, None, monday), Some(e("2026-12-11 09:00")));
        // A device that was off for two weeks: one ring, the coming one.
        assert_eq!(next_ring(&fri9, Some(e("2026-12-11 09:00")), e("2026-12-28 08:00")), Some(e("2027-01-01 09:00")));
        // Two devices work it out from the same row at different moments of the same week: the same ring.
        assert_eq!(next_ring(&fri9, Some(e("2026-12-11 09:00")), e("2026-12-12 10:00")), next_ring(&fri9, Some(e("2026-12-11 09:00")), e("2026-12-17 23:00")));
        // The rings after one, for the phone: a week apart, the count this file promises.
        let then = rings_after(&fri9, e("2026-12-11 09:00"));
        assert_eq!(then.len(), RINGS_AHEAD);
        assert_eq!(then[0], e("2026-12-18 09:00"));
        assert!(then.windows(2).all(|w| w[1] > w[0]));
        assert!(then.iter().all(|r| local(*r).map_or(false, |l| l.weekday() == Weekday::Fri && l.hour() == 9 && l.minute() == 0)));
    }

    /// "Every Friday at nine" stays nine o'clock when the clocks change. Run where the clocks
    /// change, the week of a change is an hour shorter or longer and the ring is still at
    /// nine; where they do not, every week is the same length.
    #[test]
    fn a_repeat_keeps_its_local_hour_when_the_clocks_change() {
        let fri9 = Repeat::weekly(1 << 4, 9, 0);
        let offset = |e: i64| Local.timestamp_opt(e, 0).unwrap().offset().local_minus_utc() as i64;
        let mut rings = vec![ring_after(&fri9, epoch(at("2026-12-07 09:30")).unwrap()).unwrap()];
        for _ in 0..60 { rings.push(ring_after(&fri9, *rings.last().unwrap()).unwrap()); }
        for pair in rings.windows(2) {
            let (a, b) = (local(pair[0]).unwrap(), local(pair[1]).unwrap());
            assert_eq!((b.weekday(), b.hour(), b.minute()), (Weekday::Fri, 9, 0));
            assert_eq!(b.date() - a.date(), Duration::days(7));
            assert_eq!(pair[1] - pair[0], 7 * 86400 - (offset(pair[1]) - offset(pair[0])));
        }
    }

    /// An hour the clocks skip in spring: the task rings when they land, an hour later, and
    /// is back at its own hour the next day. Nothing to check where no hour is skipped.
    #[test]
    fn a_repeat_in_the_hour_the_clocks_skip_rings_an_hour_later() {
        let rule = Repeat::weekly(EVERY_DAY, 2, 30);
        let from = at("2026-12-07 00:00").date();
        let skipped = (0..800).map(|k| from + Duration::days(k)).find(|d| matches!(Local.from_local_datetime(&d.and_hms_opt(2, 30, 0).unwrap()), chrono::LocalResult::None));
        let Some(day) = skipped else { return };
        let before = epoch(day.and_hms_opt(0, 30, 0).unwrap()).unwrap();
        let ring = ring_after(&rule, before).unwrap();
        assert_eq!(local(ring), day.and_hms_opt(3, 30, 0));
        assert_eq!(ring_after(&rule, ring).and_then(local), (day + Duration::days(1)).and_hms_opt(2, 30, 0));
    }

    /// The hour the clocks repeat in autumn: one ring that night, whichever of the two passes
    /// of that hour the next ring is worked out in, and the one after is the next day's.
    /// Nothing to check where no hour repeats.
    #[test]
    fn a_repeat_in_the_hour_the_clocks_repeat_rings_once() {
        let rule = Repeat::weekly(EVERY_DAY, 1, 30);
        let from = at("2026-12-07 00:00").date();
        let twice = (0..800).map(|k| from + Duration::days(k)).find(|d| matches!(Local.from_local_datetime(&d.and_hms_opt(1, 30, 0).unwrap()), chrono::LocalResult::Ambiguous(..)));
        let Some(day) = twice else { return };
        let chrono::LocalResult::Ambiguous(a, b) = Local.from_local_datetime(&day.and_hms_opt(1, 30, 0).unwrap()) else { return };
        let (early, late) = (a.timestamp().min(b.timestamp()), a.timestamp().max(b.timestamp()));
        // The pass this app takes the hour to mean (`epoch`), and the next day's ring.
        let ring = epoch(day.and_hms_opt(1, 30, 0).unwrap()).unwrap();
        let tomorrow = epoch((day + Duration::days(1)).and_hms_opt(1, 30, 0).unwrap()).unwrap();
        assert!(ring == early || ring == late);
        // Worked out at any moment of that night, minute by minute: the ring while it is ahead, then tomorrow's. Never both passes.
        let midnight = epoch(day.and_hms_opt(0, 0, 0).unwrap()).unwrap();
        for now in (midnight..late + 3600).step_by(60) {
            assert_eq!(ring_after(&rule, now), Some(if now < ring { ring } else { tomorrow }), "{:?}", local(now));
        }
    }

    /// The day the clocks skip an hour, minute by minute: a ring moved to an hour later is
    /// still the next ring until it has rung.
    #[test]
    fn a_ring_moved_by_the_skipped_hour_is_not_lost_on_the_way() {
        let rule = Repeat::weekly(EVERY_DAY, 2, 30);
        let from = at("2026-12-07 00:00").date();
        let skipped = (0..800).map(|k| from + Duration::days(k)).find(|d| matches!(Local.from_local_datetime(&d.and_hms_opt(2, 30, 0).unwrap()), chrono::LocalResult::None));
        let Some(day) = skipped else { return };
        let ring = epoch(day.and_hms_opt(3, 30, 0).unwrap()).unwrap();
        let tomorrow = epoch((day + Duration::days(1)).and_hms_opt(2, 30, 0).unwrap()).unwrap();
        let midnight = epoch(day.and_hms_opt(0, 0, 0).unwrap()).unwrap();
        for now in (midnight..ring + 3600).step_by(60) {
            assert_eq!(ring_after(&rule, now), Some(if now < ring { ring } else { tomorrow }), "{:?}", local(now));
        }
    }

    #[tokio::test]
    async fn a_task_that_repeats_rings_at_its_next_time_ticked_or_not() {
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::query("CREATE TABLE memories (id INTEGER PRIMARY KEY, title TEXT, tags TEXT, namespace TEXT)").execute(&pool).await.unwrap();
        let now = chrono::Utc::now().timestamp();
        // A rule that rings three hours from now, every day; and one with no time written yet.
        let ahead = local(now + 3 * 3600).unwrap();
        let rule = Repeat::weekly(EVERY_DAY, ahead.hour(), ahead.minute());
        let first = ring_after(&rule, now).unwrap();
        let second = ring_after(&rule, first).unwrap();
        let row = |state: &str, due: Option<i64>, repeat: bool| {
            let mut tags = vec!["kit:todo".to_string(), state.to_string()];
            if let Some(d) = due { tags.push(format!("due:{d}")); }
            if repeat { tags.push(format!("repeat:{}", rule.tag())); }
            serde_json::to_string(&tags).unwrap()
        };
        for (id, title, tags) in [
            (1, "Missed for two weeks", row("needed", Some(now - 14 * 86400), true)),
            (2, "Ticked early, waits for the ring after", row("bought", Some(second), true)),
            (3, "Ticked, and its ring went by", row("bought", Some(now - 60), true)),
            (4, "Taken off the list", row("removed", Some(first), true)),
            (5, "No time written", row("needed", None, true)),
            (6, "Once, ahead", row("needed", Some(now + 600), false)),
            (7, "Once, ticked", row("bought", Some(now + 600), false)),
            (8, "Once, gone by", row("needed", Some(now - 600), false)),
        ] { sqlx::query("INSERT INTO memories (id, title, tags, namespace) VALUES (?, ?, ?, 'todo')").bind(id).bind(title).bind(tags).execute(&pool).await.unwrap(); }
        let due = due_tasks(&pool).await;
        let at_of = |id: i32| due.iter().find(|d| d.id == id).map(|d| d.at);
        assert_eq!(due.iter().map(|d| d.id).collect::<Vec<_>>(), vec![6, 1, 3, 5, 2], "soonest first; one entry a task");
        assert_eq!((at_of(1), at_of(3), at_of(5), at_of(2)), (Some(first), Some(first), Some(first), Some(second)));
        // A task that repeats tells the phone of the rings after; a task with one time does not.
        let one = due.iter().find(|d| d.id == 1).unwrap();
        assert_eq!((one.then.len(), one.then[0]), (RINGS_AHEAD, second));
        assert!(due.iter().find(|d| d.id == 6).unwrap().then.is_empty());
        let json = serde_json::to_string(&due).unwrap();
        assert!(json.contains(&format!(r#""at":{first},"then":[{second},"#)) && json.contains(&format!(r#""name":"Once, ahead","at":{}}}"#, now + 600)), "{json}");

        // A ring stopped on another device is this task's when the rule comes round at that
        // moment, whatever moment the row keeps (KI-151).
        sqlx::query("DELETE FROM memories WHERE id IN (2, 3, 5)").execute(&pool).await.unwrap();
        assert_eq!(task_at(&pool, first, "Missed for two weeks").await, Some(1));
        assert_eq!(task_at(&pool, second, "missed for two weeks.").await, Some(1));
        assert_eq!(task_at(&pool, first + 60, "Missed for two weeks").await, None);
        assert_eq!(task_at(&pool, now + 600, "Once, ahead").await, Some(6));
        // A task taken off the list rings nowhere: with it at the same hour there is still one task at that moment.
        assert_eq!(task_at(&pool, second, "").await, Some(1));
    }
}
