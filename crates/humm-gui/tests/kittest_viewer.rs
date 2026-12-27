//! kittest coverage for the transcript-viewer window chrome (F-080, Task 7).
//!
//! The viewer window is a deferred OS viewport (`app.rs::HummApp::
//! show_viewer_viewports`), which an `egui_kittest` `Harness` cannot reach
//! into (it drives only its own root viewport — the same constraint the M3
//! preferences/about viewports carry). So, exactly like `kittest_prefs.rs`
//! does for the preferences tabs, this file drives the extracted plain render
//! function `views::viewer::viewer_ui` directly over a bare `egui::Ui` via
//! `Harness::new_ui_state`, proving the toolbar/view-mode/empty-state logic
//! end to end without any window plumbing.
//!
//! Segments are seeded into a temp-dir `SqliteStore` through its public APIs
//! (`create_task` + `mark_completed`), then loaded with the real
//! `ViewerVm::open`; the adapter bundle is faked (no ffmpeg/cpal/rfd — the
//! window skeleton never invokes them this task).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};
use humm_audio::Player;
use humm_core::boundary::{
    AudioDecoder, AudioOutput, FillCallback, FrameStream, MediaInfo, MediaProber, OutputStream,
    Pcm, PlaybackPcm, StreamSpec, TaskStore, VideoStreamInfo, VideoStreamer,
};
use humm_core::cancel::CancelToken;
use humm_core::domain::{
    Backend, Input, Millis, ModelSize, ModelSpec, OutputFormat, OutputSpec, Segment, Source,
    Status, TaskKind, TaskSpec, TranscriptionId, TranscriptionOptions,
};
use humm_core::error::{AudioError, CoreError, MediaError};
use humm_core::export::{DEFAULT_PARAGRAPH_SPLIT, TextKey, write_format};
use humm_core::queue::EngineFactory;
use humm_core::secrets::{MemorySecretStore, SecretKey, SecretStore};
use humm_core::settings::Settings;
use humm_core::viewer::edit::Field;
use humm_core::viewer::search::{RowMatch, SEARCH_DEBOUNCE_MS, results_label};
use humm_gui::app::HummApp;
use humm_gui::import::FileDialogs;
use humm_gui::services::{self, Capabilities, Services, TestDeps};
use humm_gui::shortcuts::ShortcutMap;
use humm_gui::translate_seam::ScriptedTranslateSpawner;
use humm_gui::viewer::{CellEditor, EditCol, PlayerState, SearchResults, ViewerDeps, ViewerVm};
use humm_gui::views::playback_controls;
use humm_gui::views::resizer::{self, ResizerAction, ResizerVm};
use humm_gui::views::viewer::viewer_ui;
use humm_store::SqliteStore;

// -- fakes: the viewer now decodes for playback on a background thread at open
//    (Task 10). The fake decoder returns 1 s of stereo silence and the fake
//    output captures the fill closure and hands back a null stream, so the
//    background player build succeeds headlessly without a real audio device.
//    The .wav fixtures are never video, so the prober/streamer stay inert. ---

struct FakeDecoder;
impl AudioDecoder for FakeDecoder {
    fn decode(&self, _path: &Path, _cancel: &CancelToken) -> Result<Pcm, MediaError> {
        unreachable!("viewer_ui never runs the transcription decode")
    }
    fn decode_playback(
        &self,
        _path: &Path,
        _cancel: &CancelToken,
    ) -> Result<PlaybackPcm, MediaError> {
        // 1 s of stereo silence at 44.1 kHz.
        Ok(PlaybackPcm::new(vec![0.0; 44_100 * 2], 2, 44_100))
    }
}

struct FakeProber;
impl MediaProber for FakeProber {
    fn probe(&self, _path: &Path) -> Result<MediaInfo, MediaError> {
        // Audio-only: the .wav fixtures are never video, so this is never
        // reached, but stays benign rather than panicking.
        Ok(MediaInfo {
            duration: Some(Millis(1000)),
            has_audio: true,
            has_video: false,
            video: None,
        })
    }
}

struct FakeStreamer;
impl VideoStreamer for FakeStreamer {
    fn open(
        &self,
        _path: &Path,
        _start: Millis,
        _info: &VideoStreamInfo,
    ) -> Result<Box<dyn FrameStream>, MediaError> {
        unreachable!("viewer_ui never streams video for an audio fixture")
    }
}

/// Captures the `fill` closure so a real audio device is never opened.
struct FakeOutput;
struct NullStream;
impl OutputStream for NullStream {
    fn play(&mut self) -> Result<(), AudioError> {
        Ok(())
    }
    fn pause(&mut self) -> Result<(), AudioError> {
        Ok(())
    }
}
impl AudioOutput for FakeOutput {
    fn open(
        &self,
        _spec: StreamSpec,
        _fill: FillCallback,
    ) -> Result<Box<dyn OutputStream>, AudioError> {
        Ok(Box::new(NullStream))
    }
}

/// Builds a ready [`Player`] over 1 s of stereo silence via [`FakeOutput`].
fn ready_player() -> Player {
    Player::new(
        PlaybackPcm::new(vec![0.0; 44_100 * 2], 2, 44_100),
        Arc::new(FakeOutput),
    )
    .expect("player opens over the fake output")
}

struct FakeDialogs;
impl FileDialogs for FakeDialogs {
    fn pick_files(&self, _start_dir: Option<&Path>) -> Option<Vec<PathBuf>> {
        None
    }
    fn pick_folder(&self, _start_dir: Option<&Path>) -> Option<PathBuf> {
        None
    }
    fn save_file(
        &self,
        _title: &str,
        _default_path: &Path,
        _filter_name: &str,
        _extension: &str,
    ) -> Option<PathBuf> {
        None
    }
}

/// A [`FileDialogs`] whose `save_file` always returns a scripted path — the
/// F-084 export tests' fake (`export_entry_writes_file_and_toasts`): the
/// real save dialog is never driven headlessly, so this stands in for "the
/// user picked `path` and clicked Save".
struct ScriptedSaveDialog {
    path: PathBuf,
}
impl FileDialogs for ScriptedSaveDialog {
    fn pick_files(&self, _start_dir: Option<&Path>) -> Option<Vec<PathBuf>> {
        unreachable!("export tests never pick files")
    }
    fn pick_folder(&self, _start_dir: Option<&Path>) -> Option<PathBuf> {
        unreachable!("export tests never pick a folder")
    }
    fn save_file(
        &self,
        _title: &str,
        _default_path: &Path,
        _filter_name: &str,
        _extension: &str,
    ) -> Option<PathBuf> {
        Some(self.path.clone())
    }
}

