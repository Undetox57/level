pub mod audio;
pub mod brightness;
pub mod leds;
pub mod media;

use std::fmt;
use std::io;
use std::process::Command;

#[derive(Debug)]
pub enum BackendError {
    CommandNotFound {
        program: &'static str,
    },
    CommandFailed {
        program: &'static str,
        detail: String,
    },
    ParseError {
        program: &'static str,
        detail: String,
    },
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CommandNotFound { program } => {
                write!(f, "'{program}' komutu sistemde bulunamadı")
            }
            Self::CommandFailed { program, detail } => {
                write!(f, "'{program}' komutu başarısız oldu: {detail}")
            }
            Self::ParseError { program, detail } => {
                write!(f, "'{program}' çıktısı ayrıştırılamadı: {detail}")
            }
        }
    }
}

impl std::error::Error for BackendError {}

pub(crate) fn run_command(program: &'static str, args: &[&str]) -> Result<String, BackendError> {
    let output = Command::new(program).args(args).output().map_err(|err| {
        if err.kind() == io::ErrorKind::NotFound {
            BackendError::CommandNotFound { program }
        } else {
            BackendError::CommandFailed {
                program,
                detail: err.to_string(),
            }
        }
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("çıkış kodu: {:?}", output.status.code())
        };
        return Err(BackendError::CommandFailed { program, detail });
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
