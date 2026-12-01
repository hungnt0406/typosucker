//! AI client: prompt, HTTP request, lenient parsing.

mod parse;
mod prompt;
mod stream;

pub use parse::parse_answer;
pub use prompt::build_messages;
pub use stream::{Part, PartFinder, SseDecoder, SseEvent};

use crate::types::{AppError, CheckResult};
use serde_json::{json, Value};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// FR-044.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(45);

const RETRY_NOTE: &str = "Your last answer was not valid. Reply again with valid JSON only, \
in exactly the schema given in the system message.";

#[derive(Clone, Debug)]
pub struct AiConfig {
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    pub explanation_languages: Vec<String>,
    pub timeout: Duration,
}

/// Checks `text`. An unreadable answer is retried once (FR-043). Firing
/// `cancel` aborts the request, including the retry.
pub async fn check(cfg: &AiConfig, text: &str, cancel: CancellationToken) -> Result<CheckResult, AppError> {
    tokio::select! {
        _ = cancel.cancelled() => Err(AppError::Cancelled),
        r = check_with_retry(cfg, text) => r,
    }
}

async fn check_with_retry(cfg: &AiConfig, text: &str) -> Result<CheckResult, AppError> {
    let mut messages = build_messages(text, &cfg.explanation_languages);
    for attempt in 0..2 {
        let body = json!({"model": cfg.model, "temperature": 0.3, "messages": messages});
        let answer = post(cfg, &body).await.and_then(|resp| content(&resp))
            .and_then(|raw| parse_answer(&raw, text, &cfg.explanation_languages));
        match answer {
            Err(AppError::BadAnswer) if attempt == 0 => {
                messages.as_array_mut().expect("messages is an array")
                    .push(json!({"role": "user", "content": RETRY_NOTE}));
            }
            other => return other,
        }
    }
    unreachable!("the second attempt always returns")
}

/// Sends one tiny request; `Ok` when the endpoint answers 2xx (FR-045).
pub async fn test_connection(cfg: &AiConfig) -> Result<(), AppError> {
    let body = json!({
        "model": cfg.model,
        "max_tokens": 5,
        "messages": [{"role": "user", "content": "Reply with OK."}],
    });
    post(cfg, &body).await.map(|_| ())
}

/// `choices[0].message.content` of a chat completion.
fn content(resp: &str) -> Result<String, AppError> {
    let v: Value = serde_json::from_str(resp).map_err(|_| AppError::BadAnswer)?;
    v["choices"][0]["message"]["content"].as_str().map(String::from).ok_or(AppError::BadAnswer)
}

/// POSTs to `<base>/chat/completions`; returns the body of a 2xx answer.
async fn post(cfg: &AiConfig, body: &Value) -> Result<String, AppError> {
    let url = format!("{}/chat/completions", cfg.base_url.trim_end_matches('/'));
    let mut req = reqwest::Client::new().post(url).timeout(cfg.timeout).json(body);
    if let Some(key) = &cfg.api_key {
        req = req.bearer_auth(key);
    }
    let resp = req.send().await.map_err(|e| transport_error(cfg, e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| transport_error(cfg, e))?;
    if status.is_success() {
        return Ok(text);
    }
    let message = error_message(&text, status.as_u16());
    Err(match status.as_u16() {
        401 | 403 => AppError::Unauthorized,
        404 => AppError::NotFound { model: cfg.model.clone(), message },
        429 => AppError::RateLimited { status: 429, message },
        s => AppError::Server { status: s, message },
    })
}

fn transport_error(cfg: &AiConfig, e: reqwest::Error) -> AppError {
    if e.is_timeout() {
        AppError::Timeout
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
