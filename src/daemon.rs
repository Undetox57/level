use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use calloop::{
    EventLoop, Interest, LoopHandle, Mode, PostAction, RegistrationToken,
    channel::{self, Event as ChannelEvent},
    generic::Generic,
    timer::{TimeoutAction, Timer},
};
use calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::{
    compositor::CompositorHandler,
    delegate_dispatch2, delegate_registry,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::wlr_layer::{LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
    shm::{Shm, ShmHandler},
};
use wayland_client::{
    Connection, QueueHandle,
    protocol::{wl_output, wl_surface},
};

use crate::config::Config;
use crate::ipc::{self, IpcError};
use crate::protocol::{AccentMode, IconKind, OsdEvent};
use crate::render::Renderer;
use crate::watchers::audio::spawn_audio_watcher;
use crate::watchers::leds::{LedTracker, register_led_watchers};
use crate::wayland::{WaylandError, WaylandOsd};

const WATCHER_DEDUP_WINDOW: Duration = Duration::from_millis(400);
const FADE_OUT_SAFETY_PAD_MS: u64 = 250;

#[derive(Debug, Clone)]
pub struct DaemonOptions {
    pub watch_audio: bool,
    pub watch_leds: bool,
    pub config_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EventOrigin {
    Ipc,
    Watcher,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EventKey {
    icon: IconKind,
    value: Option<u16>,
    label: String,
    accent: AccentMode,
}

impl EventKey {
    fn from_event(event: &OsdEvent) -> Self {
        Self {
            icon: event.icon,
            value: event.value,
            label: event.label.clone(),
            accent: event.accent,
        }
    }
}

#[derive(Debug)]
pub enum DaemonError {
    AlreadyRunning,
    Ipc(IpcError),
    Wayland(WaylandError),
    EventLoop(String),
}

impl fmt::Display for DaemonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyRunning => f.write_str("level daemon zaten çalışıyor"),
            Self::Ipc(err) => write!(f, "{err}"),
            Self::Wayland(err) => write!(f, "{err}"),
            Self::EventLoop(err) => write!(f, "olay döngüsü hatası: {err}"),
        }
    }
}

impl std::error::Error for DaemonError {}

pub(crate) struct DaemonState {
    osd: WaylandOsd,
    qh: QueueHandle<Self>,
    loop_handle: LoopHandle<'static, Self>,
    hide_timer: Option<RegistrationToken>,
    safety_timer: Option<RegistrationToken>,
    last_presented: Option<(EventKey, Instant)>,
    pub(crate) led_tracker: LedTracker,
}

impl DaemonState {
    pub(crate) fn present_event(&mut self, event: OsdEvent, origin: EventOrigin) {
        let now = Instant::now();
        let key = EventKey::from_event(&event);

        // İstemci (IPC) komutuyla zaten az önce gösterilmiş bir olayı pasif izleyici tekrar etmesin.
        if origin == EventOrigin::Watcher
            && let Some((prev_key, prev_time)) = &self.last_presented
            && prev_key == &key
            && now.duration_since(*prev_time) < WATCHER_DEDUP_WINDOW
        {
            return;
        }
        self.last_presented = Some((key, now));

        self.cancel_timers();

        let timeout_ms = event.effective_timeout_ms(self.osd.default_timeout_ms());
        self.osd.show_event(&self.qh, event);

        let timer = Timer::from_duration(Duration::from_millis(timeout_ms));
        if let Ok(token) = self
            .loop_handle
            .insert_source(timer, |_, _, state: &mut Self| {
                state.hide_timer = None;
                state.begin_hide();
                TimeoutAction::Drop
            })
        {
            self.hide_timer = Some(token);
        }
    }

    fn begin_hide(&mut self) {
        if self.osd.start_hide(&self.qh) {
            // Ekran kilitli/uykudayken frame callback gelmezse yüzeyin asılı kalmasını önle.
            let safety_ms = self
                .osd
                .fade_out_ms()
                .saturating_add(FADE_OUT_SAFETY_PAD_MS);
            let safety = Timer::from_duration(Duration::from_millis(safety_ms));
            if let Ok(token) = self
                .loop_handle
                .insert_source(safety, |_, _, state: &mut Self| {
                    state.safety_timer = None;
                    state.osd.hide_now();
                    TimeoutAction::Drop
                })
            {
                self.safety_timer = Some(token);
            }
        }
    }

