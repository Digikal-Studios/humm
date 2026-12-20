//! View rendering functions. Each submodule renders one region/window; none
//! own state beyond what's passed in (`ARCHITECTURE.md` §7 — view-models and
//! services hold state, views are pure render functions of it).

/// Wakes the ROOT viewport so `app.rs`'s harvest loop — which runs only in
/// the root's own update pass — actually gets to run.
///
/// **This is the crate-wide invariant for every child-viewport → root
/// intent**: the viewer, resizer, and Speaker-ID windows are all *deferred*
/// child viewports (`ctx.show_viewport_deferred`); a click landing directly
/// on one repaints only that child, never the root, so an intent flag/value
/// set on a VM without also calling this could sit unconsumed until
/// something unrelated happened to repaint the root — observed as a ~90 s
/// stall in the M8 windowed acceptance pass (Task 17 defect 2,
/// `docs/gui-manual/M8.md` §8.1). This is the inverse of
/// `app.rs::HummApp::repaint_other_open_viewports` (Task 11's fix,
/// root → children): here it's child → root.
///
/// Every call site that sets a root-harvested intent must call this (or
/// [`latch_root_harvested_intent`], its bool-flag convenience wrapper)
/// before returning from the click handler: `views::viewer`'s Resize/
/// Identify Speakers buttons, `views::speaker_id`'s Save button, and
/// `views::resizer`'s Extend/Resize/Merge buttons (the latter three via this
/// function directly, since `ResizerVm::pending_action` is an
/// `Option<ResizerAction>`, not a bool flag [`latch_root_harvested_intent`]
/// could take).
fn wake_root_for_harvest(ctx: &egui::Context) {
    ctx.request_repaint_of(egui::ViewportId::ROOT);
}

/// Latches a one-shot "the root viewport must harvest this" bool intent flag
/// (e.g. `ViewerVm::resize_requested`/`identify_speakers_requested`,
/// `SpeakerIdVm::save_requested`) and wakes the root via
/// [`wake_root_for_harvest`] — see that function's doc for why both steps
/// are required. A thin convenience wrapper for the common bool-flag case;
/// a call site whose intent isn't a plain bool (`views::resizer`'s
/// `Option<ResizerAction>`) calls [`wake_root_for_harvest`] directly instead,
/// right after setting its own value, so the wake-root logic itself still
/// has exactly one implementation.
fn latch_root_harvested_intent(flag: &mut bool, ctx: &egui::Context) {
    *flag = true;
    wake_root_for_harvest(ctx);
}

/// Restores the egui 0.35 table look after the 0.38 `TableStyle` change.
///
/// 0.35 laid cell text in the full cell. Columns were separated by
/// `item_spacing.x` (8) and rows by `item_spacing.y` (3). There was no cell
/// padding, and `Column::initial` / `Column::exact` widths were those full
/// cell widths.
///
/// 0.38 treats column widths and row heights as inner sizes and adds
/// `cell_margin` around them. A non-zero margin insets the text and makes
/// each column wider than the same width did on 0.35. This clears the
/// margin, keeps the 0.35 `item_spacing`, and uses invisible strokes whose
/// widths recreate the old 8×3 gaps. `Stroke::is_empty` is true for a fully
/// transparent color, and row layout skips empty strokes, so the row and
/// header gaps use alpha 1 rather than `TRANSPARENT`.
pub(crate) fn restore_pre_038_table_look(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 3.0);
        let table = &mut style.visuals.table;
        table.outer_stroke = egui::Stroke::NONE;
        table.corner_radius = egui::CornerRadius::ZERO;
        // Alpha 1 is not `Color32::TRANSPARENT`, so the stroke is not empty
        // and still occupies the old row gap. The line itself is invisible.
        let row_gap = egui::Stroke::new(3.0, egui::Color32::from_black_alpha(1));
        table.header_stroke = row_gap;
        table.row_stroke = row_gap;
        // Column gaps use stroke width even when the stroke is empty, so a
        // transparent 8 px stroke restores the old column spacing with no line.
        let column_gap = egui::Stroke::new(8.0, egui::Color32::TRANSPARENT);
        table.column_stroke = column_gap;
        table.resize_stroke = Some(column_gap);
        table.cell_margin = egui::Margin::ZERO;
    });
}

