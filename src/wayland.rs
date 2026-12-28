use std::fmt;
use std::time::{Duration, Instant};

use smithay_client_toolkit::{
    compositor::{CompositorState, FrameCallbackData, Region},
    output::OutputState,
    registry::RegistryState,
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerSurface, LayerSurfaceConfigure,
        },
    },
    shm::{Shm, slot::SlotPool},
};
use tiny_skia::Pixmap;
use wayland_client::{
    Connection, EventQueue, QueueHandle,
    globals::{GlobalList, registry_queue_init},
    protocol::{wl_shm, wl_surface},
};

use crate::daemon::DaemonState;
use crate::protocol::OsdEvent;
use crate::render::{Renderer, copy_pixmap_to_argb8888, theme::Position};

const LAYER_NAMESPACE: &str = "level";

#[derive(Debug)]
pub enum WaylandError {
    Connect(String),
    Globals(String),
    MissingGlobal(&'static str),
    ShmPool(String),
}

impl fmt::Display for WaylandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect(err) => write!(f, "Wayland oturumuna bağlanılamadı: {err}"),
            Self::Globals(err) => write!(f, "Wayland global listesi alınamadı: {err}"),
            Self::MissingGlobal(name) => {
                write!(f, "gerekli Wayland protokolü bulunamadı: {name}")
            }
            Self::ShmPool(err) => write!(f, "Wayland SHM bellek havuzu oluşturulamadı: {err}"),
        }
    }
}

impl std::error::Error for WaylandError {}

#[derive(Debug, Clone, Copy)]
enum FadePhase {
    FadingIn {
        started: Instant,
        from: f32,
        duration: Duration,
    },
    Visible,
    FadingOut {
        started: Instant,
        from: f32,
        duration: Duration,
    },
}

impl FadePhase {
    fn opacity_at(&self, now: Instant) -> (f32, bool) {
        match *self {
            Self::Visible => (1.0, false),
            Self::FadingIn {
                started,
                from,
                duration,
            } => {
                if duration.is_zero() {
                    return (1.0, true);
                }
                let t = (now.saturating_duration_since(started).as_secs_f32()
                    / duration.as_secs_f32())
                .clamp(0.0, 1.0);
                // Yumuşak ease-out cubic
                let eased = 1.0 - (1.0 - t).powi(3);
                let opacity = from + (1.0 - from) * eased;
                (opacity.clamp(0.0, 1.0), t >= 1.0)
            }
            Self::FadingOut {
                started,
                from,
                duration,
            } => {
                if duration.is_zero() {
                    return (0.0, true);
                }
                let t = (now.saturating_duration_since(started).as_secs_f32()
                    / duration.as_secs_f32())
                .clamp(0.0, 1.0);
                // Yumuşak ease-in quad
                let eased = 1.0 - (t * t);
                let opacity = from * eased;
                (opacity.clamp(0.0, 1.0), t >= 1.0)
            }
        }
    }
}

struct ActiveSurface {
    layer: LayerSurface,
    configured: bool,
    scale: i32,
    phase: FadePhase,
    frame_pending: bool,
}

pub struct WaylandOsd {
    conn: Connection,
    pub registry_state: RegistryState,
    pub output_state: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    pub shm: Shm,
    pool: SlotPool,
    renderer: Renderer,
    active: Option<ActiveSurface>,
    current_event: Option<OsdEvent>,
    cached_pixmap: Option<Pixmap>,
}

impl WaylandOsd {
    pub fn connect(
        renderer: Renderer,
    ) -> Result<(Self, Connection, EventQueue<DaemonState>), WaylandError> {
        let conn =
            Connection::connect_to_env().map_err(|err| WaylandError::Connect(err.to_string()))?;
        let (globals, event_queue) = registry_queue_init::<DaemonState>(&conn)
            .map_err(|err| WaylandError::Globals(err.to_string()))?;
        let qh = event_queue.handle();

        let osd = Self::from_globals(conn.clone(), &globals, &qh, renderer)?;
        Ok((osd, conn, event_queue))
    }

