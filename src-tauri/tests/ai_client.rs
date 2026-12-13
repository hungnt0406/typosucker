use serde_json::{json, Value};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use typosucker_lib::ai_client::{check, test_connection, AiConfig, Part, IDLE_TIMEOUT, TOTAL_TIMEOUT};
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
        idle_timeout: Duration::from_secs(5),
        total_timeout: Duration::from_secs(10),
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

/// `valid_answer()` with the keys in the schema's order (`json!` sorts them),
/// as a model writes them.
fn ordered_answer() -> String {
    r#"{"detected_language": "English",
        "mistakes": [{"start": 4, "end": 6, "wrong": "go", "fix": "went", "category": "verb tense",
                      "explanations": {"English": "past"}}],
        "corrected": "She went to school",
        "styles": {"casual": "c", "elegant": "e", "fun": "f", "professional": "p"},
        "suggestions": [{"title": "t", "example": "x", "explanations": {"English": "why"}}]}"#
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
    check(&cfg(&server.uri(), None), TEXT, CancellationToken::new(), &|_| {}).await
}

async fn bodies(server: &MockServer) -> Vec<Value> {
    server.received_requests().await.unwrap().iter().map(|r| r.body_json().unwrap()).collect()
}

#[test]
fn default_timeouts_are_20_idle_and_90_total() {
    assert_eq!(IDLE_TIMEOUT, Duration::from_secs(20));
    assert_eq!(TOTAL_TIMEOUT, Duration::from_secs(90));
}

