//! Asking the Claude API what a work is: the core's request goes out
//! with no photo, and the answer is handed to the core to check.

use std::sync::atomic::AtomicBool;

use works_core::Usage;
use works_core::describe::{Asked, Described, Describer, INSTRUCTIONS};
use works_core::intake::ExtractError;

use crate::extract::{failed, finished};
use crate::http::Transport;
use crate::messages::{Claude, Effort, MessageRequest};

/// The most tokens an answer may use, thinking included. A suggestion
/// is a sentence or two and a few words; the rest is room to think,
/// since an answer cut off is paid for and thrown away.
const MAX_ANSWER_TOKENS: u32 = 3_000;

fn request(model: &str, effort: Effort, asked: &Asked) -> MessageRequest {
    MessageRequest {
        model: model.to_owned(),
        max_tokens: MAX_ANSWER_TOKENS,
        system: INSTRUCTIONS.to_owned(),
        photos: Vec::new(),
        text: asked.text().to_owned(),
        schema: Some(asked.schema()),
        effort,
    }
}

/// The most this request can use, for the spending ceiling, before
/// anything is sent.
pub fn most(asked: &Asked) -> Usage {
    request("", Effort::Medium, asked).most()
}

/// The Claude API as the describer of works.
pub struct ClaudeDescriber<'a, T: Transport> {
    claude: Claude<'a, T>,
    model: String,
    effort: Effort,
}

impl<'a, T: Transport> ClaudeDescriber<'a, T> {
    pub fn new(claude: Claude<'a, T>, model: &str, effort: Effort) -> Self {
        Self {
            claude,
            model: model.to_owned(),
            effort,
        }
    }
}

impl<T: Transport> Describer for ClaudeDescriber<'_, T> {
    fn most(&self, asked: &Asked) -> (String, Usage) {
        (self.model.clone(), most(asked))
    }

    fn describe(&self, asked: &Asked, cancel: &AtomicBool) -> Result<Described, ExtractError> {
        let request = request(&self.model, self.effort, asked);
        let message = self.claude.message(&request, cancel).map_err(failed)?;
        let (text, attempts) = finished(message)?;
        match asked.read(&text) {
            Ok(suggestion) => Ok(Described {
                suggestion,
                attempts,
            }),
            Err(why) => Err(ExtractError::Unusable { why, attempts }),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use works_core::WorkType;
    use works_core::intake::Unusable;
    use works_core::library::form::{Field, WorkForm};
    use works_keys::ApiKey;

    use super::*;
    use crate::fake::{Fake, response};
    use crate::http::{NetError, Response};
    use crate::messages::DEFAULT_MODEL;

    fn key() -> ApiKey {
        ApiKey::new("sk-ant-api03-TESTONLY-notarealkey-0000".into()).unwrap()
    }

    fn asked() -> Asked {
        let mut form = WorkForm::new(WorkType::Book);
        form.set(Field::Title, "Low Tide");
        form.set(Field::Notes, "A gift from Reyes.");
        let offered = ["Nonfiction", "Memoir"].map(str::to_owned).to_vec();
        Asked::new(&form, offered).unwrap()
    }

    fn reply(stop: &str, text: &str) -> Result<Response, NetError> {
        response(
            200,
            &json!({
                "model": DEFAULT_MODEL,
                "content": [{"type": "text", "text": text}],
                "stop_reason": stop,
                "usage": {"input_tokens": 700, "output_tokens": 400},
            })
            .to_string(),
        )
    }

    fn describe(
        answers: Vec<Result<Response, NetError>>,
    ) -> (Result<Described, ExtractError>, Fake) {
        let fake = Fake::answering(answers);
        let api_key = key();
        let describer =
            ClaudeDescriber::new(Claude::new(&fake, &api_key), DEFAULT_MODEL, Effort::Medium);
        let result = describer.describe(&asked(), &AtomicBool::new(false));
        (result, fake)
    }

    #[test]
    fn the_work_goes_out_without_a_photo_and_comes_back_as_a_suggestion() {
        let answer = json!({
            "description": "A memoir of a year on a tidal flat.",
            "categories": ["Nonfiction", "Memoir"],
        });
        let (result, fake) = describe(vec![reply("end_turn", &answer.to_string())]);
        let described = result.unwrap();
        assert_eq!(described.suggestion.categories_text(), "Nonfiction, Memoir");
        assert_eq!(described.attempts[0].1.output_tokens, 400);

        let sent = fake.sent.borrow();
        assert_eq!(sent.len(), 1);
        let body: Value = serde_json::from_slice(sent[0].body.as_ref().unwrap()).unwrap();
        assert_eq!(body["system"], INSTRUCTIONS);
        assert_eq!(body["max_tokens"], 3_000);
        assert_eq!(body["output_config"]["format"]["schema"], asked().schema());
        // One block of words and nothing else: no photo, and nothing
        // the owner wrote about the work.
        assert_eq!(
            body["messages"][0]["content"],
            json!([{"type": "text", "text": asked().text()}])
        );
        assert!(!body.to_string().contains("Reyes"));
    }

    #[test]
    fn an_answer_that_cannot_be_used_is_charged_and_said() {
        for (stop, text, expected) in [
            ("max_tokens", "{\"description\": \"A", Unusable::CutOff),
            ("refusal", "", Unusable::Declined),
            (
                "end_turn",
                r#"{"description": null, "categories": ["Travel"]}"#,
                Unusable::Malformed("a category is not one offered"),
            ),
        ] {
            let (result, _) = describe(vec![reply(stop, text)]);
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
        let (refused, _) = describe(vec![Err(NetError::Refused)]);
        assert!(matches!(refused, Err(ExtractError::NotBilled(_))));
        let (lost, _) = describe(vec![Err(NetError::TimedOut)]);
        assert!(matches!(lost, Err(ExtractError::Lost(_))));
    }

    #[test]
    fn the_most_a_request_can_use_is_small_and_covers_the_whole_answer() {
        let most = most(&asked());
        assert_eq!(most.output_tokens, 3_000);
        assert!(most.input_tokens > 1_000 && most.input_tokens < 5_000);
    }
}
