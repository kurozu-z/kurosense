<div align="center">
  <img src="assets/icon/KuroSense-window.png" width="112" alt="Иконка KuroSense">
  <h1>KuroSense</h1>
  <p><strong>Твой DualSense. Твои настройки.</strong></p>
  <p>Нативное приложение для управления контроллером, отдачей и эмуляцией в Windows.</p>
  <p>
    <a href="https://github.com/kurozu-z/kurosense/releases/latest"><strong>Скачать</strong></a> · <a href="#интерфейс">Скриншоты</a> · <a href="#возможности">Возможности</a> · <a href="#совместимость-и-приватность">Приватность</a> · <a href="README.md">English</a>
  </p>
  <p>
    <a href="https://github.com/kurozu-z/kurosense/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/kurozu-z/kurosense?style=flat-square&amp;color=8B5CF6"></a>
    <img alt="Built with Rust" src="https://img.shields.io/badge/Built%20with-Rust-8B5CF6?style=flat-square&amp;logo=rust&amp;logoColor=white">
    <img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-8B5CF6?style=flat-square&amp;logo=windows&amp;logoColor=white">
    <a href="https://github.com/kurozu-z/kurosense/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/kurozu-z/kurosense?style=flat-square&amp;color=8B5CF6"></a>
    <a href="https://github.com/kurozu-z/kurosense/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/kurozu-z/kurosense/total?style=flat-square&amp;color=8B5CF6"></a>
  </p>
</div>

![Главный экран KuroSense](docs/screenshots/home.png)

KuroSense объединяет управление DualSense, проверку ввода, настройку обратной связи, игровые профили и выбор режима подключения. Приложение написано на Rust с нативным интерфейсом egui, без браузера и WebView.

## Интерфейс

| Движение | Подсветка |
| :---: | :---: |
| ![3D-модель контроллера и показания датчиков](docs/screenshots/motion.png) | ![Настройки RGB и индикаторов игрока](docs/screenshots/lighting.png) |
| Звук и отдача | Игровые профили |
| ![Настройки Audio-to-Haptics](docs/screenshots/audio.png) | ![Профили и привязки к EXE игр](docs/screenshots/profiles.png) |

Также: [Настройки](docs/screenshots/settings.png) и [Диагностика](docs/screenshots/diagnostics.png).

## Возможности

- **Проверка ввода.** Стики, аналоговые курки, кнопки, два контакта тачпада, заряд, сглаженные показания датчиков и текстурированная 3D-модель. Диагностика отдельно измеряет интервалы получения HID-отчётов.
- **Обратная связь.** Отдельные настройки сопротивления L2/R2, вибрация и HD-тесты, громкость, отдача тачпада, RGB и индикаторы игрока. Доступность конкретных функций зависит от подключения и контроллера.
- **Audio-to-Haptics.** Преобразование звука выбранного устройства воспроизведения Windows в HD-отдачу или обычную вибрацию. Отдельная интенсивность, трёхполосный эквалайзер и настройка программной задержки/буфера.
- **Игровые профили.** Именованные настройки, привязки к подтверждённым идентификаторам контроллеров и опциональное переключение при запуске или закрытии явно выбранного EXE игры.
- **Режимы подключения.** Прямой USB/Bluetooth, опциональный виртуальный USB через vDS или эмуляция Xbox 360 / DualShock 4 через ViGEmBus. Можно выбрать физический контроллер, которым управляешь.
- **Интеграция с Windows.** Опциональный автозапуск, сворачивание и закрытие в трей, защита от запуска второго экземпляра и отключение по бездействию только при поддержке подключения. Адаптивное обновление интерфейса и фоновых операций уменьшает лишнюю работу в простое; измерений загрузки CPU пока нет. Локальные голосовые команды Windows доступны при явном включении.
- **Язык.** По умолчанию английский; русский можно выбрать в настройках.

## Установка

