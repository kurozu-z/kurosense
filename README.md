<div align="center">
  <img src="assets/icon/KuroSense-window.png" width="112" alt="KuroSense icon">
  <h1>KuroSense</h1>
  <p><strong>Make your DualSense your own.</strong></p>
  <p>Native controller management, haptics and emulation for Windows.</p>
  <p>
    <a href="https://github.com/kurozu-z/kurosense/releases/latest"><strong>Download</strong></a> · <a href="#a-closer-look">Screenshots</a> · <a href="#features">Features</a> · <a href="#compatibility--privacy">Privacy</a> · <a href="README.ru.md">Русский</a>
  </p>
  <p>
    <a href="https://github.com/kurozu-z/kurosense/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/kurozu-z/kurosense?style=flat-square&amp;color=8B5CF6"></a>
    <img alt="Built with Rust" src="https://img.shields.io/badge/Built%20with-Rust-8B5CF6?style=flat-square&amp;logo=rust&amp;logoColor=white">
    <img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-8B5CF6?style=flat-square&amp;logo=windows&amp;logoColor=white">
    <a href="https://github.com/kurozu-z/kurosense/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/kurozu-z/kurosense?style=flat-square&amp;color=8B5CF6"></a>
    <a href="https://github.com/kurozu-z/kurosense/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/kurozu-z/kurosense/total?style=flat-square&amp;color=8B5CF6"></a>
  </p>
</div>

![KuroSense controller dashboard](docs/screenshots/home.png)

KuroSense gives you a single place to configure a DualSense, inspect its input, tune feedback, manage game profiles and choose how Windows games see the controller. Built in Rust with a native egui interface, without a browser or WebView runtime.

## A closer look

| Motion | Lighting |
| :---: | :---: |
| ![Live 3D controller orientation and sensor readouts](docs/screenshots/motion.png) | ![RGB lighting and player LED controls](docs/screenshots/lighting.png) |
| Audio & haptics | Game profiles |
| ![Audio-to-haptics controls](docs/screenshots/audio.png) | ![Named profiles and executable bindings](docs/screenshots/profiles.png) |

See [Mods catalog (synthetic example)](docs/screenshots/mods.png) and [mod detail (synthetic example)](docs/screenshots/mod-details.png). See also [Adaptive triggers](docs/screenshots/triggers.png), [Connection dropdown](docs/screenshots/connection.png), [Settings](docs/screenshots/settings.png), and [Diagnostics](docs/screenshots/diagnostics.png).

*Screenshots are rendered by the application using controlled example data; they are not hardware performance measurements.*

## Features

- **Live input.** Sticks, analog triggers, buttons, two touch contacts, battery status, smoothed motion readouts and a textured 3D orientation preview. A separate diagnostics view shows measured HID report timing.
- **Controller feedback.** Independent L2/R2 resistance profiles, vibration and HD tests, audio gains, touch feedback, RGB modes and player LEDs. Available controls depend on the selected connection and controller.
- **Audio-to-haptics.** Convert sound from a selected Windows playback endpoint into HD output or ordinary rumble. Includes independent intensity, a three-band EQ and software buffer/delay adjustment.
- **Game profiles.** Save named settings, associate them with verified controller identities and optionally switch automatically when an explicitly selected game EXE starts or stops.
- **Connection modes.** Native USB/Bluetooth, an optional virtual USB bridge through vDS, or Xbox 360 / DualShock 4 emulation via ViGEmBus. Select the physical controller to manage.
- **Desktop integration.** Optional start with Windows, minimize or close to the system tray, single-instance protection, and idle disconnect where supported. Adaptive repaint and background update pacing are designed to reduce unnecessary idle work; no CPU benchmark is claimed. Local voice commands are available through Windows speech recognition when explicitly enabled.
- **Game mod discovery.** Browse a read-only community catalog with search, feature filters, recent additions/updates and a detail view. External mod pages open only when requested. Listing a mod does not establish KuroSense compatibility.

- **Language.** English by default; Russian is available from Settings.

## Getting started