/// Table builder flags that keep 0.35 cell geometry: no padding, and edge
/// cells flush with the content around the table.
pub(crate) fn pre_038_table(
    builder: egui_extras::TableBuilder<'_>,
) -> egui_extras::TableBuilder<'_> {
    builder
        .cell_margin(egui::Margin::ZERO)
        .edge_margin(egui::Vec2b::FALSE)
}

#[cfg(test)]
mod tests {
    use super::latch_root_harvested_intent;

    /// Task 17 defect 2 (`docs/gui-manual/M8.md` §8.1): a click that only
    /// latched `resize_requested`/`identify_speakers_requested` (a bare
    /// `vm.resize_requested = true`) left the intent stranded — `app.rs`'s
    /// harvest for both flags runs in the ROOT viewport's own update pass,
    /// but the viewer is a deferred child viewport whose own repaints never
    /// drive the root. This pins the fix directly against the helper, the
    /// same "call the pure function against a raw `egui::Context`, no `Ui`/
    /// click machinery at all" shape `speaker_id.rs`'s
    /// `set_stage_requests_repaint_of_the_given_viewport_specifically` uses
    /// (and for the identical reason: an `egui_kittest` `Harness::run()`
    /// loops steps *until the root settles*, per its own `_try_run`, so it
    /// always observes `has_requested_repaint_for(ROOT) == false` by the
    /// time it returns — through a `Harness` this fix would be
    /// unobservable no matter which side of the bug is on screen).
    ///
    /// `egui::Context::default()` seeds `ViewportId::ROOT` as already
    /// wanting its first frame (the same quirk the `speaker_id.rs` test's
    /// own comment documents for that non-root case), and empirically takes
    /// *two* settled `run_ui` passes — not one — to actually clear (checked
    /// against a standalone `egui`-only probe: pass 1 still reads `true`,
    /// pass 2 reads `false`) before the "false, then true only after the
    /// call" witness below means anything.
    #[test]
    fn latch_root_harvested_intent_requests_a_root_repaint() {
        let ctx = egui::Context::default();
        // egui 0.38 can keep requesting the first frames while fonts settle.
        // Drain until the root is idle so the latch below is the only cause.
        for _ in 0..8 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |_ui| {});
            output.textures_delta.clear();
            if !ctx.has_requested_repaint_for(&egui::ViewportId::ROOT) {
                break;
            }
        }
        assert!(
            !ctx.has_requested_repaint_for(&egui::ViewportId::ROOT),
            "a settled context must not already be wanting a root repaint"
        );

        let mut flag = false;
        latch_root_harvested_intent(&mut flag, &ctx);

        assert!(flag, "the intent flag itself must still be latched");
        assert!(
            ctx.has_requested_repaint_for(&egui::ViewportId::ROOT),
            "latching the intent must also request a repaint of the ROOT \
             viewport, so app.rs's harvest (which runs only in the root's \
             own update pass) actually gets to run"
        );
    }
}

pub mod about;
pub mod audio_meter;
pub mod export_menu;
pub mod main_window;
pub mod options_sheet;
pub mod playback_controls;
pub mod preferences;
pub mod prefs_feedback;
pub mod prefs_folder_watch;
pub mod prefs_general;
pub mod prefs_postproc;
pub mod prefs_shortcuts;
pub mod presentation;
pub mod recording;
pub mod recording_advanced;
pub mod rename_notes;
pub mod resizer;
pub mod secret_field;
pub mod speaker_id;
pub mod task_table;
pub mod toasts;
pub mod update_notice;
pub mod url_dialog;
pub mod viewer;
pub mod viewer_search;
pub mod viewer_table;