1. Скачай ZIP для Windows x64 из [Releases](https://github.com/kurozu-z/kurosense/releases/latest).
2. Распакуй архив и запусти **KuroSense.exe**.
3. Подключи DualSense по USB или Bluetooth через настройки Windows. Закрой другие программы, уже управляющие этим же контроллером.
4. Выбери контроллер внутри KuroSense и настрой нужные функции.

Для прямого HID-подключения дополнительные драйверы эмуляции не нужны. KuroSense разработан и проверен на Windows 11. Остальные версии Windows и все сочетания контроллеров, прошивок и игр отдельно не проверены.

### Выбор режима подключения

| Режим | Назначение | Дополнительное ПО |
| --- | --- | --- |
| **Native DualSense** | Прямой ввод и доступные функции обратной связи по USB/Bluetooth | Не требуется для стандартного HID |
| **Virtual USB** | Представляет подключённый по Bluetooth DualSense как USB-контроллер, если мост поддерживает нужную функцию | [vDS](https://github.com/hurryman2212/vds/releases/latest) и необходимые для него компоненты USB/IP |
| **Xbox 360 / DualShock 4** | Эмуляция контроллера для игр с XInput или DS4 | [ViGEmBus](https://github.com/nefarius/ViGEmBus), проект больше не развивается |

Устанавливай внешние драйверы из официальных релизов по их собственным инструкциям. KuroSense их не устанавливает и не включает в архив. Для выбранного контроллера используй только один совместимый режим. Если имеется привязка виртуального USB vDS, сначала отключи её вручную и дождись восстановления прямого ввода, затем включи ViGEm-эмуляцию. KuroSense не выполняет скрытное сопряжение, удаление сопряжения или изменение конфигурации HidHide. Для игр с нативной поддержкой DualSense может потребоваться отключение Steam Input.

### Audio-to-Haptics

- **HD:** необходимы отдельный источник звука и активный четырёхканальный выход Sony DualSense с подтверждённой схемой передних и задних каналов. Такое подключение возможно по USB или через совместимый аудиовыход vDS; наличие vDS само по себе не гарантирует HD-режим.
- **Обычная вибрация:** используется доступное прямое HID-подключение с правом записи, в том числе совместимое Bluetooth-подключение. Это преобразование аудио в вибрацию, а не нативная HD-отдача игры.
- Захват начинается только после выбора источника и нажатия Start. Системное устройство вывода не меняется, захваченный звук не воспроизводится через динамик контроллера.

[Настройка Audio-to-Haptics и технические детали](AUDIO-TO-HAPTICS.ru.md)

## Совместимость и приватность

KuroSense не гарантирует все оригинальные функции PlayStation через Bluetooth или в режиме эмуляции. Возможности зависят от игры, прошивки, выбранного контроллера, аудиоустройств Windows и внешних драйверов. Отключение по бездействию доступно только для поддерживаемого прямого Bluetooth с подтверждённым контроллером; неподдерживаемые подключения не отключаются имитацией команды. 3D-модель показывает относительную ориентацию, а не точное положение в пространстве. Измерение интервалов HID и программного буфера не является измерением физической задержки Bluetooth.

Профили и настройки сохраняются локально в `%LOCALAPPDATA%\KuroSense`. Автоматические профили проверяют только пути EXE, которые ты явно привязал к профилям. Audio-to-Haptics использует выбранный локальный источник воспроизведения, не захватывает микрофон и не сохраняет аудиозаписи. Голосовые команды — отдельная опциональная функция локального распознавания Windows, для которой могут потребоваться установленные языковые компоненты. Для приложения не нужны учётная запись или удалённая телеметрия.

## Сборка из исходников

Нужны Rust MSVC для Windows x64, Visual Studio Build Tools с поддержкой C++ и Windows SDK (включая `rc.exe`).

```powershell
git clone https://github.com/kurozu-z/kurosense.git
cd kurosense
cargo test --release --locked
cargo build --release --locked
```

Готовый файл: `target\release\kurosense.exe`. Иконка и 3D-материалы встроены: отдельно скачивать их при обычной сборке не нужно. Тесты покрывают синтетические отчёты HID, данные модели, поведение профилей, переходы состояний и обработку сигналов. Физическую отдачу, конкретные аудиоустройства и совместимость с играми необходимо проверить на реальном оборудовании.

## Авторы и лицензии

В разделе движения используется модель [Playstation 5 Dualsense](https://sketchfab.com/3d-models/playstation-5-dualsense-878c1f882808477ab81c2fe86d5a3936) автора [AHarmlessPotato](https://sketchfab.com/AHarmlessPotato) под лицензией [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Для KuroSense изменены упаковка атрибутов меша, система координат, размер текстур и освещение; исходные 111 676 треугольников сохранены. [Атрибуция модели](assets/dualsense/ATTRIBUTION.txt).

Сторонние библиотеки сохраняют собственные лицензии и уведомления: [Third-party notices](THIRD_PARTY_NOTICES.md). Общая лицензия на собственный код KuroSense пока не объявлена. Это не изменяет лицензию указанной 3D-модели или сторонних зависимостей.

KuroSense — независимый проект, который не связан с Sony, PlayStation, Microsoft или авторами внешних драйверов и не одобрен ими.


Скриншоты получены из приложения с тестовыми данными. Они не являются измерениями физического устройства.

## История звёзд

<p align="center">
  <a href="https://star-history.com/#kurozu-z/kurosense&amp;Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=kurozu-z/kurosense&amp;type=Date&amp;theme=dark">
      <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=kurozu-z/kurosense&amp;type=Date">
      <img alt="KuroSense star history" src="https://api.star-history.com/svg?repos=kurozu-z/kurosense&amp;type=Date" width="720">
    </picture>
  </a>
</p>
