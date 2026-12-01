use pretty_assertions::assert_eq;

use super::*;
use crate::mock::MockClient;
use crate::types::Message;

fn named(name: &'static str) -> MockClient {
    MockClient::new(move |r| ChatResponse {
        content: format!("{name}:{}", r.model),
        tokens_in: 1,
        tokens_out: 1,
        ms: 0.0,
        tokens_reasoning: None,
        cached: false,
    })
}

fn req(model: &str) -> ChatRequest {
    ChatRequest::new(model, vec![Message::user("q")], 8, 0.0)
}

fn mixed() -> ProviderRouter<MockClient, MockClient> {
    ProviderRouter::new(
        [
            ("g-small", "groq"),
            ("gem-flash", "gemini"),
            ("g-big", "groq"),
        ],
        Some(named("groq")),
        Some(named("gemini")),
    )
    .unwrap()
}

#[test]
fn provider_names_parse_exactly() {
    assert_eq!("groq".parse::<Provider>().unwrap(), Provider::Groq);
    assert_eq!(" gemini ".parse::<Provider>().unwrap(), Provider::Gemini);
    for bad in ["", "Groq", "openai", "gemini-pro"] {
        assert!(
            matches!(bad.parse::<Provider>(), Err(LlmError::InvalidConfig(_))),
            "{bad}"
        );
    }
    assert_eq!(Provider::Gemini.to_string(), "gemini");
}

#[tokio::test]
async fn each_model_goes_to_its_provider() {
    let r = mixed();
    assert_eq!(
        r.chat(&req("g-small")).await.unwrap().content,
        "groq:g-small"
    );
    assert_eq!(
        r.chat(&req("gem-flash")).await.unwrap().content,
        "gemini:gem-flash"
    );
    assert_eq!(r.chat(&req("g-big")).await.unwrap().content, "groq:g-big");
    assert_eq!(r.provider_for("gem-flash"), Some(Provider::Gemini));
}

#[tokio::test]
async fn unmapped_model_is_a_config_error() {
    let e = mixed().chat(&req("nope")).await.unwrap_err();
    match e {
        LlmError::InvalidConfig(m) => assert!(m.contains("nope"), "{m}"),
        other => panic!("expected InvalidConfig, got {other:?}"),
    }
}

#[test]
fn unknown_provider_fails_at_build_time() {
    let e = ProviderRouter::new([("m", "ollama")], Some(named("g")), Some(named("m"))).unwrap_err();
    match e {
        LlmError::InvalidConfig(m) => assert!(m.contains("ollama"), "{m}"),
        other => panic!("expected InvalidConfig, got {other:?}"),
    }
}

#[test]
fn provider_without_client_fails_at_build_time() {
    let e =
        ProviderRouter::<MockClient, MockClient>::new([("m", "gemini")], Some(named("g")), None)
            .unwrap_err();
    match e {
        LlmError::InvalidConfig(m) => assert!(m.contains("gemini"), "{m}"),
        other => panic!("expected InvalidConfig, got {other:?}"),
    }
    // A Gemini client that no tier uses is fine to leave out.
    assert!(
        ProviderRouter::<MockClient, MockClient>::new([("m", "groq")], Some(named("g")), None)
            .is_ok()
    );
}

#[test]
fn same_model_on_two_providers_is_rejected_but_repeats_are_fine() {
    let e = ProviderRouter::new(
        [("m", "groq"), ("m", "gemini")],
        Some(named("g")),
        Some(named("x")),
    )
    .unwrap_err();
    assert!(matches!(e, LlmError::InvalidConfig(_)));
    assert!(
        ProviderRouter::new(
            [("m", "groq"), ("m", "groq")],
            Some(named("g")),
            Some(named("x"))
        )
        .is_ok()
    );
}

#[test]
fn empty_routes_build_an_empty_router() {
    let r =
        ProviderRouter::<MockClient, MockClient>::new(Vec::<(String, String)>::new(), None, None)
            .unwrap();
    assert_eq!(r.provider_for("m"), None);
    assert!(r.groq().is_none() && r.gemini().is_none());
}

#[test]
fn deepseek_parses_and_prints() {
    assert_eq!("deepseek".parse::<Provider>().unwrap(), Provider::DeepSeek);
    assert_eq!(Provider::DeepSeek.to_string(), "deepseek");
    assert!("DeepSeek".parse::<Provider>().is_err());
}

#[tokio::test]
async fn deepseek_model_goes_to_the_deepseek_client() {
    let r = ProviderRouter::with_clients(
        [("g-small", "groq"), ("ds-pro", "deepseek")],
        Some(named("groq")),
        None::<MockClient>,
        Some(named("deepseek")),
    )
    .unwrap();
    assert_eq!(
        r.chat(&req("ds-pro")).await.unwrap().content,
        "deepseek:ds-pro"
    );
    assert_eq!(
        r.chat(&req("g-small")).await.unwrap().content,
        "groq:g-small"
    );
    assert_eq!(r.provider_for("ds-pro"), Some(Provider::DeepSeek));
    assert!(r.deepseek().is_some());
}

#[test]
fn deepseek_tier_without_a_deepseek_client_fails_at_build_time() {
    // `new` has no DeepSeek client, so a deepseek tier must be refused.
    let e = ProviderRouter::<MockClient, MockClient>::new(
        [("ds-pro", "deepseek")],
        Some(named("g")),
        None,
    )
    .unwrap_err();
    match e {
        LlmError::InvalidConfig(m) => assert!(m.contains("deepseek"), "{m}"),
        other => panic!("expected InvalidConfig, got {other:?}"),
    }
}
