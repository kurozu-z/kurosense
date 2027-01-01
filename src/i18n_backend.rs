//! Known KuroSense runtime status/error strings. Only translate at the UI boundary;
//! persistence keys, profile names, raw device names and OS/provider diagnostics are not strings to rewrite.
//! The English UI is the default. Keep the exact original text for unknown messages.
const EXACT: &[(&str,&str)] = &[
    ("HD probe needs direct writable Bluetooth with no emulation or audio-rumble stream.", "Для HD-теста нужен прямой Bluetooth с доступом записи, без эмуляции и вибрации от звука."),
    ("HD test already running", "HD-тест уже выполняется"),
    ("HD gain is zero; increase it and apply feedback settings first", "Увеличь силу HD-отдачи и примени настройки"),
    ("HD probe: brief initialization, then left and right HD signals.", "HD-тест: короткая начальная вибрация, затем HD слева и справа."),
    ("No active controller for HD probe", "Нет активного геймпада для HD-теста"),
    ("HD reports submitted. Feel left then right; vibration itself is not verified.", "HD-сигнал отправлен. Проверь отдачу слева, затем справа."),
    ("HD test cancelled", "HD-тест отменён"),
    ("HD test interrupted by disconnect", "HD-тест прерван отключением геймпада"),
    ("Test gain is zero; increase it and apply settings first", "Сила теста равна нулю. Увеличь её и примени настройки."),
    ("Choose two different devices: the audio source and a quad-channel DualSense.", "Выбери два разных устройства: источник звука и четырёхканальный DualSense."),
    ("The device is unavailable. Refresh the output list.", "Устройство недоступно. Обнови список выходов."),
    ("Select one DualSense audio output in Windows.", "Нужен один аудиовыход DualSense в Windows"),
    ("The device did not release its audio buffer.", "Устройство не освободило аудиобуфер"),
    ("Unknown response from the vDS service.", "Неизвестный ответ службы vDS"),
    ("vDS error", "Ошибка vDS"),
    ("Check the vDS installation.", "Проверь установку vDS"),
    ("vDS did not confirm the change.", "vDS не подтвердил изменение"),
    ("Select a controller.", "Выбери геймпад"),
    ("Windows will ask for confirmation before changing the binding.", "Для изменения привязки Windows запросит подтверждение."),
    ("Press the PS button on the DualSense or connect the cable.", "Включи DualSense кнопкой PS или подключи кабель"),
    ("The controller is available for reading only.", "Контроллер доступен только для чтения"),
    ("Unknown application settings format.", "Неизвестный формат настроек приложения."),
    ("The application path contains unsupported characters.", "Путь программы содержит неподдерживаемые символы."),
    ("Invalid path to the KuroSense executable.", "Некорректный путь к EXE KuroSense."),
    ("Startup already points to another KuroSense executable. Check the entry in Windows settings.", "В автозапуске уже указан другой путь KuroSense. Проверь запись в настройках Windows."),
    ("Windows did not confirm the startup change.", "Windows не подтвердил изменение автозапуска."),
    ("Open KuroSense", "Открыть KuroSense"),
    ("Exit", "Выход"),
    ("Windows could not create the tray icon.", "Windows не создал значок в трее."),
    ("The system tray is available only on Windows.", "Трей доступен только в Windows."),
    ("The Windows system tray did not respond. The window was left open.", "Трей Windows не ответил. Окно оставлено открытым."),
    ("The HD test requires a direct Bluetooth connection without Xbox emulation.", "Для HD-теста нужен прямой Bluetooth без Xbox"),
    ("Invalid lighting settings.", "Неверные параметры подсветки"),
    ("Command sent.", "Команда отправлена"),
    ("No active controller.", "Нет активного геймпада"),
    ("HD test completed — left, then right.", "HD-тест завершён — слева, затем справа"),
    ("No HID data. Check the connection or HidHide.", "Нет данных HID. Проверь подключение или HidHide."),
    ("The settings file is too large.", "Файл настроек слишком велик."),
    ("Invalid settings file path.", "Некорректный путь настроек."),
    ("Invalid filename.", "Некорректное имя файла."),
    ("Invalid settings file.", "Некорректный файл настроек."),
    ("Invalid or excessive profile parameters.", "Некорректные или слишком большие параметры профиля."),
    ("Default", "По умолчанию"),
    ("Invalid or unsupported named-profile format.", "Некорректный или неподдерживаемый формат именованных профилей."),
    ("Profile not found.", "Профиль не найден."),
    ("Enter a profile name (1–64 characters).", "Укажи имя профиля (1–64 символа)."),
    ("A profile with that name already exists.", "Профиль с таким именем уже существует."),
    ("The profile limit has been reached.", "Достигнут лимит профилей."),
    ("The available profile IDs have been exhausted.", "Исчерпаны идентификаторы профилей."),
    ("The default profile cannot be deleted.", "Исходный профиль нельзя удалить."),
    ("Select the full path to the game executable.", "Выбери полный путь к EXE игры."),
    ("Select an existing game executable.", "Выбери существующий EXE-файл игры."),
    ("The executable path contains an unsupported name.", "Путь EXE содержит неподдерживаемое имя."),
    ("This executable is already assigned to another profile.", "Этот EXE уже назначен другому профилю."),
    ("The profile's game limit has been reached.", "Достигнут лимит игр профиля."),
    ("Invalid controller identifier.", "Некорректный идентификатор контроллера."),
    ("The device limit has been reached.", "Достигнут лимит устройств."),
    ("An absolute path to the game executable is required.", "Требуется абсолютный путь к EXE игры."),
    ("One of the selected processes could not be checked. The last profile was retained.", "Не удалось проверить один из выбранных процессов. Последний профиль сохранён."),
    ("ViGEmBus is unavailable.", "Нет ViGEmBus"),
    ("ViGEmBus could not create the controller.", "ViGEmBus не создал контроллер"),
    ("Unknown audio output mode.", "Неизвестный режим вывода звука."),
    ("No accessible DualSense. Connect a controller or check its HID permissions.", "Нет доступного DualSense. Подключи контроллер или проверь его доступ к HID."),
    ("Scanning for controllers", "Поиск контроллеров"),
    ("HID monitoring paused", "Наблюдение за HID приостановлено"),
    ("Switching controller", "Переключение контроллера"),
    ("Connect and select a compatible writable controller before starting audio haptics.", "Подключи и выбери совместимый контроллер с доступом на запись перед запуском звуковой отдачи."),
    ("Not a DualSense gamepad interface", "Это не игровой HID-интерфейс DualSense"),
    ("Controller identity changed during enumeration", "Идентификатор контроллера изменился во время обнаружения"),
    ("Idle disconnect requires native Bluetooth with a verified controller address", "Для отключения по бездействию нужен прямой Bluetooth с подтверждённым адресом контроллера"),
    ("No verified native Bluetooth identity", "Нет подтверждённого идентификатора прямого Bluetooth"),
    ("Controller address changed; disconnect cancelled", "Адрес контроллера изменился; отключение отменено"),
    ("Invalid Bluetooth address", "Некорректный адрес Bluetooth"),
    ("Native Bluetooth with a verified identity is required", "Нужен прямой Bluetooth с подтверждённым идентификатором"),
    ("The authenticated controller is not connected on an accessible Windows radio", "Подтверждённый контроллер не подключён ни к одному доступному Bluetooth-адаптеру Windows"),
    ("Virtual target released after reconnect timeout", "Виртуальный контроллер отключён по истечении времени переподключения"),
    ("Waiting for controller", "Ожидание контроллера"),
    ("Virtual target unavailable: check ViGEmBus and detach active vDS routing first.", "Виртуальный контроллер недоступен: проверь ViGEmBus и сначала отключи активное перенаправление vDS."),
    ("Invalid feedback settings", "Некорректные настройки отдачи"),
    ("Controller disconnected", "Контроллер отключён"),
    ("Bluetooth disconnected after idle", "Bluetooth отключён по бездействию"),
    ("Bluetooth only", "Только Bluetooth"),
    ("No Bluetooth", "Нет Bluetooth"),
    ("xbox connected", "Подключена эмуляция Xbox"),
    ("ds4 connected", "Подключена эмуляция DualShock 4"),
    ("Choose an installed English or Russian desktop speech recognizer.", "Выбери установленный английский или русский распознаватель речи Windows."),
    ("Enable local push-to-talk first.", "Сначала включи локальное голосовое управление по удержанию кнопки."),
    ("Local speech worker stopped.", "Локальный модуль распознавания речи остановился."),
    ("Windows desktop speech unavailable or blocked by system policy.", "Распознавание речи Windows недоступно или заблокировано системной политикой."),
    ("Windows desktop speech recognition is unavailable on this system.", "Распознавание речи Windows недоступно на этой системе."),
    ("Windows system folder not found.", "Системная папка Windows не найдена."),
    ("Missing speech input pipe.", "Не удалось открыть канал передачи данных распознавателю."),
    ("Missing speech status pipe.", "Не удалось открыть канал получения ответа распознавателя."),
    ("Speech component did not accept the command list.", "Системный распознаватель речи не принял список команд."),
    ("Local speech engine did not respond in time.", "Локальный распознаватель речи не ответил вовремя."),
    ("Could not initialize Windows desktop speech or its local grammar.", "Не удалось инициализировать распознавание речи Windows или локальный словарь команд."),
    ("Local speech worker closed unexpectedly.", "Локальный модуль распознавания речи неожиданно завершился."),
    ("Invalid reply from local recognizer.", "Некорректный ответ локального распознавателя."),
    ("Unrecognized grammar entry.", "Неизвестная команда в локальном словаре."),
    ("Local Windows speech recognition failed.", "Ошибка локального распознавания речи Windows."),
    ("A microphone session is already active.", "Микрофон уже используется локальным распознавателем."),
    ("Microphone driver did not release its buffer. Restart KuroSense before retrying.", "Драйвер микрофона не освободил буфер. Перезапусти KuroSense перед повторной попыткой."),
];
const PREFIX: &[(&str, &str)] = &[
    (
        "DualSense 4-channel audio unavailable · ",
        "Недоступен 4-канальный звук DualSense · ",
    ),
    ("Audio preparation failed · ", "Ошибка подготовки аудио · "),
    ("Audio test did not finish · ", "Аудиотест не завершён · "),
    ("No connection to vdsd · ", "Нет связи с vdsd · "),
    (
        "vDS command failed · code ",
        "Команда vDS не выполнена · код ",
    ),
    (
        "Could not open the specified executable: ",
        "Не удалось открыть указанный EXE: ",
    ),
    (
        "No available Bluetooth radio: ",
        "Нет доступного Bluetooth-адаптера: ",
    ),
    ("Bluetooth disconnect: ", "Отключение Bluetooth: "),
    ("Idle disconnect: ", "Отключение по бездействию: "),
    (
        "Could not start push-to-talk: ",
        "Не удалось запустить голосовое управление по кнопке: ",
    ),
    (
        "Cannot start Windows desktop speech: ",
        "Не удалось запустить распознавание речи Windows: ",
    ),
];
// These bounded templates preserve the variable part verbatim, including Windows codes / language.
const AFFIXES: &[(&str, &str, &str, &str)] = &[
    (
        "No installed local Windows desktop speech recognizer for ",
        ".",
        "Не установлен локальный распознаватель речи Windows для языка ",
        ".",
    ),
    (
        "Default microphone unavailable (Windows ",
        "); check Windows microphone access.",
        "Микрофон по умолчанию недоступен (Windows ",
        "); проверь разрешения доступа к микрофону Windows.",
    ),
    (
        "Microphone buffer preparation failed (",
        ").",
        "Не удалось подготовить буфер микрофона (",
        ").",
    ),
    (
        "Could not start microphone input (Windows ",
        ").",
        "Не удалось начать запись с микрофона (Windows ",
        ").",
    ),
];
const WASAPI_STAGES: &[(&str, &str)] = &[
    ("Acquire quad buffer", "Получение четырёхканального буфера"),
    ("Audio enumerator", "Обнаружение аудиоустройств"),
    ("Bind capture event", "Привязка события захвата"),
    ("Bind render event", "Привязка события вывода"),
    ("Capture interface", "Интерфейс захвата"),
    ("Capture source is unavailable", "Источник звука недоступен"),
    ("Check next packet", "Проверка следующего пакета"),
    ("Choose distinct endpoints", "Выбери разные аудиоустройства"),
    (
        "Commit initial silence",
        "Отправка начального нулевого сигнала",
    ),
    (
        "Controller no longer quadraphonic",
        "Контроллер больше не поддерживает четырёхканальный звук",
    ),
    ("Controller PCM format", "Формат PCM контроллера"),
    ("Create audio event", "Создание аудиособытия"),
    ("Endpoint count", "Количество аудиоустройств"),
    (
        "Expected system playback -> verified quad DualSense (USB/vDS)",
        "Требуется системный вывод звука → проверенный четырёхканальный DualSense (USB/vDS)",
    ),
    (
        "Haptic output is unavailable",
        "Устройство тактильной отдачи недоступно",
    ),
    ("Initialize capture thread", "Инициализация потока захвата"),
    ("Initialize COM", "Инициализация COM"),
    (
        "Initialize quad renderer",
        "Инициализация четырёхканального вывода",
    ),
    (
        "Initialize WASAPI loopback",
        "Инициализация WASAPI loopback",
    ),
    ("Invalid render queue", "Некорректная очередь вывода"),
    ("List devices", "Получение списка устройств"),
    ("List render endpoints", "Получение списка устройств вывода"),
    ("Measure render queue", "Измерение очереди вывода"),
    (
        "Open controller",
        "Подключение к аудиоустройству контроллера",
    ),
    (
        "Open haptic route",
        "Подключение к каналу тактильной отдачи",
    ),
    ("Open source", "Подключение к источнику"),
    (
        "Prime quad silence",
        "Заполнение начального четырёхканального буфера нулями",
    ),
    ("Read loopback stream", "Чтение потока loopback"),
    ("Read source packet", "Чтение аудиопакета"),
    ("Release capture packet", "Освобождение пакета захвата"),
    ("Render buffer size", "Размер буфера вывода"),
    ("Render interface", "Интерфейс вывода"),
    ("Source PCM format", "Формат PCM источника"),
    ("Start loopback", "Запуск loopback"),
    ("Start tactile output", "Запуск тактильного вывода"),
    (
        "Submit quad haptic buffer",
        "Передача четырёхканального буфера отдачи",
    ),
    (
        "Verify controller output",
        "Проверка устройства вывода контроллера",
    ),
    ("Verify source", "Проверка источника"),
    ("Wait for render event", "Ожидание события вывода"),
];

