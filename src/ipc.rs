use std::env;
use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::protocol::{MAX_EVENT_LINE_BYTES, OsdEvent, ProtocolError};

const CLIENT_IO_TIMEOUT: Duration = Duration::from_millis(200);
const SERVER_READ_TIMEOUT: Duration = Duration::from_millis(100);
const SOCKET_FILENAME: &str = "level.sock";
const LOCK_FILENAME: &str = "level.lock";

#[derive(Debug)]
pub enum IpcError {
    AlreadyRunning,
    DaemonUnavailable(io::Error),
    Io(io::Error),
    Protocol(ProtocolError),
}

impl fmt::Display for IpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyRunning => f.write_str("level daemon zaten çalışıyor"),
            Self::DaemonUnavailable(err) => {
                write!(f, "level daemon erişilebilir değil: {err}")
            }
            Self::Io(err) => write!(f, "IPC G/Ç hatası: {err}"),
            Self::Protocol(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for IpcError {}

impl From<ProtocolError> for IpcError {
    fn from(value: ProtocolError) -> Self {
        Self::Protocol(value)
    }
}

pub fn runtime_dir() -> PathBuf {
    if let Some(dir) = env::var_os("XDG_RUNTIME_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    env::temp_dir()
}

pub fn default_socket_path() -> PathBuf {
    runtime_dir().join(SOCKET_FILENAME)
}

pub fn lock_path_for_socket(socket_path: &Path) -> PathBuf {
    socket_path.with_file_name(LOCK_FILENAME)
}

pub struct SingleInstanceGuard {
    _lock_file: File,
    socket_path: PathBuf,
}

impl SingleInstanceGuard {
    pub fn acquire(socket_path: &Path) -> Result<Self, IpcError> {
        if let Some(parent) = socket_path.parent() {
            fs::create_dir_all(parent).map_err(IpcError::Io)?;
        }

        let lock_path = lock_path_for_socket(socket_path);
        let lock_file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(IpcError::Io)?;

        match lock_file.try_lock() {
            Ok(()) => Ok(Self {
                _lock_file: lock_file,
                socket_path: socket_path.to_path_buf(),
            }),
            Err(TryLockError::WouldBlock) => Err(IpcError::AlreadyRunning),
            Err(TryLockError::Error(err)) => Err(IpcError::Io(err)),
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket_path);
    }
}

pub fn bind_listener(socket_path: &Path) -> Result<(SingleInstanceGuard, UnixListener), IpcError> {
    let guard = SingleInstanceGuard::acquire(socket_path)?;

    // Exclusive lock is held, so any leftover socket file is stale and safe to remove.
    match fs::remove_file(socket_path) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(IpcError::Io(err)),
    }

    let listener = UnixListener::bind(socket_path).map_err(IpcError::Io)?;
    listener.set_nonblocking(true).map_err(IpcError::Io)?;
    Ok((guard, listener))
}

pub fn send_event(socket_path: &Path, event: &OsdEvent) -> Result<(), IpcError> {
    let payload = event.to_ndjson_line()?;
    let mut stream = UnixStream::connect(socket_path).map_err(|err| match err.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => {
            IpcError::DaemonUnavailable(err)
        }
        _ => IpcError::Io(err),
    })?;

    stream
        .set_write_timeout(Some(CLIENT_IO_TIMEOUT))
        .map_err(IpcError::Io)?;
    stream.write_all(payload.as_bytes()).map_err(IpcError::Io)?;
    stream.flush().map_err(IpcError::Io)?;
    Ok(())
}

pub fn read_events_from_stream(stream: UnixStream) -> Vec<OsdEvent> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(SERVER_READ_TIMEOUT));

    let limited = stream.take((MAX_EVENT_LINE_BYTES * 4) as u64);
    let reader = BufReader::new(limited);
    let mut events = Vec::new();

    for line in reader.lines() {
        let Ok(line) = line else {
            break;
        };
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(event) = OsdEvent::from_ndjson_line(&line) {
            events.push(event);
        }
    }

    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{AccentMode, IconKind};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_test_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("level-ipc-test-{tag}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn single_instance_lock_blocks_second_daemon_and_cleans_stale_socket() {
        let dir = unique_test_dir("lock");
        let sock = dir.join("level.sock");

        // Create a stale file at socket path before binding.
        fs::write(&sock, b"stale").unwrap();

        let (guard, listener) = bind_listener(&sock).unwrap();
        assert!(matches!(
            SingleInstanceGuard::acquire(&sock),
            Err(IpcError::AlreadyRunning)
        ));

        let event = OsdEvent {
            icon: IconKind::VolumeHigh,
            value: Some(80),
            max_value: 100,
            label: String::from("80%"),
            accent: AccentMode::Normal,
            timeout_ms: Some(1500),
        };
        send_event(&sock, &event).unwrap();

        let (stream, _) = listener.accept().unwrap();
        let received = read_events_from_stream(stream);
        assert_eq!(received, vec![event]);

        drop(listener);
        drop(guard);
        assert!(!sock.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn send_event_reports_unavailable_when_daemon_is_absent() {
        let dir = unique_test_dir("missing");
        let sock = dir.join("missing.sock");
        let event = OsdEvent::from_brightness(50);

        assert!(matches!(
            send_event(&sock, &event),
            Err(IpcError::DaemonUnavailable(_))
        ));

        let _ = fs::remove_dir_all(&dir);
    }
}
