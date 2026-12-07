use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use kisanroute_core::config;
use kisanroute_core::data::write_jsonl;
use kisanroute_core::estimator::Route;
use kisanroute_llm::{ChatResponse, MockClient};
use pretty_assertions::assert_eq;

use super::*;
use crate::backend::Backend;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A context whose every call returns fixed token counts unrelated to the
/// text, and counts how many calls were made.
fn ctx_with_counter() -> (Ctx, Arc<AtomicUsize>) {
    let settings = config::load(
        &repo().join("config.toml"),
        &PathBuf::from("/nonexistent.env"),
        &|_| None,
        false,
    )
    .unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let c = Arc::clone(&calls);
    let backend = Backend::with_mock(MockClient::new(move |_| {
        c.fetch_add(1, Ordering::SeqCst);
        ChatResponse {
            content: "Answer: A".into(),
            tokens_in: 1234,
            tokens_out: 567,
            tokens_reasoning: Some(89),
            ms: 12.5,
            cached: false,
        }
    }));
    let ctx = Ctx {
        settings,
        backend,
        gate: None,
        index: None,
        corpus: "none".into(),
        run_id: "test".into(),
        log: None,
        stt: None,
        vision: None,
        calibrated: Err("not configured in this test".into()),
    };
    (ctx, calls)
}

fn opts() -> ReplayOptions {
    ReplayOptions {
        pace_tokens: false,
        failure_backoff: Duration::ZERO,
        budget_inr: None,
        initial_spent_inr: 0.0,
        verify: true,
        single_tier: None,
    }
}

fn row(id: &str, options: bool) -> SplitRow {
    SplitRow {
        id: id.into(),
        question: format!("question {id} about wheat sowing"),
        route: Route::Easy,
        gold: "A".into(),
        source: if options { "bbk" } else { "kcc" }.into(),
        options: if options {
            vec!["a".into(), "b".into(), "c".into(), "d".into()]
        } else {
            Vec::new()
        },
    }
}

/// A frozen split of `ids` with a correct `.sha256` beside it.
fn frozen_split(dir: &Path, ids: &[&str]) -> PathBuf {
    let rows: Vec<SplitRow> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| row(id, i % 2 == 0))
        .collect();
    let path = dir.join("split.jsonl");
    write_jsonl(&path, &rows).unwrap();
    let sha = sha256_file(&path).unwrap();
    std::fs::write(
        dir.join("split.jsonl.sha256"),
        format!("{sha}  split.jsonl\n"),
    )
    .unwrap();
    path
}

#[tokio::test]
async fn every_question_gets_t1_t3_and_verify_with_reported_tokens() {
    let dir = tempfile::tempdir().unwrap();
    let split = frozen_split(dir.path(), &["q1", "q2"]);
    let out = dir.path().join("out.jsonl");
    let (ctx, calls) = ctx_with_counter();
    let s = replay(&ctx, None, &split, &out, &[], opts()).await.unwrap();
    assert_eq!((s.total, s.written, s.skipped, s.failed), (2, 2, 0, 0));
    assert_eq!(calls.load(Ordering::SeqCst), 6);
    let rows: Vec<ReplayRow> = kisanroute_core::data::read_jsonl(&out).unwrap();
    let roles: Vec<&str> = rows[0].calls.iter().map(|c| c.role.as_str()).collect();
    assert_eq!(roles, vec!["answer_t1", "answer_t3", "verify"]);
    let tiers: Vec<&str> = rows[0].calls.iter().map(|c| c.tier.as_str()).collect();
    assert_eq!(tiers, vec!["T1", "T3", "T1"]);
    for c in rows.iter().flat_map(|r| &r.calls) {
        // Exactly what the response said, not an estimate from the text.
        assert_eq!(
            (c.tokens_in, c.tokens_out, c.tokens_reasoning),
            (1234, 567, Some(89))
        );
        assert!((c.ms - 12.5).abs() < 1e-12, "{}", c.ms);
        assert_eq!(c.text, "Answer: A");
        assert_eq!(c.provider, "mock");
    }
    let t1 = s.tokens.get("openai/gpt-oss-20b").copied().unwrap();
    assert_eq!(t1, (4 * 1234, 4 * 567, 4 * 89));
}

