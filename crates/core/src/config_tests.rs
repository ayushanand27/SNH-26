use std::collections::HashMap;
use std::path::PathBuf;

use pretty_assertions::assert_eq;
use secrecy::ExposeSecret;

use super::*;

/// The real `config.toml` at the repo root.
fn real_config() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.toml")
}

/// An environment with nothing in it.
fn empty_env(_: &str) -> Option<String> {
    None
}

/// The deployed `config.live.toml` loads, has the three-model Velona ladder and
/// turns label lookup on. Only this file reaches the container.
#[test]
fn live_config_has_the_three_tier_velona_ladder_and_label_lookup() {
    let dir = tempfile::tempdir().unwrap();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.live.toml");
    let s = load(&path, &dir.path().join("none.env"), &empty_env, false).unwrap();
    let names: Vec<&str> = s.tiers.keys().map(String::as_str).collect();
    assert_eq!(names, vec!["T1", "T2", "T3"]);
    assert_eq!(s.tiers["T1"].model, "deepseek/deepseek-v4.1-flash");
    assert_eq!(s.tiers["T2"].model, "google/gemini-3.8-flash");
    assert_eq!(s.tiers["T3"].model, "moonshotai/kimi-k3.1-pro");
    assert!(s.routing.label_lookup);
    assert!(s.routing.evidence_escalates_only);
    assert!((s.budget.max_inr_per_question - 4.00).abs() < 1e-12);
    assert!(!s.server.trust_proxy);
}

/// The custom-gateway template loads, keeps the three tiers and has no Velona host.
#[test]
fn custom_gateway_example_loads_with_placeholders() {
    let dir = tempfile::tempdir().unwrap();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.custom.example.toml");
    let s = load(&path, &dir.path().join("none.env"), &empty_env, false).unwrap();
    let names: Vec<&str> = s.tiers.keys().map(String::as_str).collect();
    assert_eq!(names, vec!["T1", "T2", "T3"]);
    for t in s.tiers.values() {
        assert_eq!(t.api_key_env.as_deref(), Some("LLM_API_KEY"));
        assert!(!t.base_url.as_deref().unwrap_or_default().contains("velona"));
    }
}

#[test]
fn real_config_loads_without_keys() {
    let dir = tempfile::tempdir().unwrap();
    let s = load(
        &real_config(),
        &dir.path().join("none.env"),
        &empty_env,
        false,
    )
    .unwrap();
    let names: Vec<&str> = s.tiers.keys().map(String::as_str).collect();
    assert_eq!(names, vec!["T1", "T3"]);
    assert_eq!(s.seed, 42);
    assert!(s.usd_to_inr > 0.0);
    assert_eq!(s.server.rate_limit_per_minute, 120);
    assert_eq!(s.server.rate_limit_burst, 60);
    assert_eq!(s.server.ask_rate_limit_per_minute, 12);
    assert_eq!(s.server.ask_rate_limit_burst, 8);
    assert!((s.budget.max_inr_per_day - 50.0).abs() < 1e-12);
    assert_eq!(s.server.api_timeout_seconds, 60);
    assert!(!s.server.trust_proxy);
    assert!(s.audit.enabled);
    assert_eq!(s.audit.path, PathBuf::from("results/audit.jsonl"));
    assert!(!s.audit.store_question_text);
}

#[test]
fn audit_defaults_off_and_rejects_unknown_fields() {
    let defaults = Audit::default();
    assert!(!defaults.enabled);
    assert_eq!(defaults.path, PathBuf::from("results/audit.jsonl"));
    assert!(!defaults.store_question_text);

    let base = std::fs::read_to_string(real_config()).unwrap();
    let without_audit = base.replace(
        "[audit]\nenabled = true\npath = \"results/audit.jsonl\"\nstore_question_text = false\n\n",
        "",
    );
    let settings = load_text(&without_audit).unwrap();
    assert!(!settings.audit.enabled);
    assert_eq!(settings.audit.path, PathBuf::from("results/audit.jsonl"));
    assert!(!settings.audit.store_question_text);

    let bad = base.replace(
        "store_question_text = false",
        "store_question_text = false\nunexpected = true",
    );
    let error = load_text(&bad).unwrap_err();
    assert!(matches!(error, ConfigError::Parse(_)), "{error}");
}

