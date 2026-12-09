//! A quiet archive timeline with live operation progress and restore-to-copy actions.

use std::rc::Rc;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

use gpui::{AnyElement, App, Div, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px};
use mandara_core::ToGpui as _;
use mandara_i18n::{t, tf};
use mandara_plugins::PanelCx;
use mandara_services::backups::Operation;
use mandara_theme::{Color, MandaraPalette};

use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::tabular_nums;
use crate::icons::icon;
use crate::kit::{text, tokens};

use super::super::panel_fx::{CHIP_H_PX, SMALL_ICON_PX, meter, percent_text, pill_button, readable, redraw_in, rim};
use super::{Shared, jobs, Page};

// ── Layout ───────────────────────────────────────────────────────────────
//
// Material 3 Expressive: tonal cards with generous radii, grouped rows
// without dividers, one strong tone (the header's glyph seat) and one hero
// card for the archive's health.

/// Outer cards: their Material Expressive radius and padding.
const CARD_RADIUS: f32 = 20.0;
/// Nested blocks (paths, a marker seat): their radius.
const INNER_RADIUS: f32 = 12.0;
const CARD_PAD: f32 = tokens::LG;
/// The gap between a card's blocks.
const CARD_GAP: f32 = tokens::SM;
/// A grouped card's padding, the gap between its rows and inside one.
const GROUP_PAD: f32 = tokens::MD;
const GROUP_GAP: f32 = tokens::SM;
const ROW_GAP: f32 = tokens::XS;
/// The header's height, its glyph seat and the floor of a seated row.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const ROW_MIN_H: f32 = 44.0;
/// Glyph seats: the hero's, a timeline marker's, a notice's, the empty
/// state's, and the glyph as a share of the seat's side.
const HERO_SEAT: f32 = 36.0;
const MARKER_SEAT: f32 = 32.0;
const NOTE_SEAT: f32 = 28.0;
const EMPTY_SEAT: f32 = 48.0;
const SEAT_GLYPH_SHARE: f32 = 0.5;
/// The hero's largest line and the progress bar's height.
const HERO_PX: f32 = text::HEADLINE;
const PROGRESS_H: f32 = 6.0;
/// A tonal chip's fill over its tone (`(dark, light)`), and a stat tile's
/// smallest width.
const CHIP_FILL: (f32, f32) = (0.16, 0.12);
const STAT_MIN_W: f32 = 76.0;
/// The dot between two meta values, and a quiet icon's opacity.
const DOT_PX: f32 = 3.0;
const QUIET_ALPHA: f32 = 0.5;

// ── Shared pieces ────────────────────────────────────────────────────────

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in
/// `ink` at half its side.
pub(super) fn seat(glyph: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div().size(px(side)).flex_none()
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .bg(fill.hsla())
        .flex().items_center().justify_center()
        .child(icon(glyph, side * SEAT_GLYPH_SHARE, ink))
}

/// A flat tonal card in the shared surface designs: corners, style and rim,
/// without the glass sheen.
pub(super) fn tonal_card(fill: Color, p: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(p), p)
}

/// A status pill: glyph and word over a tint of `ink`, never colour alone.
pub(super) fn chip(glyph: &'static str, label: impl Into<SharedString>, ink: Color, p: &MandaraPalette) -> Div {
    div().h(px(CHIP_H_PX)).px(px(tokens::SM)).rounded_full().flex_none()
        .bg(ink.with_alpha(super::super::panel_fx::alpha(CHIP_FILL, p)).hsla())
        .row().items_center().gap(px(tokens::XS))
        .child(icon(glyph, SMALL_ICON_PX, ink))
        .child(div().text_size(px(text::LABEL)).font_weight(FontWeight::MEDIUM).text_color(ink.hsla()).child(label.into()))
}

/// A stat tile: a value in tabular numerals over its label.
fn stat(value: SharedString, label: &'static str, p: &MandaraPalette) -> Div {
    div().flex_none().min_w(px(STAT_MIN_W)).flex().flex_col().gap(px(tokens::XS))
        .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).font_features(tabular_nums()).text_color(p.on_surface.hsla()).child(value))
        .child(div().text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(label))
}

/// The small dot between two meta values.
fn dot(p: &MandaraPalette) -> Div {
    div().size(px(DOT_PX)).flex_none().rounded_full().bg(p.on_surface_variant.with_alpha(QUIET_ALPHA).hsla())
}

