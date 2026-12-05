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
    ("label.polling", "Polling rate", "Частота опроса"),
    ("label.lod", "Lift-off distance", "Высота отрыва"),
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
    ("label.profiles", "Profiles", "Профили"),
    ("label.apply", "Apply", "Применить"),
    ("label.delete", "Delete", "Удалить"),
    (
        "label.save_current",
        "Save current state",
        "Сохранить текущее состояние",
    ),
    ("label.name", "Name", "Название"),
    ("label.settings", "Settings", "Настройки"),
    ("label.theme", "Theme", "Тема"),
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
    ("label.coming_v1_1", "Coming in v1.1", "Появится в v1.1"),
    (
        "label.buttons_readonly",
        "Button remapping needs a protocol capture. The current assignments are shown read-only.",
        "Переназначение кнопок требует захвата протокола. Текущие назначения показаны только для чтения.",
    ),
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
    ("status.connected", "Connected", "Подключено"),
    ("status.disconnected", "Disconnected", "Отключено"),
    ("status.saved", "Saved", "Сохранено"),
    ("status.syncing", "Syncing…", "Синхронизация…"),
    ("status.mock", "Mock devices", "Виртуальные устройства"),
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
    ("action.dpi_up", "DPI +", "DPI +"),
    ("action.dpi_down", "DPI −", "DPI −"),
    ("action.dpi_cycle", "DPI cycle", "Цикл DPI"),
    ("action.profile_next", "Next profile", "Следующий профиль"),
    (
        "action.profile_prev",
        "Previous profile",
        "Предыдущий профиль",
    ),
    ("action.scroll_up", "Scroll up", "Прокрутка вверх"),
    ("action.scroll_down", "Scroll down", "Прокрутка вниз"),
    ("debug.title", "Packet log", "Журнал пакетов"),
    ("debug.empty", "No packets yet", "Пакетов пока нет"),
    (
        "error.daemon",
        "Daemon is not running",
        "Служба не запущена",
    ),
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
