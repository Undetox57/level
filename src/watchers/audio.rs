use std::io::{self, BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use calloop::channel::Sender;

use crate::backend::audio::{self, AudioState};
use crate::protocol::OsdEvent;

const PACTL: &str = "pactl";
const INITIAL_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioWatchTrigger {
    Sink,
    Source,
    Server,
}

/// `pactl subscribe` satırını sınıflandırır; ilgisiz olayları (ör. client, module, sink-input) eler.
pub fn classify_pactl_line(line: &str) -> Option<AudioWatchTrigger> {
    let trimmed = line.trim();
    if !trimmed.starts_with("Event 'change'") {
        return None;
    }

    if trimmed.contains(" on sink #") {
        Some(AudioWatchTrigger::Sink)
    } else if trimmed.contains(" on source #") {
        Some(AudioWatchTrigger::Source)
    } else if trimmed.contains(" on server #") {
        Some(AudioWatchTrigger::Server)
    } else {
        None
    }
}

struct ChildKillGuard(Child);

impl Drop for ChildKillGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// PipeWire/PulseAudio olaylarını sıfır-polling ile (`pactl subscribe`) arka planda izler.
/// Yalnızca ses seviyesi veya susturma durumu gerçekten değiştiğinde OSD olayı gönderir.
pub fn spawn_audio_watcher(tx: Sender<OsdEvent>) {
    let _ = thread::Builder::new()
        .name(String::from("level-audio-watch"))
        .spawn(move || run_audio_watcher(tx));
}

fn run_audio_watcher(tx: Sender<OsdEvent>) {
    let mut last_sink: Option<AudioState> = audio::get_volume_state().ok();
    let mut last_mic_muted: Option<bool> = audio::get_mic_state().ok().map(|s| s.muted);
    let mut backoff = INITIAL_BACKOFF;

    loop {
        let child = match Command::new(PACTL)
            .arg("subscribe")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return,
            Err(_) => {
                thread::sleep(backoff);
                backoff = (backoff * 2).min(MAX_BACKOFF);
                continue;
            }
        };

        let mut guard = ChildKillGuard(child);
        let Some(stdout) = guard.0.stdout.take() else {
            return;
        };

        // Bağlantı kurulduğunda mevcut durumu sessizce senkronize et (açılışta sahte OSD çıkmasın).
        if let Ok(state) = audio::get_volume_state() {
            last_sink = Some(state);
        }
        if let Ok(state) = audio::get_mic_state() {
            last_mic_muted = Some(state.muted);
        }
        backoff = INITIAL_BACKOFF;

        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            let Ok(line) = line else {
                break;
            };
            let Some(trigger) = classify_pactl_line(&line) else {
                continue;
            };

            if matches!(trigger, AudioWatchTrigger::Sink | AudioWatchTrigger::Server)
                && let Ok(state) = audio::get_volume_state()
                && last_sink != Some(state)
            {
                last_sink = Some(state);
                if tx
                    .send(OsdEvent::from_volume(state.percent, state.muted))
                    .is_err()
                {
                    return;
                }
            }

            if matches!(
                trigger,
                AudioWatchTrigger::Source | AudioWatchTrigger::Server
            ) && let Ok(state) = audio::get_mic_state()
                && last_mic_muted != Some(state.muted)
            {
                last_mic_muted = Some(state.muted);
                if tx.send(OsdEvent::from_mic(state.muted)).is_err() {
                    return;
                }
            }
        }

        // PipeWire yeniden başlatılırsa kısa bir bekleme sonrası tekrar bağlan.
        thread::sleep(backoff);
        backoff = (backoff * 2).min(MAX_BACKOFF);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_relevant_pactl_subscribe_lines() {
        assert_eq!(
            classify_pactl_line("Event 'change' on sink #48\n"),
            Some(AudioWatchTrigger::Sink)
        );
        assert_eq!(
            classify_pactl_line("Event 'change' on source #52\n"),
            Some(AudioWatchTrigger::Source)
        );
        assert_eq!(
            classify_pactl_line("Event 'change' on server #0\n"),
            Some(AudioWatchTrigger::Server)
        );
        assert_eq!(
            classify_pactl_line("Event 'change' on sink-input #91\n"),
            None
        );
        assert_eq!(classify_pactl_line("Event 'new' on client #12\n"), None);
    }
}
