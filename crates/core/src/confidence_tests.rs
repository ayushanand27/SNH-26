use approx::assert_relative_eq;
use pretty_assertions::assert_eq;

use super::*;

#[test]
fn parses_answer_colon() {
    assert_eq!(parse_letter("Answer: B"), Some('B'));
    assert_eq!(parse_letter("answer: b"), Some('B'));
    assert_eq!(parse_letter("Final Answer - D."), Some('D'));
}

#[test]
fn parses_answer_is_in_brackets() {
    assert_eq!(parse_letter("The answer is (c)"), Some('C'));
    assert_eq!(parse_letter("The answer is C because..."), Some('C'));
}

#[test]
fn parses_answer_in_bold() {
    assert_eq!(parse_letter("Answer: **A**"), Some('A'));
    assert_eq!(parse_letter("I pick **D**"), Some('D'));
    assert_eq!(parse_letter("**(b)**"), Some('B'));
}

#[test]
fn parses_a_line_starting_with_the_letter() {
    assert_eq!(parse_letter("B. Imidacloprid"), Some('B'));
    assert_eq!(parse_letter("Thinking...\nc) Neem oil"), Some('C'));
    assert_eq!(parse_letter("Reasoning here.\n\nD\n"), Some('D'));
}

#[test]
fn the_last_answer_wins() {
    assert_eq!(
        parse_letter("Answer: A\nWait, re-check.\nAnswer: C"),
        Some('C')
    );
}

#[test]
fn the_answer_word_beats_earlier_option_mentions() {
    // (a) and (c) are discussed, but the stated answer is B.
    assert_eq!(
        parse_letter("(a) is wrong and (c) is too late. Answer: B"),
        Some('B')
    );
    // And an option named after the answer does not override it.
    assert_eq!(parse_letter("Answer: B, since (c) is too late"), Some('B'));
}

#[test]
fn only_a_to_d_count() {
    assert_eq!(parse_letter("Answer: E"), None);
    assert_eq!(parse_letter("(e)"), None);
}

#[test]
fn an_english_article_is_not_an_option() {
    assert_eq!(parse_letter("The answer is a fungal disease"), None);
    // Words that merely start with a–d do not count either.
    assert_eq!(parse_letter("Answer: because the leaves curl"), None);
}

#[test]
fn a_sentence_starting_with_a_is_not_an_option() {
    assert_eq!(parse_letter("A farmer should wait."), None);
}

#[test]
fn no_letter_gives_none() {
    assert_eq!(parse_letter(""), None);
    assert_eq!(parse_letter("I am not sure."), None);
}

#[test]
fn vote_worked_example_b_b_c() {
    let v = vote(&[Some('B'), Some('B'), Some('C')]);
    assert_eq!(v.letter, Some('B'));
    assert_relative_eq!(v.agreement, 2.0 / 3.0, epsilon = 1e-12);
    assert_relative_eq!(v.agreement, 0.667, epsilon = 1e-3);
}

#[test]
fn vote_tie_goes_to_the_first_seen() {
    let v = vote(&[Some('C'), Some('B')]);
    assert_eq!(v.letter, Some('C'));
    assert_relative_eq!(v.agreement, 0.5, epsilon = 1e-12);
    let v = vote(&[Some('B'), Some('C'), Some('C'), Some('B')]);
    assert_eq!(v.letter, Some('B'));
}

#[test]
fn unparsed_samples_count_against_agreement() {
    let v = vote(&[Some('B'), Some('B'), None]);
    assert_eq!(v.letter, Some('B'));
    assert_relative_eq!(v.agreement, 2.0 / 3.0, epsilon = 1e-12);
}

#[test]
fn vote_with_no_letters_is_none_and_zero() {
    assert_eq!(
        vote(&[None, None]),
        Vote {
            letter: None,
            agreement: 0.0
        }
    );
    assert_eq!(vote(&[]).letter, None);
    assert_relative_eq!(vote(&[]).agreement, 0.0);
}

#[test]
fn unanimous_vote_is_full_agreement() {
    let v = vote(&[Some('A'); 5]);
    assert_eq!(v.letter, Some('A'));
    assert_relative_eq!(v.agreement, 1.0);
}

#[test]
fn escalates_only_below_the_threshold() {
    assert!(should_escalate(2.0 / 3.0, 0.8));
    assert!(!should_escalate(2.0 / 3.0, 0.6));
    assert!(!should_escalate(0.8, 0.8));
    assert!(!should_escalate(1.0, 0.8));
}

#[test]
fn nan_escalates_to_fail_safe() {
    assert!(should_escalate(f64::NAN, 0.8));
    assert!(should_escalate(1.0, f64::NAN));
}

#[test]
fn all_regexes_compile() {
    assert!(ANSWER_RE.is_some());
    assert!(BOLD_RE.is_some());
    assert!(PAREN_RE.is_some());
    assert!(LINE_RE.is_some());
}