fn fake_deps(store: Arc<SqliteStore>) -> ViewerDeps {
    ViewerDeps {
        store,
        decoder: Arc::new(FakeDecoder),
        prober: Arc::new(FakeProber),
        streamer: Arc::new(FakeStreamer),
        audio_output: Arc::new(FakeOutput),
        dialogs: Arc::new(FakeDialogs),
        secrets: Arc::new(MemorySecretStore::new()),
        translate: Arc::new(ScriptedTranslateSpawner::identity()),
        settings: Arc::new(Mutex::new(Settings::default())),
    }
}

fn seg(start: i64, end: i64, text: &str, translation: &str) -> Segment {
    Segment {
        start: Millis(start),
        end: Millis(end),
        text: text.into(),
        translation: translation.into(),
        speaker: String::new(),
    }
}

fn spec_for(file: &str) -> TaskSpec {
    TaskSpec {
        input: Input::Path(PathBuf::from(file)),
        options: TranscriptionOptions {
            language: None,
            task: TaskKind::Transcribe,
            model: ModelSpec {
                backend: Backend::Whisper,
                size: ModelSize::Small,
                hf_repo: None,
            },
            word_timestamps: false,
            initial_prompt: String::new(),
            temperature: vec![0.0],
            llm: None,
            extract_speech: false,
            identify_speakers: false,
            merge_speaker_sentences: true,
        },
        output: OutputSpec::default(),
    }
}

/// The viewer render fixture: a loaded VM plus everything `viewer_ui` needs.
struct Fixture {
    vm: ViewerVm,
    deps: ViewerDeps,
    shortcuts: ShortcutMap,
    settings: Mutex<Settings>,
    settings_path: PathBuf,
}

/// Seeds a temp-dir store with one completed transcription (`file`, `segs`) and
/// opens a viewer VM over it. Returns the fixture; the tempdir is leaked into
/// the store's lifetime via the returned guard.
fn fixture(file: &str, segs: &[Segment]) -> (Fixture, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = Arc::new(SqliteStore::open(&dir.path().join("humm.db")).expect("open store"));
    let id = TranscriptionId::new();
    store
        .create_task(&id, &spec_for(file), Source::FileImport)
        .expect("create task");
    store.mark_completed(&id, segs).expect("mark completed");

    let deps = fake_deps(Arc::clone(&store));
    let settings = Settings::default();
    let vm = ViewerVm::open(id, &deps, &settings).expect("open viewer");
    let settings_path = dir.path().join("settings.toml");
    (
        Fixture {
            vm,
            deps,
            shortcuts: ShortcutMap::from_settings(&std::collections::HashMap::new()),
            settings: Mutex::new(settings),
            settings_path,
        },
        dir,
    )
}

fn build_harness(fixture: Fixture) -> Harness<'static, Fixture> {
    Harness::new_ui_state(
        |ui, fixture: &mut Fixture| {
            viewer_ui(
                ui,
                &mut fixture.vm,
                &fixture.deps,
                &fixture.shortcuts,
                &fixture.settings,
                &fixture.settings_path,
            );
        },
        fixture,
    )
}

#[test]
fn timestamps_mode_shows_segment_table_placeholder_rows() {
    let (fixture, _dir) = fixture(
        "/tmp/a.wav",
        &[
            seg(0, 1000, "first segment here", ""),
            seg(1000, 2000, "second segment here", ""),
        ],
    );
    let mut harness = build_harness(fixture);
    harness.run();

    // Default mode is Timestamps → the placeholder list shows one row per
    // segment, each carrying its text.
    harness.get_by_label_contains("first segment here");
    harness.get_by_label_contains("second segment here");
    // And a display timestamp for the first row (00:00:00.000).
    harness.get_by_label_contains("00:00:00.000");
}

#[test]
fn text_mode_shows_paragraph_joined_text() {
    let (fixture, _dir) = fixture(
        "/tmp/a.wav",
        &[seg(0, 1000, "hello", ""), seg(1000, 2000, "world", "")],
    );
    let mut harness = build_harness(fixture);
    harness.run();

    // Open the View menu and switch to Text mode. The editor table now renders
    // a "Text" *column header* (a Label) in Timestamps mode, so target the
    // menu entry by its Button role to avoid the collision.
    harness.get_by_label("View").click();
    harness.run();
    harness
        .get(By::new().role(Role::Button).label_contains("Text"))
        .click();
    harness.run();

    // Segments joined with a single space (gap 0 < 2000ms split).
    harness.get_by_label_contains("hello world");
}

#[test]
fn translation_menu_entry_hidden_without_translations() {
    // No non-blank translation anywhere → the Translation entry is absent.
    let (no_tr, _dir) = fixture("/tmp/a.wav", &[seg(0, 1000, "hello", "")]);
    let mut harness = build_harness(no_tr);
    harness.run();
    harness.get_by_label("View").click();
    harness.run();

    // The menu is open (Timestamps entry visible) but Translation is not.
    harness.get_by_label_contains("Timestamps");
    assert!(
        harness.query_by_label_contains("Translation").is_none(),
        "Translation menu entry must be hidden when the transcript has no translations"
    );

    // With a translation present, the menu entry appears. (The table also now
    // renders a "Translation" column header — a Label — so target the menu
    // entry by its Button role.)
    let (with_tr, _dir2) = fixture("/tmp/b.wav", &[seg(0, 1000, "hello", "hola")]);
    let mut harness2 = build_harness(with_tr);
    harness2.run();
    harness2.get_by_label("View").click();
    harness2.run();
    harness2.get(By::new().role(Role::Button).label_contains("Translation"));
}

#[test]
fn empty_transcript_shows_explanatory_state() {
    let (fixture, _dir) = fixture("/tmp/silent.wav", &[]);
    let mut harness = build_harness(fixture);
    harness.run();

    harness.get_by_label_contains("No segments");
}

fn speaker_seg(start: i64, end: i64, text: &str, speaker: &str) -> Segment {
    Segment {
        start: Millis(start),
        end: Millis(end),
        text: text.into(),
        translation: String::new(),
        speaker: speaker.into(),
    }
}

#[test]
fn speakers_menu_entry_disabled_without_speakers() {
    let (fixture, _dir) = fixture("/tmp/a.wav", &[seg(0, 1000, "hello", "")]);
    let mut harness = build_harness(fixture);
    harness.run();
    harness.get_by_label("View").click();
    harness.run();
    let speakers = harness.get_by_label("Speakers");
    assert!(
        speakers.accesskit_node().is_disabled(),
        "Speakers stays disabled until a segment stores a speaker"
    );
}

