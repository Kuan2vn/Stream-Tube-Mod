//! Interface language, independent of the language requested from YouTube.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::{Display, Write};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub enum AppLanguage {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "es-419")]
    SpanishLatinAmerica,
    #[serde(rename = "ru")]
    Russian,
    #[serde(rename = "fr")]
    French,
    #[serde(rename = "az")]
    Azerbaijani,
    #[serde(rename = "uk")]
    Ukrainian,
    #[serde(rename = "kk")]
    Kazakh,
    #[serde(rename = "de")]
    German,
    #[serde(rename = "tr")]
    Turkish,
    #[serde(rename = "vi")]
    Vietnamese,
    #[serde(rename = "ja")]
    Japanese,
    #[serde(rename = "zh-CN")]
    ChineseSimplified,
    #[serde(rename = "zh-TW")]
    ChineseTraditional,
    #[serde(rename = "ar")]
    Arabic,
    #[serde(rename = "pl")]
    Polish,
    #[serde(rename = "pt")]
    PortugueseBrazil,
}

impl AppLanguage {
    pub const OPTIONS: &[(Self, &str)] = &[
        (Self::English, "English"),
        (Self::Azerbaijani, "Azərbaycanca"),
        (Self::German, "Deutsch"),
        (Self::SpanishLatinAmerica, "Español (Latinoamérica)"),
        (Self::French, "Français"),
        (Self::Turkish, "Türkçe"),
        (Self::Vietnamese, "Tiếng Việt"),
        (Self::Russian, "Русский"),
        (Self::Ukrainian, "Українська"),
        (Self::Kazakh, "Қазақша"),
        (Self::Arabic, "العربية"),
        (Self::Polish, "Polski"),
        (Self::Japanese, "日本語"),
        (Self::ChineseSimplified, "简体中文"),
        (Self::ChineseTraditional, "繁體中文"),
        (Self::PortugueseBrazil, "Português (Brasil)"),
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::SpanishLatinAmerica => "es-419",
            Self::Arabic => "ar",
            Self::Russian => "ru",
            Self::French => "fr",
            Self::Azerbaijani => "az",
            Self::Ukrainian => "uk",
            Self::Kazakh => "kk",
            Self::German => "de",
            Self::Turkish => "tr",
            Self::Vietnamese => "vi",
            Self::Japanese => "ja",
            Self::ChineseSimplified => "zh-CN",
            Self::ChineseTraditional => "zh-TW",
            Self::Polish => "pl",
            Self::PortugueseBrazil => "pt",
        }
    }

    fn catalog(self) -> Option<&'static Catalog> {
        static ES_419: Catalog = Catalog::new(include_str!("i18n/locales/es-419.json"));
        static AR: Catalog = Catalog::new(include_str!("i18n/locales/ar.json"));
        static RU: Catalog = Catalog::new(include_str!("i18n/locales/ru.json"));
        static FR: Catalog = Catalog::new(include_str!("i18n/locales/fr.json"));
        static AZ: Catalog = Catalog::new(include_str!("i18n/locales/az.json"));
        static UK: Catalog = Catalog::new(include_str!("i18n/locales/uk.json"));
        static KK: Catalog = Catalog::new(include_str!("i18n/locales/kk.json"));
        static DE: Catalog = Catalog::new(include_str!("i18n/locales/de.json"));
        static TR: Catalog = Catalog::new(include_str!("i18n/locales/tr.json"));
        static VI: Catalog = Catalog::new(include_str!("i18n/locales/vi.json"));
        static JA: Catalog = Catalog::new(include_str!("i18n/locales/ja.json"));
        static ZH_CN: Catalog = Catalog::new(include_str!("i18n/locales/zh-CN.json"));
        static ZH_TW: Catalog = Catalog::new(include_str!("i18n/locales/zh-TW.json"));
        static PL: Catalog = Catalog::new(include_str!("i18n/locales/pl.json"));
        static PT_BR: Catalog = Catalog::new(include_str!("i18n/locales/pt.json"));

        Some(match self {
            Self::English => return None,
            Self::SpanishLatinAmerica => &ES_419,
            Self::Arabic => &AR,
            Self::Russian => &RU,
            Self::French => &FR,
            Self::Azerbaijani => &AZ,
            Self::Ukrainian => &UK,
            Self::Kazakh => &KK,
            Self::German => &DE,
            Self::Turkish => &TR,
            Self::Vietnamese => &VI,
            Self::Japanese => &JA,
            Self::ChineseSimplified => &ZH_CN,
            Self::ChineseTraditional => &ZH_TW,
            Self::Polish => &PL,
            Self::PortugueseBrazil => &PT_BR,
        })
    }

    fn translate(self, source: &str) -> &str {
        if let Some(found) = self.catalog().and_then(|catalog| catalog.messages().get(source)) {
            return found.as_str();
        }
        if self == Self::Vietnamese {
            if let Some(extra) = vi_custom_extra(source) {
                return extra;
            }
        }
        source
    }
}

