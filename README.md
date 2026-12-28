# level

**"L" serisi** Wayland masaüstü ekosisteminin donanım OSD (*On-Screen Display*) aracı.  
Tamamen **saf Rust** ile yazılmış, **%100 tıklama geçirgen (click-through)**, odak çalmayan ve boşta **%0 CPU / ~4–5 MB RAM** tüketen `wlr-layer-shell-v1` tabanlı minimal OSD.

## Özellikler

* **Odak & Tıklama Yalıtımı:** `KeyboardInteractivity::None` ve boş `wl_region` sayesinde aktif pencereden odak çalmaz, fare tıklamalarını altındaki pencereye geçirir.
* **Sıfır-Gecikme & Boşta %0 CPU:** Tek iş parçacıklı `calloop` döngüsü; zaman aşımı dolduğunda yüzeyi yok edip tamamen uykuya geçer.
* **Yumuşak Geçişler:** Varsayılan `110 ms` açılış / `160 ms` kapanış opaklık animasyonu (önbelleğe alınmış `Pixmap` üzerinden); hızlı tuş tekrarında titremesiz yerinde güncelleme.
* **Tek İkili Mimarisi:** `level daemon` (`$XDG_RUNTIME_DIR/level.sock`, `File::try_lock` tek örnek kilidi) + anlık istemci alt komutları. Daemon kapalı olsa bile donanım eylemleri çalışmaya devam eder.
* **Pasif İzleyiciler (Faz 2):**
  * `pactl subscribe` ile harici ses/mikrofon değişikliklerini (Bluetooth kulaklık, durum çubuğu, tarayıcı) sıfır-polling izleme ve `400 ms` tekilleştirme.
  * `unsafe` kod olmadan `/sys/class/leds` üzerinden keşfedilen klavyelerde yalnızca `EV_LED` (`CapsLock` / `NumLock`) izleme.
* **Saf Rust Vektör Çizim:** `tiny-skia` + `ab_glyph` ile eksik font/kutucuk riski olmadan keskin ikonlar, HiDPI ölçekleme ve tam Türkçe karakter desteği.
* **İsteğe Bağlı TOML Yapılandırma:** `~/.config/level/config.toml` ile boyut, konum, süre, animasyon ve Soft-Edge Koyu Tema renkleri özelleştirilebilir.

## Kurulum

Gerekli sistem araçları (çalışma zamanı): `wpctl` (PipeWire/WirePlumber), `brightnessctl`, `playerctl`, `pactl` (isteğe bağlı pasif ses izleyicisi).

```bash
cargo build --release
install -Dm755 target/release/level ~/.local/bin/level
```

## Kullanım

```bash
# Arka plan servisi
level daemon
level daemon --config ~/.config/level/config.toml
level daemon --no-watch-audio --no-watch-leds

# Ses & Mikrofon (varsayılan adım: 5, tavan: %100; --allow-boost ile %150)
level volume up 5
level volume up 5 --allow-boost
level volume down 5
level volume mute
level mic mute

# Ekran Parlaklığı
level brightness up 5
level brightness down 5

# Medya (playerctl)
level media play-pause
level media next
level media prev
level media stop

# Manuel LED durumu
level capslock
level numlock

# Özel OSD olayı (betikler ve testler için)
level custom --icon volume_high --value 65 --label "65%"
level custom --icon volume_high --value 125 --label "125%" --accent warning
```

## Niri Entegrasyonu (`~/.config/niri/config.kdl`)

```kdl
spawn-at-startup "/home/undetox/.local/bin/level" "daemon"

binds {
    XF86AudioRaiseVolume       allow-when-locked=true { spawn "/home/undetox/.local/bin/level" "volume" "up" "5"; }
    Shift+XF86AudioRaiseVolume allow-when-locked=true { spawn "/home/undetox/.local/bin/level" "volume" "up" "5" "--allow-boost"; }
    XF86AudioLowerVolume       allow-when-locked=true { spawn "/home/undetox/.local/bin/level" "volume" "down" "5"; }
    XF86AudioMute              allow-when-locked=true { spawn "/home/undetox/.local/bin/level" "volume" "mute"; }
    XF86AudioMicMute           allow-when-locked=true { spawn "/home/undetox/.local/bin/level" "mic" "mute"; }

    XF86AudioPlay              allow-when-locked=true { spawn "/home/undetox/.local/bin/level" "media" "play-pause"; }
    XF86AudioPause             allow-when-locked=true { spawn "/home/undetox/.local/bin/level" "media" "play-pause"; }
    XF86AudioStop              allow-when-locked=true { spawn "/home/undetox/.local/bin/level" "media" "stop"; }
    XF86AudioPrev              allow-when-locked=true { spawn "/home/undetox/.local/bin/level" "media" "prev"; }
    XF86AudioNext              allow-when-locked=true { spawn "/home/undetox/.local/bin/level" "media" "next"; }

    XF86MonBrightnessUp        allow-when-locked=true { spawn "/home/undetox/.local/bin/level" "brightness" "up" "5"; }
    XF86MonBrightnessDown      allow-when-locked=true { spawn "/home/undetox/.local/bin/level" "brightness" "down" "5"; }
}
```

## Yapılandırma (`~/.config/level/config.toml`)

Dosya isteğe bağlıdır; tüm alanların varsayılan değerleri vardır:

```toml
position = "bottom"        # "bottom" | "top" | "center"
margin = 44
width = 224
height = 42
corner_radius = 12.0
bar_height = 5.0
font_size = 12.0
timeout_ms = 1500
fade_in_ms = 110           # 0 = anında açılış
fade_out_ms = 160          # 0 = anında kapanış
background_opacity = 0.88

[colors]
background = "#14161a"
border_normal = "#2d313b"
border_alert = "#e06c75"
track = "#1f2229"
fill_normal = "#d6b88d"
fill_muted = "#9aa0aa"
fill_warning = "#e06c75"
text_primary = "#e6e8ec"
text_secondary = "#9aa0aa"
icon_normal = "#e6e8ec"
icon_alert = "#e06c75"
```

## Geliştirme & Doğrulama

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Lisans

[MIT](LICENSE)
