## Summary

<!-- What changed and why? Link related issues with "Closes #..." when applicable. -->

## Verification

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --locked --target x86_64-unknown-linux-gnu --all-targets -- -D warnings`
- [ ] `cargo clippy --locked --target wasm32-unknown-unknown --all-targets -- -D warnings`
- [ ] `cargo build --locked --target x86_64-unknown-linux-gnu`
- [ ] `cargo build --locked --target wasm32-unknown-unknown`
- [ ] `cargo test --locked --target x86_64-unknown-linux-gnu`
- [ ] Wasm browser tests (`bash scripts/run-wasm-tests.sh`)

## Review checklist

- [ ] I read `AGENTS.md` and kept native and Web behavior separate where required.
- [ ] Existing behavior is unchanged unless the change is intentional and documented.
- [ ] New UI strings are in `src/ui/i18n.rs`; colors and sizes come from `src/ui/theme.rs`.
- [ ] New interactive controls have AccessKit/AccessKit-Web semantics and tests.
- [ ] New dependencies have a clear purpose, a compatible license, and updates to
      `THIRD_PARTY_LICENSES.md`, `THIRD_PARTY_NOTICES.md`, and both README credit lists.
- [ ] Documentation, configuration examples, and comments are updated.
- [ ] Screenshots are attached for visible UI changes (native and Web when applicable).

## Security

<!-- Describe any effect on secrets, shell/desktop tools, untrusted content, or release artifacts. -->