/// Vietnamese translations for custom mod UI labels (kept separate so `vi.json`
/// stays 1:1 with upstream's catalog keys for clean rebases).
fn vi_custom_extra(source: &str) -> Option<&'static str> {
    Some(match source {
        "Back" => "Quay lại",
        "Forward" => "Tiến tới",
        "Refresh" => "Tải lại",
        "Menu" => "Trình đơn",
        "New tab" => "Tab mới",
        "Duplicate tab" => "Nhân đôi tab",
        "Reopen closed tab" => "Mở lại tab vừa đóng",
        "Close other tabs" => "Đóng các tab khác",
        "Turn on Incognito" => "Bật chế độ ẩn danh",
        "You're incognito" => "Bạn đang ẩn danh",
        "Play Mix" => "Phát danh sách tổng hợp (Mix)",
        "Play related Mix playlist" => "Phát danh sách kết hợp (Mix) liên quan",
        "Switch back to video (A)" => "Chuyển lại chế độ video (A)",
        "Returned to {0}" => "Đã quay lại tài khoản {0}",
        "Switched to {0}" => "Đã chuyển sang {0}",
        "Removed {0}" => "Đã xóa {0}",
        "Add account" => "Thêm tài khoản",
        "YouTube accounts" => "Tài khoản YouTube",
        "Saved accounts" => "Tài khoản đã lưu",
        "Switch accounts anytime without signing out previous ones" => "Chuyển đổi tài khoản bất cứ lúc nào mà không đăng xuất tài khoản cũ",
        "Switch" => "Chuyển",
        "Active" => "Đang dùng",
        "System default" => "Mặc định hệ thống",
        "Preset" => "Có sẵn",
        "Interface font" => "Phông chữ giao diện",
        "Use any font installed on your computer (including UVN, UTM, etc.)" => "Dùng bất kỳ phông chữ nào đã cài trên máy (kể cả UVN, UTM...)",
        "Presets or any font installed on your computer (UVN, UTM, etc.)" => "Phông có sẵn hoặc bất kỳ phông chữ nào đã cài trên máy (UVN, UTM...)",
        "Caption bold" => "Phụ đề in đậm",
        "Bold" => "In đậm",
        "Caption italic" => "Phụ đề in nghiêng",
        "Italic" => "In nghiêng",
        "Solid box behind subtitles" => "Khung nền đặc sau phụ đề",
        "Caption outline" => "Viền chữ phụ đề",
        "Draw a border around subtitle letters" => "Vẽ viền bao quanh từng chữ phụ đề",
        "Outline thickness" => "Độ dày viền",
        "Outline color" => "Màu viền",
        "Outline opacity" => "Độ mờ viền",
        "Caption drop shadow" => "Đổ bóng chữ phụ đề",
        "Draw a drop shadow behind subtitle letters" => "Vẽ bóng đổ phía sau chữ phụ đề",
        "Shadow offset" => "Độ lệch đổ bóng",
        "Shadow color" => "Màu đổ bóng",
        "Shadow opacity" => "Độ mờ đổ bóng",
        "Filter fonts (e.g. UVN, UTM, Segoe)..." => "Lọc phông chữ (vd: UVN, UTM, Segoe)...",
        _ => return None,
    })
}

struct Catalog {
    source: &'static str,
    messages: OnceLock<HashMap<String, String>>,
}

impl Catalog {
    const fn new(source: &'static str) -> Self {
        Self {
            source,
            messages: OnceLock::new(),
        }
    }

    fn messages(&self) -> &HashMap<String, String> {
        self.messages.get_or_init(|| {
            serde_json::from_str(self.source).expect("valid embedded interface catalog")
        })
    }
}

pub fn language() -> AppLanguage {
    crate::store::settings_snapshot().app_language
}

pub fn t(source: &str) -> &str {
    language().translate(source)
}

pub fn apply_component_locale() {
    gpui_kit::component::set_locale(language().code());
}

pub fn format(source: &str, args: &[&dyn Display]) -> String {
    format_template(t(source), args)
}

fn format_template(template: &str, args: &[&dyn Display]) -> String {
    let mut message = String::with_capacity(template.len());
    let mut rest = template;
    while let Some((prefix, field_and_tail)) = rest.split_once('{') {
        let Some((field, tail)) = field_and_tail.split_once('}') else {
            break;
        };
        message.push_str(prefix);
        if let Some(value) = field
            .parse::<usize>()
            .ok()
            .and_then(|index| args.get(index))
        {
            write!(message, "{value}").expect("writing to a string");
        } else {
            message.push('{');
            message.push_str(field);
            message.push('}');
        }
        rest = tail;
    }
    message.push_str(rest);
    message
}

