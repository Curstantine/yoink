## Code Style

Follow the following conventions for module and import organization:

1. **Top-of-file order**:
   1. Crate-level attributes (`#![...]`) and module doc comments (`//! ...`).
   2. Module declarations (`pub mod`, `pub(crate) mod`, `mod`).
   3. Re-exports (`pub use`).
   4. `use` imports.
2. **Import (`use`) grouping** — separate each non-empty group with a single blank line:
   1. `std` (`std::`, `core::`, `alloc::`)
   2. External crates
   3. `cadence_*` crates
   4. Same-repo workspace crates (`clipboard`, `config`, `db`, `engine`, `extractor`, `model`, `path`, `plugin`, `updater`, `yoink_plugin_direct`, `yoink_plugin_github`, `yoink_plugin_gofile`, `yoink_plugin_mediafire`, `yoink_plugin_mega`, `yoink_plugin_pixeldrain`, `yoink_plugin_sdk`)
   5. `crate::`
   6. `super::` / `self::`
3. **Avoid leading `::` in `use` paths**: If a workspace crate name is shadowed by a local `mod`, alias the dependency in `Cargo.toml` instead of writing `use ::<crate>::...`.
