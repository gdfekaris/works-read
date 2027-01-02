//! The only crate that touches the network. Everything goes through
//! [`http::Client`], which reaches the two hosts in [`HOSTS`] and
//! nothing else.

#![forbid(unsafe_code)]

mod base64;
pub mod catalog;
pub mod describe;
pub mod extract;
#[cfg(test)]
mod fake;
pub mod http;
pub mod messages;
pub mod retry;
mod roots;

pub use http::{Client, HOSTS, Host, Method, NetError, Request, Response, Transport};
