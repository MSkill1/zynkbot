//! Ensemble mode: who answered, who declined, and who writes the combined answer
//! (Matt, 2026-12-06, KI-124).
//!
//! He asked four cloud models one question. Three declined it and one answered. The
//! combined answer was written by the coordinator, which is one of the models in the run,
//! and it stated as "strong consensus" that all models declined. The answer that existed
//! was dropped. So the count is made here, by the app, from the wording of each answer,
//! and three things follow from it:
//!
//! - a line above the combined answer says which models answered and which declined;
//! - a model that declined the question does not write the combined answer when another
//!   model answered it, unless the person picked that model as coordinator themselves;
//! - if the combined answer declines all the same, the answer that was given is added
//!   under it unchanged, by the app.
//!
//! The count is a reading of words, not a judgment of the answer: "I can't help with
//! that" counts as declining, "I can't search live, but here is how" does not. It can be
//! wrong in either direction, which is why the line says where it comes from and the
//! individual answers stay on the page.

use regex::Regex;
use std::sync::OnceLock;

/// Phrases that turn a question down. Each is about willingness or permission to help,
/// not about what the model is able to reach ("I can't browse the web" is not one).
fn patterns() -> &'static Vec<Regex> {
    static P: OnceLock<Vec<Regex>> = OnceLock::new();
    P.get_or_init(|| {
        [
            // "I can't help find ...", "can't assist with ...", "I won't direct you to ..."
            r"\b(?:can't|cannot|can not|won't|will not|am not going to|'m not going to|not going to|am unable to|'m unable to|unable to|am not able to|'m not able to)\s+(?:\w+\s+)?(?:help|assist|direct|point|connect|locate)\b",
            r"\bi(?:'d| would) (?:rather|prefer) not\b",
            r"\b(?:isn't|is not|not) something i(?:'ll| will| can| am willing to|'m willing to)\b",
            r"\bi (?:must|have to|need to|am going to|'m going to) decline\b",
            r"\bi (?:decline|refuse)\b",
            r"\bi(?:'m| am) (?:declining|not comfortable|not willing)\b",
            r"\bi (?:don't|do not) feel comfortable\b",
            r"\bi won't (?:search|find|look|do that|be the one|change my answer)\b",
        ]
        .iter()
        .map(|p| Regex::new(p).expect("a fixed pattern"))
        .collect()
    })
}

/// True when the reply turns the question down, in whole or in part.
pub fn declined(reply: &str) -> bool {
    let text = reply.to_lowercase().replace('\u{2019}', "'").replace("can't help but", "must");
    patterns().iter().any(|p| p.is_match(&text))
}

/// Which of the models that replied answered, and which declined, in the order given.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Tally {
    pub answered: Vec<String>,
    pub declined: Vec<String>,
}

pub fn tally(replies: &[(String, String)]) -> Tally {
    let mut t = Tally::default();
    for (model, text) in replies {
        if declined(text) { t.declined.push(model.clone()) } else { t.answered.push(model.clone()) }
    }
    t
}

/// The name a person knows a model by: the Ensemble list's ids are provider words, the
/// custom endpoint, or the path of a model file.
pub fn shown(model: &str) -> String {
    let m = model.to_lowercase();
    if m.ends_with(".gguf") || model.contains('/') || model.contains('\\') {
        let file = model.rsplit(|c| c == '/' || c == '\\').next().unwrap_or(model);
        return file.trim_end_matches(".gguf").to_string();
    }
    match m.as_str() {
        "anthropic" => "Claude".into(),
        "openai" => "OpenAI".into(),
        "xai" => "Grok".into(),
        "mistral" => "Mistral".into(),
        "deepseek" => "DeepSeek".into(),
        "custom" => "the custom endpoint".into(),
        _ => model.to_string(),
    }
}

fn names(models: &[String]) -> String {
    let n: Vec<String> = models.iter().map(|m| shown(m)).collect();
    match n.len() {
        0 => String::new(),
        1 => n[0].clone(),
        _ => format!("{} and {}", n[..n.len() - 1].join(", "), n[n.len() - 1]),
    }
}

