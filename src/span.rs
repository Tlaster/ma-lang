use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub file: String,
    pub line: usize,
    pub column: usize,
}
#[derive(Clone, Debug)]
pub struct MaError {
    pub span: Option<Span>,
    pub message: String,
}
impl Span {
    pub fn error(&self, message: impl Into<String>) -> MaError {
        MaError {
            span: Some(self.clone()),
            message: message.into(),
        }
    }
}
impl MaError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            span: None,
            message: message.into(),
        }
    }
}
impl fmt::Display for MaError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if let Some(s) = &self.span {
            write!(f, "{}:{}:{} ", s.file, s.line, s.column)?;
        }
        f.write_str(&self.message)
    }
}
impl std::error::Error for MaError {}
pub type Result<T> = std::result::Result<T, MaError>;
