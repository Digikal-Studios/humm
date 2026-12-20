//! The Preferences window (⌘, / Help → Preferences…): tabs **General**
//! (F-100, [`crate::views::prefs_general`]), **Models** (F-044 basic,
//! [`crate::models_ui`]), **Shortcuts** (F-005 editor + ✚ conflict
//! detection, [`crate::views::prefs_shortcuts`], Task 14), **Folder Watch**
//! (F-030c, [`crate::views::prefs_folder_watch`], Task 15), **Post-processing**
//! (ADR-010's config home for F-110/F-111/F-113/F-115/F-116,
//! [`crate::views::prefs_postproc`], Task 16), and **Privacy** (ADR-009, UX
//! §J-11), in that strip order — the full six-tab strip design spec §8/§8.6
//! (F-101) calls for.
//!
//! Rendered as a real OS window (an egui *immediate* viewport, min
//! 650×500 — `app.rs::HummApp::show_preferences_viewport`). Immediate
//! rather than deferred: a deferred viewport's callback must be
//! `Send + Sync + 'static`, which would force `PreferencesState`'s
//! `Arc<Mutex<Settings>>`/model-download threads into an `Arc<Mutex<..>>`
//! wrapper of their own just to cross that bound; immediate viewports take
//! a plain (non-`'static`) `FnMut`, so [`ui`] below can borrow `HummApp`'s
//! state directly. The tradeoff (documented in `viewport.rs`'s own docs):
//! an immediate viewport's parent (the main window) repaints every time
//! this one does and vice versa — acceptable for a Preferences window that
//! isn't itself animating, unlike e.g. a live waveform view would be.
//!
//! [`ui`] itself needs no viewport (only `&mut egui::Ui` + this module's
//! plain state), so a kittest harness drives it directly inside an ordinary
//! `egui::CentralPanel` — only the viewport wrapping in `app.rs` is left to
//! manual verification (no display in this sandboxed dev environment;
//! `docs/gui-manual/M3.md` covers it).

use std::path::Path;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};

use humm_core::secrets::SecretStore;
use humm_core::settings::Settings;

use crate::i18n::{self, tr};
use crate::import::FileDialogs;
use crate::models_ui::{self, ModelsTabState};
use crate::shortcuts::ShortcutMap;
use crate::views::prefs_feedback;
use crate::views::prefs_folder_watch::{self, FolderWatchTabState};
use crate::views::prefs_general::{self, GeneralTabState, ValidateFn};
use crate::views::prefs_postproc::{self, PostprocTabState};
use crate::views::prefs_shortcuts::{self, ShortcutsTabState};

/// Which tab is currently selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefsTab {
    /// UI language, font size, the OpenAI block, default export template,
    /// and Disable GPU (F-100 complete, design spec §8.1).
    General,
    /// F-044 basic model list.
    Models,
    /// F-005 editor + ✚ conflict detection (design spec §8.3, Task 14).
    Shortcuts,
    /// F-030c: enable/paths/delete-processed + the embedded auto-task
    /// options form (design spec §8.4, Task 15).
    FolderWatch,
    /// The four native post-processing hooks' config home (ADR-010,
    /// design spec §8.5, Task 16): Skip Already Transcribed, Automatic
    /// Transcript Resizer, AI Summary, Export to DOCX.
    PostProcessing,
    /// ADR-009/UX §J-11 telemetry + update-check toggles.
    Privacy,
}

/// The Preferences window's full live state, owned by `HummApp` for as long
/// as the window is open (rebuilt fresh — `Models` re-scanned from disk,
/// `General`'s key field re-read from the keyring — each time it's
/// (re)opened; see `app.rs`).
#[derive(Debug)]
pub struct PreferencesState {
    /// The selected tab.
    pub tab: PrefsTab,
    /// The General tab's own state (F-100 complete, design spec §8.1).
    pub general: GeneralTabState,
    /// The Models tab's own state.
    pub models: ModelsTabState,
    /// The Shortcuts tab's own state (design spec §8.3, Task 14) — starts
    /// with nothing capturing, same "rebuilt fresh on open" contract as
    /// every other tab's own state.
    pub shortcuts: ShortcutsTabState,
    /// The Folder Watch tab's own state (design spec §8.4, Task 15) — seeded
    /// from `settings.folder_watch` (and the keyring, for its embedded Api
    /// Key row), same "rebuilt fresh on open" contract as every other tab.
    pub folder_watch: FolderWatchTabState,
    /// The Post-processing tab's own state (design spec §8.5, Task 16) —
    /// seeded from `settings.postproc` (and the keyring, for the AI Summary
    /// key row), same "rebuilt fresh on open" contract as every other tab.
    pub postproc: PostprocTabState,
}

