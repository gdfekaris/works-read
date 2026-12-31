//! A stand-in for the network, for tests.

use std::cell::RefCell;

use crate::http::{NetError, Request, Response, Transport};

/// Stands in for the network: records what was sent and answers from a
/// list.
pub(crate) struct Fake {
    pub answers: RefCell<Vec<Result<Response, NetError>>>,
    pub sent: RefCell<Vec<Request>>,
}

impl Fake {
    pub fn answering(mut answers: Vec<Result<Response, NetError>>) -> Self {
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

pub(crate) fn response(status: u16, body: &str) -> Result<Response, NetError> {
    Ok(Response {
        status,
        retry_after: None,
        body: body.as_bytes().to_vec(),
    })
}
