//! View rendering functions. Each submodule renders one region/window; none
//! own state beyond what's passed in (`ARCHITECTURE.md` §7 — view-models and
//! services hold state, views are pure render functions of it).

/// Wakes the ROOT viewport so `app.rs`'s harvest loop — which runs only in
/// the root's own update pass — actually gets to run.
///
/// **This is the crate-wide invariant for every child-viewport → root
/// intent**: the viewer, resizer, Speaker-ID, and recording windows are all
/// *deferred* child viewports (`ctx.show_viewport_deferred`); a click
/// landing directly on one repaints only that child, never the root, so an
/// intent flag/value set on a VM without also calling this could sit
/// unconsumed until something unrelated happened to repaint the root —
/// observed as a ~90 s stall in the M8 windowed acceptance pass (Task 17
/// defect 2, `docs/gui-manual/M8.md` §8.1). This is the inverse of
/// `app.rs::HummApp::repaint_other_open_viewports` (Task 11's fix,
/// root → children): here it's child → root.
///
/// Every call site that sets a root-harvested intent must call this (or
/// [`latch_root_harvested_intent`], its bool-flag convenience wrapper)
/// before returning from the click handler: `views::viewer`'s Resize/
/// Identify Speakers buttons, `views::speaker_id`'s Save button,
/// `views::recording`'s Record/Stop button, and `views::resizer`'s
/// Extend/Resize/Merge buttons (the latter via this function directly,
/// since `ResizerVm::pending_action` is an `Option<ResizerAction>`, not a
/// bool flag [`latch_root_harvested_intent`] could take).
pub(crate) fn wake_root_for_harvest(ctx: &egui::Context) {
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
/// margin, keeps the 0.35 `item_spacing`, and uses transparent strokes whose
/// widths recreate the old 8×3 gaps. The strokes stay transparent so 0.38
/// does not paint row or header lines that 0.35 never drew. Gap width is
/// still reserved when the stroke is empty.
pub(crate) fn restore_pre_038_table_look(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 3.0);
        let table = &mut style.visuals.table;
        table.outer_stroke = egui::Stroke::NONE;
        table.corner_radius = egui::CornerRadius::ZERO;
        let row_gap = egui::Stroke::new(3.0, egui::Color32::TRANSPARENT);
        table.header_stroke = row_gap;
        table.row_stroke = row_gap;
        // Column gaps use stroke width even when the stroke is empty, so a
        // transparent 8 px stroke restores the old column spacing. The idle
        // 1 px resize lines are painted separately: a visible resize stroke
        // would be as wide as the gap.
        let column_gap = egui::Stroke::new(8.0, egui::Color32::TRANSPARENT);
        table.column_stroke = column_gap;
        table.resize_stroke = Some(column_gap);
        table.cell_margin = egui::Margin::ZERO;
    });
}

/// Extends stripe, hover, and selection fills into the 0.35 row gaps.
///
/// 0.35 painted those fills on `max_rect.expand2(0.5 * item_spacing)`, so
/// neighboring fills met across the 3×8 gaps. 0.38 table spacing is zero, so
/// the cell fill stops at the outer rect and the row gaps stay unfilled.
/// Paint only the gap bands, after the cell contents, so the text stays
/// uncovered. Use the table body painter, not a cell painter: a clipped
/// 0.38 cell shrinks its clip rect to the cell outer rect, which cuts off
/// the 1.5 px bands. Place the bands from the current cell layout rect.
/// egui 0.38 `Response::rect` prefers the previous pass, so a scrolling
/// table would otherwise paint the bands on last frame's row.
pub(crate) fn paint_pre_038_row_gap_fills_on(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    row_rect: egui::Rect,
    striped: bool,
    hovered: bool,
    selected: bool,
) {
    let fill = if selected {
        Some(visuals.table_selected_row_fill())
    } else if hovered {
        Some(visuals.table_hovered_row_fill())
    } else if striped {
        Some(visuals.table_stripe_fill())
    } else {
        None
    };
    let Some(fill) = fill else {
        return;
    };
    // Half of the 0.35 item spacing: 4 px sideways, 1.5 px vertically.
    let expanded = row_rect.expand2(egui::vec2(4.0, 1.5));
    let top = egui::Rect::from_min_max(
        egui::pos2(expanded.left(), expanded.top()),
        egui::pos2(expanded.right(), row_rect.top()),
    );
    let bottom = egui::Rect::from_min_max(
        egui::pos2(expanded.left(), row_rect.bottom()),
        egui::pos2(expanded.right(), expanded.bottom()),
    );
    painter.rect_filled(top, egui::CornerRadius::ZERO, fill);
    painter.rect_filled(bottom, egui::CornerRadius::ZERO, fill);
}

