use std::cell::RefCell;
use std::time::Duration;

use super::*;

const KEY: &str = "sk-ant-api03-TESTONLY-notarealkey-0000";

fn key() -> ApiKey {
    ApiKey::new(KEY.into()).unwrap()
}

/// Stands in for the network: records what was sent and answers from a
/// list.
struct Fake {
    answers: RefCell<Vec<Result<Response, NetError>>>,
    sent: RefCell<Vec<Request>>,
}

impl Fake {
    fn answering(mut answers: Vec<Result<Response, NetError>>) -> Self {
        answers.reverse();
        Self {
            answers: RefCell::new(answers),
            sent: RefCell::new(Vec::new()),
        }
    }
}

impl Transport for Fake {
    fn send(&self, request: Request) -> Result<Response, NetError> {
        self.sent.borrow_mut().push(request);
        self.answers
            .borrow_mut()
            .pop()
            .unwrap_or(Err(NetError::Network))
    }

    fn patience(&self) -> f64 {
        0.0
    }
}

fn response(status: u16, body: &str) -> Result<Response, NetError> {
    Ok(Response {
        status,
        retry_after: None,
        body: body.as_bytes().to_vec(),
    })
}

fn jpeg() -> Vec<u8> {
    vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10]
}

fn request() -> MessageRequest {
    MessageRequest {
        model: DEFAULT_MODEL.into(),
        max_tokens: 4_000,
        system: "Read what is printed.".into(),
        photos: vec![jpeg(), jpeg()],
        text: "Two photos of one book.".into(),
        schema: Some(json!({
            "type": "object",
            "properties": {"title": {"type": ["string", "null"]}},
            "required": ["title"],
            "additionalProperties": false,
        })),
        effort: Effort::Medium,
    }
}

const ANSWER: &str = r#"{
    "id": "msg_01", "type": "message", "role": "assistant",
    "model": "claude-opus-5-6",
    "content": [
        {"type": "thinking", "thinking": "", "signature": "abc"},
        {"type": "text", "text": "{\"title\": \"Low Tide\"}"}
    ],
    "stop_reason": "end_turn", "stop_details": null,
    "usage": {"input_tokens": 6000, "output_tokens": 1500,
              "cache_creation_input_tokens": 0, "cache_read_input_tokens": null,
              "service_tier": "standard"}
}"#;

fn send(fake: &Fake) -> Result<Message, NetError> {
    Claude::new(fake, &key()).message(&request(), &AtomicBool::new(false))
}

#[test]
fn the_request_is_what_the_api_documents() {
    let body = request_body(&request()).unwrap();
    assert_eq!(body["model"], "claude-opus-5-6");
    assert_eq!(body["max_tokens"], 4_000);
    assert_eq!(body["system"], "Read what is printed.");
    assert_eq!(body["fallbacks"], "default");
    assert_eq!(body["output_config"]["effort"], "medium");
    assert_eq!(body["output_config"]["format"]["type"], "json_schema");
    assert_eq!(
        body["output_config"]["format"]["schema"]["additionalProperties"],
        false
    );
    let content = body["messages"][0]["content"].as_array().unwrap();
    assert_eq!(body["messages"].as_array().unwrap().len(), 1);
    assert_eq!(body["messages"][0]["role"], "user");
    // Photos first, then the words.
    assert_eq!(content.len(), 3);
    for photo in &content[..2] {
        assert_eq!(photo["type"], "image");
        assert_eq!(photo["source"]["type"], "base64");
        assert_eq!(photo["source"]["media_type"], "image/jpeg");
        assert_eq!(photo["source"]["data"], "/9j/4AAQ");
    }
    assert_eq!(content[2]["text"], "Two photos of one book.");
}

#[test]
fn the_model_is_given_no_tools_and_no_settings_the_api_refuses() {
    let body = request_body(&request()).unwrap();
    let sent: Vec<&str> = body
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut sent_sorted = sent.clone();
    sent_sorted.sort_unstable();
    assert_eq!(
        sent_sorted,
        [
            "fallbacks",
            "max_tokens",
            "messages",
            "model",
            "output_config",
            "system"
        ]
    );
}

