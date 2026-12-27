//! "What time is it?" and "What's the date?" answered by the app from the device's own
//! clock, with no model call (Matt, 2026-12-09: "go ahead and implement the clock so that
//! it answers instantly, time and date"). It follows KI-160: three spoken answers in a row
//! gave the minute before, with the right clock in the prompt, and a wrong time read aloud
//! with no screen to look at is caught late or not at all.
//!
//! Only the plainest whole-message questions are taken. Anything with a place, an event or
//! another clause in it ("what time is it in Tokyo", "what time is the game", "what day is
//! Christmas") is not matched and goes to the model as before.

use chrono::{Datelike, NaiveDateTime, Timelike};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask { Time, Date, Both }

const LEAD: [&str; 14] = ["hey zynk", "hey zynkbot", "zynkbot", "zynk", "hey", "okay", "ok", "so", "and", "please", "um", "uh", "hi", "hello"];
const FRAME: [&str; 12] = ["can you tell me", "could you tell me", "will you tell me", "would you tell me", "can you say", "do you know", "tell me",
    "i want to know", "i need to know", "i would like to know", "i'd like to know", "remind me"];
const TAIL: [&str; 10] = ["please", "right now", "now", "exactly", "currently", "at the moment", "for me", "again", "zynkbot", "zynk"];

const TIME: [&str; 12] = ["what time is it", "what time it is", "what is the time", "what the time is", "the time", "what time do you have",
    "what time have you got", "what is the current time", "what the current time is", "do you have the time", "have you got the time", "what time is it there by you"];
const DATE: [&str; 27] = ["what is the date", "what the date is", "what is today's date", "what today's date is", "what date is it", "what date it is",
    "what is the date today", "what day is it", "what day it is", "what day is it today", "what day it is today", "what day is today", "what is today",
    "what today is", "what day of the week is it", "what day of the week it is", "what day of the week is it today", "what is the day today",
    "what is the day", "today's date", "the date", "what day is this", "what month is it", "what year is it", "what is the current date",
    "what is the date now", "what is today's day"];
const BOTH: [&str; 18] = ["what is the date and time", "what is the time and date", "what day and time is it", "what time and day is it",
    "what is the day and time", "the date and time", "the time and date", "date and time", "time and date", "what is today's date and time",
    "what is the current date and time", "what is the current time and date", "what is the date and the time", "what is the time and the date",
    "what are the date and time", "what are the time and date", "what date and time is it", "what time and date is it"];

/// What a message asks of the clock, when that is all it asks.
pub fn asked(message: &str) -> Option<Ask> {
    if message.len() > 120 { return None; }
    let lowered = message.to_lowercase().replace('\u{2019}', "'");
    let cleaned: String = lowered.chars().map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect();
    let mut s = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    s = format!(" {} ", s).replace(" what's ", " what is ").replace(" whats ", " what is ").replace(" todays ", " today's ").trim().to_string();
    let strip_front = |s: &mut String, list: &[&str]| -> bool {
        for p in list { if s == p { s.clear(); return true; } if let Some(rest) = s.strip_prefix(&format!("{} ", p)) { *s = rest.to_string(); return true; } }
        false
    };
    let strip_back = |s: &mut String, list: &[&str]| -> bool {
        for p in list { if let Some(rest) = s.strip_suffix(&format!(" {}", p)) { *s = rest.to_string(); return true; } }
        false
    };
    while strip_front(&mut s, &LEAD) {}
    while strip_back(&mut s, &TAIL) {}
    // One asking frame ("can you tell me ..."), and the address words that may follow it.
    if strip_front(&mut s, &FRAME) { while strip_front(&mut s, &LEAD) {} }
    if s.is_empty() { return None; }
    if BOTH.contains(&s.as_str()) { return Some(Ask::Both); }
    if TIME.contains(&s.as_str()) { return Some(Ask::Time); }
    if DATE.contains(&s.as_str()) { return Some(Ask::Date); }
    None
}

/// The answer, from `now` (the device's local time). `spoken`: for a reply that will be read
/// aloud, numbers are written as they are said, the way a hands-free reply is asked to be.
pub fn answer(ask: Ask, now: NaiveDateTime, spoken: bool) -> String {
    let (time, date) = if spoken { (time_said(now), date_said(now)) } else { (now.format("%-I:%M %p").to_string(), now.format("%A, %B %-d, %Y").to_string()) };
    match ask {
        Ask::Time => format!("It's {}.", time),
        Ask::Date => format!("Today is {}.", date),
        Ask::Both => format!("It's {} on {}.", time, date),
    }
}

