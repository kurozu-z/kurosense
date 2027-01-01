// English labels for controller overview and status pages. Keep Russian originals
// as keys so the existing RU interface and profile formats retain their labels.
pub(super) fn translate(s: &str) -> Option<String> {
    let label = match s {
        "Триггеры" => "Triggers",
        "Моды" => "Mods",
        "Игровые моды" => "Game mods",
        "Переключение режима…" => "Switching mode…",
        "Для HD-теста нужен прямой Bluetooth" => "Direct Bluetooth is required for HD test",
        "Нужен один USB/vDS-контроллер" => "One USB/vDS controller required",
        "Геймпад" => "Gamepad",
        "Курки" => "Triggers",
        "Подключение" => "Connection",
        "Диагностика" => "Diagnostics",
        "Движение" => "Motion",
        "Звук и отдача" => "Audio & haptics",
        "Подсветка" => "Lighting",
        "Профили" => "Profiles",
        "Настройки" => "Settings",
        "Виртуальный USB" => "Virtual USB",
        "Запуск USB" => "Starting USB",
        "Нет подключения" => "Disconnected",
        "Служба vDS работает" => "vDS service running",
        "USB/IP подключён" => "USB/IP connected",
        "vDS · нет доступа" => "vDS · no access",
        "vDS не запущена" => "vDS not running",
        "vDS не установлена" => "vDS not installed",
        "Мой геймпад" => "My gamepad",
        "Адаптивные курки" => "Adaptive triggers",
        "Тест движения" => "Motion test",
        "Нажми PS для подключения" => "Press PS to connect",
        "Ручной профиль" => "Manual profile",
        "Режим XInput" => "XInput mode",
        "Управление из игры" => "Game-controlled",
        "Левый стик" => "Left stick",
        "Правый стик" => "Right stick",
        "Вручную" => "Manual",
        "Игра" => "Game",
        "Выключить RGB" => "Turn off RGB",
        "RGB выключен" => "RGB off",
        "Индикаторы игрока" => "Player LEDs",
        "Применить" => "Apply",
        "Отдать игре" => "Game control",
        "Выбор сохранён · управляет игра" => {
            "Saved selection · game control"
        }
        "Выбор сохранён · не применён" => "Selection saved · not applied",
        "Сохранено · ошибка применения" => "Saved · apply failed",
        "Сохранено · ждёт контроллер" => "Saved · awaiting controller",
        "Сохранено · восстановится при подключении" => {
            "Saved · restored on connection"
        }
        "Проверка отдачи" => "Haptics test",
        "Обычная вибрация длится 0,35 секунды." => {
            "Standard rumble lasts 0.35 seconds."
        }
        "HD-тест проходит слева направо." => {
            "HD test runs from left to right."
        }
        "Через 4-канальный выход DualSense" => "Via DualSense 4-channel output",
        "Доступен по прямому Bluetooth" => "Available via direct Bluetooth",
        "Для HD-теста выбери прямой Bluetooth" => {
            "Use direct Bluetooth for the HD test"
        }
        "Вибрация" => "Vibration",
        "HD-тест" => "HD test",
        "Мой профиль" => "My profile",
        "Гонки" => "Racing",
        "Стрельба" => "Shooter",
        "Пульсация" => "Pulse",
        "Без эффектов" => "No effects",
        "L2   Левый курок" => "L2   Left trigger",
        "R2   Правый курок" => "R2   Right trigger",
        "Выкл." => "Off",
        "Сопротивление" => "Resistance",
        "Спуск" => "Break",
        "Начало хода" => "Start position",
        "Сила" => "Strength",
        "Частота, Гц" => "Frequency, Hz",
        "Сопротивление отключено" => "Resistance disabled",
        "Для штатных эффектов игры сбрось ручное сопротивление." => {
            "Reset manual resistance to use the game's native trigger effects."
        }
        "Сбросить" => "Reset",
        "Сохранить профиль" => "Save profile",
        "Физические геймпады" => "Physical controllers",
        "Активное устройство" => "Active device",
        "Переподключить HID" => "Reconnect HID",
        "Виртуальный USB · vDS" => "Virtual USB · vDS",
        "Подключён" => "Connected",
        "Готов" => "Ready",
        "Нет готовности" => "Not ready",
        "Не установлен" => "Not installed",
        "Нужны vDS и USB/IP, чтобы игра видела настоящий DualSense." => {
            "Install vDS and USB/IP so games recognize a native DualSense."
        }
        "Виртуальный DualSense доступен; нативные эффекты остаются у игры." => {
            "Virtual DualSense available; native effects remain game-controlled."
        }
        "Подключай виртуальный USB только к выбранному Bluetooth-геймпаду." => {
            "Attach virtual USB only to the selected Bluetooth controller."
        }
        "Сопряжение vDS" => "vDS pairing",
        "Обновить" => "Refresh",
        "Скачать vDS" => "Download vDS",
        "Отключить USB" => "Detach USB",
        "Присоединить" => "Attach",
        "Звук Windows" => "Windows sound",
        "Тест динамика" => "Speaker test",
        "Режим контроллера" => "Controller mode",
        "ViGEmBus готов" => "ViGEmBus ready",
        "ViGEmBus недоступен" => "ViGEmBus unavailable",
        "Мёртвая зона" => "Deadzone",
        "Подключи геймпад." => "Connect a controller.",
        "Перед сменой вернись в DualSense." => "Switch to DualSense first.",
        "Можно включить виртуальный геймпад." => {
            "Virtual controller available."
        }
        "Проверь драйвер и владельца vDS." => {
            "Check the driver and vDS owner."
        }
        "HidHide не меняется автоматически: игре могут быть видны оба устройства." => {
            "HidHide is not changed automatically: games may see both devices."
        }
        "Устройства и службы" => "Devices & services",
        "Ввод HID" => "HID input",
        "Служба vDS" => "vDS service",
        "Драйвер USB/IP" => "USB/IP driver",
        "USB-геймпад" => "USB controller",
        "Выход DualSense" => "DualSense output",
        "Микрофон DualSense" => "DualSense microphone",
        "Есть" => "Yes",
        "Нет" => "No",
        "Датчики" => "Sensors",
        "Связь и частота" => "Connection & polling",
        "Гироскоп" => "Gyroscope",
        "Ускорение" => "Acceleration",
        "Стики" => "Sticks",
        "Байты кнопок" => "Button bytes",
        "Тачпад" => "Touchpad",
        "Аудиоустройства определяются по имени в Windows." => {
            "Audio devices are identified by their Windows names."
        }
        "Обновить статус" => "Refresh status",
        "Поворачивай геймпад" => "Rotate the controller",
        "Включи DualSense" => "Power on DualSense",
        "Держи геймпад ровно и нажми «В центр», чтобы задать исходное положение." => {
            "Hold the controller level and press Center to set the initial orientation."
        }
        "Гироскоп, °/с" => "Gyroscope, °/s",
        "Ускорение, g" => "Acceleration, g",
        "В центр" => "Center",
        _ => {
            if let Some(n) = s
                .strip_prefix("Белый индикатор ")
                .filter(|n| n.parse::<u8>().is_ok_and(|v| (1..=5).contains(&v)))
            {
                return Some(format!("White player LED {n}"));
            }
            if let Some(n) = s
                .strip_prefix("Найдено: ")
                .filter(|n| n.parse::<usize>().is_ok())
            {
                return Some(format!("Found: {n}"));
            }
            return None;
        }
    };
    Some(label.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_overview_display_literals_have_english_labels() {
        for (number, line) in include_str!("view.rs").lines().enumerate() {
            for literal in line.split('"').skip(1).step_by(2) {
                if literal
                    .chars()
                    .any(|c| ('\u{0400}'..='\u{04ff}').contains(&c))
                {
                    let shown = literal.replace("{}", "1");
                    assert!(
                        translate(&shown).is_some(),
                        "view.rs:{}: {}",
                        number + 1,
                        literal
                    );
                }
            }
        }
    }

    #[test]
    fn dynamic_indicators_and_counts_translate_only_known_formats() {
        assert_eq!(
            translate("Белый индикатор 5").as_deref(),
            Some("White player LED 5")
        );
        assert_eq!(translate("Найдено: 0").as_deref(), Some("Found: 0"));
        assert_eq!(translate("Найдено: 17").as_deref(), Some("Found: 17"));
        assert_eq!(translate("Найдено: user-defined").as_deref(), None);
        assert_eq!(translate("A custom profile").as_deref(), None);
    }
}
