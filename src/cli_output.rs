//! The versioned envelope and process outcomes shared by CLI front ends.
use serde::Serialize;

pub const SCHEMA: u32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    Failed,
    #[serde(rename = "failed")]
    Usage,
    Refused,
    Incomplete,
    Cancelled,
}

impl Status {
    pub const fn exit_code(self) -> u8 {
        match self {
            Self::Ok => 0,
            Self::Failed => 1,
            Self::Usage => 2,
            Self::Refused => 3,
            Self::Incomplete => 4,
            Self::Cancelled => 130,
        }
    }
}

#[derive(Debug)]
pub struct CommandError {
    pub status: Status,
    pub detail: String,
    pub reported: bool,
}

impl CommandError {
    pub fn new(status: Status, detail: impl Into<String>) -> Self {
        Self {
            status,
            detail: detail.into(),
            reported: false,
        }
    }

    pub fn usage(detail: impl Into<String>) -> Self {
        Self::new(Status::Usage, detail)
    }

    pub fn refused(detail: impl Into<String>) -> Self {
        Self::new(Status::Refused, detail)
    }

    pub fn cancelled(detail: impl Into<String>) -> Self {
        Self::new(Status::Cancelled, detail)
    }

    pub fn reported(mut self) -> Self {
        self.reported = true;
        self
    }
}

impl From<String> for CommandError {
    fn from(detail: String) -> Self {
        Self::new(Status::Failed, detail)
    }
}

impl From<&str> for CommandError {
    fn from(detail: &str) -> Self {
        detail.to_owned().into()
    }
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.detail)
    }
}

impl std::ops::Deref for CommandError {
    type Target = str;

    fn deref(&self) -> &str {
        &self.detail
    }
}

/// Fields in the payload must have names distinct from the envelope fields.
#[derive(Serialize)]
pub struct Envelope<'a, T: Serialize> {
    schema: u32,
    status: Status,
    error: Option<&'a str>,
    #[serde(flatten)]
    fields: T,
}

impl<'a, T: Serialize> Envelope<'a, T> {
    pub fn new(status: Status, error: Option<&'a str>, fields: T) -> Self {
        Self {
            schema: SCHEMA,
            status,
            error,
            fields,
        }
    }

    pub fn render(&self) -> Result<String, CommandError> {
        serde_json::to_string(self).map_err(|error| error.to_string().into())
    }

    pub fn print(&self) -> Result<(), CommandError> {
        use std::io::{Write, stdout};
        writeln!(stdout().lock(), "{}", self.render()?).map_err(|error| error.to_string().into())
    }
}

#[derive(Serialize)]
pub struct Empty {}
