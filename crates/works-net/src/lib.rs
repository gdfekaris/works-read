//! The only crate that touches the network. Everything goes through
//! [`http::Client`], which reaches the two hosts in [`HOSTS`] and
//! nothing else.

#![forbid(unsafe_code)]

pub mod http;
pub mod retry;
mod roots;

pub use http::{Client, HOSTS, Host, Method, NetError, Request, Response};
