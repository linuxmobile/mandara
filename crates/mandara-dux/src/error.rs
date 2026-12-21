//! Build failures and per-icon skips, shared by every Dux module.

use std::fmt;

/// Why a Dux build stopped, or why one icon was left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DuxError {
    /// The build cannot continue (bad input, unreadable file…).
    Build(String),
    /// One icon is skipped; the rest of the build continues.
    Skip(String),
}

impl DuxError {
    pub fn build(message: impl Into<String>) -> Self {
        Self::Build(message.into())
    }

    pub fn skip(reason: impl Into<String>) -> Self {
        Self::Skip(reason.into())
    }

    /// The skip's reason, if this is a skip.
    pub fn skip_reason(&self) -> Option<&str> {
        match self {
            Self::Skip(reason) => Some(reason),
            Self::Build(_) => None,
        }
    }
}

impl fmt::Display for DuxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Build(message) | Self::Skip(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for DuxError {}

/// The result type every Dux step returns.
pub type Result<T> = std::result::Result<T, DuxError>;