#[test]
fn speakers_view_groups_adjacent_same_speaker_segments() {
    let (fixture, _dir) = fixture(
        "/tmp/a.wav",
        &[
            speaker_seg(0, 1000, "Hello there.", "Alice"),
            speaker_seg(1000, 2000, "How are you?", "Alice"),
            speaker_seg(2000, 3000, "I am fine.", "Bob"),
        ],
    );
    let mut harness = build_harness(fixture);
    harness.run();
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Speakers").click();
    harness.run();

    harness.get_by_label_contains("Speaker:");
    harness.get_by_label_contains("Alice");
    harness.get_by_label_contains("Hello there. How are you?");
    harness.get_by_label_contains("Bob");
    harness.get_by_label_contains("I am fine.");
}

/// The milestone acceptance "edits survive restart" automated half: a commit
/// driven through the editing seam is read back by a *fresh* `ViewerVm::open`
/// on the same store — proving the write reached disk, not just memory. (The
/// windowed manual restart is the other half.)
#[test]
fn edit_survives_reopen() {
    let (mut fixture, _dir) = fixture(
        "/tmp/a.wav",
        &[seg(0, 1000, "a", ""), seg(1000, 2000, "b", "")],
    );
    let id = fixture.vm.id;

    // A timestamp commit that clamps its neighbor, plus a text commit — both
    // through the store-backed editing seam.
    assert!(
        fixture
            .vm
            .apply_timestamp_edit(&fixture.deps, 1, Field::Start, Millis(800), false),
        "the start edit must land"
    );
    fixture
        .vm
        .apply_text_edit(&fixture.deps, 0, EditCol::Text, "a-edited".to_string());

    // Reopen a fresh VM over the same store — the "restart".
    let reopened = ViewerVm::open(id, &fixture.deps, &Settings::default()).expect("reopen");
    assert_eq!(
        reopened.rows[1].start,
        Millis(800),
        "edited start survived reopen"
    );
    assert_eq!(
        reopened.rows[0].end,
        Millis(800),
        "clamped neighbor end survived reopen"
    );
    assert_eq!(
        reopened.rows[0].text, "a-edited",
        "edited text survived reopen"
    );
}

/// A 100k-segment transcript renders (several frames) without panicking — the
/// virtualized table must never materialize a per-row editor (the perf bench is
/// Task 14; this is the smoke half).
#[test]
fn table_renders_100k_rows_without_panic() {
    let segs: Vec<Segment> = (0..100_000i64)
        .map(|i| seg(i * 1000, i * 1000 + 900, "segment text", ""))
        .collect();
    let (fixture, _dir) = fixture("/tmp/big.wav", &segs);
    let mut harness = build_harness(fixture);

    // Initial render plus a couple more frames to exercise virtualization.
    harness.run();
    harness.run();
    harness.run();

    assert_eq!(harness.state().vm.rows.len(), 100_000);
}

/// Esc commits a text-cell edit (the Buzz `CustomTextEdit` quirk, spec ledger
/// #6). Typing into a `TextEdit` via kittest is timing-fragile (M3 precedent),
/// so this drives the editing-state seam: it opens a Text-cell editor with a
/// changed buffer, presses Esc, and asserts the commit landed in memory AND the
/// store, and that the editor closed.
#[test]
fn esc_commits_text_edit() {
    let (mut fixture, _dir) = fixture("/tmp/a.wav", &[seg(0, 1000, "original", "")]);
    let id = fixture.vm.id;
    fixture.vm.selected = Some(0);
    fixture.vm.editing = Some(CellEditor::new(
        0,
        EditCol::Text,
        "edited-by-esc".to_string(),
        Millis(0),
    ));

    let mut harness = build_harness(fixture);
    harness.run(); // render the open editor once (it grabs focus)

    harness.key_press(egui::Key::Escape);
    harness.run();

    assert!(
        harness.state().vm.editing.is_none(),
        "Esc closes (commits) the editor"
    );
    assert_eq!(harness.state().vm.rows[0].text, "edited-by-esc");
    let persisted = harness
        .state()
        .deps
        .store
        .get_segment_rows(id)
        .expect("reread");
    assert_eq!(
        persisted[0].text, "edited-by-esc",
        "the Esc-committed text persisted to the store"
    );
}

// -- F-082 search bar (Task 9) -------------------------------------------

/// Opens the find bar and arms a query so the very next `harness.run()`
/// crosses the debounce window on real elapsed time — the "state seam"
/// (`fixture.vm.search.query`/`last_edit` are plain `pub` fields) rather than
/// driving simulated keystrokes or sleeping the test.
fn arm_search(fixture: &mut Fixture, query: &str) {
    fixture.vm.search.visible = true;
    fixture.vm.search.query = query.to_string();
    fixture.vm.search.last_edit =
        Some(Instant::now() - Duration::from_millis(SEARCH_DEBOUNCE_MS + 50));
}

#[test]
fn search_selects_matching_row_and_shows_label() {
    let (mut fixture, _dir) = fixture(
        "/tmp/a.wav",
        &[
            seg(0, 1000, "alpha", ""),
            seg(1000, 2000, "beta needle here", ""),
            seg(2000, 3000, "gamma", ""),
        ],
    );
    arm_search(&mut fixture, "needle");

    let mut harness = build_harness(fixture);
    harness.run(); // crosses the (already past-due) debounce this frame

    assert_eq!(
        harness.state().vm.search.results,
        SearchResults::Rows(vec![RowMatch {
            row: 1,
            in_translation: false
        }])
    );
    assert_eq!(
        harness.state().vm.selected,
        Some(1),
        "the matching row is selected"
    );
    let expected_label = results_label(0, 1);
    harness.get_by_label_contains(&expected_label);
}

#[test]
fn nav_wraps_modulo() {
    let (mut fixture, _dir) = fixture(
        "/tmp/a.wav",
        &[
            seg(0, 1000, "cat", ""),
            seg(1000, 2000, "cat", ""),
            seg(2000, 3000, "cat", ""),
        ],
    );
    arm_search(&mut fixture, "cat");

    let mut harness = build_harness(fixture);
    harness.run();
    assert_eq!(harness.state().vm.search.results.len(), 3);
    assert_eq!(harness.state().vm.search.current, 0);

    harness.get_by_label("\u{2193}").click(); // next
    harness.run();
    assert_eq!(harness.state().vm.search.current, 1);

    harness.get_by_label("\u{2193}").click();
    harness.run();
    harness.get_by_label("\u{2193}").click();
    harness.run();
    assert_eq!(harness.state().vm.search.current, 0, "next wraps modulo");

    harness.get_by_label("\u{2191}").click(); // prev
    harness.run();
    assert_eq!(harness.state().vm.search.current, 2, "prev wraps modulo");
}