    fn from_globals(
        conn: Connection,
        globals: &GlobalList,
        qh: &QueueHandle<DaemonState>,
        renderer: Renderer,
    ) -> Result<Self, WaylandError> {
        let compositor = CompositorState::bind(globals, qh)
            .map_err(|_| WaylandError::MissingGlobal("wl_compositor"))?;
        let layer_shell = LayerShell::bind(globals, qh)
            .map_err(|_| WaylandError::MissingGlobal("zwlr_layer_shell_v1"))?;
        let shm = Shm::bind(globals, qh).map_err(|_| WaylandError::MissingGlobal("wl_shm"))?;

        let theme = renderer.theme();
        // 2x HiDPI çift tamponlama için yeterli başlangıç havuzu
        let initial_bytes = (theme.width as usize) * (theme.height as usize) * 4 * 4;
        let pool = SlotPool::new(initial_bytes, &shm)
            .map_err(|err| WaylandError::ShmPool(err.to_string()))?;

        Ok(Self {
            conn,
            registry_state: RegistryState::new(globals),
            output_state: OutputState::new(globals, qh),
            compositor,
            layer_shell,
            shm,
            pool,
            renderer,
            active: None,
            current_event: None,
            cached_pixmap: None,
        })
    }

    pub fn default_timeout_ms(&self) -> u64 {
        self.renderer.theme().default_timeout_ms
    }

    pub fn fade_out_ms(&self) -> u64 {
        self.renderer.theme().fade_out_ms
    }

    pub fn show_event(&mut self, qh: &QueueHandle<DaemonState>, event: OsdEvent) {
        self.current_event = Some(event);
        self.cached_pixmap = None;

        let fade_in_ms = self.renderer.theme().fade_in_ms;

        if let Some(active) = &mut self.active {
            // Hızlı tuş tekrarında mevcut yüzeyi yok etmeden yerinde güncelle (sıfır titreme)
            if matches!(active.phase, FadePhase::FadingOut { .. }) {
                let now = Instant::now();
                let (current_opacity, _) = active.phase.opacity_at(now);
                active.phase = if fade_in_ms > 0 && current_opacity < 0.99 {
                    let remaining = ((1.0 - current_opacity) * fade_in_ms as f32).round() as u64;
                    FadePhase::FadingIn {
                        started: now,
                        from: current_opacity,
                        duration: Duration::from_millis(remaining.max(16)),
                    }
                } else {
                    FadePhase::Visible
                };
            }
            if active.configured {
                self.redraw(qh);
            }
            return;
        }

        let surface = self.compositor.create_surface(qh);

        // Boş wl_region: %100 tıklama geçirgen (click-through)
        if let Ok(empty_region) = Region::new(&self.compositor) {
            surface.set_input_region(Some(empty_region.wl_region()));
        }

        let theme = self.renderer.theme();
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Overlay,
            Some(LAYER_NAMESPACE),
            None,
        );

        match theme.position {
            Position::Bottom => {
                layer.set_anchor(Anchor::BOTTOM);
                layer.set_margin(0, 0, theme.margin, 0);
            }
            Position::Top => {
                layer.set_anchor(Anchor::TOP);
                layer.set_margin(theme.margin, 0, 0, 0);
            }
            Position::Center => {
                layer.set_anchor(Anchor::empty());
                layer.set_margin(0, 0, 0, 0);
            }
        }

        layer.set_exclusive_zone(0);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_size(theme.width, theme.height);
        layer.commit();