#[tokio::test]
async fn resume_skips_ids_already_written() {
    let dir = tempfile::tempdir().unwrap();
    let split = frozen_split(dir.path(), &["q1", "q2", "q3"]);
    let out = dir.path().join("out.jsonl");
    let (ctx, calls) = ctx_with_counter();
    // Run fully, then cut the file back to "q1 done, crashed writing q2".
    replay(&ctx, None, &split, &out, &[], opts()).await.unwrap();
    let text = std::fs::read_to_string(&out).unwrap();
    let first: String = text.lines().take(1).map(|l| format!("{l}\n")).collect();
    // A crash mid-write leaves a half line after q1.
    std::fs::write(&out, format!("{first}{{\"id\":\"q2\",\"spl")).unwrap();
    calls.store(0, Ordering::SeqCst);
    let s = replay(&ctx, None, &split, &out, &[], opts()).await.unwrap();
    assert_eq!((s.skipped, s.written), (1, 2));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        6,
        "only q2 and q3 were called"
    );
    let rows: Vec<ReplayRow> = kisanroute_core::data::read_jsonl(&out).unwrap();
    let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, vec!["q1", "q2", "q3"]);
    // A third run has nothing to do.
    calls.store(0, Ordering::SeqCst);
    let s = replay(&ctx, None, &split, &out, &[], opts()).await.unwrap();
    assert_eq!((s.skipped, s.written), (3, 0));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_split_whose_hash_does_not_match_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let split = frozen_split(dir.path(), &["q1"]);
    // Edit the split after freezing it.
    let mut text = std::fs::read_to_string(&split).unwrap();
    text = text.replace("wheat", "rice");
    std::fs::write(&split, text).unwrap();
    let out = dir.path().join("out.jsonl");
    let (ctx, calls) = ctx_with_counter();
    let e = replay(&ctx, None, &split, &out, &[], opts())
        .await
        .unwrap_err();
    assert!(e.to_string().contains("refusing to replay"), "{e}");
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(!out.exists());
}

#[tokio::test]
async fn a_split_without_a_sha256_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let split = frozen_split(dir.path(), &["q1"]);
    std::fs::remove_file(dir.path().join("split.jsonl.sha256")).unwrap();
    let (ctx, _) = ctx_with_counter();
    let e = replay(&ctx, None, &split, &dir.path().join("o.jsonl"), &[], opts())
        .await
        .unwrap_err();
    assert!(e.to_string().contains(".sha256"), "{e}");
}

#[tokio::test]
async fn output_recorded_against_another_split_hash_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let split = frozen_split(dir.path(), &["q1"]);
    let out = dir.path().join("out.jsonl");
    let stale = ReplayRow {
        id: "q0".into(),
        split_sha256: "0".repeat(64),
        route: "easy".into(),
        source: "kcc".into(),
        passages: Vec::new(),
        calls: Vec::new(),
    };
    write_jsonl(&out, &[stale]).unwrap();
    let (ctx, calls) = ctx_with_counter();
    let e = replay(&ctx, None, &split, &out, &[], opts())
        .await
        .unwrap_err();
    assert!(e.to_string().contains("new --out"), "{e}");
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn failing_calls_are_counted_not_written_and_the_run_stops() {
    let dir = tempfile::tempdir().unwrap();
    let split = frozen_split(dir.path(), &["q1", "q2", "q3", "q4", "q5"]);
    let out = dir.path().join("out.jsonl");
    let (mut ctx, _) = ctx_with_counter();
    ctx.backend = Backend::with_mock(MockClient::from_fn(|_| {
        Err(kisanroute_llm::LlmError::RateLimited {
            model: "m".into(),
            attempts: 4,
            retry_after: Some(Duration::from_secs(3600)),
        })
    }));
    let s = replay(&ctx, None, &split, &out, &[], opts()).await.unwrap();
    assert_eq!(s.failed, MAX_FAILURES_IN_A_ROW as usize);
    assert_eq!(s.written, 0);
    assert!(s.stopped_early);
    assert!(!out.exists() || std::fs::read_to_string(&out).unwrap().is_empty());
}

