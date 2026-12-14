# PipeWire Per-Application Audio Capture, Media Ingest, and Tauri v2 Wayland Playback

- **Ticket**: [#3 — PipeWire Per-App Audio Capture and Tauri Wayland Media Scrubbing](https://github.com/diononline-un/voice-harness/issues/3)
- **Date**: 2026-12-14
- **Environment verified against**: Arch Linux (CachyOS x86_64, Wayland/`niri`), `pipewire 1:1.6.12-1`, `wireplumber 0.5.21-1.1`, `webkit2gtk-4.1 2.54.4-1`, `gstreamer 1.28.9-3` (`gst-plugins-{base,good,bad,ugly}`, `gst-libav`), `ffmpeg 2:9.1-2.1`, `clang 23.1.7-2`, `pipewire` crate `0.10.1`, `tauri` crate `2.12.7`, `wry` crate `0.57.3`.

---

## Executive Summary & Architectural Decisions for E1

1. **Per-app PipeWire discovery & dual-track capture**:
   - Use native **`pipewire = "0.10"`** (`pipewire-rs`) behind our Rust capture trait (`ADR-0001`), **not** `cpal`, `pw-record`, or GStreamer subprocesses.
   - **Identity resolution for Source Rules** MUST bind **both** `pw::node::Node` and its owning `pw::client::Client` (`client.id`) and wait for `.info(...)` callbacks: PipeWire `Registry` `global` events publish only a reduced property subset, Electron/Chromium WebRTC apps (such as Discord voice calls) set `application.name = "WEBRTC VoiceEngine"` and `node.name = "WEBRTC VoiceEngine"` while only `application.process.binary = "Discord"` identifies the app, and Flatpak apps publish their tamper-proof ID (`pipewire.access.portal.app_id`) on the `Client` object rather than the `Node`.
   - **Non-disruptive per-app capture** MUST use a private virtual mixer node (`adapter` factory with `factory.name = "support.null-audio-sink"`, `media.class = "Stream/Input/Audio"`, `node.virtual = "true"`, `object.linger = "false"`) plus dynamic `link-factory` links (`object.linger = "false"`, `link.passive = "true"`) from every matching `Stream/Output/Audio` node's output ports, paired with a simultaneous microphone `pw::stream::Stream`. Do **not** set `stream.capture.sink = "true"` when targeting an application `Stream/Output/Audio` by name (WirePlumber rejects the direction mismatch or falls back to full desktop sink audio).
   - **Dual-track live format**: Capture at the PipeWire graph's native **48 kHz** into a crash-safe, page-flushed **2-channel Ogg Opus (`.opus`)** container (`Ch0` = Microphone / local speaker, `Ch1` = Application / remote speakers; ~35–43 MB/hour at 96 kbps) using lock-free SPSC ring buffers from RT `process()` callbacks aligned via `pw_stream_get_time_n` / `SPA_IO_Position`. Route `<audio>` playback through a Web Audio `ChannelSplitterNode(2)` + dual `GainNode` mono-mix stage so dual-track **Capture-Meeting** items play centered in both ears while enabling instant per-speaker mute/solo.
2. **Audio & video Capture ingest + waveform peaks**:
   - **Primary fast path**: Reuse `cjpais/Handy`'s MIT in-process Rust pipeline (`symphonia = "0.5.5"` with `aac`, `alac`, `isomp4`, `mkv`, `mp3`, `ogg`, `pcm`, `vorbis`, `wav`, `flac` + `symphonia-adapter-libopus = "0.2.9"` + `rubato = "5"`), extended to preserve 2 channels for dual-track **Capture-Meeting** inputs and to compute **50 ms (`20 Hz`) quantized `u8` waveform peak arrays** in the same decode pass (~70 KiB/hour mono, ~141 KiB/hour dual-track, stored in SQLite so visual scrubbing and talk-time bars survive **Retention Policy** media deletion).
   - **Fallback path**: Spawn system `ffmpeg` CLI (`ffmpeg -nostdin -v error -i <path> -vn -ac <1|2> -ar 16000 -f f32le pipe:1`) **only** when `symphonia` returns `Unsupported` (e.g., AC-3/E-AC-3, implicit HE-AAC SBR, or multi-audio-stream `.mkv`/`.mp4`). Never link `ffmpeg-next` C FFI (`libavcodec.so` SONAME churn on rolling Arch Linux).
3. **Tauri v2 + WebKitGTK playback & scrubbing on Linux/Wayland**:
   - **Do NOT use Tauri's built-in `protocol-asset` (`asset://` / `convertFileSrc`) for `<audio>` or `<video>` Capture playback.** Primary-source inspection of `tauri 2.12.7`, `wry 0.57.3`, and WebKit's `WebKitWebSourceGStreamer.cpp` proves two severe Linux bugs: (a) WebKitGTK sends **no `Range` header** on initial request `R1`, causing `protocol-asset` to `read_to_end` and duplicate the **entire multi-GB video file in RAM** (`Vec<u8>` + `glib::Bytes`), and (b) on seeks (`Range: bytes=P-`), `protocol-asset` truncates responses to `MAX_LEN = 1000 * 1024` (~1 MB), which `WebKitWebSourceGStreamer.cpp` misinterprets as total file size `P + 1 MB` and terminates with premature `GST_FLOW_EOS` ~1 MB after every scrub.
   - **Serve Capture media over an in-process `127.0.0.1:<ephemeral_port>` async HTTP range server** (`tokio::net::TcpListener`, gated by a 256-bit per-launch capability token and SQLite **Capture** ID lookup) streaming 64 KiB file chunks with proper `Accept-Ranges: bytes`, un-truncated `206 Partial Content`, and TCP backpressure.
   - **Wayland renderer policy**: Apply `cjpais/Handy`'s `webkit_renderer.rs` policy before GTK init — set `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1` on WebKitGTK `>= 2.54` (preserving damage-tracked compositing without DMA-BUF GPU crashes) and `WEBKIT_DISABLE_DMABUF_RENDERER=1` on `< 2.54`, unless overridden by the user's environment.

---

## 1. Per-Application PipeWire Discovery & Dual-Track Capture

### 1.1 PipeWire Graph Metadata & Stable Identity for Source Rules

In PipeWire (`keys.h` in `libpipewire 1:1.6.12-1`), active application playback streams are `PipeWire:Interface:Node` objects with `media.class == "Stream/Output/Audio"`, while physical/virtual microphones are `Audio/Source` and speakers/headsets are `Audio/Sink`.

Direct inspection of `pw-dump`, `/usr/include/pipewire-0.3/pipewire/keys.h`, `dimtpap/obs-pipewire-audio-capture`, and live desktop streams on Arch Linux (`pipewire 1.6.12`, `wireplumber 0.5.21`) reveals **three critical traps** for **Source Rules**:

1. **`Registry` `global` events omit most application properties**:
   When listening via `pw::registry::Registry`, `GlobalObject::props` only includes router-level keys (`media.class`, `node.name`, `object.serial`, `client.id`). Full properties (`application.process.binary`, `application.id`, `application.icon-name`) are only delivered asynchronously after binding `pw::node::Node` (`.info(...)`) and `pw::client::Client` (`.info(...)` using `client.id`).
2. **Chromium / Electron WebRTC masks `application.name` and `node.name`**:
   Live `pw-dump` inspection on this machine during an active Discord session shows four separate `pipewire-pulse` clients for Discord (`discord`, `discord_hardware_mute`, and two `WEBRTC VoiceEngine` clients). On the actual voice stream node (`id: 174`), **both** `application.name` and `node.name` are generic Chromium WebRTC strings:
   ```json
   {
     "application.name": "WEBRTC VoiceEngine",
     "application.process.binary": "Discord",
     "application.process.id": 68882,
     "client.api": "pipewire-pulse",
     "client.id": 186,
     "media.class": "Stream/Output/Audio",
     "node.name": "WEBRTC VoiceEngine",
     "object.serial": 101715
   }
   ```
   Meanwhile, Google Chrome (`application.name = "Google Chrome"`, `application.process.binary = "chrome"`) and Brave (`application.name = "Brave"`, `application.process.binary = "brave"`) also use Chromium's audio stack. Matching solely on `application.name` or `node.name` misclassifies Discord calls as `"WEBRTC VoiceEngine"` and fails to distinguish Electron WebRTC apps.
3. **Flatpak / sandboxed apps omit binary metadata on the `Node` and place verified identity on the `Client`**:
   Sandboxed Flatpak clients often publish only `application.name` and `client.id` on the stream `Node`, while PipeWire's security context attaches `pipewire.access.portal.app_id` (e.g., `com.discordapp.Discord`, `com.brave.Browser`, `com.slack.Slack`) and `application.process.binary` to the `PipeWire:Interface:Client` object.

**Recommended canonical identity precedence for Source Rules**:
Merge `Node` info dictionary + owning `Client` info dictionary (`client.id`), then resolve:
1. `Client["pipewire.access.portal.app_id"]` or `Client["pipewire.sec.app-id"]` (sandbox-verified XDG desktop ID, unspoofable by client).
2. `Node["application.id"]` or `Client["application.id"]` (desktop ID when provided natively).
3. `Node["application.process.binary"]` or `Client["application.process.binary"]` normalized lowercase basename (e.g., `discord`, `chrome`, `brave`, `slack`, `firefox`, `zoom`).
4. Display label: prefer `Client["application.name"]` (when not `"WEBRTC VoiceEngine"`), falling back to XDG `.desktop` lookup or `Node["application.name"]`, while **never** using volatile `media.name` (tab title) or `application.process.id` (PID) as a **Source Rule** key.

### 1.2 Capturing Per-App Output Without Disrupting Speakers/Headsets

#### Why `stream.capture.sink = "true"` + `target.object` is a trap for per-app streams

Inspection of WirePlumber 0.5.21's actual Lua policy scripts on disk (`/usr/share/wireplumber/scripts/lib/common-utils.lua:25-48`, `lib/linking-utils.lua:249-270`, and `linking/find-defined-target.lua:45-128`) proves how `target.object` and `stream.capture.sink` interact:

- WirePlumber maps `media.class` to internal directions (`common-utils.lua:25-35`):
  - `Audio/Sink` and `Stream/Input/Audio` (our capture stream) have `item.node.direction = "input"`.
  - `Audio/Source` and `Stream/Output/Audio` (Discord/Chrome playback stream) have `item.node.direction = "output"`.
- `common-utils.lua:37-48` computes `getTargetDirection(si_props)`:
  - When `stream.capture.sink` is `"true"` on our `Stream/Input/Audio`, `getTargetDirection` returns **`"input"`** (expecting an `Audio/Sink` monitor).
  - When `stream.capture.sink` is **unset/`"false"`**, `getTargetDirection` returns **`"output"`** (matching `Audio/Source` and `Stream/Output/Audio`).
- In `find-defined-target.lua:82-93`, if `target.object` is a **string** (`node.name`), line 87 enforces `target_props["item.node.direction"] == cutils.getTargetDirection(si_props)`. Setting `stream.capture.sink = "true"` makes that check `"output" == "input"` (**FALSE**), **rejecting the target** and falling back to recording **all desktop audio** from the default `Audio/Sink` monitor! Conversely, if `stream.capture.sink` is `"false"` and the target app closes its stream while `node.dont-fallback` is unset, WirePlumber falls back to the default `Audio/Source` (**recording the user's microphone into the remote-app channel**).
- Furthermore, a single WirePlumber-managed `Stream/Input/Audio` (`prepare-link.lua:35-65`) tracks only **one** `si_flags.peer_id`. It cannot mix multiple `Stream/Output/Audio` nodes belonging to the same app (e.g., two Chrome tabs, or Discord notifications + `WEBRTC VoiceEngine`), and if an app destroys and recreates its `Stream/Output/Audio` mid-meeting when silent (getting a new `object.serial`), a stream pinned to the old `object.serial` goes unlinked.

#### Recommended Per-App Capture Topology (Private Virtual Mixer + Passive Links)

Following the battle-tested architecture in [`dimtpap/obs-pipewire-audio-capture` (`src/pipewire-audio-capture-app.c:326-374, 504-534`)](https://github.com/dimtpap/obs-pipewire-audio-capture/blob/main/src/pipewire-audio-capture-app.c):

```
[App Stream/Output/Audio #1] ──(existing WirePlumber link)──▶ [User's Audio/Sink (Headset/Speakers)]
             │
             └──(link-factory, object.linger=false)──┐
                                                     ▼
[App Stream/Output/Audio #2] ──(link-factory)──▶ [Private support.null-audio-sink]
                                                 (media.class = Stream/Input/Audio,
                                                  node.virtual = true, FL/FR)
                                                     │ (monitor_FL / monitor_FR)
                                                     ▼
                                           [voice-harness App pw::stream::Stream] ──▶ SPSC Ch1
[User Microphone Audio/Source] ──────────▶ [voice-harness Mic pw::stream::Stream] ──▶ SPSC Ch0
```

1. **Create a session-scoped private virtual mixer node** via `core.create_object::<pw::node::Node>("adapter", ...)`:
   - `factory.name = "support.null-audio-sink"`
   - `media.class = "Stream/Input/Audio"` (**critical**: using `"Stream/Input/Audio"` instead of `"Audio/Sink"` hides the virtual mixer from GNOME/KDE/Quickshell speaker pickers and prevents WirePlumber from ever routing desktop audio into it automatically)
   - `node.name = "voice-harness.app-capture"`
   - `node.virtual = "true"`, `audio.channels = "2"`, `audio.position = "FL,FR"`, `object.linger = "false"`
2. **Connect our App `pw::stream::Stream` (`Direction::Input`)** to that private mixer's `object.serial` via `target.object`, with `PW_STREAM_FLAG_AUTOCONNECT | PW_STREAM_FLAG_MAP_BUFFERS | PW_STREAM_FLAG_DONT_RECONNECT | PW_STREAM_FLAG_RT_PROCESS`, `stream.capture.sink = "false"`, `node.want-driver = "true"`, `media.role = "Production"`.
3. **Dynamically tee matching `Stream/Output/Audio` ports** via `core.create_object::<pw::link::Link>("link-factory", ...)` (`link.output.node`, `link.output.port`, `link.input.node`, `link.input.port`, `link.passive = "true"`, `object.linger = "false"`):
   - PipeWire natively supports `1 -> N` port fan-out: the app's existing link to the user's `Audio/Sink` remains untouched at full volume, and user headset/speaker switching mid-call continues to work seamlessly via WirePlumber.
   - Multiple streams from the target app sum automatically in PipeWire's C DSP mixer.
   - When the app has zero active streams (e.g., before someone speaks or during a stream reset), the `support.null-audio-sink` continues emitting sample-accurate silence (`0.0`) on the graph clock—preventing gaps or timeline drift relative to the microphone track.
   - Because `object.linger = "false"`, even a `SIGKILL` crash of `voice-harness` causes the PipeWire daemon to garbage-collect every link and the virtual node instantaneously, leaving zero orphaned routing state.

### 1.3 Dual-Track Synchronization (App + Microphone)

- Run **one dedicated PipeWire thread** owning a `pw::main_loop::MainLoop` with both `pw::stream::Stream` instances (Mic `Stream` targeting selected `Audio/Source` `object.serial` or default source, App `Stream` targeting our private `support.null-audio-sink`) negotiated to **`F32LE`, `48000 Hz`, mono per track** (PipeWire's `audioconvert` SPA adapter downmixes stereo `FL+FR` to mono or preserves stereo and performs DLL adaptive rate-matching against the graph driver).
- Per `/usr/include/pipewire-0.3/pipewire/stream.h:150-153, 599-604`, `PW_STREAM_FLAG_RT_PROCESS` callbacks MUST never allocate, lock mutexes, or touch disk I/O. Each `process()` callback reads `pw_stream_get_time_n()` (`pw_time { now, rate, ticks, delay, queued }`) and pushes `{ graph_ticks, frames }` into a pre-allocated lock-free SPSC ring buffer.
- A non-RT Rust writer thread drains both SPSC rings, aligns initial start ticks on the common PipeWire graph clock (inserting zero-frames if one stream transitions to `STREAMING` a few milliseconds after the other or experiences an XRUN), updates live UI meter/waveform buckets, and flushes interleaved **2-channel 48 kHz Ogg Opus (`.opus`)** pages (`Ch0` = Mic, `Ch1` = App) to disk every ~200 ms.
  - **Why page-flushed 48 kHz Ogg Opus (`.opus`) for recorded Captures**: Unlike `.mp4` (unplayable if unfinalized due to missing `moov` atom), Ogg pages are self-framing; a power loss loses at most the last 200 ms. At 96 kbps stereo (48 kbps/track), a 1-hour **Capture-Meeting** takes **~43 MB** (vs. **~691 MB** for 48 kHz stereo `s16le` WAV) while preserving full 20 kHz playback fidelity and clean channel separation for zero-diarization **You vs. Remote** attribution.

### 1.4 Comparison: `pipewire-rs` vs. `pw-record` / `ffmpeg` / GStreamer / `cpal`

| Criterion | **`pipewire` (`0.10.1`) native Rust** | Spawning `pw-record` / `parec` | Spawning `ffmpeg -f pulse` | In-process GStreamer (`gstreamer-rs`) | `cpal` / `handy-recorder` |
| --- | --- | --- | --- | --- | --- |
| **Live reactive graph discovery (`Node` + `Client` + `Port`)** | **Native** (`Registry` + `Node`/`Client` listeners in one socket) | None (requires polling `pw-dump` JSON in a separate loop) | None | Partial (`GstDeviceMonitor` misses `Stream/Output/Audio` client props) | None (`cpal` on Linux enumerates ALSA/Pulse devices, not app streams) |
| **Multi-stream app capture & mid-call stream recreation** | **Native** (private `support.null-audio-sink` + dynamic `link-factory`) | **Breaks** (`pw-record --target` binds one node; exits or mis-falls-back when stream resets) | **Breaks** (Pulse compat layer cannot dynamically tee multiple transient streams cleanly) | Manual PipeWire element plumbing still required | Unsupported |
| **Sample-accurate dual-track Mic + App clock alignment** | **Native** (`pw_stream_get_time_n` graph ticks in one process) | Poor (two separate OS processes start asynchronously with independent stdio pipes) | Fragile (two Pulse inputs in filtergraph suffer startup offset & Pulse buffer jitter) | Good (`GstPipeline` clock), heavy runtime complexity | Unsupported |
| **Arch Linux build dependencies** | `libpipewire`, `clang` (`libclang` for `bindgen`), `pkgconf` | None at compile time (`pipewire` runtime) | None at compile time (`ffmpeg` runtime) | `gstreamer`, `gst-plugins-base-libs`, `glib2`, `pkgconf` | `alsa-lib` |
| **Verdict for E1** | **Selected** | Rejected | Rejected | Rejected | Rejected for Linux capture |

*Build note verified from `libspa-sys-0.10.1/build.rs` and `pipewire-sys-0.10.1/build.rs`*: `pipewire-rs` probes `libpipewire-0.3` and `libspa-0.2` via `system-deps`/`pkg-config`, generates FFI bindings at build time via `bindgen` (requiring `clang`/`clang-libs` on Arch), and compiles 5 small C shim files for `static inline` SPA functions via `cc`. All dependencies (`libpipewire 1:1.6.12-1`, `clang 23.1.7-2`, `pkgconf`) are standard Arch packages and already compile `pipewire = "=0.10.1"` cleanly on this machine.

---

## 2. Audio & Video Capture Ingest Pipeline & Waveform Peaks

### 2.1 Container & Codec Coverage: `symphonia` vs. `ffmpeg`

`voice-harness` must ingest imported audio (`.wav`, `.mp3`, `.m4a`, `.ogg`, `.opus`) and video (`.mp4`, `.mkv`, `.webm`) **Captures**, extracting 16 kHz PCM (`f32`) for `transcribe-cpp` STT / speaker diarization plus compact waveform peak arrays.

Primary-source inspection of `cjpais/Handy` (`src-tauri/Cargo.toml:48-55`, `src-tauri/src/audio_toolkit/audio/decode.rs`) and `symphonia` (`Cargo.toml`):

- **In-process Rust (`symphonia 0.5.5` + `symphonia-adapter-libopus 0.2.9` + `rubato 5`)**:
  - **Containers supported natively in pure Rust**: WAV/AIFF (`riff`), MP3, Ogg (`ogg`), ISO/MP4/M4A (`isomp4`), and Matroska/WebM (`mkv`, enabled in `symphonia` default features!). Video tracks in `.mp4`, `.mkv`, and `.webm` are cleanly skipped at the demuxer packet loop (`if packet.track_id() != audio_track_id { continue; }` in `decode.rs:461`) without decoding a single video frame.
  - **Audio codecs supported in-process**: PCM/IEEE-Float/ADPCM, MP1/MP2/MP3, FLAC, Vorbis, ALAC, AAC-LC (`symphonia-codec-aac`), and Opus (`symphonia-adapter-libopus = "0.2.9"`, compiling `libopus` via CMake; note Handy's finding that `<= 0.2.3` drops 120 ms stereo WebM/Opus packets).
  - **Known `symphonia 0.5.5` gaps** (verified against Symphonia codec docs/issues):
    1. **HE-AAC v1/v2 (SBR / Parametric Stereo)** and **xHE-AAC**: `symphonia-codec-aac` implements AAC-LC only; implicit SBR streams decode only the low-band core (potentially at half nominal sample rate if implicit signaling is used).
    2. **AC-3 / E-AC-3 / DTS / Opus-in-ISOBMFF (`.mp4`)**: Not decoded by `symphonia 0.5.5`.
    3. **Multi-track OBS `.mkv`/`.mp4` recordings** where Mic and Desktop were recorded as two separate audio elementary streams (`Track #1` + `Track #2`) rather than a single 2-channel stream (requires opening two decoders concurrently or `ffmpeg -filter_complex amerge`).
- **Why NOT `ffmpeg-next` (`libavcodec` Rust FFI)**:
  - Rolling Arch Linux ships `ffmpeg 2:9.1-2.1` today and bumps `libavcodec.so` / `libavformat.so` major SONAMEs across FFmpeg releases, breaking dynamically linked Rust binaries and `ffmpeg-sys-next` builds. Furthermore, parsing untrusted imported media containers via C `libavformat` inside the main Tauri process enlarges crash surface.
- **Recommended Hybrid Ingest Pipeline**:
  1. **Primary fast path (in-process Rust)**: Run Handy's `symphonia` + `symphonia-adapter-libopus 0.2.9` + `rubato 5` streaming resampler (`Fft<f32>`, `RESAMPLER_CHUNK_FRAMES = 1024`, trimming `resampler.output_delay()` as in `Handy/src-tauri/src/audio_toolkit/audio/decode.rs:547, 623-625` so timestamps stay sub-millisecond accurate!). Extend `decode.rs` so stereo/2-track **Capture-Meeting** files emit both per-channel 16 kHz `Vec<f32>` (when dual-track separation is selected) and a mono 16 kHz mix.
  2. **Automatic CLI fallback (`ffmpeg` subprocess over pipe)**: If `symphonia` returns `Error::Unsupported` (or when an imported `.mkv`/`.mp4` exposes multiple separate audio tracks), spawn system `ffmpeg` via `tokio::process::Command` streaming raw `f32le` 16 kHz PCM directly from `stdout` (`pipe:1`) with zero temporary WAV disk writes:
     ```bash
     ffmpeg -nostdin -hide_banner -v error -i <input_path> -vn -ac 1 -ar 16000 -f f32le pipe:1
     ```
     (Note: on Arch Linux, `ffmpeg` is guaranteed present whenever `gst-libav` is installed for WebKitGTK video playback, because `pacman -Qi gst-libav` shows a hard dependency on `ffmpeg`.)

### 2.2 Precomputing Compact Waveform Peaks for Krisp-Style Scrubbing & Talk-Time

Do **not** decode full media files in the frontend WebView via Web Audio `AudioContext.decodeAudioData()` (decoding a 1-hour `.mp4` or `.opus` in WebKitGTK allocates ~690 MB of uncompressed Float32 buffers in the WebProcess and fails entirely once a **Retention Policy** deletes the media file).

Instead, compute waveform peaks **in Rust during the single 16 kHz PCM ingest/finalization pass**:

- **Resolution**: **50 ms buckets (`20 peaks/sec` = 800 samples @ 16 kHz per bucket)**.
- **Encoding**: Per bucket (and per channel for dual-track **Capture-Meeting**), compute max absolute amplitude `peak = max(|s|)` (or RMS) mapped onto a perceptual dB floor `[-55 dBFS, 0 dBFS] -> u8 (0..=255)` (avoiding Handy issue `#1694` where linear/uncalibrated scaling left normal speech ~1 px tall).
- **Storage footprint**:
  - 1-hour **Capture-Single** (1 ch @ 20 Hz `u8`): **`72,000 bytes` (~70.3 KiB)**.
  - 1-hour dual-track **Capture-Meeting** (2 ch @ 20 Hz `u8`): **`144,000 bytes` (~140.6 KiB)**.
- **Persistence & UI**:
  - Store directly in SQLite (`capture_waveforms` table: `capture_id INTEGER PRIMARY KEY, bucket_ms INTEGER, channels INTEGER, peaks BLOB`).
  - Fetch over Tauri IPC as a raw binary payload (`tauri::ipc::Response` -> JS `Uint8Array` with zero JSON base64 overhead).
  - Render in React via a lightweight `<canvas>` timeline component using max-pooling across the visible `[startTime..endTime]` window overlaid with speaker attribution blocks (talk-time ribbon). Because the `peaks` BLOB lives in SQLite alongside the **Transcript**, timeline visualization and speaker talk-time bars remain intact even after a **Retention Policy** deletes the underlying `.opus`/`.mp4` file.

---

## 3. Tauri v2 + WebKitGTK Playback & Scrubbing on Linux/Wayland

### 3.1 Primary-Source Proof: Why Tauri's `protocol-asset` (`asset://`) Breaks Large Media on Linux WebKitGTK

We audited the exact source code of **`tauri 2.12.7`** (`src/protocol/asset.rs`), **`tauri-utils 2.x`** (`src/mime_type.rs` + `infer 0.22.0`), **`wry 0.57.3`** (`src/webkitgtk/web_context.rs`), and **WebKitGTK's GStreamer media source** ([`WebKit/WebKit` `Source/WebCore/platform/graphics/gstreamer/WebKitWebSourceGStreamer.cpp`](https://github.com/WebKit/WebKit/blob/main/Source/WebCore/platform/graphics/gstreamer/WebKitWebSourceGStreamer.cpp)).

While `infer 0.22.0` correctly detects magic-byte MIME types for all 8 target formats (`video/mp4`, `video/x-matroska`, `video/webm`, `audio/mpeg`, `audio/m4a`, `audio/opus`, `audio/ogg`, `audio/x-wav`), **`protocol-asset` + `wry` custom URI schemes suffer from two structural bugs on Linux WebKitGTK**:

1. **Bug A — Multi-GB RAM spike on initial `<video>` / `<audio>` load (`R1`)**:
   - In `WebKitWebSourceGStreamer.cpp:125-126, 652-660`, initial request `R1` starts with `requestedPosition = 0` and `stopPosition = UINT64_MAX`. Line 652 checks:
     ```cpp
     if (members->requestedPosition || members->stopPosition != UINT64_MAX) {
         // Sets Range: header ONLY when seeking or bounded!
     }
     ```
     **WebKitGTK sends NO `Range` header on `R1`!**
   - In `tauri-2.12.7/src/protocol/asset.rs:101, 225-237`, when no `Range` header is present, Tauri falls into `else`:
     ```rust
     let mut local_buf = Vec::with_capacity(len as usize);
     file.read_to_end(&mut local_buf).await?;
     ```
     And `wry-0.57.3/src/webkitgtk/web_context.rs:220-227` wraps that `Vec<u8>` via `MemoryInputStream::from_bytes(&glib::Bytes::from(buffer))` (`wry`'s `UriSchemeProtocolHandler` cannot return a streaming `gio::FileInputStream`). Opening a 1.5 GB meeting `.mp4` via `convertFileSrc()` immediately allocates **~3 GB of RAM** before playback begins (also tracked upstream in [`tauri-apps/tauri#4133`](https://github.com/tauri-apps/tauri/issues/4133)).
2. **Bug B — Premature `EOS` (~1 MB playback cutoff) & corrupted duration on every scrub/seek (`R2+`)**:
   - When the user scrubs `<video>` or `<audio>` to byte offset `P > 0`, `WebKitWebSourceGStreamer.cpp:657` sends an open-ended `Range: bytes=P-` (`stopPosition == UINT64_MAX`), expecting a continuous stream from `P` to `EOF` (which GStreamer throttles itself via `HIGH_QUEUE_THRESHOLD` / `stopLoaderIfNeeded` at line 459).
   - Instead, `tauri-2.12.7/src/protocol/asset.rs:125, 140` forcefully clamps every range response to **`const MAX_LEN: u64 = 1000 * 1024`** (~1 MB), returning `206 Partial Content` with `Content-Length: 1024000` and closing the `MemoryInputStream` at 1 MB.
   - In `WebKitWebSourceGStreamer.cpp:1056, 1066-1067, 1127-1128`, `responseReceived` reads `length = response.expectedContentLength()` (`1024000`) and executes:
     ```cpp
     if (length > 0 && members->requestedPosition && response.httpStatusCode() == httpStatus206PartialContent)
         length += members->requestedPosition;
     // ...
     members->size = length; // Overwrites total media byte size with P + 1,024,000!
     ```
     Once GStreamer consumes that 1 MB chunk, `CachedResourceStreamingClient::loadFinished` (line 1286) sets `members->doesHaveEOS = true`, and `webKitWebSrcCreate` (line 579) emits **`GST_FLOW_EOS`**, halting playback ~1 MB after the seek!

### 3.2 Recommended Playback Transport: In-Process `127.0.0.1` Streaming Range Server

Instead of `protocol-asset`, run a minimal in-process loopback HTTP server on `127.0.0.1:0` (ephemeral OS-assigned port, bound once at Tauri startup on `tokio`'s existing runtime):

- **URL & Security model**:
  - `http://127.0.0.1:<port>/media/<256bit_launch_token>/<capture_id>`
  - Lookup `<capture_id>` in SQLite (no filesystem paths exposed in URLs; disables `assetProtocol` wildcard `allow: ["**"]` completely).
  - Lock Tauri CSP `media-src` to `'self' http://127.0.0.1:*`. Reject requests missing the constant-time-compared `<256bit_launch_token>`.
- **Exact HTTP semantics required by `WebKitWebSourceGStreamer.cpp`**:
  - Always include `Accept-Ranges: bytes` (`WebKitWebSourceGStreamer.cpp:1124` sets `isSeekable = length > 0 && Accept-Ranges != "none"`).
  - Always disable `Content-Encoding` compression (`WebKitWebSourceGStreamer.cpp:649, 1056` requires exact uncompressed byte `Content-Length`).
  - On `GET` **without** `Range` (`R1`): respond `200 OK`, `Content-Length: <file_len>`, `Accept-Ranges: bytes`, `Content-Type: <mime>`, and stream 64 KiB chunks from `tokio::fs::File` via async TCP socket (`ReaderStream`). Memory usage stays **~64 KiB** even for 10 GB `.mkv` files; when GStreamer hits `HIGH_QUEUE_THRESHOLD` and closes/pauses `R1`, `tokio` simply drops the file handle cleanly.
  - On `GET` **with** `Range: bytes=<start>-` or `bytes=<start>-<end>` (`R2+`): do **not** artificially truncate `end` to 1 MB! Set `end = requested_end.unwrap_or(file_len - 1).min(file_len - 1)`, seek `tokio::fs::File` to `start`, respond `206 Partial Content` with `Content-Length: (end - start + 1)`, `Content-Range: bytes <start>-<end>/<file_len>`, `Accept-Ranges: bytes`, and stream `[start..=end]` in 64 KiB chunks. `WebKitWebSourceGStreamer` computes `length = (file_len - start) + start == file_len`, preserving exact duration and scrubbing instantaneously across multi-hour `.mp4`/`.mkv`/`.webm`/`.opus` **Captures**.
  - On `HEAD`: return headers (`Content-Length: <file_len>`, `Accept-Ranges: bytes`, `Content-Type`) with empty body.
  - *Note on imported `.mp4` files*: if an external `.mp4` has its `moov` atom at the end of the file, GStreamer seeks to the tail via a `Range` request to parse the index, then seeks back to byte `0` — which works out of the box when un-truncated `206` range streaming is implemented.

### 3.3 GStreamer Codec Packages Required on Arch Linux

Verified on Arch Linux (`pacman -Qi` and `gst-inspect-1.0` across GStreamer `1.28.9-3` and `webkit2gtk-4.1 2.54.4-1`):

`webkit2gtk-4.1` only hard-depends on `gstreamer`, `gst-plugins-base-libs`, and `gst-plugins-bad-libs` (the shared libraries, **not** the demuxer/decoder plugin packages!). Without the plugin packages below, WebKitGTK `<audio>`/`<video>` silently fails with `MEDIA_ERR_SRC_NOT_SUPPORTED`:

| Arch Package | Required For (`gst-inspect-1.0` elements verified locally) | Need in `voice-harness` |
| --- | --- | --- |
| **`gst-plugins-base`** | `oggdemux`, `opusdec`, `vorbisdec`, `typefindfunctions` | **Mandatory** (`.opus`, `.ogg`, `.webm` Opus/Vorbis audio) |
| **`gst-plugins-good`** | `qtdemux` (`isomp4`), `matroskademux`, `wavparse`, `mpegaudioparse`, `mpg123audiodec`, `flacdec`, `vp8dec`, `vp9dec` | **Mandatory** (`.mp4`/`.m4a`, `.mkv`/`.webm`, `.wav`, `.mp3` demuxing + VP8/VP9/MP3 decode) |
| **`gst-plugins-bad`** | `opusparse`, `h264parse`, `h265parse`, `av1parse`, `av1dec` (`aom`), `faad`/`fdkaacdec` (AAC), `vah264dec`/`vah265dec`/`vaav1dec` (VA-API) | **Mandatory** (codec parsers, AAC, AV1, VA-API hardware video decode) |
| **`gst-libav`** | `avdec_h264`, `avdec_h265`, `avdec_aac`, `avdec_ac3`, `avdec_eac3` (and pulls `ffmpeg` CLI!) | **Mandatory** (CPU fallback H.264/HEVC/AAC/AC-3 decode for `.mp4`/`.mkv`) |
| `gst-plugins-ugly` | `x264` (encoder), `a52dec`, `mpeg2dec` | **Optional** (not needed when `gst-libav` is installed) |

**Startup self-check recommendation**: At app launch on Linux, probe GStreamer registry presence (or `ldconfig`/plugin dir `/usr/lib/gstreamer-1.0/libgst{isomp4,matroska,ogg,opus,libav}.so`) and show a non-blocking banner (`sudo pacman -S gst-plugins-base gst-plugins-good gst-plugins-bad gst-libav`) if any mandatory plugin is missing.

### 3.4 Wayland & WebKitGTK 2.54+ DMABUF Renderer Policy

Directly verified from [`cjpais/Handy` `src-tauri/src/webkit_renderer.rs`](https://github.com/cjpais/Handy/blob/main/src-tauri/src/webkit_renderer.rs) and the local `webkit2gtk-4.1 2.54.4-1` package on Wayland (`niri` + AMD Radeon RX 9070 XT):

- **The old workaround (`WEBKIT_DISABLE_DMABUF_RENDERER=1`) is broken on WebKitGTK >= 2.54**:
  - Tauri apps historically set `WEBKIT_DISABLE_DMABUF_RENDERER=1` on Linux/Wayland to avoid GPU/driver DMA-BUF crashes ([`tauri-apps/tauri#9394`](https://github.com/tauri-apps/tauri/issues/9394)).
  - Starting in **WebKitGTK 2.54** (currently shipped on Arch Linux: `2.54.4-1`), WebKit composites **only damaged regions** per frame. With `WEBKIT_DISABLE_DMABUF_RENDERER=1` (non-composited path), every partial frame uses a fresh buffer where undamaged pixels become transparent, causing ghosting/flicker during 60 fps playhead & waveform animations.
- **The fix (`WEBKIT_DMABUF_RENDERER_FORCE_SHM=1` on `>= 2.54`)**:
  - Call `webkit_renderer::apply()` at the top of `main()` **before** `tauri::Builder::default()` initializes GTK/WebKit:
    1. If the user/packager explicitly set `WEBKIT_DISABLE_DMABUF_RENDERER` or `WEBKIT_DMABUF_RENDERER_FORCE_SHM` in `std::env`, respect it unchanged.
    2. Otherwise query `webkit2gtk_sys::webkit_get_major_version()` / `webkit_get_minor_version()`:
       - If `(major, minor) >= (2, 54)` -> `std::env::set_var("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1")` (keeps the accelerated damage-tracking compositor active while placing its swapchain in POSIX shared memory instead of GPU DMA-BUF imports).
       - Else (`< 2.54`) -> `std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1")`.
- **Hardware `<video>` decode escape hatch**:
  - On `gst-plugins-bad`, VA-API decoders (`vah264dec`, `vah265dec`, `vaav1dec`) have higher rank than `gst-libav`'s CPU decoders (`avdec_h264`). If a user's Wayland GPU driver produces black video frames when GStreamer VA-API surfaces hand off to WebKit's SHM swapchain, setting `GST_PLUGIN_FEATURE_RANK=vah264dec:NONE,vah265dec:NONE,vaav1dec:NONE` via an advanced settings toggle cleanly forces `gst-libav` CPU video decoding without restarting the desktop session.

---

## Primary Sources Cited

1. **PipeWire `1:1.6.12-1` C API headers** (local Arch Linux `/usr/include/pipewire-0.3/pipewire/keys.h` and `/usr/include/pipewire-0.3/pipewire/stream.h`): `PW_KEY_APP_PROCESS_BINARY`, `PW_KEY_STREAM_CAPTURE_SINK`, `PW_KEY_TARGET_OBJECT`, `PW_KEY_NODE_ALWAYS_PROCESS`, `PW_KEY_LINK_PASSIVE`, `PW_STREAM_FLAG_RT_PROCESS`, and `pw_stream_get_time_n()`.
2. **Live PipeWire graph dump on Arch Linux (`pw-dump` / `wpctl status`)**: Verified `PipeWire:Interface:Node` and `PipeWire:Interface:Client` metadata across Discord (`WEBRTC VoiceEngine` vs. `application.process.binary = "Discord"`), Brave (`brave`), Google Chrome (`chrome`), and Slack (`slack`).
3. **WirePlumber `0.5.21-1.1` Lua linking policy scripts** (local `/usr/share/wireplumber/scripts/lib/common-utils.lua`, `lib/linking-utils.lua`, `linking/find-defined-target.lua`, `linking/prepare-link.lua`, `linking/link-target.lua`): Verified `getTargetDirection`, `stream.capture.sink` direction inversion, string `node.name` vs. numeric `object.serial` matching, and single-peer link replacement.
4. **`pipewire-rs` (`pipewire 0.10.1`, `libspa-sys 0.10.1`, `pipewire-sys 0.10.1`)**: Verified `examples/audio-capture.rs`, `examples/create-delete-remote-objects.rs`, and `build.rs` `system-deps` + `bindgen` (`libclang`) + `cc` build requirements.
5. **[`dimtpap/obs-pipewire-audio-capture`](https://github.com/dimtpap/obs-pipewire-audio-capture)** (`src/pipewire-audio-capture-app.c`, `src/pipewire-audio.c`): Verified private virtual `support.null-audio-sink` (`media.class = "Stream/Input/Audio"`) + dynamic `link-factory` port teeing and dual `Node` + `Client` binary lookup.
6. **[`cjpais/Handy`](https://github.com/cjpais/Handy)** (`src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/src/webkit_renderer.rs`, `src-tauri/src/audio_toolkit/audio/decode.rs`, `visualizer.rs`): Verified `symphonia 0.5.5` + `symphonia-adapter-libopus 0.2.9` + `rubato 5` 16 kHz resampler delay trimming and WebKitGTK 2.54 `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1` renderer policy.
7. **[`pdeljanov/Symphonia`](https://github.com/pdeljanov/Symphonia)** (`symphonia/Cargo.toml` & `symphonia-codec-aac`): Verified built-in `mkv`/`webm`, `isomp4`, `ogg`, `wav`, `mp3`, `aac` (AAC-LC only, no SBR/HE-AAC), `alac`, `flac`, `vorbis` support.
8. **Tauri `2.12.7` & Wry `0.57.3` & `infer 0.22.0` source** (`tauri-2.12.7/src/protocol/asset.rs`, `tauri-utils/src/mime_type.rs`, `wry-0.57.3/src/webkitgtk/web_context.rs`, [`tauri-apps/tauri#4133`](https://github.com/tauri-apps/tauri/issues/4133)): Verified full-file `read_to_end` on range-less GET, `MAX_LEN = 1000 * 1024` range clamping, and `MemoryInputStream::from_bytes` buffering.
9. **[`WebKit/WebKit` `Source/WebCore/platform/graphics/gstreamer/WebKitWebSourceGStreamer.cpp`](https://github.com/WebKit/WebKit/blob/main/Source/WebCore/platform/graphics/gstreamer/WebKitWebSourceGStreamer.cpp)** & WebKitGTK `2.54.4-1` headers (`/usr/include/webkitgtk-4.1/webkit/WebKitURIScheme{Request,Response}.h`): Verified omission of `Range` header on `R1` (`requestedPosition == 0 && stopPosition == UINT64_MAX`) and open-ended `206` `expectedContentLength() + requestedPosition` size calculation / `loadFinished` `GST_FLOW_EOS` semantics.
10. **Arch Linux GStreamer `1.28.9-3` & FFmpeg `2:9.1-2.1` package metadata** (`pacman -Qi` & `gst-inspect-1.0`): Verified exact demuxer/decoder plugin mapping across `gst-plugins-{base,good,bad,ugly}` and `gst-libav`.