// Catalogs can reorder arguments. Apply Rust's numeric formats at the call site.
macro_rules! tf {
    ($source:expr $(, $arg:expr)* $(,)?) => {
        $crate::i18n::format($source, &[$(&($arg) as &dyn std::fmt::Display),*])
    };
}

pub(crate) use tf;

#[cfg(test)]
mod tests {
    use super::{AppLanguage, format_template};
    use crate::store::Settings;

    #[test]
    fn old_settings_keep_the_interface_in_english() {
        let settings: Settings = serde_json::from_str(r#"{"language":"ru"}"#).unwrap();
        assert_eq!(settings.app_language, AppLanguage::English);
        assert_eq!(settings.language, "ru");
    }

    #[test]
    fn russian_interface_round_trips_independently() {
        let settings: Settings =
            serde_json::from_str(r#"{"app_language":"ru","language":"en"}"#).unwrap();
        assert_eq!(settings.app_language, AppLanguage::Russian);
        assert_eq!(settings.language, "en");
        assert_eq!(
            serde_json::to_value(settings).unwrap()["app_language"],
            "ru"
        );
    }

    #[test]
    fn falls_back_to_the_source_text() {
        assert_eq!(AppLanguage::English.translate("Settings"), "Settings");
        assert_eq!(AppLanguage::Russian.translate("Settings"), "Настройки");
        assert_eq!(
            AppLanguage::Russian.translate("An untranslated label"),
            "An untranslated label"
        );
    }

    #[test]
    fn every_language_has_the_same_messages_and_arguments() {
        let reference = AppLanguage::Russian.catalog().unwrap().messages();
        let placeholders = |text: &str| {
            let mut slots: Vec<_> = text
                .split('{')
                .skip(1)
                .filter_map(|part| part.split_once('}'))
                .filter_map(|(field, _)| field.parse::<usize>().ok())
                .collect();
            slots.sort_unstable();
            slots
        };
        for &(language, _) in AppLanguage::OPTIONS {
            let saved = serde_json::to_value(language).unwrap();
            assert_eq!(saved, language.code());
            assert_eq!(
                serde_json::from_value::<AppLanguage>(saved).unwrap(),
                language
            );
            let Some(catalog) = language.catalog() else {
                continue;
            };
            let messages = catalog.messages();
            assert_eq!(messages.len(), reference.len(), "{}", language.code());
            for source in reference.keys() {
                let translated = &messages[source];
                assert!(
                    !translated.trim().is_empty(),
                    "{}: {source}",
                    language.code()
                );
                assert_eq!(
                    placeholders(translated),
                    placeholders(source),
                    "{}: {source}",
                    language.code()
                );
            }
        }
    }

    #[test]
    fn formatting_can_reorder_arguments_without_interpreting_inserted_text() {
        assert_eq!(
            format_template("{1} / {0}", &[&"title {1}", &42]),
            "42 / title {1}"
        );
        assert_eq!(
            format_template("{0}%", &[&format_args!("{:.1}", 1.24)]),
            "1.2%"
        );
    }

    #[test]
    fn arabic_interface_round_trips_and_translates() {
        let settings: Settings =
            serde_json::from_str(r#"{"app_language":"ar","language":"en"}"#).unwrap();
        assert_eq!(settings.app_language, AppLanguage::Arabic);
        assert_eq!(
            serde_json::to_value(settings).unwrap()["app_language"],
            "ar"
        );
        assert_eq!(AppLanguage::Arabic.translate("Settings"), "الإعدادات");
        assert_eq!(AppLanguage::Arabic.translate("Home"), "الصفحة الرئيسية");
        assert_eq!(AppLanguage::Arabic.translate("Subscribe"), "اشتراك");
    }

    #[test]
    fn portuguese_brazil_interface_round_trips_and_translates() {
        let settings: Settings =
            serde_json::from_str(r#"{"app_language":"pt","language":"en"}"#).unwrap();
        assert_eq!(settings.app_language, AppLanguage::PortugueseBrazil);
        assert_eq!(serde_json::to_value(settings).unwrap()["app_language"], "pt");
        assert_eq!(AppLanguage::PortugueseBrazil.translate("Settings"), "Configurações");
        assert_eq!(AppLanguage::PortugueseBrazil.translate("Home"), "Início");
        assert_eq!(AppLanguage::PortugueseBrazil.translate("Subscribe"), "Inscrever-se");
    }
}