#[test]
fn translation_matches_append_after_text_matches() {
    let (mut fixture, _dir) = fixture(
        "/tmp/a.wav",
        &[
            seg(0, 1000, "no match here", "needle"),
            seg(1000, 2000, "needle text", "no match"),
        ],
    );
    arm_search(&mut fixture, "needle");

    let mut harness = build_harness(fixture);
    harness.run();

    let SearchResults::Rows(matches) = &harness.state().vm.search.results else {
        panic!("Timestamps mode must produce Row-kind results");
    };
    assert_eq!(
        matches,
        &vec![
            RowMatch {
                row: 1,
                in_translation: false
            },
            RowMatch {
                row: 0,
                in_translation: true
            },
        ],
        "text matches (row 1) come before the translation match (row 0)"
    );
}

// -- Review fix round 1 regressions --------------------------------------

/// Defect 1 (critical, spec §2.3 / Buzz `eventFilter`'s `Key_Escape` branch,
/// `transcription_viewer_widget.py:1064-1076`): Esc while the search input
/// has focus must hide the bar *and* clear the search. Probe-confirmed
/// broken before the fix — egui's singleline `TextEdit` surrenders focus for
/// an unfiltered Escape *before* any widget even renders this frame
/// (`Memory::Focus::begin_pass`), so a naive `response.has_focus()` check
/// after `.show()` never sees it; `response.lost_focus()` is the
/// transition-aware fix.
#[test]
fn esc_in_focused_input_hides_and_clears_bar() {
    let (mut fixture, _dir) = fixture(
        "/tmp/a.wav",
        &[seg(0, 1000, "needle here", ""), seg(1000, 2000, "x", "")],
    );
    arm_search(&mut fixture, "needle");
    let mut harness = build_harness(fixture);
    harness.run(); // crosses the debounce, bar shows with results

    harness.get(By::new().role(Role::TextInput)).focus();
    harness.run(); // the focus request takes effect

    harness.key_press(egui::Key::Escape);
    harness.run();

    assert!(
        !harness.state().vm.search.visible,
        "Esc in the focused input must hide the bar"
    );
    assert!(
        harness.state().vm.search.query.is_empty(),
        "Esc in the focused input must clear the query"
    );
}

/// Companion to the Escape fix: plain Enter while the input has focus must
/// still advance to the next match (Buzz `returnPressed.connect(search_
/// next)`) — the identical `has_focus()`-after-`.show()` mechanics broke
/// this path too (probe-confirmed before the fix: a real Enter keypress
/// never advanced `current`), fixed by the same `lost_focus()` idiom.
#[test]
fn enter_in_focused_input_advances_to_next_match() {
    let (mut fixture, _dir) = fixture(
        "/tmp/a.wav",
        &[
            seg(0, 1000, "needle here", ""),
            seg(1000, 2000, "needle there", ""),
        ],
    );
    arm_search(&mut fixture, "needle");
    let mut harness = build_harness(fixture);
    harness.run();
    assert_eq!(harness.state().vm.search.current, 0);

    harness.get(By::new().role(Role::TextInput)).focus();
    harness.run();

    harness.key_press(egui::Key::Enter);
    harness.run();

    assert_eq!(
        harness.state().vm.search.current,
        1,
        "Enter in the focused input must advance to the next match"
    );
}

// -- F-083 synced playback (Task 10) -------------------------------------
//
// The player state is seeded directly on the VM before the harness runs
// (`ViewerVm::player` is a public field, and `ensure_player_started` leaves a
// pre-resolved player untouched), so these exercise the render/echo paths
// deterministically without the background decode thread or a real audio
// device — the M3 precedent for state-seam-driven kittests where the pointer
// path is timing-fragile.

/// The degraded player: a `Failed` decode renders disabled controls whose
/// tooltip names the cause (spec §2.1 unhappy path).
#[test]
fn player_failed_state_disables_controls_with_tooltip() {
    let (mut fixture, _dir) = fixture("/tmp/missing.wav", &[seg(0, 1000, "a", "")]);
    fixture.vm.player = PlayerState::Failed("file not found".to_string());
    let mut harness = build_harness(fixture);
    harness.run();

    let play = harness.get_by_label("\u{25b6}");
    assert!(
        play.accesskit_node().is_disabled(),
        "the play control must be disabled when playback failed"
    );
    // The cause is text next to the disabled control, not only a hover.
    harness.get_by_label_contains("Playback unavailable: file not found");
}

/// The controls bar is hidden by default and auto-shows the frame playback
/// starts in Timestamps mode (spec §2.1, Buzz `on_audio_playback_state_changed`).
#[test]
fn controls_bar_appears_on_play_in_timestamps_mode() {
    let (mut fixture, _dir) = fixture(
        "/tmp/a.wav",
        &[seg(0, 1000, "a", ""), seg(1000, 2000, "b", "")],
    );
    assert!(
        !fixture.vm.playback_controls_visible,
        "the controls bar is hidden by default"
    );
    let player = ready_player();
    player.play();
    fixture.vm.player = PlayerState::Ready(player);

    let mut harness = build_harness(fixture);
    // A playing player requests a ~60 Hz repaint every frame, so `run()` (which
    // loops until the UI stops repainting) would hit its step cap — one `step`
    // is enough for the auto-show transition.
    harness.step();

    assert!(
        harness.state().vm.playback_controls_visible,
        "the controls bar auto-shows when playback starts in Timestamps mode"
    );
    harness.get_by_label_contains("Playback Controls");
}

/// The editable speed combo echoes the parsed+clamped value (spec §2.1). Driven
/// through the commit seam (`playback_controls::commit_speed_text`) rather than
/// simulated typing, which is timing-fragile in kittest.
#[test]
fn speed_combo_echoes_clamped_value() {
    let (mut fixture, _dir) = fixture("/tmp/a.wav", &[seg(0, 1000, "a", "")]);
    fixture.vm.player = PlayerState::Ready(ready_player());
    fixture.vm.playback_controls_visible = true;

    // An over-max value without a trailing 'x' echoes as the clamped "5.00x".
    fixture.vm.speed_text = "9".to_string();
    playback_controls::commit_speed_text(&mut fixture.vm);
    assert_eq!(fixture.vm.speed_text, "5.00x");
    assert!((fixture.vm.playback_rate - 5.0).abs() < f32::EPSILON);

    // A trailing-'x' value is kept verbatim while its parse still applies.
    fixture.vm.speed_text = "1.5x".to_string();
    playback_controls::commit_speed_text(&mut fixture.vm);
    assert_eq!(fixture.vm.speed_text, "1.5x");
    assert!((fixture.vm.playback_rate - 1.5).abs() < f32::EPSILON);

    // Garbage reverts the buffer to the current rate's "%.2fx" form.
    fixture.vm.speed_text = "not-a-speed".to_string();
    playback_controls::commit_speed_text(&mut fixture.vm);
    assert_eq!(fixture.vm.speed_text, "1.50x");
    assert!((fixture.vm.playback_rate - 1.5).abs() < f32::EPSILON);
}