    fn cancel_safety_timer(&mut self) {
        if let Some(token) = self.safety_timer.take() {
            self.loop_handle.remove(token);
        }
    }

    fn cancel_timers(&mut self) {
        if let Some(token) = self.hide_timer.take() {
            self.loop_handle.remove(token);
        }
        self.cancel_safety_timer();
    }
}

pub fn run(socket_path: &Path, options: DaemonOptions) -> Result<(), DaemonError> {
    let (_guard, listener) = ipc::bind_listener(socket_path).map_err(|err| match err {
        IpcError::AlreadyRunning => DaemonError::AlreadyRunning,
        other => DaemonError::Ipc(other),
    })?;

    let config = Config::load(options.config_path.as_deref());
    let renderer = Renderer::new(config.to_theme());
    let (osd, conn, event_queue) = WaylandOsd::connect(renderer).map_err(DaemonError::Wayland)?;
    let qh = event_queue.handle();

    let mut event_loop: EventLoop<'static, DaemonState> =
        EventLoop::try_new().map_err(|err| DaemonError::EventLoop(err.to_string()))?;
    let loop_handle = event_loop.handle();

    WaylandSource::new(conn, event_queue)
        .insert(loop_handle.clone())
        .map_err(|err| DaemonError::EventLoop(err.to_string()))?;

    let (event_tx, event_rx) = channel::channel::<OsdEvent>();
    loop_handle
        .insert_source(event_rx, |msg, _, state: &mut DaemonState| {
            if let ChannelEvent::Msg(event) = msg {
                state.present_event(event, EventOrigin::Watcher);
            }
        })
        .map_err(|err| DaemonError::EventLoop(err.to_string()))?;

    let ipc_source = Generic::new(listener, Interest::READ, Mode::Level);
    loop_handle
        .insert_source(ipc_source, |_, listener, state: &mut DaemonState| {
            loop {
                match listener.accept() {
                    Ok((stream, _)) => {
                        for event in ipc::read_events_from_stream(stream) {
                            state.present_event(event, EventOrigin::Ipc);
                        }
                    }
                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                    Err(_) => break,
                }
            }
            Ok(PostAction::Continue)
        })
        .map_err(|err| DaemonError::EventLoop(err.to_string()))?;

    if options.watch_audio {
        spawn_audio_watcher(event_tx);
    }
    if options.watch_leds {
        register_led_watchers(&loop_handle);
    }

    let mut state = DaemonState {
        osd,
        qh,
        loop_handle,
        hide_timer: None,
        safety_timer: None,
        last_presented: None,
        led_tracker: LedTracker::from_sysfs(),
    };

    loop {
        event_loop
            .dispatch(None, &mut state)
            .map_err(|err| DaemonError::EventLoop(err.to_string()))?;
    }
}

impl CompositorHandler for DaemonState {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        new_factor: i32,
    ) {
        self.osd
            .handle_scale_factor_changed(qh, surface, new_factor);
    }

    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_transform: wl_output::Transform,
    ) {
    }

    fn frame(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
        if self.osd.handle_frame(qh, surface) {
            self.cancel_safety_timer();
        }
    }

    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for DaemonState {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.osd.output_state
    }

    fn new_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }

    fn update_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }

    fn output_destroyed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }
}

impl LayerShellHandler for DaemonState {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, layer: &LayerSurface) {
        self.cancel_timers();
        self.osd.handle_closed(layer);
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        self.osd.handle_configure(qh, layer, configure);
    }
}

impl ShmHandler for DaemonState {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.osd.shm
    }
}

impl ProvidesRegistryState for DaemonState {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.osd.registry_state
    }
    registry_handlers![OutputState];
}

delegate_registry!(DaemonState);
delegate_dispatch2!(DaemonState);
