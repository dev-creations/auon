use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceLocation {
    pub file: String,
    pub line: usize,
    pub col: usize,
}

impl fmt::Display for SourceLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.file, self.line, self.col)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BlameLayer {
    SpecDefect,
    SnapshotDrift,
    UiStaticDefect,
    UiRuntimeDefect,
    BackendDefect,
    BrowserDefect,
    EnvironmentDrift,
    RuntimeBug,
}

impl fmt::Display for BlameLayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            BlameLayer::SpecDefect => "SPEC_DEFECT",
            BlameLayer::SnapshotDrift => "SNAPSHOT_DRIFT",
            BlameLayer::UiStaticDefect => "UI_STATIC_DEFECT",
            BlameLayer::UiRuntimeDefect => "UI_RUNTIME_DEFECT",
            BlameLayer::BackendDefect => "BACKEND_DEFECT",
            BlameLayer::BrowserDefect => "BROWSER_DEFECT",
            BlameLayer::EnvironmentDrift => "ENVIRONMENT_DRIFT",
            BlameLayer::RuntimeBug => "RUNTIME_BUG",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: String,
    pub severity: Severity,
    pub blame: BlameLayer,
    pub message: String,
    pub hint: Option<String>,
    pub location: Option<SourceLocation>,
}

impl Diagnostic {
    pub fn error(code: impl Into<String>, blame: BlameLayer, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            severity: Severity::Error,
            blame,
            message: message.into(),
            hint: None,
            location: None,
        }
    }

    pub fn warning(code: impl Into<String>, blame: BlameLayer, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            severity: Severity::Warning,
            blame,
            message: message.into(),
            hint: None,
            location: None,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn with_location(mut self, loc: SourceLocation) -> Self {
        self.location = Some(loc);
        self
    }
}