#[test]
fn requests_the_app_should_never_make_are_not_sent() {
    let fake = Fake::answering(vec![]);
    let claude_key = key();
    let claude = Claude::new(&fake, &claude_key);
    let cancel = AtomicBool::new(false);
    let mut not_jpeg = request();
    not_jpeg.photos = vec![b"GIF89a".to_vec()];
    let mut too_many = request();
    too_many.photos = vec![jpeg(); MAX_PHOTOS + 1];
    let mut odd_model = request();
    odd_model.model = "claude opus\r\nx-evil: 1".into();
    let mut empty = request();
    empty.photos.clear();
    empty.text.clear();
    for bad in [not_jpeg, too_many, odd_model, empty] {
        assert!(matches!(
            claude.message(&bad, &cancel),
            Err(NetError::Invalid(_))
        ));
    }
    assert!(fake.sent.borrow().is_empty());
}

#[test]
fn a_request_goes_to_the_messages_endpoint_with_its_headers() {
    let fake = Fake::answering(vec![response(200, ANSWER)]);
    send(&fake).unwrap();
    let sent = fake.sent.borrow();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].host, Host::Model);
    assert_eq!(sent[0].method, Method::Post);
    assert_eq!(sent[0].path, "/v1/messages");
    let header = |name: &str| {
        sent[0]
            .headers
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.as_str().to_owned())
    };
    assert_eq!(header("x-api-key").as_deref(), Some(KEY));
    assert_eq!(header("anthropic-version").as_deref(), Some("2026-10-21"));
    assert_eq!(
        header("anthropic-beta").as_deref(),
        Some("server-side-fallback-2026-07-01")
    );
    assert_eq!(header("content-type").as_deref(), Some("application/json"));
    // The key is in its header and nowhere else.
    let body = String::from_utf8(sent[0].body.clone().unwrap()).unwrap();
    assert!(!body.contains("TESTONLY"));
    assert!(!sent[0].path.contains("TESTONLY"));
}

#[test]
fn an_answer_is_read_past_its_thinking() {
    let fake = Fake::answering(vec![response(200, ANSWER)]);
    let message = send(&fake).unwrap();
    assert_eq!(message.stop, Stop::EndTurn);
    assert_eq!(message.model, "claude-opus-5-6");
    assert_eq!(message.text, r#"{"title": "Low Tide"}"#);
    assert_eq!(
        message.attempts,
        [(
            "claude-opus-5-6".to_owned(),
            Usage {
                input_tokens: 6000,
                output_tokens: 1500,
                ..Usage::default()
            }
        )]
    );
}

#[test]
fn every_stop_reason_is_told_apart() {
    for (reason, details, expected) in [
        ("max_tokens", "null", Stop::MaxTokens),
        (
            "refusal",
            r#"{"type": "refusal", "category": "cyber", "explanation": null}"#,
            Stop::Refusal {
                category: Some("cyber".into()),
            },
        ),
        (
            "refusal",
            r#"{"type": "refusal", "category": null}"#,
            Stop::Refusal { category: None },
        ),
        ("schema_enforcement_failed", "null", Stop::SchemaFailed),
        ("pause_turn", "null", Stop::Other("pause_turn".into())),
        ("tool_use", "null", Stop::Other("tool_use".into())),
        (
            "model_context_window_exceeded",
            "null",
            Stop::Other("model_context_window_exceeded".into()),
        ),
    ] {
        let body = format!(
            r#"{{"model": "claude-opus-5-6", "content": [], "stop_reason": "{reason}",
                "stop_details": {details},
                "usage": {{"input_tokens": 10, "output_tokens": 0}}}}"#
        );
        let message = message(body.as_bytes(), KEY).unwrap();
        assert_eq!(message.stop, expected);
        assert_eq!(message.text, "");
    }
}

