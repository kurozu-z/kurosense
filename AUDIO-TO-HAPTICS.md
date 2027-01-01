# Audio-to-haptics on Windows

[English](AUDIO-TO-HAPTICS.md) · [Русский](AUDIO-TO-HAPTICS.ru.md)

Open **Audio & haptics** and refresh the device list. Choose the Windows playback endpoint where the sound is actually playing (for example, your headphones). Choose an available mode and press **Start**. Begin with low strength. Stop immediately if the effect is uncomfortable. After changing the controller or playback endpoint, select the new route and start again.

## Output modes

- **HD (USB / vDS):** Requires a separate active four-channel Sony DualSense or DualSense Edge output with the Front Left, Front Right, Back Left, and Back Right channel layout. The haptic signal is sent only to the rear pair; the front channels contain zeros. An installed vDS bridge alone does not prove that its audio endpoint supports this mode.
- **Standard rumble (USB / Bluetooth):** Requires a selected writable direct HID controller. Low- and high-frequency energy drives the two standard motor amplitudes. This is not native HD tactile audio or a game's authored haptic effect. A vDS virtual USB route is not a direct HID rumble route.
- **Source:** WASAPI loopback reads the selected playback endpoint, not a specific game or microphone. Audio is processed locally in memory; it is not saved, transmitted, or replayed through the speaker. Source and HD target must be different, preventing capture feedback. KuroSense does not change the Windows default output or automatically switch to another endpoint.

## Tuning

- Strength controls the tactile signal, independent of system volume. The three-band EQ adjusts low, mid and high energy (approximately below 100 Hz, 100–400 Hz, and above 400 Hz). It does not change the sound heard through your headphones.
- The software buffer can be adjusted from 0–120 ms. Adaptive buffering estimates variation in WASAPI packet arrival and adjusts the buffer to avoid underruns. Calibrate with a steady sound for several seconds; if insufficient packets arrive, calibration is not treated as complete.
- These measurements describe application buffering and packet timing, not physical end-to-end latency from the speaker to your hand. Bluetooth radio delay and the physical controller's response require separate real-device measurement.

## Validation

Automated tests cover default-off behavior, route verification, bounds, stereo separation, EQ, resampling, buffer limits, and calibration on synthetic samples. Real HD output, direct BT rumble, and support inside individual games need hardware-specific confirmation.

Windows API: [WASAPI loopback](https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording) · [IAudioCaptureClient](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nn-audioclient-iaudiocaptureclient).
