//! The language the system is set to, for the first start: a Portuguese or Chinese system opens
//! in its language, anything else in English. Read only while the settings hold no language yet.

use super::Lang;

/// The interface language for a locale name such as `pt-BR`, `zh_CN.UTF-8` or `en_US`.
pub fn of(locale: &str) -> Lang {
    let lang = locale.trim().split(['-', '_', '.', '@']).next().unwrap_or_default().to_ascii_lowercase();
    match lang.as_str() {
        "pt" => Lang::Pt,
        "zh" => Lang::ZhCn,
        "ru" => Lang::Ru,
        _ => Lang::En,
    }
}

/// The system's language, English when it cannot be read.
pub fn system() -> Lang {
    system_locale().map_or(Lang::En, |l| of(&l))
}

#[cfg(windows)]
fn system_locale() -> Option<String> {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    // LOCALE_NAME_MAX_LENGTH.
    let mut name = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    (len > 1).then(|| String::from_utf16_lossy(&name[..len as usize - 1]))
}

#[cfg(target_os = "macos")]
fn system_locale() -> Option<String> {
    // The languages the user put first in System Settings, which is what apps open in.
    objc2_foundation::NSLocale::preferredLanguages().firstObject().map(|l| l.to_string())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn system_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(|v| std::env::var(v).ok().filter(|l| !l.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales_map_to_the_interface_languages() {
        for (locale, lang) in [
            ("pt-BR", Lang::Pt),
            ("pt_PT.UTF-8", Lang::Pt),
            ("PT", Lang::Pt),
            ("zh-CN", Lang::ZhCn),
            ("zh_TW.UTF-8", Lang::ZhCn),
            ("zh-Hans-CN", Lang::ZhCn),
            ("en-US", Lang::En),
            ("de_DE@euro", Lang::En),
            ("C", Lang::En),
            ("C.UTF-8", Lang::En),
            ("POSIX", Lang::En),
            ("", Lang::En),
            ("ptx", Lang::En),
        ] {
            assert_eq!(of(locale), lang, "{locale}");
        }
    }

    #[test]
    fn the_system_language_is_one_of_them() {
        assert!(Lang::ALL.contains(&system()));
    }
}
