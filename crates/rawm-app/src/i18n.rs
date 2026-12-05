//! Key-based translations.
//!
//! Every user-visible string goes through [`translate`]; there are no hardcoded
//! UI strings. Adding a language means adding one column to [`TABLE`].

use rawm_profiles::Language;

/// A supported UI language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    /// English.
    En,
    /// Russian.
    Ru,
}

impl Lang {
    /// Resolves the configured language, following the OS when asked to.
    #[must_use]
    pub fn resolve(configured: Language) -> Self {
        match configured {
            Language::En => Self::En,
            Language::Ru => Self::Ru,
            Language::System => Self::system(),
        }
    }

    /// Detects the OS language.
    #[must_use]
    pub fn system() -> Self {
        for variable in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(value) = std::env::var(variable)
                && value.to_ascii_lowercase().starts_with("ru")
            {
                return Self::Ru;
            }
        }
        Self::En
    }

    /// Returns the two-letter code.
    #[must_use]
    #[allow(dead_code)]
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ru => "ru",
        }
    }
}

/// `(key, English, Russian)`.
type Entry = (&'static str, &'static str, &'static str);

const TABLE: &[Entry] = &[
    ("app.title", "OpenRawmHub", "OpenRawmHub"),
    (
        "app.subtitle",
        "RAWM peripheral configurator",
        "Настройка периферии RAWM",
    ),
    ("tab.performance", "Performance", "Производительность"),
    ("tab.buttons", "Buttons", "Кнопки"),
    ("tab.lighting", "Lighting", "Подсветка"),
    ("tab.macros", "Macros", "Макросы"),
    ("tab.profiles", "Profiles", "Профили"),
    ("tab.settings", "Settings", "Настройки"),
    ("tab.debug", "Debug", "Отладка"),
    (
        "device.none",
        "No device connected",
        "Устройство не подключено",
    ),
    ("device.battery", "Battery", "Батарея"),
    ("device.charging", "Charging", "Зарядка"),
    ("device.firmware", "Firmware", "Прошивка"),
    ("device.rssi", "Signal", "Сигнал"),
    ("device.onboard", "Onboard slot", "Слот памяти"),
    ("label.dpi_x", "DPI X", "DPI по X"),
    ("label.dpi_y", "DPI Y", "DPI по Y"),
    ("label.dpi", "DPI", "DPI"),
    ("label.link_xy", "Link X/Y", "Связать X/Y"),
    ("label.polling", "Polling rate", "Частота опроса"),
    ("label.lod", "Lift-off distance", "Высота отрыва"),
    ("label.power_mode", "Power mode", "Режим питания"),
    ("label.sensor", "Sensor", "Сенсор"),
    ("label.tuning", "Tuning & Timings", "Тюнинг и тайминги"),
    ("power.office", "Office", "Офис"),
    ("power.lp", "LP", "LP"),
    ("power.hp", "HP", "HP"),
    ("power.gaming_plus", "Gaming+", "Gaming+"),
    ("lod.low", "Low", "Низкая"),
    ("lod.medium", "Medium", "Средняя"),
    ("lod.high", "High", "Высокая"),
    ("label.motion_sync", "Motion Sync", "Motion Sync"),
    ("label.ripple", "Ripple Control", "Ripple Control"),
    ("label.angle_snap", "Angle Snapping", "Angle Snapping"),
    ("label.glass", "Glass Mode", "Glass Mode"),
    ("label.angle_tuning", "Angle Tuning", "Angle Tuning"),
    ("label.sleep", "Sleep time", "Время сна"),
    ("label.key_delay", "Key delay", "Задержка клавиш"),
    ("label.buttons", "Button assignment", "Назначение кнопок"),
    ("label.lighting", "Lighting", "Подсветка"),
    ("label.brightness", "Brightness", "Яркость"),
    ("label.speed", "Speed", "Скорость"),
    ("label.mode", "Mode", "Режим"),
    ("label.color", "Colour", "Цвет"),
    ("light.off", "Off", "Выкл"),
    ("light.static", "Customize", "Свой цвет"),
    ("light.loop", "Loop", "Дыхание"),
    ("light.dpi", "DPI levels", "По DPI"),
    (
        "light.auto_off",
        "Automatically turns off when idle",
        "Автовыключение при простое",
    ),
    ("label.profiles", "Profiles", "Профили"),
    ("label.apply", "Apply", "Применить"),
    ("label.update", "Update", "Обновить"),
    ("label.delete", "Delete", "Удалить"),
    ("label.active", "Active", "Активен"),
    ("label.auto", "AUTO", "АВТО"),
    (
        "label.previous_profile",
        "Previous profile",
        "Предыдущий профиль",
    ),
    (
        "label.monitored_apps",
        "Monitored applications",
        "Отслеживаемые приложения",
    ),
    (
        "label.locate_apps",
        "Locate applications",
        "Найти приложения",
    ),
    ("label.add_exe", "Add .exe file", "Добавить .exe файл"),
    ("label.browse", "Browse...", "Обзор..."),
    (
        "label.search_apps",
        "Filter applications...",
        "Поиск приложений...",
    ),
    ("label.close", "Close", "Закрыть"),
    ("label.manual_rule", "Manual entry", "Ввести вручную"),
    (
        "label.no_apps_found",
        "No matching applications found",
        "Приложения не найдены",
    ),
    (
        "label.select_exe",
        "Select application executable",
        "Выберите исполняемый файл",
    ),
    (
        "label.save_current",
        "Save current state",
        "Сохранить текущее состояние",
    ),
    ("label.name", "Name", "Название"),
    ("label.settings", "Settings", "Настройки"),
    ("label.theme", "Theme", "Тема"),
    ("label.accent", "Accent colour", "Цвет акцента"),
    ("label.language", "Language", "Язык"),
    (
        "label.autostart",
        "Launch at startup",
        "Запускать при старте",
    ),
    (
        "label.start_minimized",
        "Start minimized",
        "Запускать свёрнутым",
    ),
    ("label.notifications", "Notifications", "Уведомления"),
    ("label.pause", "Pause auto-profiles", "Пауза автопрофилей"),
    (
        "label.show_debug",
        "Show Debug tab",
        "Показывать вкладку отладки",
    ),
    ("label.auto_profiles", "Auto-profiles", "Автопрофили"),
    ("label.rules", "Rules", "Правила"),
    ("label.add_rule", "Add rule", "Добавить правило"),
    ("label.rule_name", "Rule name", "Название правила"),
    ("label.rule_exe", "Application (exe)", "Приложение (exe)"),
    ("label.trigger", "Trigger", "Триггер"),
    (
        "label.default_profile",
        "Default profile",
        "Профиль по умолчанию",
    ),
    ("label.no_rules", "No rules yet", "Правил пока нет"),
    ("label.onboard", "Onboard & Device", "Память и устройство"),
    (
        "label.auto_flash_hint",
        "Auto-profile active: edits apply to RAM & profile JSON only.",
        "Активен автопрофиль: правки идут только в RAM и JSON.",
    ),
    (
        "label.buttons_reset",
        "Reset defaults",
        "Сбросить по умолчанию",
    ),
    (
        "label.buttons_guard",
        "Safety guard: Left click must remain assigned to at least one button before reassigning M1.",
        "Защита: левый клик должен оставаться хотя бы на одной кнопке перед переназначением M1.",
    ),
    (
        "label.buttons_primary_lock",
        "Primary (Left click)",
        "Основная (ЛКМ)",
    ),
    (
        "label.buttons_live_hint",
        "Changes apply to device RAM immediately. Use Save to onboard slot in Profiles to persist to mouse flash.",
        "Изменения сразу применяются в RAM мыши. Для записи во флеш-память используйте «Сохранить в слот памяти» во вкладке Профили.",
    ),
    (
        "label.custom_shortcut",
        "Keyboard shortcut & media",
        "Клавиатурная комбинация и медиа",
    ),
    ("label.target_button", "Target button", "Кнопка"),
    (
        "label.modifiers",
        "Modifiers (max 2)",
        "Модификаторы (до 2)",
    ),
    ("label.key", "Key", "Клавиша"),
    ("label.apply_shortcut", "Bind key", "Назначить"),
    ("label.media_key", "Media key", "Медиа-клавиша"),
    ("label.onboard_slot", "Target slot", "Целевой слот"),
    ("trigger.while_running", "While running", "Пока запущено"),
    ("trigger.focus", "On focus", "При фокусе"),
    ("label.refresh", "Refresh", "Обновить"),
    (
        "label.save_onboard",
        "Save to onboard slot",
        "Сохранить в слот памяти",
    ),
    ("label.restore", "Factory restore", "Сброс к заводским"),
    ("label.reboot", "Reboot device", "Перезагрузить устройство"),
    ("label.active_profile", "Active profile", "Активный профиль"),
    ("label.auto_rule", "Auto rule", "Автоправило"),
    ("label.none", "None", "Нет"),
    ("label.off", "Off", "Выкл"),
    ("label.min_unit", "min", "мин"),
    ("label.ms_unit", "ms", "мс"),
    ("label.stage", "Stage", "Уровень"),
    ("status.connected", "Connected", "Подключено"),
    ("status.disconnected", "Disconnected", "Отключено"),
    ("status.saved", "Saved", "Сохранено"),
    ("status.syncing", "Syncing…", "Синхронизация…"),
    ("status.mock", "Mock", "Макет"),
    (
        "debug.title",
        "Diagnostics & packet log",
        "Отладка и журнал пакетов",
    ),
    ("debug.empty", "No events recorded yet", "Событий пока нет"),
    ("debug.copy", "Copy", "Копировать"),
    ("debug.clear", "Clear", "Очистить"),
    ("debug.copied", "Copied", "Скопировано"),
    ("debug.mode", "Capture mode", "Режим захвата"),
    ("debug.mode.off", "Off", "Выкл"),
    ("debug.mode.standard", "Standard (HID)", "Обычный (HID)"),
    (
        "debug.mode.developer",
        "Developer (All)",
        "Разработчик (Всё)",
    ),
    ("debug.filter.all", "All", "Всё"),
    ("debug.filter.hid", "HID", "HID"),
    ("debug.filter.trace", "Watcher", "Правила"),
    ("debug.filter.ipc", "IPC", "IPC"),
    ("debug.filter.system", "Logs", "Логи"),
    ("debug.log_file", "Log file", "Файл лога"),
    ("label.create_default", "Create default", "Создать базу"),
    (
        "label.no_profiles_saved",
        "(none saved yet)",
        "(пока нет профилей)",
    ),
    (
        "label.stop_daemon",
        "Stop background service",
        "Остановить фоновую службу",
    ),
    ("label.stop_btn", "Quit All", "Выйти полностью"),
    ("tip.title_min", "Minimize", "Свернуть"),
    (
        "tip.title_max",
        "Maximize / Restore",
        "Развернуть / Восстановить",
    ),
    ("tip.title_close", "Close window", "Закрыть окно"),
    (
        "tip.stop_daemon",
        "Shut down the background daemon and close this window.",
        "Остановить фоновую службу (демон) и полностью закрыть приложение.",
    ),
    (
        "tip.debug_mode",
        "Standard captures HID packets; Developer intercepts raw HID, IPC, window watcher, rules, and all logs.",
        "Обычный записывает HID-пакеты; Разработчик перехватывает сырой HID, IPC, окна/процессы, правила и все логи.",
    ),
    (
        "tip.create_default",
        "Create a baseline profile bound specifically to the currently selected device model.",
        "Создать базовый профиль, привязанный именно к текущей модели устройства.",
    ),
    (
        "tip.refresh",
        "Re-read device info, battery, and active settings",
        "Перечитать статус, заряд батареи и текущие параметры",
    ),
    (
        "tip.dpi_stage",
        "Click to activate stage; click colour dot to cycle indicator colour",
        "Нажмите для выбора уровня DPI; точка меняет цвет индикатора",
    ),
    (
        "tip.link_xy",
        "Keep X and Y DPI synchronized, or unlink to set axes separately",
        "Связать оси X и Y или отвязать для раздельной настройки",
    ),
    (
        "tip.polling",
        "USB report rate. Higher Hz reduces latency but uses more battery",
        "Частота опроса сенсора. Выше Гц — меньше задержка, выше расход батареи",
    ),
    (
        "tip.lod",
        "Lift-Off Distance: height above the pad where tracking stops when lifted",
        "Высота отрыва: расстояние до коврика, на котором сенсор прекращает трекинг",
    ),
    (
        "tip.power_office",
        "Office: lowest power draw; polling rate capped at 125 Hz",
        "Офис: минимальный расход батареи, частота опроса ограничена 125 Гц",
    ),
    (
        "tip.power_lp",
        "LP (Low Power): balanced wireless battery life, up to 1000 Hz",
        "LP (низкое питание): баланс автономности и отклика, до 1000 Гц",
    ),
    (
        "tip.power_hp",
        "HP (High Power): high-performance tracking for gaming",
        "HP (высокая мощность): высокая производительность для игр",
    ),
    (
        "tip.power_gaming_plus",
        "Gaming+: peak sensor responsiveness and highest power draw",
        "Gaming+: максимальный отклик сенсора и максимальный расход заряда",
    ),
    (
        "tip.motion_sync",
        "Synchronizes sensor frames with USB polling for smoother tracking",
        "Синхронизирует кадры сенсора с USB-опросом для более плавного трекинга",
    ),
    (
        "tip.ripple",
        "Smooths wave-like high-speed pointer jitter at very high DPI",
        "Сглаживает волнообразное дрожание курсора на высоких значениях DPI",
    ),
    (
        "tip.angle_snap",
        "Corrects pointer offset jitter to straighten horizontal/vertical lines",
        "Выравнивает почти прямые движения курсора для уменьшения дрожания",
    ),
    (
        "tip.glass",
        "Optimizes sensor tracking on glass or glossy surfaces",
        "Оптимизирует работу сенсора на стекле и глянцевых поверхностях",
    ),
    (
        "tip.angle_tuning",
        "Compensates for the angle between mouse grip direction and horizontal",
        "Компенсирует наклон хвата мыши относительно горизонтальной оси",
    ),
    (
        "tip.sleep",
        "Idle duration after which the wireless mouse enters sleep mode",
        "Время бездействия, через которое беспроводная мышь уходит в сон",
    ),
    (
        "tip.key_delay",
        "Switch debounce time; higher values prevent accidental double-clicks",
        "Задержка антидребезга кнопок; выше значение — меньше ложных двойных кликов",
    ),
    (
        "tip.light_auto_off",
        "Turns off mouse LEDs automatically while idle to save battery",
        "Автоматически выключает подсветку мыши во время простоя",
    ),
    (
        "tip.light_mode",
        "Loop: breathing effect; Customize: solid colour; DPI levels: indicates active DPI stage",
        "Дыхание: плавная смена; Свой цвет: статичный; По DPI: цвет текущего уровня DPI",
    ),
    (
        "tip.light_brightness",
        "LED brightness level (0–100%)",
        "Яркость подсветки (0–100%)",
    ),
    (
        "tip.profile_apply",
        "Apply saved settings to device RAM",
        "Применить сохранённые настройки в RAM устройства",
    ),
    (
        "tip.profile_update",
        "Overwrite this profile with current mouse settings",
        "Перезаписать этот профиль текущими настройками мыши",
    ),
    (
        "tip.locate_apps",
        "Scan running, installed, and Steam apps to add a monitored rule",
        "Найти запущенные, установленные и Steam-приложения для правила",
    ),
    (
        "tip.add_exe",
        "Choose any executable (.exe) file from disk",
        "Выбрать любой исполняемый (.exe) файл на диске",
    ),
    (
        "tip.trigger",
        "While running: stays active until app exits (no Alt+Tab flicker). On focus: switches per active window.",
        "Пока запущено: активно до закрытия (без миганий при Alt+Tab). При фокусе: по активному окну.",
    ),
    (
        "tip.save_onboard",
        "Write current settings into onboard flash memory (0x34)",
        "Сохранить текущие настройки во встроенную flash-память мыши (0x34)",
    ),
    (
        "tip.restore",
        "Restore device parameters to factory defaults",
        "Сбросить параметры устройства до заводских",
    ),
    (
        "tip.reboot",
        "Restart the device controller",
        "Перезагрузить контроллер устройства",
    ),
    (
        "tip.autostart",
        "Start OpenRawmHub daemon automatically when signing in",
        "Запускать фоновую службу OpenRawmHub автоматически при входе в систему",
    ),
    (
        "tip.start_minimized",
        "Start minimized in the system tray without opening the window",
        "Запускать свёрнутым в трей без открытия окна",
    ),
    (
        "tip.notifications",
        "Show a notification when an auto-profile switches",
        "Показывать уведомление при автопереключении профиля",
    ),
    (
        "tip.pause",
        "Temporarily pause automatic profile switching",
        "Временно приостановить автоматическое переключение профилей",
    ),
    (
        "tip.show_debug",
        "Show the live HID TX/RX packet inspector in the sidebar",
        "Показывать живой инспектор HID-пакетов TX/RX в боковом меню",
    ),
    ("theme.system", "System", "Системная"),
    ("theme.light", "Light", "Светлая"),
    ("theme.dark", "Dark", "Тёмная"),
    ("lang.system", "System", "Системный"),
    ("lang.en", "English", "English"),
    ("lang.ru", "Russian", "Русский"),
    ("action.disabled", "Disabled", "Отключено"),
    ("action.left", "Left click", "Левый клик"),
    ("action.right", "Right click", "Правый клик"),
    ("action.middle", "Middle click", "Средний клик"),
    ("action.back", "Back", "Назад"),
    ("action.forward", "Forward", "Вперёд"),
    ("action.dpi_up", "Next CPI stage", "След. уровень DPI"),
    ("action.dpi_down", "Prev CPI stage", "Пред. уровень DPI"),
    ("action.dpi_cycle", "Cycle CPI stage", "Цикл DPI"),
    ("action.dpi_step_up", "CPI + step", "Шаг DPI +"),
    ("action.dpi_step_down", "CPI − step", "Шаг DPI −"),
    ("action.profile_next", "Next profile", "Следующий профиль"),
    (
        "action.profile_prev",
        "Previous profile",
        "Предыдущий профиль",
    ),
    ("action.scroll_up", "Scroll up", "Прокрутка вверх"),
    ("action.scroll_down", "Scroll down", "Прокрутка вниз"),
    (
        "error.daemon",
        "Daemon is not running",
        "Служба не запущена",
    ),
    ("buttons.device_map", "Device map", "Схема устройства"),
    (
        "buttons.map_note",
        "RAM preview · Save onboard in Profiles",
        "В RAM · На карту памяти — в Профилях",
    ),
    ("buttons.primary", "Primary", "Основная"),
    (
        "macros.subtitle",
        "Record a sequence once, then bind it to any button. Delays are stored in milliseconds.",
        "Запишите последовательность и назначьте на кнопку. Задержки хранятся в миллисекундах.",
    ),
    ("macros.new", "+ New macro", "+ Новый макрос"),
    ("macros.library", "Library", "Библиотека"),
    (
        "macros.empty",
        "No macros saved yet",
        "Макросы ещё не добавлены",
    ),
    (
        "macros.select_prompt",
        "Select a macro on the left or create a new one",
        "Выберите макрос слева или создайте новый",
    ),
    (
        "macros.foot_note",
        "Macros execute on the device.",
        "Макросы выполняются на устройстве.",
    ),
    ("macros.delete", "Delete", "Удалить"),
    ("macros.name", "NAME", "НАЗВАНИЕ"),
    ("macros.trigger", "TRIGGER", "ТРИГГЕР"),
    ("macros.actions", "ACTIONS", "ДЕЙСТВИЯ"),
    ("macros.record", "Record", "Запись"),
    (
        "macros.recording",
        "Recording… press keys (click to stop)",
        "Запись… нажимайте клавиши (клик — стоп)",
    ),
    ("macros.add_step", "+ Add step", "+ Добавить шаг"),
    ("macros.add_delay", "+ Add delay", "+ Добавить задержку"),
    ("macros.save", "Save macro", "Сохранить макрос"),
    ("macros.steps_suffix", "steps", "шагов"),
    ("macros.actions_suffix", "actions", "действий"),
    ("macros.total_suffix", "ms total", "мс всего"),
    ("macros.step.down", "Key down", "Нажатие"),
    ("macros.step.up", "Key up", "Отпускание"),
    ("macros.step.delay", "Delay", "Задержка"),
];

/// Translates `key`, falling back to the key itself.
#[must_use]
pub fn translate(lang: Lang, key: &str) -> &'static str {
    for (entry_key, english, russian) in TABLE {
        if *entry_key == key {
            return match lang {
                Lang::En => english,
                Lang::Ru => russian,
            };
        }
    }
    // The key is a `&'static str` only when it comes from the table; callers
    // pass literals, so leaking is not a concern here.
    Box::leak(key.to_owned().into_boxed_str())
}

/// Returns every key, used by the completeness test.
#[allow(dead_code)]
pub fn keys() -> impl Iterator<Item = &'static str> {
    TABLE.iter().map(|(key, _, _)| *key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_both_translations() {
        for (key, english, russian) in TABLE {
            assert!(!key.is_empty());
            assert!(!english.is_empty(), "{key} has no English text");
            assert!(!russian.is_empty(), "{key} has no Russian text");
        }
    }

    #[test]
    fn keys_are_unique() {
        let mut all: Vec<&str> = keys().collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
    }

    #[test]
    fn translation_switches_language() {
        assert_eq!(translate(Lang::En, "tab.profiles"), "Profiles");
        assert_eq!(translate(Lang::Ru, "tab.profiles"), "Профили");
    }

    #[test]
    fn unknown_keys_fall_back_to_the_key() {
        assert_eq!(translate(Lang::En, "missing.key"), "missing.key");
    }
}