#[test]
fn prices_and_limits_positive() {
    let dir = tempfile::tempdir().unwrap();
    let s = load(
        &real_config(),
        &dir.path().join("none.env"),
        &empty_env,
        false,
    )
    .unwrap();
    for t in s.tiers.values() {
        assert!(t.price_in_per_1m_usd > 0.0 && t.price_out_per_1m_usd > 0.0);
        assert!(t.requests_per_min > 0 && t.requests_per_day > 0);
    }
}

#[test]
fn missing_keys_raise_clear_error() {
    let dir = tempfile::tempdir().unwrap();
    let err = load(
        &real_config(),
        &dir.path().join("none.env"),
        &empty_env,
        true,
    )
    .unwrap_err();
    let msg = err.to_string();
    for k in REQUIRED_KEYS {
        assert!(msg.contains(k), "{msg} should name {k}");
    }
}

#[test]
fn keys_read_from_env_file() {
    let dir = tempfile::tempdir().unwrap();
    let env_path = dir.path().join(".env");
    std::fs::write(&env_path, "GROQ_API_KEY=g\nGEMINI_API_KEY=m\n").unwrap();
    let s = load(&real_config(), &env_path, &empty_env, true).unwrap();
    assert_eq!(s.keys.groq.as_ref().unwrap().expose_secret(), "g");
    assert!(s.keys.hf.is_none());
}

#[test]
fn environment_variable_beats_env_file() {
    let dir = tempfile::tempdir().unwrap();
    let env_path = dir.path().join(".env");
    std::fs::write(&env_path, "GROQ_API_KEY=from_file\nGEMINI_API_KEY=m\n").unwrap();
    let vars = HashMap::from([("GROQ_API_KEY", "from_env")]);
    let env = |name: &str| vars.get(name).map(|v| (*v).to_string());
    let s = load(&real_config(), &env_path, &env, true).unwrap();
    assert_eq!(s.keys.groq.as_ref().unwrap().expose_secret(), "from_env");
}

#[test]
fn keys_never_printed() {
    let dir = tempfile::tempdir().unwrap();
    let env_path = dir.path().join(".env");
    std::fs::write(&env_path, "GROQ_API_KEY=secretg\nGEMINI_API_KEY=secretm\n").unwrap();
    let s = load(&real_config(), &env_path, &empty_env, true).unwrap();
    let shown = format!("{s:?}");
    assert!(!shown.contains("secretg"));
    assert!(!shown.contains("secretm"));
}

#[test]
fn missing_config_file_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let err = load(
        &dir.path().join("nope.toml"),
        &dir.path().join("none.env"),
        &empty_env,
        false,
    )
    .unwrap_err();
    assert!(matches!(err, ConfigError::NotFound(_)));
}

#[test]
fn misspelt_field_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let bad = std::fs::read_to_string(real_config())
        .unwrap()
        .replace("seed = 42", "sead = 42");
    let path = dir.path().join("bad.toml");
    std::fs::write(&path, bad).unwrap();
    let err = load(&path, &dir.path().join("none.env"), &empty_env, false).unwrap_err();
    assert!(matches!(err, ConfigError::Parse(_)), "{err}");
}

#[test]
fn zero_price_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let bad = std::fs::read_to_string(real_config()).unwrap().replacen(
        "price_in_per_1m_usd = 0.075",
        "price_in_per_1m_usd = 0.0",
        1,
    );
    let path = dir.path().join("bad.toml");
    std::fs::write(&path, bad).unwrap();
    let err = load(&path, &dir.path().join("none.env"), &empty_env, false).unwrap_err();
    assert!(matches!(err, ConfigError::Invalid(_)), "{err}");
}

