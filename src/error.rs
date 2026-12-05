// MIT License

// Copyright (c) 2024 - present Nicholas D. Crosbie

// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:

// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.

// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

// User-facing error type for grepq.
// Every recoverable failure is converted into a `GrepqError`, which carries a
// short message and an optional hint, and is reported on stderr by `report`
// instead of panicking.

use colored::*;
use std::fmt;
use std::io;

#[derive(Debug)]
pub struct GrepqError {
    pub message: String,
    pub hint: Option<String>,
    // When true, the error is a closed output pipe (e.g. `grepq ... | head`)
    // and grepq should exit quietly with status 0.
    pub broken_pipe: bool,
}

pub type GrepqResult<T> = Result<T, GrepqError>;

impl GrepqError {
    pub fn new(message: impl Into<String>) -> Self {
        GrepqError {
            message: message.into(),
            hint: None,
            broken_pipe: false,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    // Wrap an I/O error with context, preserving broken-pipe detection.
    pub fn io(context: impl fmt::Display, e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::BrokenPipe {
            return GrepqError {
                message: String::new(),
                hint: None,
                broken_pipe: true,
            };
        }
        GrepqError::new(format!("{}: {}", context, e))
    }

    // Error raised while writing output records.
    pub fn write(e: io::Error) -> Self {
        GrepqError::io("failed to write output", e)
    }

    // Error raised while writing to the SQLite database.
    pub fn sql(context: impl fmt::Display, e: rusqlite::Error) -> Self {
        GrepqError::new(format!("{}: {}", context, e))
            .with_hint("check that the current directory is writable and has enough free space")
    }
}

impl fmt::Display for GrepqError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)?;
        if let Some(hint) = &self.hint {
            write!(f, "\n  hint: {}", hint)?;
        }
        Ok(())
    }
}

impl std::error::Error for GrepqError {}

impl From<String> for GrepqError {
    fn from(message: String) -> Self {
        GrepqError::new(message)
    }
}

impl From<&str> for GrepqError {
    fn from(message: &str) -> Self {
        GrepqError::new(message)
    }
}

impl From<io::Error> for GrepqError {
    fn from(e: io::Error) -> Self {
        GrepqError::io("I/O error", e)
    }
}

// Print an error to stderr in a style similar to clap's usage errors.
pub fn report(err: &GrepqError) {
    eprintln!("{} {}", "error:".red().bold(), err.message);
    if let Some(hint) = &err.hint {
        for (i, line) in hint.lines().enumerate() {
            if i == 0 {
                eprintln!("  {} {}", "hint:".cyan().bold(), line);
            } else {
                eprintln!("        {}", line);
            }
        }
    }
}

// Print a warning to stderr in the same style as `report`.
pub fn warn(message: &str) {
    eprintln!("{} {}", "warning:".yellow().bold(), message);
}