/// A tonal pill action with keyboard activation, in `ink`.
pub(super) fn pill(id: impl Into<SharedString>, glyph: &'static str, label: impl Into<SharedString>, ink: Color, p: &MandaraPalette, action: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    let action: super::super::panel_fx::controls::Action = Rc::new(action);
    let click = action.clone();
    super::super::panel_fx::controls::keyboard(pill_button(id.into(), Some(glyph), label, ink, p, move |window, cx| click(window, cx)), p, action).into_any_element()
}

/// A seated row that is itself the action: the same id and click as the
/// pill it replaces, but the whole row is pressable and keyboard-reachable.
pub(super) fn row_action(id: impl Into<SharedString>, p: &MandaraPalette, body: Div, action: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    let action: super::super::panel_fx::controls::Action = Rc::new(action);
    let click = action.clone();
    let hover = p.surface_container_high;
    let row = body.id(id.into()).cursor_pointer()
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .hover(move |style| style.bg(hover.hsla()))
        .on_click(move |_, window, cx| click(window, cx));
    super::super::panel_fx::controls::keyboard(row, p, action).into_any_element()
}

/// A notice card: a glyph seat, then the message in `ink`.
pub(super) fn notice(glyph: &'static str, ink: Color, message: impl Into<SharedString>, p: &MandaraPalette) -> Div {
    let message: SharedString = message.into();
    tonal_card(p.surface_container_low, p).p(px(tokens::MD)).row().items_start().gap(px(tokens::SM))
        .child(seat(glyph, NOTE_SEAT, p.surface_container_high, ink))
        .child(div().flex_1().min_w(px(0.0)).pt(px(tokens::XS)).text_size(px(text::BODY_S)).text_color(ink.hsla()).child(crate::bidi::paragraph(message.to_string())))
}

// ── Archive view ────────────────────────────────────────────────────────

/// The header: a glyph seat in the panel's one strong tone, the title and
/// the supporting line, then the settings action.
fn panel_header(trailing: Option<AnyElement>, p: &MandaraPalette) -> Div {
    div().h(px(HEADER_H)).row().items_center().gap(px(tokens::MD))
        .child(seat("box", HEADER_SEAT, p.primary_container, readable(p.primary, p)))
        .child(div().flex_1().min_w(px(0.0)).flex().flex_col()
            .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(p.on_surface.hsla()).child(t("Backups")))
            .child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).truncate().child(t("Keep a way back"))))
        .children(trailing)
}

/// One archive snapshot: its marker, time, state, meta, source folders and
/// the restore action.
fn snapshot(row: &super::timeline::Row, busy: bool, model: &Shared, p: &MandaraPalette) -> AnyElement {
    let identity = row.identity.clone();
    let model = model.clone();
    let mut meta = div().row().items_center().gap(px(tokens::SM))
        .child(div().font_features(tabular_nums()).text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(row.files.clone()));
    if let Some(age) = &row.age {
        meta = meta.child(dot(p)).child(div().font_features(tabular_nums()).text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(age.clone()));
    }
    let size: SharedString = if row.bytes.is_some() { ltr_isolate(row.size.as_ref()).into() } else { row.size.clone() };
    let entry = div().w_full().row().items_start().gap(px(tokens::MD))
        .child(seat("check", MARKER_SEAT, p.surface_container_high, p.success_emerald))
        .child(div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(ROW_GAP))
            .child(div().row().items_center().gap(px(tokens::SM))
                .child(div().flex_1().min_w(px(0.0)).font_features(tabular_nums()).font_weight(FontWeight::SEMIBOLD).truncate().child(row.time.clone()))
                .child(chip("check", t("Archived"), p.success_emerald, p)))
            .child(meta)
            .child(div().text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).truncate().child(row.detail.clone()))
            .when(!row.paths.is_empty() || row.more.is_some(), |el| el.child(
                div().rounded(px(crate::style::radius(INNER_RADIUS))).bg(p.surface_container.hsla()).p(px(tokens::SM)).flex().flex_col().gap(px(ROW_GAP))
                    .children(row.paths.iter().map(|path| div().truncate().text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(path.clone())))
                    .children(row.more.clone().map(|more| div().text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(more))))))
        .child(div().flex_none().flex().flex_col().cross_end().gap(px(ROW_GAP))
            .child(div().font_features(tabular_nums()).text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).child(size))
            .when(!busy, |el| el.child(pill(row.restore_id.clone(), "clock", t("Restore a copy…"), p.primary, p, move |_, cx| {
                let identity = identity.clone();
                let model = model.clone();
                let settings = super::preferences(cx).0.clone();
                cx.spawn(async move |cx| {
                    let selected = mandara_services::runtime::unblock(|| mandara_services::file_chooser::pick_folder(t("Choose where to restore a copy"), None)).await;
                    cx.update(|cx| {
                        match selected {
                            Ok(Some(parent)) => { if let Err(error) = jobs::start_scoped(&model, &settings, Operation::Restore { snapshot: identity, parent }, cx) { model.borrow_mut().error = Some(error); } }
                            Ok(None) => {}
                            Err(error) => model.borrow_mut().error = Some(error),
                        }
                        model.borrow().views.notify(cx);
                    });
                }).detach();
            }))));
    entry.into_any_element()
}

