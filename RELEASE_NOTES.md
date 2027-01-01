## KuroSense — first public release

A native Windows x64 controller manager for DualSense, built in Rust. This first public release is version 0.4.5.

### Highlights

- English-first desktop interface with a Russian language option.
- Controller dashboard, two-contact touchpad visualization and smoothed 3D motion diagnostics.
- Independent adaptive-trigger, vibration, audio-feedback, RGB and player-light controls.
- Audio-to-haptics with a selected playback source, conditional four-channel HD output, standard HID rumble, EQ, intensity and software buffer controls.
- Native USB/Bluetooth, optional virtual USB via vDS and optional Xbox 360 / DualShock 4 emulation via ViGEmBus.
- Named and controller-specific profiles with optional exact-EXE game switching.
- Optional Windows startup, tray behavior, verified native Bluetooth idle disconnect and local voice commands.
- Stable connection controls during background status refreshes.
- Adaptive repaint and background update pacing intended to reduce needless idle work, plus protection against starting a second app instance. CPU savings have not yet been independently measured.

- Unified scrollable dropdowns for devices and game bindings. (Device names are preserved.)
- Repeatable HD test scheduling with a bounded startup pulse, clean initialization and silent drain; verified quad routing for USB/vDS. Physical feedback must still be confirmed by the player.

- Exact packed DualShock 4 report ABI; explicit mode-switch acknowledgement, rejection recovery and bounded UI timeout.

### Download

Extract `KuroSense-0.4.5-Windows-x64.zip` and launch **KuroSense.exe**. A SHA-256 checksum file is included as a separate release asset. The executable is not code-signed. You do not need an additional driver for direct standard HID access. For virtual USB or ViGEm emulation, install the corresponding external driver from its official project release. See the README for setup and mode switching.

### Important limitations

HD audio output requires an active, verified Sony four-channel endpoint. Bluetooth rumble is not native HD haptics. Compatibility with every game, controller firmware, Windows version and simultaneous physical-controller setup is not guaranteed. Device-specific feedback behavior and real end-to-end latency are not established by synthetic tests. Idle disconnect is limited to verified supported native Bluetooth transport.

The release uses the attributed CC BY 4.0 DualSense model by AHarmlessPotato. Upstream dependencies retain their licenses; see the included notices.

**Русский:** [README.ru.md](https://github.com/kurozu-z/kurosense/blob/main/README.ru.md).