/// Paints the idle 1 px column lines egui_extras 0.35 drew on a resizable table.
///
/// 0.38 ties the resize-line width to the column gap, and it skips a fully
/// transparent stroke. The gap stays 8 px; these lines sit in the middle of
/// each gap, including after the last column, matching 0.35.
///
/// 0.35 moved the line to the pointer in the same frame as the drag and kept
/// the active stroke for the whole drag. 0.38 stores the new width at the end
/// of the frame, so the laid-out header edge lags. Follow the pointer while
/// that column's resize handle is dragged, then stop at `min_xs` so a drag
/// past the column minimum stays on the clamped edge.
pub(crate) fn paint_pre_038_resize_lines(
    ui: &egui::Ui,
    xs: &[f32],
    min_xs: &[f32],
    y: egui::Rangef,
    table_id_salt: &str,
    last_dragged: bool,
) {
    let visuals = ui.visuals();
    let grab = ui.style().interaction.resize_grab_radius_side;
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let dragging_something = ui.input(|i| i.pointer.any_down() || i.pointer.any_pressed());
    let state_id = ui.scope_id().with(egui::IdSalt::new(table_id_salt));
    for (i, &laid_out_x) in xs.iter().enumerate() {
        let resize_id = state_id.with("resize_column").with(i);
        let dragged = (last_dragged && i + 1 == xs.len())
            || ui
                .ctx()
                .read_response(resize_id)
                .is_some_and(|response| response.dragged());
        let mut x = laid_out_x;
        if dragged && let Some(pointer) = ui.ctx().pointer_latest_pos() {
            x = pointer.x;
            if let Some(&min_x) = min_xs.get(i) {
                x = x.max(min_x);
            }
        }
        let hovered =
            pointer.is_some_and(|pos| (pos.x - laid_out_x).abs() <= grab && y.contains(pos.y));
        let stroke = if dragged {
            visuals.widgets.active.bg_stroke
        } else if hovered && !dragging_something {
            visuals.widgets.hovered.bg_stroke
        } else {
            visuals.widgets.noninteractive.bg_stroke
        };
        ui.painter()
            .vline(x, y, egui::Stroke::new(1.0, stroke.color));
    }
}

/// Width of the current last task-table column, if a drag has set one.
///
/// The last column is not handed to egui_extras as resizable, so its 0.38
/// handle at the cell edge is not registered. The width lives here and is
/// fed back as `Column::initial` on the next frame.
pub(crate) fn pre_038_last_column_width(ui: &egui::Ui, column_id: &str) -> Option<f32> {
    let id = ui.scope_id().with("humm-last-column-width");
    ui.data_mut(|data| data.get_persisted::<LastColumnWidth>(id))
        .filter(|stored| stored.column_id == column_id)
        .map(|stored| stored.width)
}

/// Column widths `main` stored in `gui.ron` for this table.
///
/// egui keys persisted values by `TypeId`, and egui_extras 0.38.1's private
/// `TableState` does not share a `TypeId` with 0.35.0. The 0.35 entry is
/// still in the file, so read `column_widths` from the entry whose recovered
/// `Id` matches this table.
pub(crate) fn pre_038_saved_table_widths(
    ui: &egui::Ui,
    table_id_salt: &str,
    column_ids: &[&str],
) -> Option<Vec<f32>> {
    let cache_id = ui
        .scope_id()
        .with("humm-saved-table-widths")
        .with(table_id_salt);
    if let Some(cached) = ui.data(|data| data.get_temp::<SavedTableWidths>(cache_id)) {
        return cached.widths_for(column_ids);
    }
    let state_id = ui.scope_id().with(egui::IdSalt::new(table_id_salt));
    let widths = std::fs::read_to_string(humm_core::paths::config_dir().join("gui.ron"))
        .ok()
        .and_then(|text| saved_table_widths_from_gui_ron(&text, state_id));
    let cached = SavedTableWidths {
        column_ids: column_ids.iter().map(|id| (*id).to_owned()).collect(),
        widths: widths.clone(),
    };
    ui.data_mut(|data| data.insert_temp(cache_id, cached));
    widths.filter(|widths| widths.len() == column_ids.len())
}