#[tokio::test]
async fn rate_limited_question_is_provider_failure_and_resume_retries_it() {
    let dir = tempfile::tempdir().unwrap();
    let split = frozen_split(dir.path(), &["q1"]);
    let out = dir.path().join("out.jsonl");
    let (mut ctx, _) = ctx_with_counter();
    let attempts = Arc::new(AtomicUsize::new(0));
    let scripted_attempts = Arc::clone(&attempts);
    ctx.backend = Backend::with_mock(MockClient::from_fn(move |_| {
        if scripted_attempts.fetch_add(1, Ordering::SeqCst) == 0 {
            Err(kisanroute_llm::LlmError::RateLimited {
                model: "m".into(),
                attempts: 4,
                retry_after: None,
            })
        } else {
            Ok(ChatResponse {
                content: "Answer: A".into(),
                tokens_in: 1,
                tokens_out: 1,
                tokens_reasoning: None,
                ms: 1.0,
                cached: false,
            })
        }
    }));

    let failed = replay(&ctx, None, &split, &out, &[], opts()).await.unwrap();
    assert_eq!(failed.provider_failures, 1);
    assert!(failed.provider_failure_ids.contains("q1"));
    assert_eq!(failed.written, 0);
    assert!(!out.exists());

    let retry = replay(&ctx, None, &split, &out, &[], opts()).await.unwrap();
    assert_eq!(retry.provider_failures, 0);
    assert_eq!(retry.written, 1);
    assert_eq!(attempts.load(Ordering::SeqCst), 4);
    assert_eq!(
        kisanroute_core::data::read_jsonl::<ReplayRow>(&out)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn token_wait_worked_example() {
    assert_eq!(token_wait(1_600, 8_000), Duration::from_secs(12));
    assert_eq!(token_wait(0, 8_000), Duration::ZERO);
    assert_eq!(token_wait(100, 0), Duration::ZERO);
}

#[test]
fn mcq_prompt_carries_options_and_kcc_prompt_does_not() {
    let q = prompt_question(&row("q1", true));
    assert!(
        q.contains("A) a") && q.contains("D) d") && q.contains("Answer: X"),
        "{q}"
    );
    assert_eq!(
        prompt_question(&row("q2", false)),
        "question q2 about wheat sowing"
    );
}

#[tokio::test]
async fn extra_tier_is_recorded_after_verify_with_its_own_role() {
    let dir = tempfile::tempdir().unwrap();
    let split = frozen_split(dir.path(), &["q1"]);
    let out = dir.path().join("out.jsonl");
    let (ctx, calls) = ctx_with_counter();
    let s = replay(&ctx, None, &split, &out, &["DS".to_string()], opts())
        .await
        .unwrap();
    assert_eq!(s.written, 1);
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    let rows: Vec<ReplayRow> = kisanroute_core::data::read_jsonl(&out).unwrap();
    let roles: Vec<&str> = rows[0].calls.iter().map(|c| c.role.as_str()).collect();
    assert_eq!(roles, vec!["answer_t1", "answer_t3", "verify", "answer_ds"]);
    assert_eq!(rows[0].calls[3].tier, "DS");
}

#[tokio::test]
async fn unknown_extra_tier_is_refused_before_any_call() {
    let dir = tempfile::tempdir().unwrap();
    let split = frozen_split(dir.path(), &["q1"]);
    let (ctx, calls) = ctx_with_counter();
    let e = replay(
        &ctx,
        None,
        &split,
        &dir.path().join("o.jsonl"),
        &["T9".to_string()],
        opts(),
    )
    .await
    .unwrap_err();
    assert!(e.to_string().contains("second_opinion.T9"), "{e}");
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[test]
fn second_opinion_tier_is_not_on_the_escalation_ladder() {
    let (ctx, _) = ctx_with_counter();
    let ladder = kisanroute_core::plan::escalation_ladder(&ctx.settings);
    assert_eq!(ladder, vec!["T1".to_string(), "T3".to_string()]);
    assert!(ctx.settings.any_tier("DS").is_some());
    assert!(
        ctx.settings
            .tier_for_model("deepseek/deepseek-v4.1-flash")
            .is_some()
    );
}

#[tokio::test]
async fn fill_adds_only_the_extra_answer_and_keeps_the_other_calls() {
    let dir = tempfile::tempdir().unwrap();
    let split = frozen_split(dir.path(), &["q1", "q2"]);
    let out = dir.path().join("out.jsonl");
    let (ctx, calls) = ctx_with_counter();
    replay(&ctx, None, &split, &out, &[], opts()).await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 6);
    let before: Vec<ReplayRow> = kisanroute_core::data::read_jsonl(&out).unwrap();

    let extra = vec!["DS".to_string()];
    let s = fill_extra(&ctx, None, &split, &out, &extra, opts())
        .await
        .unwrap();
    assert_eq!((s.written, s.skipped, s.failed), (2, 0, 0));
    // Two extra calls, nothing else.
    assert_eq!(calls.load(Ordering::SeqCst), 8);
    let after: Vec<ReplayRow> = kisanroute_core::data::read_jsonl(&out).unwrap();
    for (b, a) in before.iter().zip(&after) {
        assert_eq!(a.calls[..3], b.calls[..]);
        let roles: Vec<&str> = a.calls.iter().map(|c| c.role.as_str()).collect();
        assert_eq!(roles, vec!["answer_t1", "answer_t3", "verify", "answer_ds"]);
    }

    // A second fill has nothing left to do and makes no call.
    let again = fill_extra(&ctx, None, &split, &out, &extra, opts())
        .await
        .unwrap();
    assert_eq!((again.written, again.skipped), (0, 2));
    assert_eq!(calls.load(Ordering::SeqCst), 8);
}

#[tokio::test]
async fn fill_refuses_an_empty_replay_and_an_unknown_tier() {
    let dir = tempfile::tempdir().unwrap();
    let split = frozen_split(dir.path(), &["q1"]);
    let out = dir.path().join("missing.jsonl");
    let (ctx, calls) = ctx_with_counter();
    let e = fill_extra(&ctx, None, &split, &out, &["DS".to_string()], opts())
        .await
        .unwrap_err();
    assert!(e.to_string().contains("no rows to fill"), "{e}");
    let e = fill_extra(&ctx, None, &split, &out, &["T3".to_string()], opts())
        .await
        .unwrap_err();
    assert!(e.to_string().contains("second_opinion.T3"), "{e}");
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}
