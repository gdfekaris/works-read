//! Reading the photos of a book with the Claude API: the core's fixed
//! request goes out, and the answer is handed to the core to check.

use std::sync::atomic::AtomicBool;

use works_core::Usage;
use works_core::intake::{
    ExtractError, Extracted, Extraction, Extractor, INSTRUCTIONS, MAX_PHOTOS, Photo, REQUEST,
    Unusable, schema,
};

use crate::http::{NetError, Transport};
use crate::messages::{Claude, Effort, Message, MessageRequest, Stop};

/// The most tokens an answer may use, thinking included. A drafted
/// entry is a few hundred; the rest is room to think, since an answer
/// cut off is paid for and thrown away.
const MAX_ANSWER_TOKENS: u32 = 8_000;
/// The same for the few words that check the key works.
const MAX_TEST_TOKENS: u32 = 2_000;
const TEST_REQUEST: &str = "Reply with the single word: ready";

/// The most a request to read this many photos can use, for the
/// spending ceiling, before anything is sent.
pub fn most(photos: usize) -> Usage {
    MessageRequest {
        model: String::new(),
        max_tokens: MAX_ANSWER_TOKENS,
        system: INSTRUCTIONS.to_owned(),
        // Only the number of photos matters to the count.
        photos: vec![Vec::new(); photos.min(MAX_PHOTOS)],
        text: REQUEST.to_owned(),
        schema: Some(schema()),
        effort: Effort::Medium,
    }
    .most()
}

/// The most the test of the key can use.
pub fn most_for_test() -> Usage {
    Usage {
        input_tokens: 1_000 + u64::try_from(TEST_REQUEST.len()).unwrap_or(u64::MAX),
        output_tokens: u64::from(MAX_TEST_TOKENS),
        ..Usage::default()
    }
}

/// Sorts a failure of the connection by what it means for the bill.
pub(crate) fn failed(error: NetError) -> ExtractError {
    let why = error.to_string();
    match error {
        // Never sent, or answered with an error, which is not charged.
        NetError::Refused
        | NetError::Unreachable
        | NetError::Tls
        | NetError::Invalid(_)
        | NetError::Cancelled
        | NetError::Status { .. } => ExtractError::NotBilled(why),
        // Sent, and the answer did not arrive whole.
        NetError::TimedOut | NetError::TooLarge | NetError::BadResponse(_) | NetError::Network => {
            ExtractError::Lost(why)
        }
    }
}

/// The answer's text if the model finished it, or why it cannot be
/// used.
pub(crate) fn finished(message: Message) -> Result<(String, Vec<(String, Usage)>), ExtractError> {
    let why = match message.stop {
        Stop::EndTurn => return Ok((message.text, message.attempts)),
        Stop::MaxTokens => Unusable::CutOff,
        Stop::Refusal { .. } => Unusable::Declined,
        Stop::SchemaFailed => Unusable::Malformed("it did not fit the form"),
        Stop::Other(_) => Unusable::Malformed("it stopped for a reason the app does not know"),
    };
    Err(ExtractError::Unusable {
        why,
        attempts: message.attempts,
    })
}

/// The Claude API as the reader of photos.
pub struct ClaudeExtractor<'a, T: Transport> {
    claude: Claude<'a, T>,
    model: String,
    effort: Effort,
}

impl<'a, T: Transport> ClaudeExtractor<'a, T> {
    pub fn new(claude: Claude<'a, T>, model: &str, effort: Effort) -> Self {
        Self {
            claude,
            model: model.to_owned(),
            effort,
        }
    }

    fn request(&self, photos: Vec<Vec<u8>>) -> MessageRequest {
        MessageRequest {
            model: self.model.clone(),
            max_tokens: MAX_ANSWER_TOKENS,
            system: INSTRUCTIONS.to_owned(),
            photos,
            text: REQUEST.to_owned(),
            schema: Some(schema()),
            effort: self.effort,
        }
    }

    fn test_request(&self) -> MessageRequest {
        MessageRequest {
            model: self.model.clone(),
            max_tokens: MAX_TEST_TOKENS,
            system: String::new(),
            photos: Vec::new(),
            text: TEST_REQUEST.to_owned(),
            schema: None,
            effort: Effort::Low,
        }
    }

    /// The most the test of the key can use.
    pub fn most_for_test(&self) -> (String, Usage) {
        (self.model.clone(), self.test_request().most())
    }

