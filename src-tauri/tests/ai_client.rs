use serde_json::{json, Value};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use typosucker_lib::ai_client::{check, test_connection, AiConfig, REQUEST_TIMEOUT};
use typosucker_lib::types::AppError;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TEXT: &str = "She go to school";

fn cfg(base: &str, key: Option<&str>) -> AiConfig {
    AiConfig {
        base_url: base.to_string(),
        api_key: key.map(String::from),
        model: "test-model".into(),
        explanation_languages: vec!["English".into()],
        timeout: Duration::from_secs(5),
    }
}

fn valid_answer() -> String {
    json!({
        "detected_language": "English",
        "mistakes": [{"start": 4, "end": 6, "wrong": "go", "fix": "went",
                      "category": "verb tense", "explanations": {"English": "past"}}],
        "corrected": "She went to school",
        "styles": {"casual": "c", "elegant": "e", "fun": "f", "professional": "p"},
        "suggestions": [{"title": "t", "example": "x", "explanations": {"English": "why"}}]
    })
    .to_string()
}

fn completion(content: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({"choices": [{"message": {"content": content}}]}))
}

async fn server_with(resp: ResponseTemplate) -> MockServer {
    let s = MockServer::start().await;
    Mock::given(method("POST")).and(path("/chat/completions")).respond_with(resp).mount(&s).await;
    s
}

async fn run(server: &MockServer) -> Result<typosucker_lib::types::CheckResult, AppError> {
    check(&cfg(&server.uri(), None), TEXT, CancellationToken::new()).await
}

async fn bodies(server: &MockServer) -> Vec<Value> {
    server.received_requests().await.unwrap().iter().map(|r| r.body_json().unwrap()).collect()
}

#[test]
fn default_timeout_is_45_seconds() {
    assert_eq!(REQUEST_TIMEOUT, Duration::from_secs(45));
}

#[tokio::test]
async fn posts_to_chat_completions_with_or_without_trailing_slash() {
    let s = server_with(completion(&valid_answer())).await;
    for base in [s.uri(), format!("{}/", s.uri())] {
        check(&cfg(&base, Some("k")), TEXT, CancellationToken::new()).await.unwrap();
    }
    let reqs = s.received_requests().await.unwrap();
    assert_eq!(reqs.len(), 2);
    let body: Value = reqs[0].body_json().unwrap();
    assert_eq!(body["model"], "test-model");
    assert_eq!(body["temperature"], 0.3);
    assert_eq!(body["messages"][1]["content"], TEXT);
}

#[tokio::test]
async fn bearer_header_only_when_a_key_is_set() {
    let s = server_with(completion(&valid_answer())).await;
    check(&cfg(&s.uri(), Some("k")), TEXT, CancellationToken::new()).await.unwrap();
    check(&cfg(&s.uri(), None), TEXT, CancellationToken::new()).await.unwrap();
    let reqs = s.received_requests().await.unwrap();
    assert_eq!(reqs[0].headers.get("authorization").unwrap(), "Bearer k");
    assert!(reqs[1].headers.get("authorization").is_none());
}

#[tokio::test]
async fn valid_answer_is_returned() {
    let s = server_with(completion(&valid_answer())).await;
    let r = run(&s).await.unwrap();
    assert_eq!(r.corrected, "She went to school");
    assert!(r.mistakes[0].located);
}