/// Drops the cached `gui.ron` widths so a column reset stays on the defaults.
pub(crate) fn clear_pre_038_saved_table_widths(ui: &egui::Ui, table_id_salt: &str) {
    let cache_id = ui
        .scope_id()
        .with("humm-saved-table-widths")
        .with(table_id_salt);
    ui.data_mut(|data| {
        data.insert_temp(
            cache_id,
            SavedTableWidths {
                column_ids: Vec::new(),
                widths: None,
            },
        );
    });
}

/// Records the last-column width already restored from `gui.ron`.
///
/// On the first frame after launch, egui_extras still shows the persisted
/// `TableState` width. The next frame resets a non-resizable column to
/// `Column::initial`, so that restored width has to be stored before then.
pub(crate) fn seed_pre_038_last_column_width(ui: &egui::Ui, column_id: &str, width: f32) {
    if width <= 0.0 || pre_038_last_column_width(ui, column_id).is_some() {
        return;
    }
    // A width stored for another column stays until that column is last again.
    let id = ui.scope_id().with("humm-last-column-width");
    if ui
        .data_mut(|data| data.get_persisted::<LastColumnWidth>(id))
        .is_some()
    {
        return;
    }
    ui.data_mut(|data| {
        data.insert_persisted(
            id,
            LastColumnWidth {
                column_id: column_id.to_owned(),
                width,
            },
        );
    });
}

/// Stores the last-column width. Used by drag and by double-click auto-size.
pub(crate) fn store_pre_038_last_column_width(ui: &egui::Ui, column_id: &str, width: f32) {
    let id = ui.scope_id().with("humm-last-column-width");
    ui.data_mut(|data| {
        data.insert_persisted(
            id,
            LastColumnWidth {
                column_id: column_id.to_owned(),
                width,
            },
        );
    });
}

/// Clears the stored last-column width. Called with the table width reset.
pub(crate) fn clear_pre_038_last_column_width(ui: &egui::Ui) {
    let id = ui.scope_id().with("humm-last-column-width");
    ui.data_mut(|data| data.remove::<LastColumnWidth>(id));
}

/// Grabs the last task-table column on the painted 0.35 line.
///
/// egui_extras 0.38 puts that handle on the last cell's right edge. 0.35
/// grabbed `last.right() + 4` within the default 3 px radius. This overlay
/// uses that zone and stores the clamped width for the next frame.
pub(crate) fn grab_pre_038_last_column(
    ui: &mut egui::Ui,
    line_x: Option<f32>,
    column_width: f32,
    column_id: &str,
    auto_width: f32,
    y: egui::Rangef,
) -> bool {
    let Some(line_x) = line_x else {
        return false;
    };
    let grab = ui.style().interaction.resize_grab_radius_side;
    let rect = egui::Rect::from_x_y_ranges((line_x - grab)..=(line_x + grab), y);
    let id = ui.scope_id().with("humm-last-column-resize");
    let response = ui.interact(rect, id, egui::Sense::click_and_drag());
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
    }
    if response.double_clicked() {
        // 0.35 reads this double-click at the start of the next frame and
        // lays that frame out at the content width. Store the width measured
        // on this frame so the next frame's Column::initial is already that
        // width when it is painted.
        store_pre_038_last_column_width(ui, column_id, auto_width.max(40.0));
        ui.ctx().request_repaint();
    }
    if response.dragged()
        && let Some(pointer) = ui.ctx().pointer_latest_pos()
    {
        let width = (column_width + pointer.x - line_x).max(40.0);
        store_pre_038_last_column_width(ui, column_id, width);
        ui.ctx().request_repaint();
    }
    response.dragged()
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct LastColumnWidth {
    column_id: String,
    width: f32,
}

#[derive(Clone)]
struct SavedTableWidths {
    column_ids: Vec<String>,
    widths: Option<Vec<f32>>,
}