#[test]
fn real_config_has_a_positive_question_budget() {
    let dir = tempfile::tempdir().unwrap();
    let s = load(
        &real_config(),
        &dir.path().join("none.env"),
        &empty_env,
        false,
    )
    .unwrap();
    assert!(s.budget.max_inr_per_question > 0.0);
}

#[test]
fn zero_server_limits_and_timeout_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let original = std::fs::read_to_string(real_config()).unwrap();
    for (field, invalid) in [
        ("rate_limit_per_minute = 120", "rate_limit_per_minute = 0"),
        ("rate_limit_burst = 60", "rate_limit_burst = 0"),
        ("api_timeout_seconds = 60", "api_timeout_seconds = 0"),
        (
            "ask_rate_limit_per_minute = 12",
            "ask_rate_limit_per_minute = 0",
        ),
        ("ask_rate_limit_burst = 8", "ask_rate_limit_burst = 0"),
        ("max_inr_per_day = 50.0", "max_inr_per_day = 0.0"),
    ] {
        let config = original.replacen(field, invalid, 1);
        let path = dir.path().join("invalid.toml");
        std::fs::write(&path, config).unwrap();
        let error = load(&path, &dir.path().join("none.env"), &empty_env, false).unwrap_err();
        assert!(
            matches!(error, ConfigError::Invalid(_)),
            "{invalid}: {error}"
        );
    }
}

/// The real config with the budget line replaced by `line`.
fn load_with_budget_line(line: &str) -> Result<Settings, ConfigError> {
    let dir = tempfile::tempdir().unwrap();
    let text = std::fs::read_to_string(real_config()).unwrap();
    let start = text.find("max_inr_per_question").unwrap();
    let end = start + text[start..].find('\n').unwrap();
    let bad = format!("{}{line}{}", &text[..start], &text[end..]);
    let path = dir.path().join("bad.toml");
    std::fs::write(&path, bad).unwrap();
    load(&path, &dir.path().join("none.env"), &empty_env, false)
}

#[test]
fn zero_negative_nan_or_infinite_budget_is_rejected() {
    for line in [
        "max_inr_per_question = 0.0",
        "max_inr_per_question = -0.5",
        "max_inr_per_question = nan",
        "max_inr_per_question = inf",
    ] {
        let err = load_with_budget_line(line).unwrap_err();
        assert!(matches!(err, ConfigError::Invalid(_)), "{line}: {err}");
    }
}

#[test]
fn missing_budget_fails_to_load() {
    // Fail closed: no budget means no run, never an unlimited one.
    let dir = tempfile::tempdir().unwrap();
    let text = std::fs::read_to_string(real_config()).unwrap();
    let start = text.find("[budget]").unwrap();
    let end = start + text[start..].find("\n\n").unwrap_or(text.len() - start);
    let bad = format!("{}{}", &text[..start], &text[end..]);
    let path = dir.path().join("bad.toml");
    std::fs::write(&path, bad).unwrap();
    let err = load(&path, &dir.path().join("none.env"), &empty_env, false).unwrap_err();
    assert!(matches!(err, ConfigError::Parse(_)), "{err}");
}

#[test]
fn deepseek_key_is_read_and_never_printed() {
    let dir = tempfile::tempdir().unwrap();
    let env_path = dir.path().join(".env");
    std::fs::write(
        &env_path,
        "GROQ_API_KEY=g\nGEMINI_API_KEY=m\nDEEPSEEK_API_KEY=sk-dsecret\n",
    )
    .unwrap();
    let s = load(&real_config(), &env_path, &empty_env, true).unwrap();
    assert_eq!(
        s.keys.deepseek.as_ref().unwrap().expose_secret(),
        "sk-dsecret"
    );
    assert!(!format!("{s:?}").contains("sk-dsecret"));
    assert!(ALL_KEYS.contains(&"DEEPSEEK_API_KEY"));
    // Optional: the program runs on Groq alone.
    assert!(!REQUIRED_KEYS.contains(&"DEEPSEEK_API_KEY"));
}

