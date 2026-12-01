//! AI client: prompt, HTTP request, lenient parsing.

mod parse;
mod prompt;
mod stream;

pub use parse::parse_answer;
pub use prompt::build_messages;
pub use stream::{Part, PartFinder, SseDecoder, SseEvent};

use crate::types::{AppError, CheckResult};
use serde_json::{json, Value};
use std::future::Future;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// FR-008: no data for this long ends the request.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(20);
/// FR-008: one request may take this long in total.
pub const TOTAL_TIMEOUT: Duration = Duration::from_secs(90);

const RETRY_NOTE: &str = "Your last answer was not valid. Reply again with valid JSON only, \
in exactly the schema given in the system message.";

#[derive(Clone, Debug)]
pub struct AiConfig {
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    pub explanation_languages: Vec<String>,
    pub idle_timeout: Duration,
    pub total_timeout: Duration,
}

/// Checks `text`, streaming; `on_part` gets each part as it completes. An
/// unreadable answer is retried once (FR-007). Firing `cancel` aborts the
/// request, including the retry.
pub async fn check(
    cfg: &AiConfig,
    text: &str,
    cancel: CancellationToken,
    on_part: &(dyn Fn(Part) + Send + Sync),
) -> Result<CheckResult, AppError> {
    tokio::select! {
        _ = cancel.cancelled() => Err(AppError::Cancelled),
        r = check_with_retry(cfg, text, on_part) => r,
    }
}

async fn check_with_retry(
    cfg: &AiConfig,
    text: &str,
    on_part: &(dyn Fn(Part) + Send + Sync),
) -> Result<CheckResult, AppError> {
    let mut messages = build_messages(text, &cfg.explanation_languages);
    for attempt in 0..2 {
        let body = json!({"model": cfg.model, "temperature": 0.3, "stream": true, "messages": messages});
        let answer = tokio::time::timeout(cfg.total_timeout, attempt_once(cfg, text, &body, on_part))
            .await
            .unwrap_or(Err(AppError::Timeout { idle: false }));
        match answer {
            Err(AppError::BadAnswer) if attempt == 0 => {
                on_part(Part::Reset);
                messages.as_array_mut().expect("messages is an array")
                    .push(json!({"role": "user", "content": RETRY_NOTE}));
            }
            other => return other,
        }
    }
    unreachable!("the second attempt always returns")
}

/// One request: reads the stream (or a plain JSON body) and parses the answer.
async fn attempt_once(
    cfg: &AiConfig,
    text: &str,
    body: &Value,
    on_part: &(dyn Fn(Part) + Send + Sync),
) -> Result<CheckResult, AppError> {
    let mut resp = idle(cfg, request(cfg, body).send()).await?;
    let status = resp.status();
    if !status.is_success() {
        let err_body = read_body(cfg, &mut resp).await?;
        return Err(status_error(cfg, status.as_u16(), &err_body));
    }
    let is_stream = resp.headers().get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/event-stream"));
    if !is_stream {
        let whole = read_body(cfg, &mut resp).await?;
        return parse_answer(&content(&whole)?, text, &cfg.explanation_languages);
    }

    let mut decoder = SseDecoder::new();
    let mut finder = PartFinder::new(text);
    let mut dropped = None;
    'read: loop {
        match idle(cfg, resp.chunk()).await {
            Ok(Some(bytes)) => {
                for event in decoder.feed(&bytes) {
                    match event {
                        SseEvent::Content(piece) => finder.push(&piece).into_iter().for_each(on_part),
                        SseEvent::Done => break 'read,
                    }
                }
            }
            Ok(None) => break,
            Err(e @ AppError::Timeout { .. }) => return Err(e),
            // The connection dropped: parse what arrived (failure table of the spec).
            Err(e) => {
                dropped = Some(e);
                break;
            }
        }
    }
    match (parse_answer(finder.text(), text, &cfg.explanation_languages), dropped) {
        (Err(AppError::BadAnswer), Some(e)) => Err(e),
        (r, _) => r,
    }
}

/// The whole body, with the idle limit applied to each chunk, not to the
/// download (FR-008); the caller's total limit still bounds it.
async fn read_body(cfg: &AiConfig, resp: &mut reqwest::Response) -> Result<String, AppError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = idle(cfg, resp.chunk()).await? {
        bytes.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Sends one tiny request; `Ok` when the endpoint answers 2xx (FR-045).
pub async fn test_connection(cfg: &AiConfig) -> Result<(), AppError> {
    let body = json!({
        "model": cfg.model,
        "max_tokens": 5,
        "messages": [{"role": "user", "content": "Reply with OK."}],
    });
    let resp = request(cfg, &body).timeout(cfg.total_timeout).send().await.map_err(|e| transport_error(cfg, e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| transport_error(cfg, e))?;
    if status.is_success() {
        return Ok(());
    }
    Err(status_error(cfg, status.as_u16(), &text))
}

/// `choices[0].message.content` of a chat completion.
fn content(resp: &str) -> Result<String, AppError> {
    let v: Value = serde_json::from_str(resp).map_err(|_| AppError::BadAnswer)?;
    v["choices"][0]["message"]["content"].as_str().map(String::from).ok_or(AppError::BadAnswer)
}

/// A POST to `<base>/chat/completions`.
fn request(cfg: &AiConfig, body: &Value) -> reqwest::RequestBuilder {
    let url = format!("{}/chat/completions", cfg.base_url.trim_end_matches('/'));
    let req = reqwest::Client::new().post(url).json(body);
    match &cfg.api_key {
        Some(key) => req.bearer_auth(key),
        None => req,
    }
}

/// Waits for `f`, at most the idle limit (FR-008).
async fn idle<T>(cfg: &AiConfig, f: impl Future<Output = Result<T, reqwest::Error>>) -> Result<T, AppError> {
    match tokio::time::timeout(cfg.idle_timeout, f).await {
        Ok(r) => r.map_err(|e| transport_error(cfg, e)),
        Err(_) => Err(AppError::Timeout { idle: true }),
    }
}

fn status_error(cfg: &AiConfig, status: u16, body: &str) -> AppError {
    let message = error_message(body, status);
    match status {
        401 | 403 => AppError::Unauthorized,
        404 => AppError::NotFound { model: cfg.model.clone(), message },
        429 => AppError::RateLimited { status: 429, message },
        s => AppError::Server { status: s, message },
    }
}

fn transport_error(cfg: &AiConfig, e: reqwest::Error) -> AppError {
    if e.is_timeout() {
        AppError::Timeout { idle: false }
    } else {
        AppError::Unreachable { url: cfg.base_url.clone() }
    }
}

/// The server's error text: `error.message` of a JSON body, else the body.
fn error_message(body: &str, status: u16) -> String {
    let from_json = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(String::from));
    match from_json.unwrap_or_else(|| body.trim().to_string()) {
        m if m.is_empty() => format!("HTTP {status}"),
        m => m,
    }
}