#[tokio::test]
async fn one_invalid_answer_is_retried_with_a_note() {
    let s = MockServer::start().await;
    Mock::given(method("POST")).respond_with(completion("sorry, no JSON")).up_to_n_times(1).mount(&s).await;
    Mock::given(method("POST")).respond_with(completion(&valid_answer())).mount(&s).await;
    assert!(run(&s).await.is_ok());
    let b = bodies(&s).await;
    assert_eq!(b.len(), 2);
    let last = b[1]["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["role"], "user");
    assert!(last["content"].as_str().unwrap().contains("valid JSON"));
    assert_eq!(b[1]["messages"][1]["content"], TEXT);
}

#[tokio::test]
async fn two_invalid_answers_are_a_bad_answer() {
    let s = server_with(completion("nope")).await;
    assert_eq!(run(&s).await, Err(AppError::BadAnswer));
    assert_eq!(s.received_requests().await.unwrap().len(), 2);
}

/// The issue's trigger: a mistake with no `fix`/`category`.
fn answer_missing(field: &str) -> String {
    let mut v: Value = serde_json::from_str(&valid_answer()).unwrap();
    v["mistakes"][0].as_object_mut().unwrap().remove(field);
    v.to_string()
}

#[tokio::test]
async fn mistake_missing_fix_or_category_is_retried_then_bad_answer() {
    for field in ["fix", "category"] {
        let s = server_with(completion(&answer_missing(field))).await;
        assert_eq!(run(&s).await, Err(AppError::BadAnswer), "missing {field}");
        assert_eq!(s.received_requests().await.unwrap().len(), 2, "missing {field}");
    }
}

#[tokio::test]
async fn mistake_missing_fix_then_valid_answer_is_ok_after_one_retry() {
    let s = MockServer::start().await;
    Mock::given(method("POST")).respond_with(completion(&answer_missing("fix"))).up_to_n_times(1).mount(&s).await;
    Mock::given(method("POST")).respond_with(completion(&valid_answer())).mount(&s).await;
    let r = run(&s).await.unwrap();
    assert_eq!(r.mistakes[0].fix, "went");
    assert_eq!(s.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn http_errors_map_to_app_errors_without_retry() {
    let with_status = |code: u16, msg: &str| {
        ResponseTemplate::new(code).set_body_json(json!({"error": {"message": msg}}))
    };
    let cases = [
        (401, AppError::Unauthorized),
        (403, AppError::Unauthorized),
        (404, AppError::NotFound { model: "test-model".into(), message: "no such model".into() }),
        (429, AppError::RateLimited { status: 429, message: "no such model".into() }),
        (500, AppError::Server { status: 500, message: "no such model".into() }),
        (502, AppError::Server { status: 502, message: "no such model".into() }),
    ];
    for (code, want) in cases {
        let s = server_with(with_status(code, "no such model")).await;
        assert_eq!(run(&s).await, Err(want), "status {code}");
        assert_eq!(s.received_requests().await.unwrap().len(), 1, "status {code}");
    }
}

#[tokio::test]
async fn non_json_error_body_is_used_as_the_message() {
    let s = server_with(ResponseTemplate::new(502).set_body_string("upstream down")).await;
    assert_eq!(
        run(&s).await,
        Err(AppError::Server { status: 502, message: "upstream down".into() })
    );
}

#[tokio::test]
async fn connection_refused_is_unreachable() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let base = format!("http://127.0.0.1:{port}/v1");
    let r = check(&cfg(&base, None), TEXT, CancellationToken::new()).await;
    assert_eq!(r, Err(AppError::Unreachable { url: base }));
}

#[tokio::test]
async fn slow_server_times_out() {
    let s = server_with(completion(&valid_answer()).set_delay(Duration::from_secs(2))).await;
    let mut c = cfg(&s.uri(), None);
    c.timeout = Duration::from_millis(200);
    assert_eq!(check(&c, TEXT, CancellationToken::new()).await, Err(AppError::Timeout));
}

#[tokio::test]
async fn cancel_mid_request_is_cancelled() {
    let s = server_with(completion(&valid_answer()).set_delay(Duration::from_secs(5))).await;
    let token = CancellationToken::new();
    let t2 = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        t2.cancel();
    });
    assert_eq!(check(&cfg(&s.uri(), None), TEXT, token).await, Err(AppError::Cancelled));
}

#[tokio::test]
async fn test_connection_sends_one_tiny_request() {
    let s = server_with(completion("ok")).await;
    test_connection(&cfg(&s.uri(), Some("k"))).await.unwrap();
    let b = bodies(&s).await;
    assert_eq!(b.len(), 1);
    assert!(b[0]["max_tokens"].as_u64().unwrap() <= 5);
    assert_eq!(b[0]["model"], "test-model");
}

#[tokio::test]
async fn test_connection_reports_unauthorized() {
    let s = server_with(ResponseTemplate::new(401)).await;
    assert_eq!(test_connection(&cfg(&s.uri(), None)).await, Err(AppError::Unauthorized));
}
