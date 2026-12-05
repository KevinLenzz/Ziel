use super::*;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn languages_differ_for_key_labels() {
    for key in [Key::More, Key::AddProvider, Key::ConnectOrUpdate] {
        assert_ne!(t(Lang::Zh, key), t(Lang::En, key));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn locale_prefix_selects_chinese_or_english() {
    for chinese in ["zh_CN.UTF-8", "zh-Hans-CN", "ZH", " zh_TW"] {
        assert_eq!(Lang::from_locale(chinese), Lang::Zh, "{chinese}");
    }
    for english in ["en_US.UTF-8", "en-GB", "C", "POSIX", "de_DE.UTF-8", ""] {
        assert_eq!(Lang::from_locale(english), Lang::En, "{english}");
    }
}