const ONES: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen",
    "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];

fn two_digits(n: u32) -> String {
    if n < 20 { return ONES[n as usize].to_string(); }
    if n % 10 == 0 { TENS[(n / 10) as usize].to_string() } else { format!("{}-{}", TENS[(n / 10) as usize], ONES[(n % 10) as usize]) }
}

/// "three forty PM", "three oh five PM", "three PM", "twelve AM".
fn time_said(now: NaiveDateTime) -> String {
    let (pm, hour) = now.hour12();
    let minute = now.minute();
    let half = if pm { "PM" } else { "AM" };
    match minute {
        0 => format!("{} {}", two_digits(hour), half),
        1..=9 => format!("{} oh {} {}", two_digits(hour), ONES[minute as usize], half),
        _ => format!("{} {} {}", two_digits(hour), two_digits(minute), half),
    }
}

fn day_said(day: u32) -> String {
    const FIRST: [&str; 20] = ["", "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth", "eleventh", "twelfth",
        "thirteenth", "fourteenth", "fifteenth", "sixteenth", "seventeenth", "eighteenth", "nineteenth"];
    match day {
        1..=19 => FIRST[day as usize].to_string(),
        20 => "twentieth".to_string(),
        30 => "thirtieth".to_string(),
        21..=29 => format!("twenty-{}", FIRST[(day - 20) as usize]),
        _ => format!("thirty-{}", FIRST[(day - 30) as usize]),
    }
}

/// "twenty twenty-six", "two thousand", "two thousand five", "nineteen oh five", "twenty one hundred".
fn year_said(year: i32) -> String {
    if !(1000..=9999).contains(&year) { return year.to_string(); }
    let (hi, lo) = ((year / 100) as u32, (year % 100) as u32);
    if year % 1000 == 0 { return format!("{} thousand", ONES[(year / 1000) as usize]); }
    if (2001..=2009).contains(&year) { return format!("two thousand {}", ONES[lo as usize]); }
    match lo {
        0 => format!("{} hundred", two_digits(hi)),
        1..=9 => format!("{} oh {}", two_digits(hi), ONES[lo as usize]),
        _ => format!("{} {}", two_digits(hi), two_digits(lo)),
    }
}