#[test]
fn every_model_that_worked_on_a_request_is_counted() {
    let body = r#"{
        "model": "claude-opus-4-8",
        "content": [
            {"type": "fallback", "from": {"model": "claude-opus-5-6"},
             "to": {"model": "claude-opus-4-8"},
             "trigger": {"type": "refusal", "category": "cyber"}},
            {"type": "text", "text": "{}"}
        ],
        "stop_reason": "end_turn",
        "usage": {"input_tokens": 6100, "output_tokens": 900,
                  "iterations": [
                      {"type": "message", "model": "claude-opus-5-6",
                       "input_tokens": 6000, "output_tokens": 40},
                      {"type": "fallback_message", "model": "claude-opus-4-8",
                       "input_tokens": 6100, "output_tokens": 900}
                  ]}
    }"#;
    let message = message(body.as_bytes(), KEY).unwrap();
    assert_eq!(message.model, "claude-opus-4-8");
    assert_eq!(message.text, "{}");
    let models: Vec<&str> = message.attempts.iter().map(|(m, _)| m.as_str()).collect();
    assert_eq!(models, ["claude-opus-5-6", "claude-opus-4-8"]);
    assert_eq!(message.attempts[0].1.output_tokens, 40);
    assert_eq!(message.attempts[1].1.input_tokens, 6100);
}

#[test]
fn answers_that_are_not_what_was_asked_for_are_refused() {
    for body in [
        "",
        "not json",
        "[]",
        r#"{"content": [], "usage": {}}"#,
        r#"{"model": "claude-opus-5-6", "content": []}"#,
        r#"{"model": "x y", "content": [], "usage": {"input_tokens": 1}}"#,
        r#"{"model": 5, "content": [], "usage": {"input_tokens": 1}}"#,
    ] {
        assert!(
            matches!(message(body.as_bytes(), KEY), Err(NetError::BadResponse(_))),
            "{body}"
        );
    }
    let huge = format!(
        r#"{{"model": "m", "content": [{{"type": "text", "text": "{}"}}],
            "stop_reason": "end_turn", "usage": {{"input_tokens": 1}}}}"#,
        "a".repeat(MAX_TEXT_CHARS + 1)
    );
    assert_eq!(message(huge.as_bytes(), KEY), Err(NetError::TooLarge));
    // Odd shapes inside a sound answer are read as nothing, not trusted.
    let odd = r#"{"model": "m", "content": {"type": "text", "text": "x"},
                  "stop_reason": 7, "usage": {"input_tokens": -4, "iterations": "no"}}"#;
    let message = message(odd.as_bytes(), KEY).unwrap();
    assert_eq!(message.text, "");
    assert_eq!(message.stop, Stop::Other(String::new()));
    assert_eq!(message.attempts, [("m".to_owned(), Usage::default())]);
}

#[test]
fn an_error_from_the_api_is_said_in_its_words() {
    let body = r#"{"type": "error", "error": {"type": "authentication_error",
                   "message": "invalid x-api-key"}, "request_id": "req_1"}"#;
    let fake = Fake::answering(vec![response(401, body)]);
    let error = send(&fake).unwrap_err();
    assert_eq!(
        error.to_string(),
        "the service answered with error 401 (authentication_error): invalid x-api-key"
    );
    // Not tried again: the answer would be the same.
    assert_eq!(fake.sent.borrow().len(), 1);
}

#[test]
fn a_busy_service_is_tried_again_and_a_mistake_is_not() {
    let busy = r#"{"type": "error", "error": {"type": "overloaded_error", "message": "busy"}}"#;
    let fake = Fake::answering(vec![
        response(529, busy),
        Err(NetError::Unreachable),
        response(200, ANSWER),
    ]);
    assert!(send(&fake).is_ok());
    assert_eq!(fake.sent.borrow().len(), 3);

    let fake = Fake::answering(vec![response(529, busy); 10]);
    assert!(matches!(
        send(&fake),
        Err(NetError::Status { status: 529, .. })
    ));
    assert_eq!(
        fake.sent.borrow().len(),
        usize::try_from(crate::retry::MAX_ATTEMPTS).unwrap()
    );

    // A timeout may come after the work was done and billed.
    let fake = Fake::answering(vec![Err(NetError::TimedOut), response(200, ANSWER)]);
    assert_eq!(send(&fake), Err(NetError::TimedOut));
    assert_eq!(fake.sent.borrow().len(), 1);
}