// Common Win32 errors produced by Rust std::io::Error::to_string(). Match BOTH
// the message and code; never infer the message from an arbitrary numeric suffix.
const SYSTEM: &[(u32, &str, &str)] = &[
    (2, "The system cannot find the file specified.", "Не удается найти указанный файл."),
    (3, "The system cannot find the path specified.", "Системе не удается найти указанный путь."),
    (5, "Access is denied.", "Отказано в доступе."),
    (6, "The handle is invalid.", "Неверный дескриптор."),
    (8, "Not enough memory resources are available to process this command.", "Недостаточно ресурсов памяти для обработки этой команды."),
    (13, "The data is invalid.", "Недопустимые данные."),
    (21, "The device is not ready.", "Устройство не готово."),
    (31, "A device attached to the system is not functioning.", "Присоединенное к системе устройство не работает."),
    (32, "The process cannot access the file because it is being used by another process.", "Процесс не может получить доступ к файлу, так как этот файл занят другим процессом."),
    (50, "The request is not supported.", "Такой запрос не поддерживается."),
    (87, "The parameter is incorrect.", "Параметр задан неверно."),
    (109, "The pipe has been ended.", "Канал был закрыт."),
    (121, "The semaphore timeout period has expired.", "Превышен таймаут семафора."),
    (122, "The data area passed to a system call is too small.", "Область данных, переданная по системному вызову, слишком мала."),
    (126, "The specified module could not be found.", "Не найден указанный модуль."),
    (127, "The specified procedure could not be found.", "Не найдена указанная процедура."),
    (183, "Cannot create a file when that file already exists.", "Невозможно создать файл, так как он уже существует."),
    (995, "The I/O operation has been aborted because of either a thread exit or an application request.", "Операция ввода/вывода была прервана из-за завершения потока команд или по запросу приложения."),
    (997, "Overlapped I/O operation is in progress.", "Протекает наложенное событие ввода/вывода."),
    (1058, "The service cannot be started, either because it is disabled or because it has no enabled devices associated with it.", "Указанная служба не может быть запущена, так как отключена либо она сама, либо все связанные с ней устройства."),
    (1060, "The specified service does not exist as an installed service.", "Указанная служба не установлена."),
    (1117, "The request could not be performed because of an I/O device error.", "Запрос не был выполнен из-за ошибки ввода/вывода на устройстве."),
    (1167, "The device is not connected.", "Устройство не подключено."),
    (1168, "Element not found.", "Элемент не найден."),
    (1223, "The operation was canceled by the user.", "Операция была отменена пользователем."),
    (1460, "This operation returned because the timeout period expired.", "Возврат из операции произошел из-за превышения времени ожидания."),
    (1722, "The RPC server is unavailable.", "Сервер RPC недоступен."),
    (1784, "The supplied user buffer is not valid for the requested operation.", "Имеющийся буфер не подходит для указанной операции."),
    (2250, "This network connection does not exist.", "Сетевое подключение не существует."),
];