        self.active = Some(ActiveSurface {
            layer,
            configured: false,
            scale: 1,
            phase: FadePhase::Visible,
            frame_pending: false,
        });
        let _ = self.conn.flush();
    }

    /// Yumuşak kapanış başlatır. `fade_out_ms == 0` ise yüzeyi anında yok eder.
    /// Kapanış animasyonu başlatıldıysa `true`, yüzey hemen yok edildiyse `false` döndürür.
    pub fn start_hide(&mut self, qh: &QueueHandle<DaemonState>) -> bool {
        let fade_out_ms = self.renderer.theme().fade_out_ms;
        if fade_out_ms == 0 {
            self.hide_now();
            return false;
        }

        let Some(active) = &mut self.active else {
            return false;
        };
        if !active.configured {
            self.hide_now();
            return false;
        }

        let now = Instant::now();
        let (current_opacity, _) = active.phase.opacity_at(now);
        if current_opacity <= 0.01 {
            self.hide_now();
            return false;
        }

        active.phase = FadePhase::FadingOut {
            started: now,
            from: current_opacity,
            duration: Duration::from_millis(fade_out_ms),
        };
        self.redraw(qh);
        true
    }

    pub fn hide_now(&mut self) {
        if self.active.take().is_some() {
            self.current_event = None;
            self.cached_pixmap = None;
            let _ = self.conn.flush();
        }
    }

    pub fn handle_configure(
        &mut self,
        qh: &QueueHandle<DaemonState>,
        layer: &LayerSurface,
        _configure: LayerSurfaceConfigure,
    ) {
        let matches = self
            .active
            .as_ref()
            .is_some_and(|active| active.layer.wl_surface() == layer.wl_surface());
        if !matches {
            return;
        }

        let fade_in_ms = self.renderer.theme().fade_in_ms;
        if let Some(active) = &mut self.active {
            let was_configured = active.configured;
            active.configured = true;
            if !was_configured {
                active.phase = if fade_in_ms > 0 {
                    FadePhase::FadingIn {
                        started: Instant::now(),
                        from: 0.0,
                        duration: Duration::from_millis(fade_in_ms),
                    }
                } else {
                    FadePhase::Visible
                };
            }
        }
        self.redraw(qh);
    }

    /// Wayland `frame` geri çağrısını işler. Yüzey kapanıp yok edildiyse `true` döndürür.
    pub fn handle_frame(
        &mut self,
        qh: &QueueHandle<DaemonState>,
        surface: &wl_surface::WlSurface,
    ) -> bool {
        let matches = self
            .active
            .as_ref()
            .is_some_and(|active| active.layer.wl_surface() == surface);
        if !matches {
            return false;
        }

        if let Some(active) = &mut self.active {
            active.frame_pending = false;
            if matches!(active.phase, FadePhase::Visible) {
                return false;
            }
        }

        self.redraw(qh)
    }

    pub fn handle_closed(&mut self, layer: &LayerSurface) {
        let matches = self
            .active
            .as_ref()
            .is_some_and(|active| active.layer.wl_surface() == layer.wl_surface());
        if matches {
            self.active = None;
            self.current_event = None;
            self.cached_pixmap = None;
        }
    }

    pub fn handle_scale_factor_changed(
        &mut self,
        qh: &QueueHandle<DaemonState>,
        surface: &wl_surface::WlSurface,
        new_factor: i32,
    ) {
        let clamped = new_factor.max(1);
        let should_redraw = if let Some(active) = &mut self.active {
            if active.layer.wl_surface() == surface && active.scale != clamped {
                active.scale = clamped;
                surface.set_buffer_scale(clamped);
                self.cached_pixmap = None;
                active.configured
            } else {
                false
            }
        } else {
            false
        };

        if should_redraw {
            self.redraw(qh);
        }
    }

    /// Mevcut kareyi çizer. Kapanış animasyonu tamamlanıp yüzey yok edildiyse `true` döndürür.
    fn redraw(&mut self, qh: &QueueHandle<DaemonState>) -> bool {
        let now = Instant::now();
        let (scale, phase, opacity, done) = {
            let Some(active) = &self.active else {
                return false;
            };
            let (opacity, done) = active.phase.opacity_at(now);
            (active.scale.max(1), active.phase, opacity, done)
        };

        if done && matches!(phase, FadePhase::FadingOut { .. }) {
            self.hide_now();
            return true;
        }

        let need_next_frame = match phase {
            FadePhase::FadingIn { .. } => {
                if done {
                    if let Some(active) = &mut self.active {
                        active.phase = FadePhase::Visible;
                    }
                    false
                } else {
                    true
                }
            }
            FadePhase::FadingOut { .. } => true,
            FadePhase::Visible => false,
        };

        if self.cached_pixmap.is_none() {
            let Some(event) = &self.current_event else {
                return false;
            };
            self.cached_pixmap = self.renderer.render(event, scale as u32);
        }

        let Some(pixmap) = &self.cached_pixmap else {
            return false;
        };

        let width_px = pixmap.width() as i32;
        let height_px = pixmap.height() as i32;
        let stride = width_px * 4;

        let Ok((buffer, canvas)) =
            self.pool
                .create_buffer(width_px, height_px, stride, wl_shm::Format::Argb8888)
        else {
            return false;
        };

        copy_pixmap_to_argb8888(pixmap, canvas, opacity);

        if let Some(active) = &mut self.active {
            let wl_surface = active.layer.wl_surface();
            wl_surface.set_buffer_scale(scale);
            wl_surface.damage_buffer(0, 0, width_px, height_px);
            if need_next_frame && !active.frame_pending {
                wl_surface.frame(qh, FrameCallbackData(wl_surface.clone()));
                active.frame_pending = true;
            }
            if buffer.attach_to(wl_surface).is_ok() {
                active.layer.commit();
                let _ = self.conn.flush();
            }
        }

        false
    }
}