impl SavedTableWidths {
    fn widths_for(&self, column_ids: &[&str]) -> Option<Vec<f32>> {
        let widths = self.widths.as_ref()?;
        if self.column_ids.len() != column_ids.len() || widths.len() != column_ids.len() {
            return None;
        }
        if self
            .column_ids
            .iter()
            .zip(column_ids)
            .any(|(saved, current)| saved != current)
        {
            return None;
        }
        Some(widths.clone())
    }
}

#[derive(serde::Deserialize)]
struct GuiRonMemory {
    data: PersistedEntries,
}

#[derive(serde::Deserialize)]
struct PersistedEntries(Vec<(u64, PersistedEntry)>);

#[derive(serde::Deserialize)]
struct PersistedEntry {
    type_id: PersistedTypeId,
    ron: String,
    #[serde(default)]
    generation: usize,
}

#[derive(serde::Deserialize)]
struct PersistedTypeId(u64);

#[derive(serde::Deserialize)]
struct SavedTableState {
    column_widths: Vec<f32>,
}

fn saved_table_widths_from_gui_ron(text: &str, state_id: egui::Id) -> Option<Vec<f32>> {
    let stored: std::collections::HashMap<String, String> = ron::from_str(text).ok()?;
    let memory: GuiRonMemory = ron::from_str(stored.get("egui")?).ok()?;
    let mut best: Option<(usize, Vec<f32>)> = None;
    for (raw, entry) in memory.data.0 {
        if raw ^ entry.type_id.0 != state_id.value() {
            continue;
        }
        let Ok(state) = ron::from_str::<SavedTableState>(&entry.ron) else {
            continue;
        };
        if state.column_widths.is_empty() {
            continue;
        }
        // A TableState the running app rewrote is saved at generation 1.
        // An unread older entry keeps a generation that grows on every load,
        // so the lower generation is the width this build last stored.
        if best
            .as_ref()
            .is_none_or(|(generation, _)| entry.generation <= *generation)
        {
            best = Some((entry.generation, state.column_widths));
        }
    }
    best.map(|(_, widths)| widths)
}

/// The body row egui_extras will hover-fill this frame.
///
/// 0.38 paints the cell hover fill from `hovered_row_index` captured on the
/// previous frame. `Table::body` removes that temp value before the row
/// callback runs, so read it before `TableBuilder::body`. `Response::hovered`
/// is a different test: it hit-tests this frame against last frame's widget
/// rect, which is one frame ahead of the cell fill.
pub(crate) fn pre_038_hovered_row(ui: &egui::Ui, table_id_salt: &str) -> Option<usize> {
    let state_id = ui.scope_id().with(egui::IdSalt::new(table_id_salt));
    ui.data(|data| data.get_temp(state_id.with("__table_hovered_row")))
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

    #[test]
    fn gui_ron_table_state_widths_survive_a_typeid_change() {
        let state_id = egui::Id::NULL.with("humm-task-table-probe");
        let type_id = 3934118549787714914_u64;
        let raw = state_id.value() ^ type_id;
        let memory = format!(
            "(data:([({raw},(type_id:({type_id}),ron:\"(column_widths:[400.0,180.0,222.0])\",generation:1))]))"
        );
        let gui_ron = format!("{{ \"egui\": {memory:?} }}");
        assert_eq!(
            super::saved_table_widths_from_gui_ron(&gui_ron, state_id),
            Some(vec![400.0, 180.0, 222.0])
        );
        assert_eq!(
            super::saved_table_widths_from_gui_ron(&gui_ron, egui::Id::NULL.with("other-table")),
            None
        );
    }

    #[test]
    fn gui_ron_prefers_the_table_state_this_build_rewrote() {
        let state_id = egui::Id::NULL.with("humm-task-table-probe");
        let old_type = 3934118549787714914_u64;
        let new_type = 676323668535541952_u64;
        let old_raw = state_id.value() ^ old_type;
        let new_raw = state_id.value() ^ new_type;
        let memory = format!(
            "(data:([({old_raw},(type_id:({old_type}),ron:\"(column_widths:[400.0,180.0,222.0])\",generation:4)),({new_raw},(type_id:({new_type}),ron:\"(column_widths:[400.0,180.0,333.0])\",generation:1))]))"
        );
        let gui_ron = format!("{{ \"egui\": {memory:?} }}");
        assert_eq!(
            super::saved_table_widths_from_gui_ron(&gui_ron, state_id),
            Some(vec![400.0, 180.0, 333.0])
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
