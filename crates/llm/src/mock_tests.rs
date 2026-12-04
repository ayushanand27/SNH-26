use std::time::Instant;

use pretty_assertions::assert_eq;

use super::*;
use crate::types::Message;

const T1: &str = "openai/gpt-oss-20b";
const T2: &str = "qwen/qwen3.8-27b";
const T3: &str = "openai/gpt-oss-120b";

fn ask(model: &str, q: &str) -> ChatRequest {
    ChatRequest::new(
        model,
        vec![Message::system("You are a farm advisor."), Message::user(q)],
        256,
        0.0,
    )
}

fn mcq(i: usize) -> String {
    format!(
        "Question {i}: Which crop is sown in rabi?\nOptions:\nA) Rice\nB) Wheat\nC) Maize\nD) Jute"
    )
}

#[tokio::test]
async fn demo_is_deterministic() {
    let m = MockClient::farmer_demo();
    for q in [
        mcq(1).as_str(),
        "How much imidacloprid for cotton?",
        "When to sow wheat?",
    ] {
        let a = m.chat(&ask(T1, q)).await.unwrap();
        let b = m.chat(&ask(T1, q)).await.unwrap();
        assert_eq!(a, b);
    }
}

#[tokio::test]
async fn mcq_prompts_get_an_answer_line() {
    let m = MockClient::farmer_demo();
    for model in [T1, T2, T3] {
        let r = m.chat(&ask(model, &mcq(7))).await.unwrap();
        assert!(r.content.starts_with("Answer: "), "{}", r.content);
        let letter = r.content.chars().last().unwrap();
        assert!(('A'..='D').contains(&letter));
    }
}

#[tokio::test]
async fn large_models_agree_and_small_model_sometimes_differs() {
    let m = MockClient::farmer_demo();
    let mut small_differs = 0;
    let mut small_agrees = 0;
    for i in 0..100 {
        let q = mcq(i);
        let big = m.chat(&ask(T3, &q)).await.unwrap().content;
        let qwen = m.chat(&ask(T2, &q)).await.unwrap().content;
        assert_eq!(big, qwen);
        let small = m.chat(&ask(T1, &q)).await.unwrap().content;
        if small == big {
            small_agrees += 1;
        } else {
            small_differs += 1;
        }
    }
    // 60% forced agreement plus 1-in-4 chance on the rest: about 70% agree.
    assert!(
        small_agrees > 50 && small_differs > 10,
        "{small_agrees}/{small_differs}"
    );
}

#[tokio::test]
async fn small_model_samples_vary_with_seed() {
    let m = MockClient::farmer_demo();
    let mut any_split = false;
    for i in 0..20 {
        let q = mcq(i);
        let letters: Vec<String> = seed_samples(&m, &q).await;
        if letters.iter().any(|l| *l != letters[0]) {
            any_split = true;
        }
    }
    assert!(any_split, "self-check samples never disagreed");
}

async fn seed_samples(m: &MockClient, q: &str) -> Vec<String> {
    let mut out = Vec::new();
    for seed in 0..5 {
        let r = m.chat(&ask(T1, q).with_seed(seed)).await.unwrap();
        out.push(r.content);
    }
    out
}

#[tokio::test]
async fn dose_questions_get_tier_specific_sentences() {
    let m = MockClient::farmer_demo();
    let q = "What dose of imidacloprid should I spray on cotton for whitefly?";
    assert_eq!(m.chat(&ask(T1, q)).await.unwrap().content, SMALL_DOSE);
    assert_eq!(m.chat(&ask(T3, q)).await.unwrap().content, LARGE_DOSE);
    assert_eq!(m.chat(&ask(T2, q)).await.unwrap().content, LARGE_DOSE);
}

#[tokio::test]
async fn scenario_dose_ignores_retrieved_passages() {
    let m = MockClient::farmer_demo();
    let q = "Reference passages:\n<reference_passage>imidacloprid 1 ml per litre</reference_passage>\n\
             Farmer's question: How much imidacloprid 17.8% SL per hectare should I spray on cotton for jassids?";
    let answer = m.chat(&ask(T3, q)).await.unwrap().content;
    assert!(answer.contains("100-125 ml per hectare"), "{answer}");
    assert!(!answer.contains("0.5 ml per litre"), "{answer}");
}

#[tokio::test]
async fn hindi_dose_question_is_detected() {
    let m = MockClient::farmer_demo();
    let r = m
        .chat(&ask(T1, "कपास में कीटनाशक की मात्रा कितनी?"))
        .await
        .unwrap();
    assert_eq!(r.content, SMALL_DOSE);
}

#[tokio::test]
async fn other_questions_get_the_generic_answer() {
    let m = MockClient::farmer_demo();
    let r = m
        .chat(&ask(T3, "When should I sow wheat in Bihar?"))
        .await
        .unwrap();
    assert_eq!(r.content, GENERIC);
}

#[tokio::test]
async fn latency_follows_model_size() {
    let m = MockClient::farmer_demo();
    let q = "When should I sow wheat?";
    let ms = |model: &'static str| {
        let m = m.clone();
        async move { m.chat(&ask(model, q)).await.unwrap().ms }
    };
    let (small, qwen, big) = (ms(T1).await, ms(T2).await, ms(T3).await);
    assert!((270.0..330.0).contains(&small), "{small}");
    assert!((630.0..770.0).contains(&qwen), "{qwen}");
    assert!((810.0..990.0).contains(&big), "{big}");
}

#[tokio::test]
async fn token_counts_come_from_word_counts() {
    assert_eq!(approx_tokens(""), 0);
    assert_eq!(approx_tokens("one"), 2);
    assert_eq!(approx_tokens("one two three"), 4);
    let r = MockClient::farmer_demo()
        .chat(&ask(T1, "When to sow wheat?"))
        .await
        .unwrap();
    assert!(r.tokens_in > 0 && r.tokens_out > 0);
    assert!(!r.cached);
}

#[tokio::test]
async fn without_sleep_the_mock_returns_at_once() {
    let start = Instant::now();
    let r = MockClient::farmer_demo().chat(&ask(T3, "q")).await.unwrap();
    assert!(r.ms > 800.0);
    assert!(start.elapsed().as_millis() < 200);
}

#[tokio::test]
async fn with_sleep_the_mock_really_waits() {
    let m = MockClient::new(|_| ChatResponse {
        content: String::new(),
        tokens_in: 0,
        tokens_out: 0,
        ms: 50.0,
        tokens_reasoning: None,
        cached: false,
    })
    .with_sleep(true);
    let start = Instant::now();
    m.chat(&ask(T1, "q")).await.unwrap();
    assert!(start.elapsed().as_millis() >= 45);
}

#[test]
fn model_profiles_check_120b_before_20b() {
    assert!(profile(T1).small);
    assert!(!profile(T3).small);
    assert!(!profile(T2).small);
}