/// Defect 2 (important): the find-bar visibility persist must cover the ⌘F
/// path too, not just the toolbar-button click — `viewer_ui` must snapshot
/// `vm.search.visible` *before* any shortcut consumption can mutate it, or
/// the diff-on-change check compares a value against itself and never saves.
#[test]
fn cmd_f_toggle_persists_find_visibility() {
    let (fixture, _dir) = fixture("/tmp/a.wav", &[seg(0, 1000, "hello", "")]);
    assert!(
        !fixture.vm.search.visible,
        "find bar starts hidden by default"
    );
    let mut harness = build_harness(fixture);

    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    harness.run();

    assert!(
        harness.state().vm.search.visible,
        "⌘F must open the find bar"
    );
    let persisted = harness
        .state()
        .settings
        .lock()
        .expect("settings lock")
        .viewer
        .find_widget_visible;
    assert!(
        persisted,
        "⌘F must persist find_widget_visible, not just the toolbar-button path"
    );
}

// -- F-084 export menu (Task 11) -----------------------------------------

/// The Export menu shows only the 3 `- Text` entries without translations,
/// and all 6 `{TXT,SRT,VTT} x {Text,Translation}` entries once translations
/// exist — Buzz `translation_action.setVisible(has_translation)`.
#[test]
fn translation_entries_hidden_without_translations() {
    let (no_tr, _dir) = fixture("/tmp/a.wav", &[seg(0, 1000, "hello", "")]);
    let mut harness = build_harness(no_tr);
    harness.run();
    harness.get_by_label("Export").click();
    harness.run();

    harness.get(By::new().role(Role::Button).label_contains("TXT - Text"));
    harness.get(By::new().role(Role::Button).label_contains("SRT - Text"));
    harness.get(By::new().role(Role::Button).label_contains("VTT - Text"));
    assert!(
        harness.query_by_label_contains("Translation").is_none(),
        "Translation export entries must be hidden when the transcript has no translations"
    );

    let (with_tr, _dir2) = fixture("/tmp/b.wav", &[seg(0, 1000, "hello", "hola")]);
    let mut harness2 = build_harness(with_tr);
    harness2.run();
    harness2.get_by_label("Export").click();
    harness2.run();

    harness2.get(By::new().role(Role::Button).label_contains("TXT - Text"));
    harness2.get(By::new().role(Role::Button).label_contains("SRT - Text"));
    harness2.get(By::new().role(Role::Button).label_contains("VTT - Text"));
    harness2.get(
        By::new()
            .role(Role::Button)
            .label_contains("TXT - Translation"),
    );
    harness2.get(
        By::new()
            .role(Role::Button)
            .label_contains("SRT - Translation"),
    );
    harness2.get(
        By::new()
            .role(Role::Button)
            .label_contains("VTT - Translation"),
    );
}

/// Selecting an entry writes the chosen path via the shared writer, flashes
/// success feedback naming the path, and persists the transcript's last
/// export folder — driven through the [`ScriptedSaveDialog`] fake since
/// kittest never drives a real native save dialog.
#[test]
fn export_entry_writes_file_and_toasts() {
    let segs = [
        seg(0, 1000, "Hello world", ""),
        seg(1200, 2000, "second segment", ""),
    ];
    let (mut fixture, _dir) = fixture("/tmp/a.wav", &segs);
    let id = fixture.vm.id;

    let export_dir = tempfile::tempdir().expect("export tempdir");
    let chosen_path = export_dir.path().join("a.txt");
    fixture.deps.dialogs = Arc::new(ScriptedSaveDialog {
        path: chosen_path.clone(),
    });

    let mut harness = build_harness(fixture);
    harness.run();
    harness.get_by_label("Export").click();
    harness.run();
    harness
        .get(By::new().role(Role::Button).label_contains("TXT - Text"))
        .click();
    harness.run();

    // The file exists with exactly the bytes the shared writer produces for
    // the same segments/key.
    let written = std::fs::read(&chosen_path).expect("exported file exists");
    let mut expected = Vec::new();
    write_format(
        OutputFormat::Txt,
        &segs,
        TextKey::Text,
        DEFAULT_PARAGRAPH_SPLIT,
        &mut expected,
    )
    .expect("direct write_format call");
    assert_eq!(
        written, expected,
        "exported bytes must match write_format directly"
    );

    // Success feedback names the written path.
    harness.get_by_label_contains("Written to");
    harness.get_by_label_contains("a.txt");

    // The chosen folder is persisted as this transcript's last export folder.
    let persisted = harness
        .state()
        .deps
        .store
        .last_export_folder(id)
        .expect("read last export folder");
    assert_eq!(persisted.as_deref(), Some(export_dir.path()));
}

// -- F-085 viewer Translate (Task 15, design spec §7.3) ------------------

/// The gate-3 happy path end to end, through the real toolbar Translate
/// button: a configured sticky `file_transcriber` model/prompt plus a keyed
/// `MemorySecretStore` reaches `run_translation`, the scripted spawner
/// uppercases each row synchronously into the harvest channel, and the next
/// frame's `ViewerVm::harvest_translations` lands every result in the store
/// and flips `has_translations` — unhiding the Translation table column and
/// the View menu's Translation entry live, with no viewer reopen (Buzz
/// `update_translation`/`on_translation_available`).
#[test]
fn translate_end_to_end_updates_rows_live() {
    let segs = [
        seg(0, 1000, "hello", ""),
        seg(1000, 2000, "world", ""),
        seg(2000, 3000, "again", ""),
    ];
    let (mut fixture, _dir) = fixture("/tmp/a.wav", &segs);
    let id = fixture.vm.id;

    let secrets = MemorySecretStore::new();
    secrets.set(SecretKey::OpenAiApiKey, "sk-test").unwrap();
    fixture.deps.secrets = Arc::new(secrets) as Arc<dyn SecretStore>;
    fixture.deps.translate = Arc::new(ScriptedTranslateSpawner::uppercase());
    {
        let mut settings = fixture.settings.lock().unwrap();
        settings.file_transcriber.llm_model = Some("gpt-4o-mini".to_string());
        settings.file_transcriber.llm_prompt = Some("Translate.".to_string());
    }

    let mut harness = build_harness(fixture);
    harness.run();

    // No Translation column/menu entry yet — nothing has translated.
    assert!(harness.query_by_label_contains("Translation").is_none());

    harness.get_by_label("Translate").click();
    // One frame runs the click (spawns the translator + enqueues every row,
    // filling the harvest channel synchronously via the scripted spawner);
    // the next frame's `harvest_translations` (which runs *before* the
    // toolbar each frame) drains it.
    harness.run();
    harness.run();

    // The Translation table-column header now renders (a `Label`, distinct
    // from the View menu's `Button` entry of the same text).
    harness.get(By::new().role(Role::Label).label_contains("Translation"));

    // Every row's translation landed in the store, uppercased.
    let persisted = harness
        .state()
        .deps
        .store
        .get_segment_rows(id)
        .expect("reread");
    assert_eq!(persisted[0].translation, "HELLO");
    assert_eq!(persisted[1].translation, "WORLD");
    assert_eq!(persisted[2].translation, "AGAIN");

    // The View menu's Translation entry is present too.
    harness.get_by_label("View").click();
    harness.run();
    harness.get(By::new().role(Role::Button).label_contains("Translation"));
}