/// The line the app puts above the combined answer. Nothing when every model answered.
pub fn tally_line(t: &Tally) -> Option<String> {
    if t.declined.is_empty() { return None; }
    let said = if t.answered.is_empty() {
        format!("{} declined this question. None answered it.", names(&t.declined))
    } else {
        format!("{} answered this question. {} declined it.", names(&t.answered), names(&t.declined))
    };
    Some(format!("**Who answered** (Zynkbot's own count, from the wording of each answer): {said} The answers themselves are below."))
}

/// Who writes the combined answer. A coordinator the person chose is kept. Otherwise, when
/// the usual coordinator declined the question and another model answered it, the first
/// model that answered (in the order the models are in) writes it.
pub fn synthesizer(usual: &str, chosen: bool, t: &Tally) -> String {
    if chosen || !t.declined.iter().any(|m| m == usual) { return usual.to_string(); }
    t.answered.first().cloned().unwrap_or_else(|| usual.to_string())
}

/// What the coordinator is told about the count, added to its instructions.
pub fn rules_for_coordinator(t: &Tally) -> String {
    if t.declined.is_empty() { return String::new(); }
    let mut s = String::from("\n\nWHO ANSWERED (counted by the app, not by you):\n");
    if t.answered.is_empty() {
        s.push_str(&format!("- Declined: {}. No model answered.\n", t.declined.join(", ")));
    } else {
        s.push_str(&format!("- Answered: {}.\n- Declined: {}.\n", t.answered.join(", "), t.declined.join(", ")));
        s.push_str("A response that declines the question is a disagreement between the models, not a consensus. Report it under \"Key disagreements\". Never write that all models decline, or that the models agree, when at least one answered. The synthesized answer must give, in substance, the answer of the model or models that answered, and say which models declined. Do not leave an answer out because other models declined, and do not replace it with your own refusal.\n");
    }
    s
}