#[tokio::test]
async fn posts_to_chat_completions_with_or_without_trailing_slash() {
    let s = server_with(completion(&valid_answer())).await;
    for base in [s.uri(), format!("{}/", s.uri())] {
        check(&cfg(&base, Some("k")), TEXT, CancellationToken::new(), &|_| {}).await.unwrap();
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
    check(&cfg(&s.uri(), Some("k")), TEXT, CancellationToken::new(), &|_| {}).await.unwrap();
    check(&cfg(&s.uri(), None), TEXT, CancellationToken::new(), &|_| {}).await.unwrap();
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
    let r = check(&cfg(&base, None), TEXT, CancellationToken::new(), &|_| {}).await;
    assert_eq!(r, Err(AppError::Unreachable { url: base }));
}

#[tokio::test]
async fn slow_server_times_out() {
    let s = server_with(completion(&valid_answer()).set_delay(Duration::from_secs(2))).await;
    let mut c = cfg(&s.uri(), None);
    c.total_timeout = Duration::from_millis(200);
    assert_eq!(check(&c, TEXT, CancellationToken::new(), &|_| {}).await, Err(AppError::Timeout { idle: false }));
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
    assert_eq!(check(&cfg(&s.uri(), None), TEXT, token, &|_| {}).await, Err(AppError::Cancelled));
}

#[tokio::test]
async fn test_connection_sends_one_tiny_request() {
    let s = server_with(completion("ok")).await;
    test_connection(&cfg(&s.uri(), Some("k"))).await.unwrap();
    let b = bodies(&s).await;
    assert_eq!(b.len(), 1);
    assert!(b[0]["max_tokens"].as_u64().unwrap() <= 5);
    assert_eq!(b[0]["model"], "test-model");
    assert!(b[0].get("stream").is_none(), "test connection is not streamed");
}

#[tokio::test]
async fn test_connection_reports_unauthorized() {
    let s = server_with(ResponseTemplate::new(401)).await;
    assert_eq!(test_connection(&cfg(&s.uri(), None)).await, Err(AppError::Unauthorized));
}

fn sse(pieces: &[&str]) -> ResponseTemplate {
    let mut body = String::new();
    for p in pieces {
        body += &format!("data: {}\n\n", json!({"choices": [{"delta": {"content": p}}]}));
    }
    body += "data: [DONE]\n\n";
    // `set_body_string` would replace the content type with text/plain.
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

fn halves(s: &str) -> Vec<&str> {
    let m = s.len() / 2;
    let m = (0..=m).rev().find(|i| s.is_char_boundary(*i)).unwrap();
    vec![&s[..m], &s[m..]]
}

#[tokio::test]
async fn streamed_answer_sends_parts_then_returns_the_parsed_result() {
    let a = ordered_answer();
    let s = server_with(sse(&halves(&a))).await;
    let parts = std::sync::Mutex::new(vec![]);
    let r = check(&cfg(&s.uri(), None), TEXT, CancellationToken::new(), &|p| parts.lock().unwrap().push(p)).await.unwrap();
    assert_eq!(r.corrected, "She went to school");
    let kinds: Vec<_> = parts.lock().unwrap().iter().map(|p| serde_json::to_value(p).unwrap()["kind"].clone()).collect();
    assert_eq!(kinds[0], "language");
    assert!(kinds.contains(&json!("mistake")) && kinds.contains(&json!("suggestion")));
    assert_eq!(bodies(&s).await[0]["stream"], true);
}

#[tokio::test]
async fn plain_json_answer_still_works_without_parts() {
    let s = server_with(completion(&valid_answer())).await;
    let n = std::sync::atomic::AtomicUsize::new(0);
    let r = check(&cfg(&s.uri(), None), TEXT, CancellationToken::new(), &|_| {
        n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    })
    .await;
    assert!(r.is_ok());
    assert_eq!(n.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn unreadable_stream_sends_reset_and_retries_once() {
    let s = MockServer::start().await;
    Mock::given(method("POST")).respond_with(sse(&["{\"detected_language\": \"English\", oops"])).up_to_n_times(1).mount(&s).await;
    Mock::given(method("POST")).respond_with(sse(&[&valid_answer()])).mount(&s).await;
    let parts = std::sync::Mutex::new(vec![]);
    let r = check(&cfg(&s.uri(), None), TEXT, CancellationToken::new(), &|p| parts.lock().unwrap().push(p)).await;
    assert!(r.is_ok());
    let p = parts.lock().unwrap();
    let reset_at = p.iter().position(|x| *x == Part::Reset).expect("reset sent");
    assert!(p[..reset_at].iter().any(|x| matches!(x, Part::Language { .. })));
    assert_eq!(s.received_requests().await.unwrap().len(), 2);
    let b = bodies(&s).await;
    assert_eq!(b[1]["messages"].as_array().unwrap().last().unwrap()["role"], "user");
}

#[tokio::test]
async fn idle_stream_times_out_with_the_idle_message() {
    let s = server_with(sse(&[&valid_answer()]).set_delay(Duration::from_secs(2))).await;
    let mut c = cfg(&s.uri(), None);
    c.idle_timeout = Duration::from_millis(200);
    let e = check(&c, TEXT, CancellationToken::new(), &|_| {}).await.unwrap_err();
    assert_eq!(e, AppError::Timeout { idle: true });
    assert_eq!(e.to_string(), "No answer for 20 seconds");
}

#[tokio::test]
async fn total_limit_times_out_with_the_total_message() {
    let s = server_with(sse(&[&valid_answer()]).set_delay(Duration::from_secs(2))).await;
    let mut c = cfg(&s.uri(), None);
    c.total_timeout = Duration::from_millis(200);
    let e = check(&c, TEXT, CancellationToken::new(), &|_| {}).await.unwrap_err();
    assert_eq!(e, AppError::Timeout { idle: false });
    assert_eq!(e.to_string(), "No complete answer after 90 seconds");
}

/// Reads one HTTP request (headers and body) from `sock`.
fn read_request(sock: &mut std::net::TcpStream) {
    use std::io::Read;
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = sock.read(&mut buf).unwrap();
        got.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&got).to_string();
        if let Some(end) = text.find("\r\n\r\n") {
            let len = text[..end].to_lowercase().split("content-length:").nth(1)
                .and_then(|r| r.lines().next()).and_then(|l| l.trim().parse::<usize>().ok()).unwrap_or(0);
            if got.len() >= end + 4 + len { break; }
        }
    }
}

/// A server that answers `status` with `body` in 30-byte chunks, `gap` apart.
/// With `stall`, it stops after the first chunk and holds the connection open.
fn progressive_server(status: u16, content_type: &str, body: &str, gap: Duration, stall: bool) -> String {
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (content_type, body) = (content_type.to_string(), body.as_bytes().to_vec());
    std::thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        read_request(&mut sock);
        write!(sock, "HTTP/1.1 {status} X\r\ncontent-type: {content_type}\r\ntransfer-encoding: chunked\r\n\r\n").unwrap();
        for (i, piece) in body.chunks(30).enumerate() {
            if i > 0 {
                if stall { std::thread::sleep(Duration::from_secs(3)); return; }
                std::thread::sleep(gap);
            }
            write!(sock, "{:x}\r\n", piece.len()).unwrap();
            sock.write_all(piece).unwrap();
            write!(sock, "\r\n").unwrap();
            sock.flush().unwrap();
        }
        write!(sock, "0\r\n\r\n").unwrap();
    });
    base
}

