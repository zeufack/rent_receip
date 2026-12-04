//! Errors caused by the caller rather than by the system.
//!
//! They travel inside [`anyhow::Error`] like any other error; the REST API
//! downcasts to [`UserError`] to pick a 4xx status, and treats everything
//! else as a 500.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The request itself is malformed or inconsistent.
    Invalid,
    /// The addressed resource does not exist.
    NotFound,
    /// The request clashes with the current state (duplicate, missing setup).
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserError {
    pub kind: Kind,
    pub message: String,
}

impl fmt::Display for UserError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for UserError {}

fn make(kind: Kind, message: impl Into<String>) -> anyhow::Error {
    UserError {
        kind,
        message: message.into(),
    }
    .into()
}

pub fn invalid(message: impl Into<String>) -> anyhow::Error {
    make(Kind::Invalid, message)
}

pub fn not_found(message: impl Into<String>) -> anyhow::Error {
    make(Kind::NotFound, message)
}

pub fn conflict(message: impl Into<String>) -> anyhow::Error {
    make(Kind::Conflict, message)
}

/// The kind of the first [`UserError`] in the chain, if any.
pub fn kind_of(err: &anyhow::Error) -> Option<Kind> {
    err.chain()
        .find_map(|cause| cause.downcast_ref::<UserError>())
        .map(|user| user.kind)
}
