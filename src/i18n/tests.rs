use super::*;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn languages_differ_for_key_labels() {
    for key in [Key::More, Key::AddProvider, Key::ConnectOrUpdate] {
        assert_ne!(t(Lang::Zh, key), t(Lang::En, key));
    }
}