/// Gate 1 (Buzz `on_translate_button_clicked`,
/// `transcription_viewer_widget.py:1301-1306`): no key in the keyring →
/// Buzz's exact "API Key Required" / "Please enter OpenAI API Key in
/// preferences" info modal, through the real toolbar button. `fake_deps`'s
/// default `MemorySecretStore` is already empty — no override needed.
#[test]
fn translate_without_key_shows_api_key_required_modal() {
    let (fixture, _dir) = fixture("/tmp/a.wav", &[seg(0, 1000, "hello", "")]);
    let mut harness = build_harness(fixture);
    harness.run();

    harness.get_by_label("Translate").click();
    harness.run();

    harness.get_by_label_contains("API Key Required");
    harness.get_by_label_contains("Please enter OpenAI API Key in preferences");
}

// -- F-086 resizer window (Task 12) --------------------------------------

/// A spec with a caller-chosen word-timestamps flag — the resizer's Resize
/// (needs it **off**) / Merge (needs it **on**) section gate.
fn spec_for_wt(file: &str, word_timestamps: bool) -> TaskSpec {
    let mut spec = spec_for(file);
    spec.options.word_timestamps = word_timestamps;
    spec
}

/// The resizer render fixture: a loaded [`ResizerVm`] plus everything
/// [`resizer::ui`] needs.
struct ResizerFixture {
    vm: ResizerVm,
    settings: Mutex<Settings>,
    settings_path: PathBuf,
}

/// Seeds a completed transcription (with the given word-timestamps flag) and
/// opens a resizer VM over it.
fn resizer_fixture(word_timestamps: bool) -> (ResizerFixture, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = Arc::new(SqliteStore::open(&dir.path().join("humm.db")).expect("open store"));
    let id = TranscriptionId::new();
    store
        .create_task(
            &id,
            &spec_for_wt("/tmp/clip.wav", word_timestamps),
            Source::FileImport,
        )
        .expect("create task");
    store
        .mark_completed(&id, &[seg(0, 1000, "hello world", "")])
        .expect("mark completed");

    let deps = fake_deps(Arc::clone(&store));
    let settings = Settings::default();
    let vm = ResizerVm::open(id, &deps, &settings).expect("open resizer");
    let settings_path = dir.path().join("settings.toml");
    (
        ResizerFixture {
            vm,
            settings: Mutex::new(settings),
            settings_path,
        },
        dir,
    )
}

fn build_resizer_harness(fixture: ResizerFixture) -> Harness<'static, ResizerFixture> {
    Harness::new_ui_state(
        |ui, fixture: &mut ResizerFixture| {
            resizer::ui(
                ui,
                &mut fixture.vm,
                &fixture.settings,
                &fixture.settings_path,
            );
        },
        fixture,
    )
}

/// The Resize section is enabled only with word timestamps **off**, and the
/// Merge section only with word timestamps **on** (Buzz
/// `resize_group_box.setEnabled(word_level_timings != 1)` /
/// `merge_options_group_box.setEnabled(word_level_timings == 1)`).
#[test]
fn resize_button_disabled_with_word_timestamps() {
    // Word timestamps ON → Resize disabled, Merge enabled.
    let (with_wt, _dir) = resizer_fixture(true);
    let mut harness = build_resizer_harness(with_wt);
    harness.run();
    assert!(
        harness
            .get_by_label("Resize")
            .accesskit_node()
            .is_disabled(),
        "Resize must be disabled when word timestamps were enabled"
    );
    assert!(
        !harness.get_by_label("Merge").accesskit_node().is_disabled(),
        "Merge must be enabled when word timestamps were enabled"
    );

    // Word timestamps OFF → the inverse.
    let (no_wt, _dir2) = resizer_fixture(false);
    let mut harness2 = build_resizer_harness(no_wt);
    harness2.run();
    assert!(
        !harness2
            .get_by_label("Resize")
            .accesskit_node()
            .is_disabled(),
        "Resize must be enabled when word timestamps were disabled"
    );
    assert!(
        harness2
            .get_by_label("Merge")
            .accesskit_node()
            .is_disabled(),
        "Merge must be disabled when word timestamps were disabled"
    );
}

/// A fake [`EngineFactory`] for a resizer app test that never runs a job (the
/// seeded row is already Completed; the resize path never touches the queue).
struct NeverCalledEngineFactory;
impl EngineFactory for NeverCalledEngineFactory {
    fn create(
        &mut self,
        _model: &ModelSpec,
        _resolved: Option<&Path>,
    ) -> Result<Box<dyn humm_core::boundary::TranscriptionEngine>, CoreError> {
        unreachable!("the resizer path never enqueues a task")
    }
}

fn resizer_test_services(store: Arc<SqliteStore>, dir: &Path) -> Services {
    services::init_with(TestDeps {
        store,
        media_dir: dir.join("media"),
        model_root: dir.join("models"),
        settings: Settings::default(),
        settings_path: dir.join("settings.toml"),
        engines: Box::new(NeverCalledEngineFactory),
        fetcher: None,
        capabilities: Capabilities::default(),
        artifacts: None,
        secrets: services::default_test_secrets(),
        translate: services::default_test_translate(),
        llm: None,
        validate: services::default_test_validate(),
        isolator: None,
    })
}