#[test]
fn a_cancelled_request_is_not_sent() {
    let fake = Fake::answering(vec![response(200, ANSWER)]);
    let result = Claude::new(&fake, &key()).message(&request(), &AtomicBool::new(true));
    assert_eq!(result, Err(NetError::Cancelled));
    assert!(fake.sent.borrow().is_empty());
}

/// The key goes through every way a request can fail, and is in none of
/// the words that come back, however they are printed.
#[test]
fn the_key_never_leaks() {
    let echo = |status: u16| {
        response(
            status,
            &format!(
                r#"{{"type": "error", "error": {{"type": "invalid {KEY}",
                    "message": "bad key {KEY} and again {KEY}"}}}}"#
            ),
        )
    };
    // A key echoed with a hidden character inside it.
    let split = format!("{}\u{200b}{}", &KEY[..10], &KEY[10..]);
    let hidden = response(
        403,
        &format!(r#"{{"error": {{"type": "permission_error", "message": "{split}"}}}}"#),
    );
    let outcomes = vec![
        echo(400),
        echo(401),
        echo(500),
        hidden,
        response(200, &format!("not json {KEY}")),
        response(200, &format!(r#"{{"model": "{KEY}", "usage": {{}}}}"#)),
        response(
            200,
            &format!(
                r#"{{"model": "m", "content": [{{"type": "text", "text": "{KEY}"}}], "usage": {{}}}}"#
            ),
        ),
        response(302, KEY),
        Err(NetError::Tls),
        Err(NetError::TimedOut),
        Err(NetError::Network),
        Err(NetError::Refused),
        Err(NetError::TooLarge),
    ];
    for outcome in outcomes {
        let fake = Fake::answering(vec![outcome]);
        let api_key = key();
        let claude = Claude::new(&fake, &api_key);
        let result = claude.message(&request(), &AtomicBool::new(false));
        let error = result.unwrap_err();
        let source = std::error::Error::source(&error).map(ToString::to_string);
        let words = format!(
            "{error} {error:?} {source:?} {:?} {api_key:?}",
            fake.sent.borrow()
        );
        assert!(!words.contains("TESTONLY"), "{words}");
        assert!(!words.contains("notarealkey"), "{words}");
    }
    // And when it works, the key is not in what comes back either.
    let fake = Fake::answering(vec![response(200, ANSWER)]);
    assert!(!format!("{:?}", send(&fake)).contains("TESTONLY"));
}

#[test]
fn what_the_service_says_is_made_safe_to_show() {
    let long = "x".repeat(5_000);
    let body =
        format!(r#"{{"error": {{"type": "a\u0007b\u202ec", "message": "{long}\n<b>bold</b>"}}}}"#);
    let fake = Fake::answering(vec![response(400, &body)]);
    match send(&fake).unwrap_err() {
        NetError::Status { kind, message, .. } => {
            assert_eq!(kind, "abc");
            assert_eq!(message.chars().count(), MAX_MESSAGE_CHARS);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(scrubbed("line\none <i>", ""), "lineone <i>");
}

#[test]
fn the_most_a_request_can_use_is_never_under_what_it_does() {
    let most = request().most();
    // Two photos at their dearest, the words, and the whole answer.
    assert!(most.input_tokens >= 2 * MAX_PHOTO_TOKENS + 1_000);
    assert!(most.input_tokens < 2 * MAX_PHOTO_TOKENS + 2_000);
    assert_eq!(most.output_tokens, 4_000);
    let mut without = request();
    without.photos.clear();
    assert!(without.most().input_tokens < most.input_tokens);
}

#[test]
fn waits_between_tries_are_real_outside_tests() {
    struct Plain;
    impl Transport for Plain {
        fn send(&self, _: Request) -> Result<Response, NetError> {
            Err(NetError::Network)
        }
    }
    assert!((Plain.patience() - 1.0).abs() < f64::EPSILON);
    assert_eq!(
        Duration::from_secs(2).mul_f64(Plain.patience()).as_secs(),
        2
    );
}