    /// Sends a few words to see that the key works and the model
    /// answers. Returns what it used.
    pub fn test(&self, cancel: &AtomicBool) -> Result<Vec<(String, Usage)>, ExtractError> {
        let message = self
            .claude
            .message(&self.test_request(), cancel)
            .map_err(failed)?;
        finished(message).map(|(_, attempts)| attempts)
    }
}

impl<T: Transport> Extractor for ClaudeExtractor<'_, T> {
    fn most(&self, photos: usize) -> (String, Usage) {
        // Only the number of photos matters to the count, not their
        // bytes.
        let request = self.request(vec![Vec::new(); photos.min(MAX_PHOTOS)]);
        (self.model.clone(), request.most())
    }

    fn extract(&self, photos: &[Photo], cancel: &AtomicBool) -> Result<Extraction, ExtractError> {
        if photos.is_empty() || photos.len() > MAX_PHOTOS {
            return Err(ExtractError::NotBilled(format!(
                "choose between 1 and {MAX_PHOTOS} photos"
            )));
        }
        let request = self.request(photos.iter().map(|p| p.jpeg().to_vec()).collect());
        let message = self.claude.message(&request, cancel).map_err(failed)?;
        let (text, attempts) = finished(message)?;
        match Extracted::from_answer(&text) {
            Ok(extracted) => Ok(Extraction {
                extracted,
                attempts,
            }),
            Err(why) => Err(ExtractError::Unusable { why, attempts }),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use works_core::library::form::Field;
    use works_keys::ApiKey;

    use super::*;
    use crate::fake::{Fake, response};
    use crate::http::Response;
    use crate::messages::DEFAULT_MODEL;

    fn key() -> ApiKey {
        ApiKey::new("sk-ant-api03-TESTONLY-notarealkey-0000".into()).unwrap()
    }

    fn photo() -> Photo {
        Photo::new(vec![0xFF, 0xD8, 0xFF, 0xE0])
    }

    fn entry() -> Value {
        json!({
            "title": "Low Tide", "subtitle": null, "publisher": "Northlight Press",
            "city": "Lakeland", "year_published": "2019", "year_first_published": null,
            "edition": null, "volume": null, "series": null, "isbn": "9780306406157",
            "people": [{"role": "author", "family_name": "Okafor",
                        "given_names": "Ada", "suffix": null}],
            "description": null, "form": "unknown", "subjects": [],
        })
    }

    /// A reply from the API whose text is `text`.
    fn reply(stop: &str, text: &str) -> Result<Response, NetError> {
        response(
            200,
            &json!({
                "model": DEFAULT_MODEL,
                "content": [{"type": "thinking", "thinking": "", "signature": "s"},
                            {"type": "text", "text": text}],
                "stop_reason": stop,
                "usage": {"input_tokens": 6000, "output_tokens": 1500},
            })
            .to_string(),
        )
    }

    fn extract(
        answers: Vec<Result<Response, NetError>>,
    ) -> (Result<Extraction, ExtractError>, Fake) {
        let fake = Fake::answering(answers);
        let api_key = key();
        let reader =
            ClaudeExtractor::new(Claude::new(&fake, &api_key), DEFAULT_MODEL, Effort::Medium);
        let result = reader.extract(&[photo(), photo()], &AtomicBool::new(false));
        (result, fake)
    }

    #[test]
    fn photos_go_out_with_the_fixed_request_and_come_back_as_a_draft() {
        let (result, fake) = extract(vec![reply("end_turn", &entry().to_string())]);
        let extraction = result.unwrap();
        assert_eq!(extraction.extracted.to_form().get(Field::Title), "Low Tide");
        assert_eq!(extraction.attempts.len(), 1);
        assert_eq!(extraction.attempts[0].1.input_tokens, 6000);

        let sent = fake.sent.borrow();
        let body: Value = serde_json::from_slice(sent[0].body.as_ref().unwrap()).unwrap();
        assert_eq!(body["system"], INSTRUCTIONS);
        assert_eq!(body["max_tokens"], 8_000);
        assert_eq!(body["output_config"]["format"]["schema"], schema());
        let content = body["messages"][0]["content"].as_array().unwrap();
        assert_eq!(content.len(), 3);
        assert_eq!(content[2]["text"], REQUEST);
        // Nothing else goes: two photos, the request, and no more.
        assert_eq!(content[0]["type"], "image");
        assert_eq!(content[1]["type"], "image");
    }

    #[test]
    fn each_way_an_answer_can_be_unusable_is_charged_and_said() {
        for (stop, text, expected) in [
            ("max_tokens", "{\"title\": \"Low", Unusable::CutOff),
            ("refusal", "", Unusable::Declined),
            (
                "schema_enforcement_failed",
                "",
                Unusable::Malformed("it did not fit the form"),
            ),
            (
                "pause_turn",
                "",
                Unusable::Malformed("it stopped for a reason the app does not know"),
            ),
            (
                "end_turn",
                "Low Tide",
                Unusable::Malformed("it is not JSON"),
            ),
            (
                "end_turn",
                "{\"title\": \"Low Tide\"}",
                Unusable::Malformed("it has the wrong fields"),
            ),
        ] {
            let (result, _) = extract(vec![reply(stop, text)]);
            match result {
                Err(ExtractError::Unusable { why, attempts }) => {
                    assert_eq!(why, expected);
                    assert_eq!(attempts.len(), 1, "{stop}");
                }
                other => panic!("{stop}: {other:?}"),
            }
        }
    }

    #[test]
    fn failures_are_sorted_by_whether_they_can_be_charged() {
        let error = r#"{"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}}"#;
        for (answer, billed) in [
            (response(401, error), false),
            (response(400, error), false),
            (Err(NetError::Tls), false),
            (Err(NetError::Refused), false),
            (Err(NetError::TimedOut), true),
            (Err(NetError::Network), true),
            (response(200, "not json"), true),
        ] {
            let (result, _) = extract(vec![answer]);
            match result {
                Err(ExtractError::NotBilled(_)) => assert!(!billed),
                Err(ExtractError::Lost(_)) => assert!(billed),
                other => panic!("{other:?}"),
            }
        }
        let (result, _) = extract(vec![response(401, error)]);
        assert_eq!(
            result.unwrap_err().to_string(),
            "The photos were not read: the service answered with error 401 \
             (authentication_error): invalid x-api-key."
        );
    }

    #[test]
    fn no_photos_or_too_many_are_never_sent() {
        let fake = Fake::answering(vec![]);
        let api_key = key();
        let reader = ClaudeExtractor::new(Claude::new(&fake, &api_key), DEFAULT_MODEL, Effort::Low);
        let cancel = AtomicBool::new(false);
        for photos in [Vec::new(), vec![photo(); MAX_PHOTOS + 1]] {
            assert!(matches!(
                reader.extract(&photos, &cancel),
                Err(ExtractError::NotBilled(_))
            ));
        }
        assert!(fake.sent.borrow().is_empty());
    }

    #[test]
    fn the_most_a_request_can_use_covers_every_photo_and_the_whole_answer() {
        let fake = Fake::answering(vec![]);
        let api_key = key();
        let reader = ClaudeExtractor::new(
            Claude::new(&fake, &api_key),
            "claude-haiku-5-5",
            Effort::Low,
        );
        let (model, one) = reader.most(1);
        let (_, three) = reader.most(3);
        assert_eq!(model, "claude-haiku-5-5");
        assert_eq!(one.output_tokens, 8_000);
        assert_eq!(three.input_tokens - one.input_tokens, 2 * 4_784);
        // The instructions and schema are counted too, generously.
        assert!(one.input_tokens > 4_784 + 3_000);
        let (_, test) = reader.most_for_test();
        assert!(test.input_tokens < 1_200 && test.output_tokens == 2_000);
        // The same figures without a key in hand, for reserving.
        assert_eq!(most(3), three);
        assert_eq!(most(100), reader.most(MAX_PHOTOS).1);
        assert_eq!(most_for_test(), test);
    }

    #[test]
    fn the_test_of_the_key_sends_a_few_words_and_no_photo() {
        let fake = Fake::answering(vec![reply("end_turn", "ready")]);
        let api_key = key();
        let reader =
            ClaudeExtractor::new(Claude::new(&fake, &api_key), DEFAULT_MODEL, Effort::High);
        let used = reader.test(&AtomicBool::new(false)).unwrap();
        assert_eq!(used[0].1.output_tokens, 1500);
        let sent = fake.sent.borrow();
        let body: Value = serde_json::from_slice(sent[0].body.as_ref().unwrap()).unwrap();
        assert_eq!(
            body["messages"][0]["content"],
            json!([{"type": "text", "text": TEST_REQUEST}])
        );
        assert_eq!(body["output_config"], json!({"effort": "low"}));
        assert!(body.get("system").is_none());
    }
}
