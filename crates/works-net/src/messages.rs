//! The Claude Messages API, called directly over HTTPS: photos and a
//! fixed request go in, and one answer comes back, held to a schema.
//!
//! The model is given no tools. Its answer is text for the app to
//! check; nothing in it is ever carried out.

use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};
use works_core::Usage;
use works_keys::ApiKey;
use zeroize::Zeroizing;

use crate::http::{Host, Method, NetError, Request, Response, Transport};

/// The API version the requests are written for.
pub const API_VERSION: &str = "2026-10-21";
/// Lets another model answer when the first declines a request.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// The model used unless the owner picks another.
pub const DEFAULT_MODEL: &str = "claude-opus-5-6";
/// The models the owner can pick from.
pub const MODELS: [&str; 3] = ["claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5"];
/// The most photos one request carries.
pub const MAX_PHOTOS: usize = 8;
/// The most input tokens one photo can cost, whatever its size: the
/// API scales larger photos down to this.
pub const MAX_PHOTO_TOKENS: u64 = 4_784;
/// The most characters shown of anything the service says.
const MAX_MESSAGE_CHARS: usize = 300;
/// The most characters of an answer's text that are kept.
const MAX_TEXT_CHARS: usize = 100_000;

/// How hard the model should think.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effort {
    Low,
    Medium,
    High,
}

impl Effort {
    const fn code(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// One request: the app's fixed instructions, the photos, and what the
/// answer must look like.
#[derive(Clone, Debug, PartialEq)]
pub struct MessageRequest {
    pub model: String,
    /// The most tokens the answer may use, thinking included.
    pub max_tokens: u32,
    pub system: String,
    /// JPEGs, re-encoded from pixels so they carry no metadata.
    pub photos: Vec<Vec<u8>>,
    pub text: String,
    /// The JSON Schema the answer must follow.
    pub schema: Option<Value>,
    pub effort: Effort,
}

impl MessageRequest {
    /// The most this request can use, for the spending ceiling: every
    /// photo at its dearest, the words at a token for each byte, and the
    /// whole of the answer.
    pub fn most(&self) -> Usage {
        let schema = self.schema.as_ref().map_or(0, |s| s.to_string().len());
        let words = self.system.len() + self.text.len() + schema;
        let photos = u64::try_from(self.photos.len()).unwrap_or(u64::MAX);
        Usage {
            input_tokens: photos
                .saturating_mul(MAX_PHOTO_TOKENS)
                .saturating_add(u64::try_from(words).unwrap_or(u64::MAX))
                .saturating_add(1_000),
            output_tokens: u64::from(self.max_tokens),
            ..Usage::default()
        }
    }
}

/// Why the model stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The answer is whole.
    EndTurn,
    /// Cut off at the limit: the answer is incomplete and is not used.
    MaxTokens,
    /// The model declined; the answer is not used.
    Refusal { category: Option<String> },
    /// The answer did not fit the schema; it is not used.
    SchemaFailed,
    /// Anything else, which the app does not use either.
    Other(String),
}

/// The model's answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    /// The model that answered.
    pub model: String,
    pub stop: Stop,
    /// The answer's text; with a schema, the JSON. Use it only after
    /// [`Stop::EndTurn`].
    pub text: String,
    /// Every model that worked on the request and what it used, the one
    /// that answered last. All of it is billed.
    pub attempts: Vec<(String, Usage)>,
}

fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// A model name as Anthropic writes them.
fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 100
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
}

/// Control characters, and those that take up no space or change the
/// direction of text.
fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{00AD}' | '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

/// Text from the service, made safe to show: the key taken out wherever
/// it appears, hidden characters dropped, and the length capped.
fn scrubbed(text: &str, key: &str) -> String {
    // Hidden characters go first, so one inside an echoed key cannot
    // keep it from being found.
    let shown: String = text.chars().filter(|c| !hidden(*c)).collect();
    let shown = if key.is_empty() {
        shown
    } else {
        shown.replace(key, "[key]")
    };
    shown.chars().take(MAX_MESSAGE_CHARS).collect()
}

/// The error a response other than success stands for, from the body
/// the API sends: `{"type": "error", "error": {"type", "message"}}`.
fn status_error(response: &Response, key: &str) -> NetError {
    let body: Value = serde_json::from_slice(&response.body).unwrap_or_default();
    let error = &body["error"];
    NetError::Status {
        status: response.status,
        kind: scrubbed(error["type"].as_str().unwrap_or(""), key),
        message: scrubbed(error["message"].as_str().unwrap_or(""), key),
        retry_after: response.retry_after,
    }
}

fn bad(what: &str) -> NetError {
    NetError::BadResponse(what.to_owned())
}

fn usage(from: &Value) -> Usage {
    let count = |name: &str| from[name].as_u64().unwrap_or(0);
    Usage {
        input_tokens: count("input_tokens"),
        output_tokens: count("output_tokens"),
        cache_read_tokens: count("cache_read_input_tokens"),
        cache_write_tokens: count("cache_creation_input_tokens"),
    }
}