impl PreferencesState {
    /// Builds fresh state opened on the General tab — Buzz's own preferences
    /// dialog always opens on its first tab (`preferences_dialog.py:46-48`),
    /// and General is that first tab both in Buzz and in this tab strip's own
    /// order. `models` is scanned from `root` and seeded from the current
    /// custom-URL setting; `general` is seeded from `secrets`/`settings`
    /// (a full snapshot the caller takes when the window opens — General
    /// now reads `openai`, `ui.{locale,font_size}`,
    /// `file_transcriber.default_export_template`, and `models.force_cpu`,
    /// F-100 complete). The Models tab's Lumii row (F-044/J-9, design spec
    /// §8.2) is gated by [`i18n::lumii_locale_requested`] against `settings`
    /// plus the real `LC_ALL`/`LANG` system-locale fallback — the same raw
    /// derivation `HummApp::new`'s own startup locale negotiation uses,
    /// computed fresh here since a Preferences window (re)open is exactly
    /// when a locale change made elsewhere takes effect on this tab too.
    pub fn new(
        root: &Path,
        custom_url: Option<&str>,
        secrets: &Arc<dyn SecretStore>,
        settings: &Settings,
    ) -> Self {
        let system_locale = i18n::locale_from_env_vars(
            std::env::var("LC_ALL").ok().as_deref(),
            std::env::var("LANG").ok().as_deref(),
        );
        let include_lumii = i18n::lumii_locale_requested(settings, system_locale.as_deref());
        let custom_model_available = custom_url.is_some();
        PreferencesState {
            tab: PrefsTab::General,
            general: GeneralTabState::new(secrets.as_ref(), settings),
            models: ModelsTabState::new(root, custom_url, include_lumii),
            shortcuts: ShortcutsTabState::default(),
            folder_watch: FolderWatchTabState::new(
                &settings.folder_watch,
                secrets.as_ref(),
                custom_model_available,
                include_lumii,
            ),
            postproc: PostprocTabState::new(&settings.postproc, secrets.as_ref()),
        }
    }
}

/// Renders the tab strip + the selected tab's content. `dialogs` is only
/// used by the Folder Watch and Post-processing tabs' own Browse buttons
/// (design spec §8.4/§8.5) — every other tab ignores it, same "threaded
/// everywhere, consumed where needed" shape `secrets`/`validate` already
/// have in this signature.
#[allow(clippy::too_many_arguments)]
pub fn ui(
    ui: &mut egui::Ui,
    state: &mut PreferencesState,
    model_root: &Path,
    settings: &Arc<Mutex<Settings>>,
    settings_path: &Path,
    secrets: &Arc<dyn SecretStore>,
    validate: &ValidateFn,
    shortcuts_generation: &Arc<AtomicUsize>,
    current_shortcuts: &ShortcutMap,
    dialogs: &dyn FileDialogs,
) {
    // Bare kittest harnesses never go through `HummApp::new`, so install the
    // same CJK/symbol fallback production uses before any glyph is laid out.
    crate::fonts::install(ui.ctx());
    // `horizontal_wrapped`, not `horizontal` (F-101 ride-along, design spec
    // §7.1/M7 finding): at `ui.font_size = 24` the six tabs' rendered widths
    // sum past the window's 650pt min width (`app.rs::HummApp::
    // show_preferences_viewport`), so a plain `horizontal` row clips the
    // last tab(s) off the visible strip with no way to reach them. Wrapping
    // lets the strip spill onto a second line instead of clipping.
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut state.tab, PrefsTab::General, tr("prefs-tab-general"));
        ui.selectable_value(&mut state.tab, PrefsTab::Models, tr("prefs-tab-models"));
        ui.selectable_value(
            &mut state.tab,
            PrefsTab::Shortcuts,
            tr("prefs-tab-shortcuts"),
        );
        ui.selectable_value(
            &mut state.tab,
            PrefsTab::FolderWatch,
            tr("prefs-tab-folder-watch"),
        );
        ui.selectable_value(
            &mut state.tab,
            PrefsTab::PostProcessing,
            tr("prefs-tab-postproc"),
        );
        ui.selectable_value(&mut state.tab, PrefsTab::Privacy, tr("prefs-tab-privacy"));
    });
    ui.separator();
    prefs_feedback::show(ui);

    match state.tab {
        PrefsTab::General => {
            prefs_general::ui(
                ui,
                &mut state.general,
                settings,
                settings_path,
                secrets,
                validate,
                dialogs,
            );
        }
        PrefsTab::Models => {
            models_ui::ui(ui, &mut state.models, model_root, settings, settings_path);
        }
        PrefsTab::Shortcuts => {
            prefs_shortcuts::ui(
                ui,
                &mut state.shortcuts,
                settings,
                settings_path,
                shortcuts_generation,
                current_shortcuts,
            );
        }
        PrefsTab::FolderWatch => {
            prefs_folder_watch::ui(
                ui,
                &mut state.folder_watch,
                settings,
                settings_path,
                secrets,
                dialogs,
            );
        }
        PrefsTab::PostProcessing => {
            prefs_postproc::ui(
                ui,
                &mut state.postproc,
                settings,
                settings_path,
                secrets,
                dialogs,
            );
        }
        PrefsTab::Privacy => privacy_tab_ui(ui, settings, settings_path),
    }
}