1. Download the Windows x64 ZIP from [Releases](https://github.com/kurozu-z/kurosense/releases/latest).
2. Extract it and open **KuroSense.exe**.
3. Connect your DualSense using USB or Bluetooth through Windows. Close other controller tools that are already managing the same device.
4. Select the controller inside KuroSense, then configure the features you want.

The direct HID mode does not need an additional emulation driver. KuroSense is currently a Windows desktop application, developed and tested on Windows 11. Other Windows versions and every combination of controller, firmware and game have not been independently validated.

### Choose the connection mode

| Mode | Purpose | Additional software |
| --- | --- | --- |
| **Native DualSense** | Direct controller input and supported feedback controls over USB/Bluetooth | None for standard HID access |
| **Virtual USB** | Present the Bluetooth controller as a USB DualSense, when the bridge supports it | [vDS](https://github.com/hurryman2212/vds/releases/latest), including its required USB/IP components |
| **Xbox 360 / DualShock 4** | Emulate a controller for games requiring XInput or DS4 | [ViGEmBus](https://github.com/nefarius/ViGEmBus), a retired upstream driver |

Install external drivers from their official releases and follow their own instructions. They are not installed or bundled by KuroSense. Enable one compatible mode for the selected controller at a time. If vDS has an existing USB registration, disconnect that bridge explicitly and wait for native input to return before enabling ViGEm emulation. KuroSense never silently pairs, unpairs or changes HidHide configuration. For games with native DualSense support, check whether Steam Input has to be disabled.

### Audio-to-haptics

- **HD:** a separate source endpoint and an active, verified four-channel Sony DualSense output with the expected front/rear channel layout are required. Native USB or a compatible vDS audio endpoint can provide this; the presence of vDS alone does **not** establish HD support.
- **Standard rumble:** works through an available writable native HID connection, including compatible Bluetooth connections. It is an approximation of the source audio, not native game HD haptics.
- Capture starts only after you select a source and press Start. The system's default output is not changed, and the captured sound is not replayed through the controller speaker.

[Audio-to-haptics configuration and technical notes (Russian)](AUDIO-TO-HAPTICS.md)

### Game mods

Open **Mods** to browse the live [DSX-Mods catalog by Paliverse](https://github.com/Paliverse/DSX-Mods). Searching and filtering are local. The application requests the upstream catalog and visible covers over HTTPS only when you open or refresh the page, and keeps a bounded local cache under %LOCALAPPDATA%/KuroSense/mods-catalog-v1. The external source may receive the normal network information associated with these requests. No controller data or telemetry is sent to it.

This is a read-only discovery feature, not a DSX-compatible mod server: it does not install, execute or control game mods, and their compatibility with KuroSense is unverified. No third-party catalog entries or cover files are bundled, mirrored or included in the release. Catalog text and artwork remain the property of their respective owners; the catalog is independently maintained by Paliverse. KuroSense is not endorsed by DSX or Paliverse.

## Compatibility & privacy

KuroSense does not promise every original PlayStation feature over Bluetooth or under controller emulation. Games, Windows audio endpoints, firmware, the selected controller and third-party drivers determine what works. Idle disconnect is limited to supported, verified native Bluetooth connections; an unsupported connection is not powered off by a simulated action. The motion preview shows relative orientation, not an absolute tracked position. Report interval and software buffering measurements are not physical end-to-end Bluetooth latency measurements.

Profiles and settings are stored locally under `%LOCALAPPDATA%\KuroSense`. Game automation checks only paths that you explicitly bind to profiles. Audio-to-haptics uses the selected local playback endpoint; it does not record your microphone or write audio recordings. Voice commands are a separate opt-in feature using local Windows recognition and may require installed speech components. KuroSense has no account requirement or remote telemetry service.

## Build from source

Requires a Windows x64 MSVC Rust toolchain, Visual Studio Build Tools with C++ support, and the Windows SDK (including `rc.exe`).

```powershell
git clone https://github.com/kurozu-z/kurosense.git
cd kurosense
cargo test --release --locked
cargo build --release --locked
```

The application is built at `target\release\kurosense.exe`. The 3D assets and multi-size Windows icon are embedded; normal builds do not need to download those assets separately. The test suite covers synthetic reports, model data, profile behavior, state transitions and signal processing. Real physical feedback, audio endpoints and game compatibility still need device-specific testing.

## Credits & licensing

The Motion view uses [Playstation 5 Dualsense](https://sketchfab.com/3d-models/playstation-5-dualsense-878c1f882808477ab81c2fe86d5a3936) by [AHarmlessPotato](https://sketchfab.com/AHarmlessPotato), licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). KuroSense repacks the mesh attributes, transforms axes, resizes textures and adapts lighting while preserving the original 111,676 triangles. See [model attribution](assets/dualsense/ATTRIBUTION.txt).

Third-party libraries retain their respective licenses and notices: [Third-party notices](THIRD_PARTY_NOTICES.md). A project-wide license for KuroSense's own code has not been declared. This does not change the license of the attributed 3D model or upstream dependencies.

KuroSense is an independent project and is not affiliated with or endorsed by Sony, PlayStation, Microsoft, or the third-party driver authors.

## Star History

<p align="center">
  <a href="https://star-history.com/#kurozu-z/kurosense&amp;Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=kurozu-z/kurosense&amp;type=Date&amp;theme=dark">
      <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=kurozu-z/kurosense&amp;type=Date">
      <img alt="KuroSense star history" src="https://api.star-history.com/svg?repos=kurozu-z/kurosense&amp;type=Date" width="720">
    </picture>
  </a>
</p>