/// The JSON body of a request.
pub(crate) fn request_body(request: &MessageRequest) -> Result<Value, NetError> {
    if !plain_id(&request.model) {
        return Err(NetError::Invalid("the model's name"));
    }
    if request.photos.len() > MAX_PHOTOS {
        return Err(NetError::Invalid("too many photos"));
    }
    if request.photos.is_empty() && request.text.is_empty() {
        return Err(NetError::Invalid("a request needs photos or words"));
    }
    // Photos first, then the words about them, as the API reads best.
    let mut content = Vec::new();
    for photo in &request.photos {
        if !is_jpeg(photo) {
            return Err(NetError::Invalid("a photo is not a JPEG"));
        }
        content.push(json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": "image/jpeg",
                "data": crate::base64::encode(photo),
            }
        }));
    }
    if !request.text.is_empty() {
        content.push(json!({"type": "text", "text": request.text}));
    }
    let mut output = json!({"effort": request.effort.code()});
    if let Some(schema) = &request.schema {
        output["format"] = json!({"type": "json_schema", "schema": schema});
    }
    let mut body = json!({
        "model": request.model,
        "max_tokens": request.max_tokens,
        "messages": [{"role": "user", "content": content}],
        "output_config": output,
        "fallbacks": "default",
    });
    if !request.system.is_empty() {
        body["system"] = json!(request.system);
    }
    Ok(body)
}

/// Reads a successful response. One that repeats the key anywhere is
/// refused whole, so the key cannot ride into the usage records or onto
/// the screen inside a field of the answer.
pub(crate) fn message(body: &[u8], key: &str) -> Result<Message, NetError> {
    let repeats = !key.is_empty() && body.windows(key.len()).any(|w| w == key.as_bytes());
    if repeats {
        return Err(bad("it repeats the key"));
    }
    let raw: Value = serde_json::from_slice(body).map_err(|_| bad("it is not JSON"))?;
    let model = raw["model"]
        .as_str()
        .filter(|id| plain_id(id))
        .ok_or_else(|| bad("it names no model"))?
        .to_owned();
    let stop = match raw["stop_reason"].as_str() {
        Some("end_turn") => Stop::EndTurn,
        Some("max_tokens") => Stop::MaxTokens,
        Some("refusal") => Stop::Refusal {
            category: raw["stop_details"]["category"]
                .as_str()
                .map(|c| scrubbed(c, "")),
        },
        Some("schema_enforcement_failed") => Stop::SchemaFailed,
        other => Stop::Other(scrubbed(other.unwrap_or(""), "")),
    };
    // Thinking comes first and is empty; the answer is the last text.
    let text = raw["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .next_back()
        .unwrap_or("");
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(NetError::TooLarge);
    }
    if !raw["usage"].is_object() {
        return Err(bad("it does not say what was used"));
    }
    // When one model declined and another answered, each is listed and
    // each is billed; otherwise there is only the one.
    let mut attempts: Vec<(String, Usage)> = raw["usage"]["iterations"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|step| {
            let by = step["model"].as_str().filter(|id| plain_id(id));
            (by.unwrap_or(&model).to_owned(), usage(step))
        })
        .collect();
    if attempts.is_empty() {
        attempts.push((model.clone(), usage(&raw["usage"])));
    }
    Ok(Message {
        model,
        stop,
        text: text.to_owned(),
        attempts,
    })
}

/// The Claude API, called with the owner's key.
pub struct Claude<'a, T: Transport> {
    transport: &'a T,
    key: &'a ApiKey,
}

impl<'a, T: Transport> Claude<'a, T> {
    pub fn new(transport: &'a T, key: &'a ApiKey) -> Self {
        Self { transport, key }
    }

    fn headers(&self) -> Vec<(&'static str, Zeroizing<String>)> {
        vec![
            ("x-api-key", Zeroizing::new(self.key.expose().to_owned())),
            ("anthropic-version", Zeroizing::new(API_VERSION.to_owned())),
            ("anthropic-beta", Zeroizing::new(FALLBACK_BETA.to_owned())),
            (
                "content-type",
                Zeroizing::new("application/json".to_owned()),
            ),
        ]
    }

    /// Sends one request and returns the answer, whatever its stop
    /// reason. Tried again only when the service is busy or was never
    /// reached.
    pub fn message(
        &self,
        request: &MessageRequest,
        cancel: &AtomicBool,
    ) -> Result<Message, NetError> {
        let body = serde_json::to_vec(&request_body(request)?)
            .map_err(|_| NetError::Invalid("the request could not be written"))?;
        let response = crate::retry::send(
            self.transport,
            || Request {
                host: Host::Model,
                method: Method::Post,
                path: "/v1/messages".into(),
                headers: self.headers(),
                body: Some(body.clone()),
            },
            cancel,
        )?;
        if response.status != 200 {
            return Err(status_error(&response, self.key.expose()));
        }
        message(&response.body, self.key.expose())
    }
}

#[cfg(test)]
mod tests;