pub(super) fn translate(s: &str) -> Option<String> {
    convert(s, false, 0)
}
pub(super) fn russian(s: &str) -> Option<String> {
    convert(s, true, 0)
}

fn convert(s: &str, ru: bool, depth: usize) -> Option<String> {
    // Nested errors can be prefixed by the active emulation backend. Never attempt unbounded recursive decoding.
    if depth > 4 {
        return None;
    }
    for &(en, rs) in EXACT {
        let (before, after) = if ru { (en, rs) } else { (rs, en) };
        if before == s {
            return Some(after.into());
        }
    }
    for &(en_pre, en_end, rs_pre, rs_end) in AFFIXES {
        let (pre, end, new_pre, new_end) = if ru {
            (en_pre, en_end, rs_pre, rs_end)
        } else {
            (rs_pre, rs_end, en_pre, en_end)
        };
        if let Some(detail) = s.strip_prefix(pre).and_then(|x| x.strip_suffix(end)) {
            if !detail.is_empty() {
                return Some(format!("{new_pre}{detail}{new_end}"));
            }
        }
    }
    if let Some((message, number)) = s.rsplit_once(" (os error ") {
        if let Some(code) = number.strip_suffix(')').and_then(|n| n.parse::<u32>().ok()) {
            for &(n, en, rs) in SYSTEM {
                if n != code {
                    continue;
                }
                let (before, after) = if ru { (en, rs) } else { (rs, en) };
                if message.trim_end_matches('.') == before.trim_end_matches('.') {
                    return Some(format!("{after} (os error {number}"));
                }
            }
        }
    }
    // WASAPI error messages are generated from fixed C++ stage names and the exact HRESULT.
    if let Some((stage, number)) = s.split_once(" (WASAPI 0x") {
        if number
            .strip_suffix(')')
            .is_some_and(|num| num.len() == 8 && num.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            for &(en, rs) in WASAPI_STAGES {
                let (before, after) = if ru { (en, rs) } else { (rs, en) };
                if stage == before {
                    return Some(format!("{after} (WASAPI 0x{number}"));
                }
            }
        }
    }
    for &(en, rs) in PREFIX {
        let (before, after) = if ru { (en, rs) } else { (rs, en) };
        if let Some(detail) = s.strip_prefix(before) {
            if !detail.is_empty() {
                return Some(format!(
                    "{after}{}",
                    convert(detail, ru, depth + 1).as_deref().unwrap_or(detail)
                ));
            }
        }
        // Reformat a known already-localized envelope only if its nested diagnostic can be translated.
        if let Some(detail) = s.strip_prefix(after) {
            if let Some(result) = convert(detail, ru, depth + 1) {
                return Some(format!("{after}{result}"));
            }
        }
    }
    for (prefix_en, prefix_ru) in [
        ("xbox: ", "Xbox: "),
        ("ds4: ", "DualShock 4: "),
        ("vDS · ", "vDS · "),
    ] {
        if let Some(detail) = s
            .strip_prefix(prefix_en)
            .or_else(|| s.strip_prefix(prefix_ru))
        {
            let translated = convert(detail, ru, depth + 1);
            let nice = if prefix_en == "xbox: " {
                "Xbox: "
            } else if prefix_en == "ds4: " {
                "DualShock 4: "
            } else {
                prefix_en
            };
            if let Some(body) = translated {
                return Some(format!("{nice}{body}"));
            }
            if !s.starts_with(nice) {
                return Some(format!("{nice}{detail}"));
            }
        }
    }
    // Unknown OS or third-party messages remain intact.
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_bilingual_roundtrip() {
        for &(en, rs) in EXACT {
            assert_eq!(translate(rs).as_deref(), Some(en));
            assert_eq!(russian(en).as_deref(), Some(rs));
        }
    }
    #[test]
    fn dynamic_codes_and_paths() {
        let err = r"Не удалось открыть указанный EXE: C:\Games\Моя игра\game.exe (os error 5)";
        let en = translate(err).unwrap();
        assert_eq!(
            en,
            r"Could not open the specified executable: C:\Games\Моя игра\game.exe (os error 5)"
        );
        assert_eq!(russian(&en).as_deref(), Some(err));
        for &(ep, es, rp, rs) in AFFIXES {
            let en = format!("{ep}ru-RU 17{es}");
            let r = format!("{rp}ru-RU 17{rs}");
            assert_eq!(russian(&en), Some(r.clone()));
            assert_eq!(translate(&r), Some(en));
        }
    }
    #[test]
    fn nested_and_wasapi() {
        assert_eq!(
            russian("Idle disconnect: No verified native Bluetooth identity").as_deref(),
            Some("Отключение по бездействию: Нет подтверждённого идентификатора прямого Bluetooth")
        );
        assert_eq!(
            translate("ds4: Нет ViGEmBus").as_deref(),
            Some("DualShock 4: ViGEmBus is unavailable.")
        );
        for &(en, rs) in WASAPI_STAGES {
            let suffix = " (WASAPI 0x88890004)";
            let e = format!("{en}{suffix}");
            let r = format!("{rs}{suffix}");
            assert_eq!(russian(&e), Some(r.clone()));
            assert_eq!(translate(&r), Some(e));
        }
    }
    #[test]
    fn standard_win32_error_keeps_code_and_rejects_ambiguous_details() {
        for &(code, en, rs) in SYSTEM {
            let english = format!("{en} (os error {code})");
            let russian_text = format!("{rs} (os error {code})");
            assert_eq!(translate(&russian_text), Some(english.clone()));
            assert_eq!(russian(&english), Some(russian_text));
        }
        assert_eq!(translate("Отказано в доступе. (os error 7)"), None);
        assert_eq!(translate("x: Отказано в доступе. (os error 5)"), None);
        assert_eq!(
            translate("Нет связи с vdsd · Отказано в доступе. (os error 5)").as_deref(),
            Some("No connection to vdsd · Access is denied. (os error 5)")
        );
    }
    #[test]
    fn unknown_diagnostics_are_unchanged() {
        for s in [
            "Mystery device xyz",
            r"C:\Игры\Тест.exe",
            "7c:31:88:00:11:34",
            "Initialize COM (WASAPI 0xINVALID!)",
            "profile id 2",
            "preset_aaa",
            "80/80 writes in 4ms",
        ] {
            assert_eq!(translate(s), None);
            assert_eq!(russian(s), None);
        }
    }
}
