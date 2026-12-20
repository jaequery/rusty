use std::fmt;

/// `Result<T, rusty::Error>`, the return type for fallible pages and handlers.
pub type Result<T = (), E = Error> = std::result::Result<T, E>;

/// An error from a page, layout or route handler, with the HTTP status to answer with.
///
/// Any `std::error::Error` converts into it with `?` (status 500). Use
/// [`Error::not_found`] from a page to render the `not_found.rs` page.
pub struct Error {
    status: u16,
    message: String,
    source: Option<Box<dyn std::error::Error + Send + Sync + 'static>>,
}

impl Error {
    /// An error with an HTTP status and a message.
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Error {
            status,
            message: message.into(),
            source: None,
        }
    }

    /// 404: renders the app's `not_found.rs` page.
    pub fn not_found() -> Self {
        Error::new(404, "Not Found")
    }

    /// 400: the request was invalid.
    pub fn bad_request(message: impl Into<String>) -> Self {
        Error::new(400, message)
    }

    /// 500 with a message.
    pub fn internal(message: impl Into<String>) -> Self {
        Error::new(500, message)
    }

    /// The HTTP status code.
    pub fn status(&self) -> u16 {
        self.status
    }

    /// The message shown on error pages and in JSON error bodies.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The underlying error, if this was converted from one.
    pub fn source(&self) -> Option<&(dyn std::error::Error + Send + Sync + 'static)> {
        self.source.as_deref()
    }

    /// Sets the HTTP status.
    pub fn with_status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }
}

impl<E: std::error::Error + Send + Sync + 'static> From<E> for Error {
    fn from(err: E) -> Self {
        Error {
            status: 500,
            message: err.to_string(),
            source: Some(Box::new(err)),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.status)
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Error")
            .field("status", &self.status)
            .field("message", &self.message)
            .finish()
    }
}