/// The archive when it has no history to show: what it is, and the one
/// action that can start it.
fn empty_archive(archive_ready: bool, busy: bool, loading: bool, unloaded: bool, model: &Shared, p: &MandaraPalette) -> AnyElement {
    let shared = model.clone();
    tonal_card(p.surface_container_low, p).p(px(CARD_PAD)).flex().flex_col().items_center().gap(px(CARD_GAP))
        .child(seat("box", EMPTY_SEAT, p.surface_container_high, readable(p.primary, p)))
        .child(div().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).child(t("Your backups will appear here")))
        .child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).text_center().child(crate::bidi::paragraph(if loading {
            t("Loading backup history…").to_string()
        } else {
            t("Encrypted backups can live on another disk. Local snapshots stay on this filesystem.").to_string()
        })))
        .children((archive_ready && !busy && !loading && unloaded).then(|| pill("backups-init", "lock", t("Initialize repository"), p.primary, p, move |_, cx| {
            if let Err(error) = jobs::start(&shared, Operation::Initialize, cx) { shared.borrow_mut().error = Some(error); shared.borrow().views.notify(cx); }
        })))
        .into_any_element()
}

pub(super) fn render(model: &Shared, context: &PanelCx, p: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
    if context.progress() <= 0.0 { return div().into_any_element(); }
    model.borrow().visibility.track(context);
    let preferences = super::preferences(cx);
    let language = mandara_i18n::language();
    if model.borrow().page == Page::Archive && model.borrow().active.is_none() && model.borrow().history_settings.as_ref().is_none_or(|(settings, lang, format)| settings != &preferences.0 || *lang != language || *format != preferences.1.format) {
        let mut state = model.borrow_mut();
        state.read_cancel.store(true, Ordering::Release);
        state.history_settings = Some((preferences.0.clone(), language, preferences.1.format));
        state.history_page = 0;
        state.history.borrow_mut().clear();
        state.opened = false;
        state.retain_summary_for(&preferences.0);
    }
    model.borrow().views.track(window);
    model.borrow().history.borrow().views.track(window);
    if context.progress() > 0.0 && !model.borrow().opened {
        model.borrow_mut().opened = true;
        model.borrow_mut().read_cancel = Arc::new(AtomicBool::new(false));
        jobs::refresh(model, true, cx);
        let shared = model.clone();
        let watch = model.borrow().close_watch.clone();
        model.borrow().visibility.on_last_close(&watch, cx, move |_| {
            let mut model = shared.borrow_mut();
            model.opened = false;
            model.read_cancel.store(true, Ordering::Release);
            model.history.borrow_mut().clear();
            model.storage.clear();
            model.cleanup.clear();
            model.visibility.clear();
        });
    }
    let state = model.borrow();
    let history = state.history.borrow();
    let busy = state.active.is_some();
    let mut body = div().size_full().p(px(tokens::LG)).flex().flex_col().gap(px(tokens::MD))
        .child(panel_header(Some(pill("backups-settings", "sliders", t("Settings"), p.on_surface_variant, p, |_, cx| {
            crate::state::open_studio_at(Some("plugins/backups/settings".into()), cx)
        })), p));
    let selected_page = state.page;
    let navigation = super::super::extras::segmented("backup-tabs", [
        (Page::Archive, t("Backups"), "lock"),
        (Page::Snapshots, t("Snapshots"), "clock"),
        (Page::Cleanup, t("Cleanup"), "disk"),
    ].into_iter().map(|(page, label, glyph)| {
        let shared = model.clone();
        super::super::extras::Segment { label: label.into(), icon: Some(glyph), active: selected_page == page || page == Page::Cleanup && selected_page == Page::Maintenance,
            on_click: Rc::new(move |_, cx| { shared.borrow_mut().select_page(page); if page == Page::Archive { jobs::refresh(&shared, true, cx); } shared.borrow().views.notify(cx); }) }
    }).collect(), p);
    body = body.child(navigation);
    if selected_page != Page::Archive {
        if let Some(error) = &state.error { body = body.child(notice("alert", p.warning_amber, error.clone(), p)); }
        if busy {
            body = body.child(div().rounded(px(crate::style::radius(INNER_RADIUS))).bg(p.surface_container_low.hsla()).p(px(tokens::MD)).row().items_center().gap(px(tokens::SM))
                .child(seat("timer", NOTE_SEAT, p.surface_container_high, readable(p.primary, p)))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(text::BODY_S)).child(t(state.status)))
                .child(pill("storage-cancel-active", "close", t("Cancel"), p.on_surface_variant, p, {
                    let shared = model.clone();
                    move |_, cx| jobs::cancel(&shared, cx)
                })));
        }
        drop(history); drop(state);
        return body.child(if selected_page == Page::Cleanup { super::cleanup::render(model, p, window, cx) }
            else { super::storage::render(model, selected_page == Page::Maintenance, p, window, cx) }).into_any_element();
    }

    // ── The hero: the archive's health at a glance ──────────────────────
    let rows = history.value.as_deref().map_or(&[][..], Vec::as_slice);
    let newest = rows.first();
    let health = if busy {
        None
    } else if state.error.is_some() || history.error.is_some() || !preferences.1.archive_ready {
        Some(chip("alert", t("Needs attention"), p.warning_amber, p))
    } else if newest.is_some() {
        Some(chip("check", t("Everything looks healthy"), p.success_emerald, p))
    } else {
        None
    };
    let mut hero = tonal_card(p.surface_container_low, p).p(px(CARD_PAD)).flex().flex_col().gap(px(CARD_GAP))
        .child(div().min_h(px(ROW_MIN_H)).row().items_center().gap(px(tokens::MD))
            .child(seat("box", HERO_SEAT, p.surface_container_high, p.on_surface_variant))
            .child(div().flex_1().min_w(px(0.0)).flex().flex_col()
                .child(div().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface.hsla()).truncate().child(t("Your backup archive")))
                .child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).truncate().child(if preferences.1.archive_ready {
                    ltr_isolate(&preferences.0.repository.display().to_string())
                } else {
                    t("Encrypted backups can live on another disk. Local snapshots stay on this filesystem.").to_string()
                })))
            .children(health));
    if busy {
        redraw_in(jobs::PROGRESS_TICK, window, cx);
        let progress = state.progress.lock().unwrap_or_else(|error| error.into_inner());
        hero = hero.child(div().text_size(px(HERO_PX)).font_weight(FontWeight::SEMIBOLD).truncate().child(t(state.status)));
        if progress.total_files > 0 {
            hero = hero.child(meter(progress.percent_done as f32, PROGRESS_H, p.primary, p.secondary, p))
                .child(div().row().items_center().gap(px(tokens::SM))
                    .child(div().font_features(tabular_nums()).text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(tf("{done} of {total} files", &[("done", &progress.files_done), ("total", &progress.total_files)])))
                    .child(div().font_features(tabular_nums()).text_size(px(text::LABEL)).font_weight(FontWeight::SEMIBOLD).text_color(readable(p.primary, p).hsla()).child(ltr_isolate(&percent_text(progress.percent_done as f32)))));
        }
        let shared = model.clone();
        hero = hero.child(pill("backups-cancel", "close", t("Cancel"), p.on_surface_variant, p, move |_, cx| jobs::cancel(&shared, cx)));
    } else {
        let (when, total) = match newest {
            Some(row) => (row.time.clone(), if rows.iter().all(|row| row.bytes.is_some()) { Some(rows.iter().filter_map(|row| row.bytes).sum::<u64>()) } else { None }),
            None if history.busy() => (t("Loading backup history…").into(), None),
            None => (t("Never").into(), None),
        };
        let age = newest.and_then(|row| row.age.clone());
        let mut readout = div().w_full().flex().flex_col().gap(px(tokens::XS))
            .child(div().font_features(tabular_nums()).text_size(px(HERO_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.on_surface.hsla()).truncate().child(when));
        if newest.is_some() {
            readout = readout.child(div().row().items_center().gap(px(tokens::MD))
                .child(div().flex_1().min_w(px(0.0)).font_features(tabular_nums()).text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).truncate().when_some(age, |el, age| el.child(age)))
                .child(stat(ltr_isolate(&rows.len().to_string()).into(), t("Snapshots"), p))
                .child(stat(total.map_or_else(|| t("Size unavailable").to_string(), |bytes| ltr_isolate(&crate::widgets::system::format_bytes(bytes))).into(), t("Size"), p)));
        }
        hero = hero.child(readout);
        if preferences.1.archive_ready {
            let shared = model.clone();
            let check = model.clone();
            hero = hero.child(div().row().flex_wrap().gap(px(tokens::SM))
                .children(preferences.1.backup_ready.then(|| pill("backups-start", "plus", t("Back up now"), p.primary, p, move |_, cx| {
                    if let Err(error) = jobs::start(&shared, Operation::Backup, cx) { shared.borrow_mut().error = Some(error); shared.borrow().views.notify(cx); }
                })))
                .child(pill("backups-check", "check", t("Check repository"), p.on_surface_variant, p, move |_, cx| {
                    if let Err(error) = jobs::start(&check, Operation::Check, cx) { check.borrow_mut().error = Some(error); check.borrow().views.notify(cx); }
                })));
        }
        if !preferences.1.archive_ready {
            hero = hero.child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).child(crate::bidi::paragraph(t("Choose a repository, password file and source folders in Settings. Initialize only a new repository."))));
        } else if !preferences.1.backup_ready {
            hero = hero.child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).child(crate::bidi::paragraph(t("Add source folders in Settings to enable Back up now."))));
        }
    }
    body = body.child(hero);
    if let Some(error) = state.error.as_ref().or(history.error.as_ref()) {
        body = body.child(notice("alert", p.warning_amber, error.clone(), p));
    } else if let Some(summary) = &state.summary {
        body = body.child(notice("check", p.success_emerald, summary.restored_to.as_ref().map_or_else(|| t("Completed successfully").to_string(), |path| tf("Copies restored to {path}", &[("path", &path.display())])), p));
    }

    // ── The timeline: calm grouped rows ─────────────────────────────────
    let mut list = div().id("backup-history").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(GROUP_GAP));
    if rows.is_empty() {
        list = list.child(empty_archive(preferences.1.archive_ready, busy, history.busy(), history.value.is_none(), model, p));
    } else {
        let page = state.history_page.min(rows.len().saturating_sub(1) / super::timeline::ROWS_PER_PAGE);
        let mut group = tonal_card(p.surface_container_low, p).p(px(GROUP_PAD)).flex().flex_col().gap(px(GROUP_GAP));
        group = group.children(rows.iter().skip(page * super::timeline::ROWS_PER_PAGE).take(super::timeline::ROWS_PER_PAGE).map(|row| snapshot(row, busy, model, p)));
        if rows.len() > super::timeline::ROWS_PER_PAGE {
            let previous = model.clone(); let next = model.clone();
            let mut pages = div().row().items_center().gap(px(tokens::SM));
            if page > 0 { pages = pages.child(pill("backup-previous", "chevron-left", t("Previous"), p.on_surface_variant, p, move |_, cx| { previous.borrow_mut().history_page = page - 1; previous.borrow().views.notify(cx); })); }
            if (page + 1) * super::timeline::ROWS_PER_PAGE < rows.len() { pages = pages.child(pill("backup-next", "chevron-right", t("Next"), p.on_surface_variant, p, move |_, cx| { next.borrow_mut().history_page = page + 1; next.borrow().views.notify(cx); })); }
            group = group.child(pages);
        }
        list = list.child(group);
    }
    let shared = model.clone();
    body.child(list).child(div().row().justify_end()
        .child(pill("backups-refresh", "refresh", t("Refresh"), p.on_surface_variant, p, move |_, cx| jobs::refresh(&shared, true, cx)))).into_any_element()
}