/// End-to-end resize (create-new) driven through the app's resizer seams: the
/// source's segments are equalized into a **new** Completed transcript, the
/// task table gains the new row, and the originating viewer + resizer both
/// close (Buzz `transcriptions_updated` → viewer/resizer close).
#[test]
fn resize_end_to_end_creates_new_completed_row() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = Arc::new(SqliteStore::open(&dir.path().join("humm.db")).expect("open store"));
    let source = TranscriptionId::new();
    let src_segs = [seg(
        0,
        1000,
        "one two three four five six seven eight nine ten",
        "",
    )];
    store
        .create_task(
            &source,
            &spec_for_wt("/tmp/a.wav", false),
            Source::FileImport,
        )
        .expect("create source");
    store.mark_completed(&source, &src_segs).expect("complete");

    let mut app = HummApp::new_for_test(resizer_test_services(Arc::clone(&store), dir.path()));
    app.open_viewer_for_test(source);
    app.open_resizer_for_test(source);
    assert!(app.is_viewer_open_for_test(source));
    assert!(app.is_resizer_open_for_test(source));

    // Configure the resizer: create-new + a small target so the segment splits.
    {
        let resizer = app.resizer_for_test(source).expect("resizer is open");
        let mut vm = resizer.lock().expect("lock resizer");
        vm.create_new = true;
        vm.target_chars = 15;
    }

    let affected = app
        .run_resizer_action_for_test(source, ResizerAction::Resize)
        .expect("resize returns the affected id");
    assert_ne!(affected, source, "create-new mints a fresh id");

    // The new row is Completed with exactly the equalized segments.
    let new_row = store.get_task(&affected).expect("get").expect("row exists");
    assert_eq!(new_row.status, Status::Completed);
    let expected = humm_core::resize::equalize(&src_segs, 15);
    let new_segs: Vec<Segment> = store
        .get_segment_rows(affected)
        .expect("segments")
        .into_iter()
        .map(|row| Segment {
            start: row.start,
            end: row.end,
            text: row.text,
            translation: row.translation,
            speaker: String::new(),
        })
        .collect();
    assert_eq!(
        new_segs, expected,
        "stored segments match equalize() output"
    );
    assert!(
        new_segs.len() > 1,
        "the target split produced multiple rows"
    );

    // The task table gained the new row; the originating viewer + resizer closed.
    assert!(
        app.has_task_row_for_test(affected),
        "the new transcript row is in the task table"
    );
    assert!(
        !app.is_viewer_open_for_test(source),
        "the originating viewer closes on update"
    );
    assert!(
        !app.is_resizer_open_for_test(source),
        "the resizer closes on update"
    );
}

// -- F-086 final review: resizer save-failure surfacing -------------------
//
// A save failure (Extend/Resize's synchronous tail, or the Merge worker's
// background one) must land on the resizer's own error banner — not the
// success-shaped `AppEvent::TranscriptionsUpdated`, which would refresh the
// table and close the originating viewer + resizer over a change that never
// actually saved.
//
// To provoke a real (not mocked) store failure deterministically: open the
// viewer + resizer while the source row still exists (both reads need it),
// then detach its `transcription_segment` rows from their parent by deleting
// the `transcription` row through a second raw connection with
// `PRAGMA foreign_keys=OFF` (bypassing the cascade `SqliteStore::configure`
// would otherwise apply). The orphaned segment rows are left in place, so the
// resizer's *read* (`get_segment_rows`) still succeeds — only the later
// *write* (`replace_segments`/`mark_replaced_completed`, which re-INSERTs
// against a `transcription_id` with no parent) now hits a genuine SQLite
// foreign-key-constraint error, on the store's own connection where
// `foreign_keys=ON` is never touched.

/// Detaches `id`'s already-inserted segment rows from their parent (see the
/// section comment above) so the *next* write against `id` fails with a real
/// foreign-key-constraint error.
fn orphan_transcription_row(db_path: &Path, id: TranscriptionId) {
    let conn = rusqlite::Connection::open(db_path).expect("open raw connection");
    conn.execute_batch("PRAGMA foreign_keys=OFF;")
        .expect("disable fk enforcement on this connection");
    conn.execute(
        "DELETE FROM transcription WHERE id = ?1",
        rusqlite::params![id.to_string()],
    )
    .expect("delete the parent row without cascading to its segments");
}

/// A save failure on the synchronous Extend/Resize path: `save_segments`
/// errors, so `finish_sync_resize` must surface it on the resizer's own
/// banner (mirroring the merge worker's `RegroupError` arm) rather than
/// applying `AppEvent::TranscriptionsUpdated` — the viewer and resizer both
/// stay open, `running` clears, and the action returns no affected id.
#[test]
fn sync_resize_save_failure_surfaces_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("humm.db");
    let store = Arc::new(SqliteStore::open(&db_path).expect("open store"));
    let source = TranscriptionId::new();
    store
        .create_task(
            &source,
            &spec_for_wt("/tmp/a.wav", false),
            Source::FileImport,
        )
        .expect("create source");
    store
        .mark_completed(&source, &[seg(0, 1000, "hello world", "")])
        .expect("complete");

    let mut app = HummApp::new_for_test(resizer_test_services(Arc::clone(&store), dir.path()));
    app.open_viewer_for_test(source);
    app.open_resizer_for_test(source);
    assert!(app.is_viewer_open_for_test(source));
    assert!(app.is_resizer_open_for_test(source));

    // Both windows are open (both reads already ran); now doom the save.
    orphan_transcription_row(&db_path, source);
    {
        let resizer = app.resizer_for_test(source).expect("resizer is open");
        let mut vm = resizer.lock().expect("lock resizer");
        vm.create_new = false;
        vm.target_chars = 15;
    }

    let affected = app.run_resizer_action_for_test(source, ResizerAction::Resize);
    assert_eq!(
        affected, None,
        "a save failure returns no affected id (nothing was actually saved)"
    );

    let resizer = app
        .resizer_for_test(source)
        .expect("the resizer stays open on a save failure");
    let vm = resizer.lock().expect("lock resizer");
    assert!(!vm.running, "running clears on a save failure");
    let error = vm.error_for_test().expect("the save failure is recorded");
    assert!(
        error.contains("The changes could not be saved"),
        "unexpected banner text: {error:?}"
    );
    drop(vm);

    assert!(
        app.is_viewer_open_for_test(source),
        "the viewer stays open on a save failure"
    );
    assert!(
        app.is_resizer_open_for_test(source),
        "the resizer stays open on a save failure"
    );
}