fn tier_toml(extra: &str) -> String {
    format!(
        "provider = \"deepseek\"\nmodel = \"deepseek/deepseek-v4-pro\"\n\
         price_in_per_1m_usd = 1.0\nprice_out_per_1m_usd = 2.0\n\
         requests_per_min = 30\ntokens_per_min = 8000\nrequests_per_day = 1000\n{extra}"
    )
}

#[test]
fn tier_base_url_is_optional() {
    let t: Tier = toml::from_str(&tier_toml("")).unwrap();
    assert_eq!(t.base_url, None);
    let t: Tier = toml::from_str(&tier_toml("base_url = \"https://velona.in/v1\"\n")).unwrap();
    assert_eq!(t.base_url.as_deref(), Some("https://velona.in/v1"));
}

#[test]
fn real_config_tiers_use_the_providers_own_url() {
    let dir = tempfile::tempdir().unwrap();
    let s = load(
        &real_config(),
        &dir.path().join("none.env"),
        &empty_env,
        false,
    )
    .unwrap();
    assert!(s.tiers.values().all(|t| t.base_url.is_none()));
}

#[test]
fn tier_base_url_must_be_http() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = load(
        &real_config(),
        &dir.path().join("none.env"),
        &empty_env,
        false,
    )
    .unwrap();
    s.tiers.get_mut("T3").unwrap().base_url = Some("velona.in/v1".into());
    let err = s.validate().unwrap_err().to_string();
    assert!(err.contains("T3") && err.contains("base_url"), "{err}");
    s.tiers.get_mut("T3").unwrap().base_url = Some("https://velona.in/v1".into());
    assert!(s.validate().is_ok());
}

fn three_tier_config() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.three_tier.toml")
}

fn load_text(text: &str) -> Result<Settings, ConfigError> {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("c.toml");
    std::fs::write(&p, text).unwrap();
    load(&p, &PathBuf::from("/nonexistent.env"), &empty_env, false)
}

#[test]
fn three_tier_config_loads_and_reads_named_keys() {
    let env = |k: &str| match k {
        "MISTRAL_API_KEY" => Some("m-key".to_string()),
        "GEMINI_API_KEY" => Some("g-key".to_string()),
        _ => None,
    };
    let s = load(
        &three_tier_config(),
        &PathBuf::from("/nonexistent.env"),
        &env,
        false,
    )
    .unwrap();
    assert!(s.routing.three_tier && s.media.voice && s.media.image);
    assert_eq!(s.routing.verifier, "GEMINI");
    assert!(s.keys.by_env.contains_key("MISTRAL_API_KEY"));
    assert!(s.keys.by_env.contains_key("GEMINI_API_KEY"));
    assert!(!format!("{:?}", s.keys).contains("m-key"));
    assert!(s.tier_for_model("gemini-3.5-flash-lite").is_some());
}

#[test]
fn openai_tier_needs_base_url_and_key_name() {
    let base = std::fs::read_to_string(real_config()).unwrap();
    let text = format!(
        "{base}\n[tiers.T2]\nprovider = \"openai\"\nmodel = \"m\"\nprice_in_per_1m_usd = 1.0\nprice_out_per_1m_usd = 1.0\nrequests_per_min = 1\ntokens_per_min = 1\nrequests_per_day = 1\n"
    );
    let err = load_text(&text).unwrap_err();
    assert!(
        err.to_string().contains("base_url and api_key_env"),
        "{err}"
    );
}

#[test]
fn three_tier_without_t2_is_rejected() {
    let base = std::fs::read_to_string(real_config()).unwrap();
    let err = load_text(&format!("{base}\n[routing]\nthree_tier = true\n")).unwrap_err();
    assert!(err.to_string().contains("T2"), "{err}");
}

#[test]
fn image_without_vision_table_is_rejected() {
    let base = std::fs::read_to_string(real_config()).unwrap();
    let start = base.find("\n[vision]\n").unwrap();
    let no_vision = &base[..start];
    let err = load_text(no_vision).unwrap_err();
    assert!(err.to_string().contains("[vision]"), "{err}");
}

