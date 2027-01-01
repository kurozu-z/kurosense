## KuroSense 0.4.8 - Tray idle and USB HD reliability

- Fixed a native Windows event-loop busy spin while the app is hidden or minimized to the tray. Visible rendering remains on the normal path.
- Reduced idle background refreshes when no controller is connected.
- Improved USB/vDS HD and speaker test endpoint discovery after restart: revalidate the selected controller, wait briefly for its verified quad audio endpoint, and warm up the stream. No automatic USB detach/reattach or fallback to an unrelated audio device.
- Preserves profiles, language, settings, and the read-only Mods catalog from 0.4.6.

### Verification

123 automated tests passed; three opt-in hardware/network tests were skipped. On one Windows 11 PC, three short isolated tray-idle samples with no controller connected measured 0.00–0.04% total CPU, compared with 8.09% on the previous build; restoring the tray window succeeded in all three runs. Results depend on the system. Physical HD feedback and every controller/game combination have not been independently verified.

### Update

Close the previous version, including its tray icon. Extract **KuroSense-0.4.8-Windows-x64.zip**, then run KuroSense.exe. Existing profiles and settings remain. The executable is unsigned and no drivers are bundled. Verify the ZIP using the accompanying SHA-256 file.

### Русский

Исправлена высокая загрузка процессора при сворачивании в трей без геймпада. Улучшен поиск аудиоустройства HD после перезапуска с подключённым USB/vDS, без автоматического переподключения. Настройки и профили сохраняются. Физическая HD-отдача зависит от устройства и не проверялась независимо.

[Russian README](README.ru.md) · [Third-party notices](THIRD_PARTY_NOTICES.md)