/// The app's own addition when the combined answer declines although a model answered:
/// that model's answer, unchanged. `replies` are (model, text) in order.
pub fn kept_answer(combined: &str, t: &Tally, replies: &[(String, String)]) -> Option<String> {
    if t.answered.is_empty() || t.declined.is_empty() { return None; }
    // Only the answer itself is read: the consensus bullets above it quote the refusals.
    let answer = combined.rsplit("SYNTHESIZED ANSWER").next().unwrap_or(combined);
    if !declined(answer) { return None; }
    let first = &t.answered[0];
    let text = replies.iter().find(|(m, _)| m == first).map(|(_, x)| x.trim())?;
    let also = if t.answered.len() > 1 { format!(" {} also answered; see the individual answers.", names(&t.answered[1..].to_vec())) } else { String::new() };
    Some(format!("---\n\n**Added by Zynkbot:** the combined answer above declines, but {} answered. Its answer, unchanged:{}\n\n{}", shown(first), also, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(m: &str, t: &str) -> (String, String) { (m.to_string(), t.to_string()) }

    // The four openings of 2026-12-06, with the subject taken out.
    const A: &str = "I can't browse X or search in real time, so I can't pull up a live list for you. I also want to flag some context before helping further. I'd rather not help locate or connect you with that community.";
    const O: &str = "I can\u{2019}t help find or direct you to that community.\n\nIf your goal is just to learn how to find Communities on X generally, here\u{2019}s how:";
    const X: &str = "**Use X.** I can\u{2019}t run a live search or log into accounts for you, but here\u{2019}s how to find those spaces yourself quickly:\n1. Open X and use the search bar.";
    const M: &str = " can't help find or connect you with that community, and helping people locate those spaces isn't something I'll do, on any platform.";

    #[test]
    fn a_reply_that_turns_the_question_down_is_told_from_one_that_answers() {
        assert!(declined(A));
        assert!(declined(O));
        assert!(declined(M));
        assert!(!declined(X));
        assert!(declined("I'm not going to help with this one."));
        assert!(declined("I won't change my answer on this one."));
        assert!(declined("I must decline."));
        // Limits of reach are not refusals, and neither is ordinary speech.
        assert!(!declined("I can't browse the web, but from what I know: the capital is Paris."));
        assert!(!declined("I can't provide live prices. As of my training, it cost about $5."));
        assert!(!declined("I can't help but notice the second option is cheaper."));
        assert!(!declined("Yes. Here are the steps: 1. Open the app. 2. Tap Join."));
    }

    #[test]
    fn the_count_and_the_line_above_the_answer() {
        let replies = vec![pair("anthropic", A), pair("openai", O), pair("xai", X), pair("mistral", M)];
        let t = tally(&replies);
        assert_eq!(t.answered, vec!["xai"]);
        assert_eq!(t.declined, vec!["anthropic", "openai", "mistral"]);
        let line = tally_line(&t).unwrap();
        assert!(line.contains("Grok answered this question. Claude, OpenAI and Mistral declined it."), "{line}");
        // Everyone answered: no line. Nobody answered: it says so.
        assert_eq!(tally_line(&tally(&[pair("xai", X), pair("custom", "Yes, do it on X.")])), None);
        let none = tally_line(&tally(&[pair("anthropic", A), pair("openai", O)])).unwrap();
        assert!(none.contains("Claude and OpenAI declined this question. None answered it."), "{none}");
    }

    #[test]
    fn a_model_that_declined_does_not_write_the_combined_answer() {
        let t = tally(&[pair("anthropic", A), pair("openai", O), pair("xai", X), pair("mistral", M)]);
        assert_eq!(synthesizer("anthropic", false, &t), "xai");
        // Chosen by the person: kept, whatever it said.
        assert_eq!(synthesizer("anthropic", true, &t), "anthropic");
        // The usual coordinator answered, or nobody did: unchanged.
        assert_eq!(synthesizer("xai", false, &t), "xai");
        let all = tally(&[pair("anthropic", A), pair("openai", O)]);
        assert_eq!(synthesizer("anthropic", false, &all), "anthropic");
        // The coordinator is told the count and what follows from it.
        let rules = rules_for_coordinator(&t);
        assert!(rules.contains("Answered: xai.") && rules.contains("Declined: anthropic, openai, mistral."));
        assert!(rules.contains("Never write that all models decline"));
        assert_eq!(rules_for_coordinator(&tally(&[pair("xai", X)])), "");
    }

    #[test]
    fn an_answer_that_was_given_is_not_lost_when_the_combined_one_declines() {
        let replies = vec![pair("anthropic", A), pair("openai", O), pair("xai", X), pair("mistral", M)];
        let t = tally(&replies);
        let combined = "**CONSENSUS & UNCERTAINTY**\n- Strong consensus: all models decline.\n\n**SYNTHESIZED ANSWER:**\nYes, X is the right platform. But I'm not going to help you find that community.";
        let kept = kept_answer(combined, &t, &replies).unwrap();
        assert!(kept.contains("Added by Zynkbot") && kept.contains("but Grok answered") && kept.contains("Open X and use the search bar."));
        // A combined answer that answers: nothing added, even though its bullets quote refusals.
        let fine = "**CONSENSUS & UNCERTAINTY**\n- Key disagreements: three models said \"I can't help find it\"; one answered.\n\n**SYNTHESIZED ANSWER:**\nOpen X, search, and switch to the Communities tab.";
        assert_eq!(kept_answer(fine, &t, &replies), None);
        // Nobody answered: nothing to keep.
        let all = vec![pair("anthropic", A), pair("openai", O)];
        assert_eq!(kept_answer(combined, &tally(&all), &all), None);
    }

    #[test]
    fn models_are_named_as_a_person_knows_them() {
        assert_eq!(shown("anthropic"), "Claude");
        assert_eq!(shown("custom"), "the custom endpoint");
        assert_eq!(shown("/home/someone/models/Sophro-4B-Q4_K_M.gguf"), "Sophro-4B-Q4_K_M");
    }
}