/// The Privacy tab (ADR-009, UX §J-11): a telemetry toggle with a
/// plain-English list of exactly what one `app_launched` event contains
/// (the six property keys, spelled out, plus the anonymous identifier), and
/// an update-check toggle. Both persist immediately on change (Buzz
/// preferences apply live — no separate Ok/Apply step).
fn privacy_tab_ui(ui: &mut egui::Ui, settings: &Arc<Mutex<Settings>>, settings_path: &Path) {
    let (mut telemetry_enabled, mut check_enabled) = {
        let guard = settings
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (guard.privacy.telemetry_enabled, guard.updates.check_enabled)
    };

    let telemetry_response = ui.checkbox(&mut telemetry_enabled, tr("privacy-telemetry-checkbox"));

    if disabled_at_compile_time() {
        ui.label(tr("privacy-telemetry-disabled-caption"));
    }

    ui.indent("humm-privacy-telemetry-items", |ui| {
        ui.label(tr("privacy-telemetry-items-intro"));
        ui.label(format!(
            "\u{2022} {}",
            tr("privacy-telemetry-item-app-version")
        ));
        ui.label(format!(
            "\u{2022} {}",
            tr("privacy-telemetry-item-system-name")
        ));
        ui.label(format!(
            "\u{2022} {}",
            tr("privacy-telemetry-item-os-version")
        ));
        ui.label(format!(
            "\u{2022} {}",
            tr("privacy-telemetry-item-kernel-release")
        ));
        ui.label(format!(
            "\u{2022} {}",
            tr("privacy-telemetry-item-cpu-architecture")
        ));
        ui.label(format!(
            "\u{2022} {}",
            tr("privacy-telemetry-item-system-locale")
        ));
        ui.label(format!(
            "\u{2022} {}",
            tr("privacy-telemetry-item-identifier")
        ));
    });

    ui.separator();
    let update_response = ui.checkbox(&mut check_enabled, tr("privacy-update-checkbox"));

    if telemetry_response.changed() || update_response.changed() {
        let mut guard = settings
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.privacy.telemetry_enabled = telemetry_enabled;
        guard.updates.check_enabled = check_enabled;
        crate::views::prefs_feedback::record_save(
            guard.save(settings_path),
            true,
            "could not persist the privacy settings",
        );
    }
}

/// Whether telemetry is off *for compile-time reasons* regardless of the
/// toggle above it — no build-time PostHog key, or a debug build (ADR-009).
/// Rendered as an explanatory caption under the checkbox (binding decision)
/// so a user who flips it on in a debug build isn't left wondering why
/// nothing gets sent.
fn disabled_at_compile_time() -> bool {
    option_env!("HUMM_POSTHOG_KEY").is_none() || cfg!(debug_assertions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use humm_core::secrets::MemorySecretStore;
    use pretty_assertions::assert_eq;

    #[test]
    fn new_opens_on_the_general_tab() {
        let dir = tempfile::tempdir().expect("tempdir");
        let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::new());
        let state = PreferencesState::new(dir.path(), None, &secrets, &Settings::default());
        assert_eq!(state.tab, PrefsTab::General);
    }

    #[test]
    fn new_hides_lumii_row_without_lv_locale_setting() {
        let dir = tempfile::tempdir().expect("tempdir");
        let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::new());
        let state = PreferencesState::new(dir.path(), None, &secrets, &Settings::default());
        assert!(
            !state
                .models
                .rows
                .iter()
                .any(|row| row.size == humm_core::domain::ModelSize::Lumii)
        );
    }

    /// The actual production wiring, end to end: `settings.ui.locale =
    /// Some("lv_LV")` reaches the Models tab's Lumii row through
    /// `PreferencesState::new`'s own `i18n::lumii_locale_requested` call —
    /// design spec §9.3's "the lv_LV Lumii gate reads the *setting*" made
    /// concrete, without needing an egui context (this constructor is plain
    /// data, no rendering involved).
    #[test]
    fn new_includes_lumii_row_when_lv_locale_requested() {
        let dir = tempfile::tempdir().expect("tempdir");
        let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::new());
        let mut settings = Settings::default();
        settings.ui.locale = Some("lv_LV".to_string());
        let state = PreferencesState::new(dir.path(), None, &secrets, &settings);
        assert!(
            state
                .models
                .rows
                .iter()
                .any(|row| row.size == humm_core::domain::ModelSize::Lumii)
        );
    }

    #[test]
    fn disabled_at_compile_time_is_true_in_debug_builds() {
        // Every test build is a debug build (`cargo test` never sets
        // `--release`), and this dev environment never sets
        // `HUMM_POSTHOG_KEY` at build time either — both gates independently
        // already force this `true`, which is exactly the "no accidental
        // network calls from tests" property the module relies on.
        assert!(disabled_at_compile_time());
    }
}
