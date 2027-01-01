## KuroSense 0.4.6 — Game mod discovery

- New **Mods** page: browse a live external community catalog by game, name and feature; sort by recently added, updated or name.
- Separate mod details with creator credit, source links and on-demand artwork; explicit indication that KuroSense compatibility is unverified.
- Fetches only when opened or refreshed; bounded local cache and visible-cover loading, with no automatic installation, launching or executing mods.
- English and Russian UI; native desktop rendering, keyboard-accessible dropdowns and small-window layout.

Catalog source: [DSX-Mods by Paliverse](https://github.com/Paliverse/DSX-Mods). The software does not bundle, redistribute or mirror the catalog entries, artworks or mods. This release does **not** implement the DSX UDP or named-pipe mod protocol and does not claim that listed mods work with KuroSense.

### Download and verification

Extract KuroSense-0.4.6-Windows-x64.zip, close older instances including the system tray, and open KuroSense.exe. Your configuration is preserved. Windows x64 binary is unsigned. A separate SHA-256 file is provided. 120 unit tests passed; one opt-in live, read-only catalog test validated 41 records, 30 cover references, and the SHA-256 of a sample JPEG. UI smoke tests covered two languages and minimum-size windows on synthetic catalog data. Hardware and game-specific mod behavior are not verified in this release.

### Русский

Добавлена вкладка «Моды»: поиск, фильтры, сортировка, новые/обновлённые записи, подробные карточки и ссылки на оригинальные страницы. Каталог загружается по HTTPS, обложки только по необходимости. Это каталог для просмотра, не мод-сервер DSX; работа модов с KuroSense пока не подтверждена. Установка модов автоматически не выполняется. Закрой старый экземпляр программы и запусти новый EXE. Настройки сохраняются.

[Russian README](README.ru.md) · [Third-party notices](THIRD_PARTY_NOTICES.md)