/// A save failure on the background Merge path: the worker's
/// `mark_replaced_completed`/`replace_segments` call errors, so it must
/// surface the error on the resizer's own banner instead of posting the
/// success-shaped `AppEvent::TranscriptionsUpdated` — neither the viewer nor
/// the resizer closes.
#[test]
fn merge_save_failure_surfaces_error_and_keeps_windows() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("humm.db");
    let store = Arc::new(SqliteStore::open(&db_path).expect("open store"));
    let source = TranscriptionId::new();
    store
        .create_task(
            &source,
            &spec_for_wt("/tmp/a.wav", true),
            Source::FileImport,
        )
        .expect("create source");
    store
        .mark_completed(&source, &[seg(0, 1000, "hello world", "")])
        .expect("complete");

    let mut app = HummApp::new_for_test(resizer_test_services(Arc::clone(&store), dir.path()));
    app.open_viewer_for_test(source);
    app.open_resizer_for_test(source);
    assert!(app.is_viewer_open_for_test(source));
    assert!(app.is_resizer_open_for_test(source));

    // Both windows are open (both reads already ran); now doom the save.
    orphan_transcription_row(&db_path, source);
    {
        let resizer = app.resizer_for_test(source).expect("resizer is open");
        let mut vm = resizer.lock().expect("lock resizer");
        vm.create_new = false;
    }

    let affected = app.run_resizer_action_for_test(source, ResizerAction::Merge);
    assert_eq!(affected, None, "Merge always returns None synchronously");

    // The worker runs on a background thread; poll until it clears `running`
    // (the same deadline-loop idiom `kittest_actions.rs` uses for its
    // background-worker assertions).
    let resizer = app
        .resizer_for_test(source)
        .expect("the resizer stays open on a save failure");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let running = resizer.lock().expect("lock resizer").running;
        if !running {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "merge worker did not finish in time"
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    let vm = resizer.lock().expect("lock resizer");
    let error = vm.error_for_test().expect("the save failure is recorded");
    assert!(
        error.contains("The changes could not be saved"),
        "unexpected banner text: {error:?}"
    );
    drop(vm);

    assert!(
        app.is_viewer_open_for_test(source),
        "the viewer stays open on a merge save failure"
    );
    assert!(
        app.is_resizer_open_for_test(source),
        "the resizer stays open on a merge save failure"
    );
}

// -- F-087 interface note: `AppEvent::TranscriptionsUpdated::close_source` --
//
// Task 11 (Speaker-ID window) split `AppEvent::TranscriptionsUpdated` to add
// a `close_source: bool` field so the Speaker-ID window's own Save (which
// must *not* close the source viewer) could share this event with the
// resizer's (which must). This is the regression pin for the resizer half of
// that split; `kittest_speaker_id.rs::save_writes_copied_transcription_with_
// labels` is its sibling for the speaker-id half (asserts the source viewer
// stays open after a speaker-id save).

/// The resizer's synchronous Extend/Resize path (and, by the same shared
/// `apply_transcriptions_updated`, its background Merge path too) must keep
/// sending `close_source: true` and keep closing the originating viewer +
/// resizer exactly as before that field existed.
#[test]
fn resizer_close_semantics_unchanged() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = Arc::new(SqliteStore::open(&dir.path().join("humm.db")).expect("open store"));
    let source = TranscriptionId::new();
    store
        .create_task(
            &source,
            &spec_for_wt("/tmp/a.wav", false),
            Source::FileImport,
        )
        .expect("create source");
    store
        .mark_completed(&source, &[seg(0, 1000, "hello world", "")])
        .expect("complete");

    let mut app = HummApp::new_for_test(resizer_test_services(Arc::clone(&store), dir.path()));
    app.open_viewer_for_test(source);
    app.open_resizer_for_test(source);
    assert!(app.is_viewer_open_for_test(source));
    assert!(app.is_resizer_open_for_test(source));

    // In-place, not create-new (`settings.viewer.resizer_create_new_transcript`
    // defaults `true` — override it so `affected == source` is the simplest
    // possible case for this regression pin).
    {
        let resizer = app.resizer_for_test(source).expect("resizer is open");
        resizer.lock().expect("lock resizer").create_new = false;
    }

    let affected = app
        .run_resizer_action_for_test(source, ResizerAction::Extend)
        .expect("extend returns the affected id");
    assert_eq!(
        affected, source,
        "in-place Extend affects the source itself"
    );

    assert!(
        !app.is_viewer_open_for_test(source),
        "close_source: true still closes the viewer (unchanged by the close_source split)"
    );
    assert!(
        !app.is_resizer_open_for_test(source),
        "close_source: true still closes the resizer too"
    );
}

// -- Task 17 defect 2: a viewer's Resize/Identify Speakers intents must wake
//    the ROOT viewport, not just latch a flag ------------------------------
//
// `app.rs::show_viewer_viewports` harvests `resize_requested`/
// `identify_speakers_requested` in the ROOT viewport's own update pass
// (`app.rs:2412-2443`), but the viewer is a *deferred child* viewport
// (`ctx.show_viewport_deferred`) — its own repaints, driven by input landing
// directly on the viewer window, never re-run the root's update loop. A
// user who clicks Identify Speakers (or Resize) and keeps the mouse over the
// viewer therefore sees nothing happen until something unrelated happens to
// repaint the root (observed as a ~90 s stall in the M8 windowed acceptance
// pass, `docs/gui-manual/M8.md` §8.1). The fix (`views::viewer::
// latch_root_harvested_intent`) latches the flag *and* requests a repaint of
// `ViewportId::ROOT` at the same click site.
//
// The repaint-targeting half is pinned by `views::viewer::tests::
// latch_root_harvested_intent_requests_a_root_repaint` instead of here:
// `egui_kittest::Harness::run()` loops steps *until the root settles* (its
// own `_try_run`, which keeps calling `step()` while
// `root_viewport_output().repaint_delay == Duration::ZERO`), so by the time
// any `harness.run()` call returns, `has_requested_repaint_for(ROOT)` is
// always `false` again — through a `Harness` this fix is unobservable no
// matter which side of the bug is on screen (confirmed empirically: this
// assertion failed identically before *and* after the fix landed). These two
// tests instead pin the half a `Harness` *can* observe: that a real click
// still latches the flag itself, unchanged by refactoring the click site to
// call the new helper.
#[test]
fn resize_click_latches_the_intent_flag() {
    let (fixture, _dir) = fixture("/tmp/a.wav", &[seg(0, 1000, "hello", "")]);
    let mut harness = build_harness(fixture);
    harness.run();
    assert!(!harness.state().vm.resize_requested);

    harness.get_by_label("Resize").click();
    harness.run();

    assert!(
        harness.state().vm.resize_requested,
        "clicking Resize must still latch resize_requested"
    );
}

#[test]
fn identify_speakers_click_latches_the_intent_flag() {
    let (fixture, _dir) = fixture("/tmp/a.wav", &[seg(0, 1000, "hello", "")]);
    let mut harness = build_harness(fixture);
    harness.run();
    assert!(!harness.state().vm.identify_speakers_requested);

    harness.get_by_label("Identify Speakers").click();
    harness.run();

    assert!(
        harness.state().vm.identify_speakers_requested,
        "clicking Identify Speakers must still latch identify_speakers_requested"
    );
}