fn idle_cfg(base: &str, idle_ms: u64) -> AiConfig {
    AiConfig { idle_timeout: Duration::from_millis(idle_ms), total_timeout: Duration::from_secs(5), ..cfg(base, None) }
}

// The whole body takes far longer than the idle limit, but bytes keep arriving.
// The gap is 100 ms against a 600 ms limit: a sleep that overshoots on a busy machine must not look idle.
#[tokio::test]
async fn a_slow_but_steady_json_body_is_not_an_idle_timeout() {
    let body = json!({"choices": [{"message": {"content": valid_answer()}}]}).to_string();
    let base = progressive_server(200, "application/json", &body, Duration::from_millis(100), false);
    let r = check(&idle_cfg(&base, 600), TEXT, CancellationToken::new(), &|_| {}).await;
    assert_eq!(r.unwrap().corrected, "She went to school");
}

#[tokio::test]
async fn a_slow_but_steady_error_body_is_still_mapped() {
    let message = format!("overloaded: {}", "x".repeat(300));
    let body = json!({"error": {"message": message}}).to_string();
    let base = progressive_server(500, "application/json", &body, Duration::from_millis(100), false);
    let r = check(&idle_cfg(&base, 600), TEXT, CancellationToken::new(), &|_| {}).await;
    assert_eq!(r, Err(AppError::Server { status: 500, message }));
}

#[tokio::test]
async fn a_stalled_json_body_is_an_idle_timeout() {
    let body = json!({"choices": [{"message": {"content": valid_answer()}}]}).to_string();
    let base = progressive_server(200, "application/json", &body, Duration::ZERO, true);
    let r = check(&idle_cfg(&base, 200), TEXT, CancellationToken::new(), &|_| {}).await;
    assert_eq!(r, Err(AppError::Timeout { idle: true }));
}

#[tokio::test]
async fn a_stalled_error_body_is_an_idle_timeout() {
    let body = json!({"error": {"message": "x".repeat(100)}}).to_string();
    let base = progressive_server(500, "application/json", &body, Duration::ZERO, true);
    let r = check(&idle_cfg(&base, 200), TEXT, CancellationToken::new(), &|_| {}).await;
    assert_eq!(r, Err(AppError::Timeout { idle: true }));
}

/// A server that starts an event stream with `pieces`, then drops the connection
/// without ending the chunked body.
fn dropping_server(pieces: &[&str]) -> (String, std::thread::JoinHandle<()>) {
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let mut sse_body = String::new();
    for p in pieces {
        sse_body += &format!("data: {}\n\n", json!({"choices": [{"delta": {"content": p}}]}));
    }
    let h = std::thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        read_request(&mut sock);
        write!(sock, "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\r\n{:x}\r\n{}\r\n", sse_body.len(), sse_body).unwrap();
        sock.flush().unwrap();
        // dropped here: no terminating 0-length chunk
    });
    (base, h)
}

#[tokio::test]
async fn a_dropped_stream_with_an_unreadable_answer_is_unreachable_without_retry() {
    let (base, h) = dropping_server(&["{\"detected_language\": \"English\", \"mistakes\": ["]);
    let parts = std::sync::Mutex::new(vec![]);
    let r = check(&cfg(&base, None), TEXT, CancellationToken::new(), &|p| parts.lock().unwrap().push(p)).await;
    h.join().unwrap();
    assert_eq!(r, Err(AppError::Unreachable { url: base }));
    assert_eq!(parts.lock().unwrap().len(), 1, "the language part was sent, no reset");
}

#[tokio::test]
async fn a_dropped_stream_with_a_readable_answer_is_a_result() {
    let (base, h) = dropping_server(&[&valid_answer()]);
    let r = check(&cfg(&base, None), TEXT, CancellationToken::new(), &|_| {}).await;
    h.join().unwrap();
    assert_eq!(r.unwrap().corrected, "She went to school");
}