/// "Wednesday, December ninth, twenty twenty-six".
fn date_said(now: NaiveDateTime) -> String {
    format!("{}, {} {}, {}", now.format("%A"), now.format("%B"), day_said(now.day()), year_said(now.year()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime { NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap() }

    #[test]
    fn the_plain_questions_are_taken() {
        for m in ["What time is it?", "what time is it", "What's the time?", "Whats the time", "what is the time right now?", "Hey Zynk, what time is it?",
            "Can you tell me what time it is?", "Tell me the time, please.", "Do you know what time it is?", "What time is it now", "OK so what time is it",
            "what time is it again", "Do you have the time?"] {
            assert_eq!(asked(m), Some(Ask::Time), "{}", m);
        }
        for m in ["What's the date?", "What is the date?", "what is today's date", "What’s today’s date?", "What day is it?", "what day is it today",
            "What day is today?", "What day of the week is it?", "Tell me the date", "Do you know what day it is?", "what year is it", "What is today?",
            "whats todays date"] {
            assert_eq!(asked(m), Some(Ask::Date), "{}", m);
        }
        for m in ["What is the date and time?", "What's the time and date?", "what day and time is it", "Tell me the date and time."] {
            assert_eq!(asked(m), Some(Ask::Both), "{}", m);
        }
    }

    /// The questions of 9 December as the Pixel heard them.
    #[test]
    fn the_three_questions_of_test_147() {
        assert_eq!(asked("What is the date and time?"), Some(Ask::Both));
        assert_eq!(asked("What time is it?"), Some(Ask::Time));
        assert_eq!(asked("What is the date?"), Some(Ask::Date));
    }

    #[test]
    fn anything_more_than_the_question_goes_to_the_model() {
        for m in ["What time is it in Tokyo?", "What time is the game tonight?", "what time is it there", "What day is Christmas this year?",
            "What's the date of the next election?", "What time should I leave for the airport?", "What time does the hardware store close?",
            "what is the time difference between here and London", "What day is it in Sydney right now?", "Remind me what time the appointment is",
            "what time is it and what should I make for dinner", "time", "date", "What is the date of my appointment?", "what's today's weather",
            "What is today's plan?", "what time was it when I called", "Remember: what time is it", "", "tell me", "what is the time complexity of quicksort",
            "What year is it in the Hebrew calendar?", "what day is it going to rain"] {
            assert_eq!(asked(m), None, "{}", m);
        }
        assert_eq!(asked(&"what time is it ".repeat(20)), None);
    }

    #[test]
    fn the_typed_answers() {
        let now = at("2026-12-09 15:40");
        assert_eq!(answer(Ask::Time, now, false), "It's 3:40 PM.");
        assert_eq!(answer(Ask::Date, now, false), "Today is Wednesday, December 9, 2026.");
        assert_eq!(answer(Ask::Both, now, false), "It's 3:40 PM on Wednesday, December 9, 2026.");
        assert_eq!(answer(Ask::Time, at("2026-12-09 00:05"), false), "It's 12:05 AM.");
        assert_eq!(answer(Ask::Time, at("2026-12-09 12:00"), false), "It's 12:00 PM.");
    }

    #[test]
    fn the_spoken_answers_write_numbers_as_they_are_said() {
        let now = at("2026-12-09 15:40");
        assert_eq!(answer(Ask::Time, now, true), "It's three forty PM.");
        assert_eq!(answer(Ask::Date, now, true), "Today is Wednesday, December ninth, twenty twenty-six.");
        assert_eq!(answer(Ask::Both, now, true), "It's three forty PM on Wednesday, December ninth, twenty twenty-six.");
        // The minute that went wrong on 9 December, and the one after it.
        assert_eq!(answer(Ask::Time, at("2026-12-09 13:34"), true), "It's one thirty-four PM.");
        assert_eq!(answer(Ask::Time, at("2026-12-09 13:35"), true), "It's one thirty-five PM.");
        assert_eq!(answer(Ask::Time, at("2026-12-09 09:00"), true), "It's nine AM.");
        assert_eq!(answer(Ask::Time, at("2026-12-09 09:05"), true), "It's nine oh five AM.");
        assert_eq!(answer(Ask::Time, at("2026-12-09 00:00"), true), "It's twelve AM.");
        assert_eq!(answer(Ask::Time, at("2026-12-09 12:10"), true), "It's twelve ten PM.");
        assert_eq!(answer(Ask::Time, at("2026-12-09 23:59"), true), "It's eleven fifty-nine PM.");
        assert_eq!(answer(Ask::Date, at("2027-01-01 08:00"), true), "Today is Friday, January first, twenty twenty-seven.");
        assert_eq!(answer(Ask::Date, at("2027-03-22 08:00"), true), "Today is Monday, March twenty-second, twenty twenty-seven.");
        assert_eq!(answer(Ask::Date, at("2027-03-30 08:00"), true), "Today is Tuesday, March thirtieth, twenty twenty-seven.");
        assert_eq!(answer(Ask::Date, at("2027-03-31 08:00"), true), "Today is Wednesday, March thirty-first, twenty twenty-seven.");
    }

    #[test]
    fn years_as_they_are_said() {
        assert_eq!(year_said(2026), "twenty twenty-six");
        assert_eq!(year_said(2030), "twenty thirty");
        assert_eq!(year_said(2000), "two thousand");
        assert_eq!(year_said(2005), "two thousand five");
        assert_eq!(year_said(1905), "nineteen oh five");
        assert_eq!(year_said(2100), "twenty-one hundred");
        assert_eq!(year_said(2101), "twenty-one oh one");
    }

    #[test]
    fn every_minute_of_a_day_and_every_day_of_a_year_can_be_said() {
        let mut t = at("2028-01-01 00:00");
        for _ in 0..(24 * 60) { let s = time_said(t); assert!(!s.contains(char::is_numeric) && !s.contains("  "), "{}", s); t += chrono::Duration::minutes(1); }
        let mut d = at("2028-01-01 12:00");
        for _ in 0..366 { let s = date_said(d); assert!(!s.contains(char::is_numeric) && !s.contains(" ,"), "{}", s); d += chrono::Duration::days(1); }
    }
}