#[test]
fn policy_defaults_to_shipped_and_parses_names() {
    let s = load(
        &real_config(),
        &PathBuf::from("/nonexistent.env"),
        &empty_env,
        false,
    )
    .unwrap();
    assert_eq!(s.policy.default, LivePolicy::Shipped);
    assert_eq!(s.policy.second_opinion, "DS");
    assert_eq!(
        "calibrated".parse::<LivePolicy>(),
        Ok(LivePolicy::Calibrated)
    );
    assert_eq!("routed".parse::<LivePolicy>(), Ok(LivePolicy::Shipped));
    assert!("fast".parse::<LivePolicy>().is_err());
    assert_eq!(LivePolicy::Calibrated.as_str(), "calibrated");
}

#[test]
fn calibrated_default_needs_its_second_opinion_table() {
    let base = std::fs::read_to_string(real_config()).unwrap();
    let text = base
        .replace(
            "[policy]\ndefault = \"shipped\"",
            "[policy]\ndefault = \"calibrated\"",
        )
        .replace("second_opinion = \"DS\"", "second_opinion = \"NOPE\"");
    assert_ne!(text, base, "config.toml must have a [policy] table");
    let err = load_text(&text).unwrap_err();
    assert!(err.to_string().contains("[second_opinion.NOPE]"), "{err}");
    let ok = base.replace(
        "[policy]\ndefault = \"shipped\"",
        "[policy]\ndefault = \"calibrated\"",
    );
    assert_eq!(
        load_text(&ok).unwrap().policy.default,
        LivePolicy::Calibrated
    );
}

#[test]
fn routelite_is_off_by_default_and_on_in_config_lite() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let at = |f: &str| {
        load(
            &root.join(f),
            std::path::Path::new("/nonexistent.env"),
            &|_| None,
            false,
        )
        .unwrap()
    };
    assert!(!at("config.toml").routing.lite);
    assert!(at("config.lite.toml").routing.lite);
}

#[test]
fn velona_lite_config_keeps_the_models_and_only_changes_the_host() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let at = |f: &str| {
        load(
            &root.join(f),
            std::path::Path::new("/nonexistent.env"),
            &|name| (name == "VELONA_API_KEY" || name == "GROQ_API_KEY").then(|| "k".to_string()),
            false,
        )
        .unwrap()
    };
    let groq = at("config.lite.toml");
    let velona = at("config.lite.velona.toml");
    assert!(velona.routing.lite);
    for tier in ["T1", "T3"] {
        assert_eq!(groq.tiers[tier].model, velona.tiers[tier].model);
        assert_eq!(velona.tiers[tier].provider, "openai");
        assert_eq!(
            velona.tiers[tier].base_url.as_deref(),
            Some("https://velona.in/v1")
        );
        assert!(velona.tiers[tier].send_openai_params);
        assert!(!groq.tiers[tier].send_openai_params);
    }
}

#[test]
fn thresholds_default_to_the_frozen_constants_and_bad_values_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.live.toml");
    let s = load(&path, &dir.path().join("none.env"), &empty_env, false).unwrap();
    assert_eq!(
        s.estimator.easy_below_points,
        crate::estimator::EASY_BELOW_POINTS
    );
    assert_eq!(
        s.estimator.high_risk_at_points,
        crate::estimator::HIGH_RISK_AT_POINTS
    );
    assert!((s.routing.confidence_threshold - 0.8).abs() < 1e-12);
    assert_eq!(s.routing.retrieve_k, crate::plan::RETRIEVE_K);
    let fresh = || load(&path, &dir.path().join("none.env"), &empty_env, false).unwrap();
    let mut bad = fresh();
    bad.estimator.easy_below_points = 200;
    assert!(bad.validate().is_err());
    let mut bad = fresh();
    bad.routing.confidence_threshold = 1.5;
    assert!(bad.validate().is_err());
    let mut bad = fresh();
    bad.routing.retrieve_k = 0;
    assert!(bad.validate().is_err());
}
