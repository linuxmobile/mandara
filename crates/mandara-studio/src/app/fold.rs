//! Collapsible page sections ("folds"): every settings group on a page,
//! and the long bespoke cards, sit in one. The first fold on a page starts
//! open so a page never looks empty; the rest start closed with a one-line
//! preview of what's inside, so a page reads as a short table of contents.
//! Search results open everything. Your choices are remembered per page
//! ([`crate::ui_state::UiState::sections`]); "Expand all / Collapse all"
//! sits next to the title of pages with several folds.
//!
//! Opening and closing morph like a bar panel: the body is measured by a
//! probe canvas, clipped to a spring-driven height, and its content
//! reveals over the second part of the morph (the shell panels' own
//! choreography) while the chevron turns and the preview line folds away.
//! Closing lands without overshoot (an exit spring), opening keeps the
//! spring's hint of give, and interrupting either keeps its velocity.
//! A fold first seen this session starts at rest (a page never animates
//! on arrival), and a closed fold builds no body at all.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui::{canvas, AnyElement, ClickEvent, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px};
use mandara_core::spring::MotionProfile;
use mandara_core::{FrameClock, SpringConfig, SpringValue, ToGpui};
use mandara_i18n::t;
use mandara_theme::MandaraPalette;
use mandara_ui::bidi::Bidi as _;
use mandara_ui::icons::icon;
use mandara_ui::components::surfaces::{CardSurface as _, Fill};

use super::StudioView;
use crate::tokens::*;

/// Pages with at least this many folds get "Expand all / Collapse all".
pub(super) const TOOLBAR_MIN_FOLDS: usize = 3;
/// Labels shown in a closed fold's preview line.
pub(super) const PREVIEW_LABELS: usize = 4;

/// What a fold shows in its header.
pub(super) struct FoldHead {
    /// A glyph or app icon before the title (a rule's app).
    pub icon: Option<AnyElement>,
    pub title: SharedString,
    /// One line under the title while closed (what's inside).
    pub preview: String,
    /// A small count chip ("6").
    pub badge: Option<String>,
    /// Right-aligned extras (the group's Reset).
    pub trailing: Option<AnyElement>,
    /// Closed until opened, even as the page's first fold (bespoke
    /// sections; the first settings group opens instead).
    pub closed: bool,
}

/// "Height, Corner roundness, Opacity and 3 more".
pub(super) fn preview_of<'a>(labels: impl IntoIterator<Item = &'a str>) -> String {
    let labels: Vec<&str> = labels.into_iter().collect();
    let shown: Vec<String> = labels.iter().take(PREVIEW_LABELS).map(|l| mandara_i18n::tr(l)).collect();
    let rest = labels.len().saturating_sub(PREVIEW_LABELS);
    if rest == 0 { shown.join(", ") } else { mandara_i18n::tf("{list} and {count} more", &[("list", &shown.join(", ")), ("count", &rest)]) }
}

/// A disclosure's morph spring: the bar panel's stiffness and damping, so a
/// section grows the way a panel pours out of the bar — a hint of overshoot
/// opening, landing shut without one (an exit target) closing.
fn reveal_spring() -> SpringConfig { mandara_core::spring::spatial_default() }
/// Body content starts revealing at this morph progress, fully revealed
/// when the morph completes: the shell panels' own content window.
const REVEAL_START: f32 = 0.25;
/// How far the body rises while it reveals (one spacing step).
const REVEAL_RISE_PX: f32 = SPACE_10_PX;
/// A measurement moving by less than this (logical px) is sub-pixel and
/// does not refresh the window.
const MEASURE_EPSILON_PX: f32 = 0.5;

/// One disclosure's animation: a 0 (shut) to 1 (open) spring and the body
/// height its probe canvas last measured (0 until first built).
struct RevealAnim {
    value: SpringValue<f32>,
    height: Rc<Cell<f32>>,
}

impl RevealAnim {
    /// At rest in `open`: a disclosure first seen this session (a page
    /// switch, a search result) never animates on arrival.
    fn seated(open: bool) -> Self {
        Self { value: SpringValue::new(if open { 1.0 } else { 0.0 }, reveal_spring()), height: Rc::new(Cell::new(0.0)) }
    }

    /// Heads the spring at `open`, keeping position and velocity, so
    /// reversing mid-morph pours straight back.
    fn retarget(&mut self, open: bool) {
        if open {
            self.value.set_target(1.0);
        } else {
            self.value.set_exit_target(0.0);
        }
    }

    /// Whether a frame is still owed: displaced from the target or moving.
    fn pending(&self) -> bool {
        self.value.is_animating() || self.value.value() != self.value.target()
    }
}

/// Every disclosure's morph state, keyed by a stable caller-chosen id
/// (a fold key, a nav group, a bespoke editor's row). A global, like the
/// other Studio page state: entities other than [`StudioView`] (the Users
/// page, the time card, the auth widgets) touch disclosures too, and the
/// Studio render loop steps them all.
#[derive(Default)]
pub(super) struct Reveals {
    anims: HashMap<String, RevealAnim>,
    clock: FrameClock,
}

impl gpui::Global for Reveals {}

/// A disclosure's state for this frame, handed to [`wrap_body`].
pub(super) struct RevealSnap {
    /// The morph fraction: past 1 while an opening overshoots.
    pub value: f32,
    height: Rc<Cell<f32>>,
    animating: bool,
    open: bool,
}

impl RevealSnap {
    /// Whether the body must be built this frame: open, or still morphing
    /// shut. A shut, settled disclosure builds nothing.
    pub(super) fn shows(&self) -> bool {
        self.open || self.value > 0.0
    }

    /// The fraction clamped for colours and opacity (the raw value may
    /// overshoot past 1 or, on an exit, sit exactly on 0).
    pub(super) fn clamped(&self) -> f32 {
        self.value.clamp(0.0, 1.0)
    }
}

/// The content reveal over morph progress `v`: 0 until [`REVEAL_START`],
/// then a smoothstep to 1 — the shell panels' window-opening choreography.
fn reveal_progress(v: f32) -> f32 {
    let t = ((v.clamp(0.0, 1.0) - REVEAL_START) / (1.0 - REVEAL_START)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Registers `key`'s disclosure at `open` for this frame and heads its
/// spring there. Call once per render per disclosure, before deciding
/// whether to build the body ([`RevealSnap::shows`]).
pub(super) fn touch(cx: &mut gpui::App, key: &str, open: bool) -> RevealSnap {
    let anim = cx.default_global::<Reveals>().anims.entry(key.to_string()).or_insert_with(|| RevealAnim::seated(open));
    anim.retarget(open);
    RevealSnap { value: anim.value.value(), height: anim.height.clone(), animating: anim.value.is_animating(), open }
}

/// Steps every disclosure's spring for this frame, asking for the next
/// frame only while one moves. Reduced motion (in `profile`) snaps.
/// Call once at the top of the Studio render, before anything builds.
pub(super) fn step(cx: &mut gpui::App, window: &mut Window, profile: &MotionProfile) {
    let state = cx.default_global::<Reveals>();
    let dt = state.clock.tick(Instant::now());
    let mut moving = false;
    for anim in state.anims.values_mut() {
        moving |= anim.value.step_in(dt, profile);
    }
    if moving {
        window.request_animation_frame();
    } else {
        state.clock.idle();
    }
}

/// Whether any disclosure still owes a frame (its spring was retargeted
/// this render, after [`step`] ran). The render asks for one more frame
/// when this holds, so the morph starts the frame after the click.
pub(super) fn pending(cx: &gpui::App) -> bool {
    cx.try_global::<Reveals>().is_some_and(|s| s.anims.values().any(RevealAnim::pending))
}

/// A disclosure chevron's turn at morph fraction `v` (past 1 while an
/// opening overshoots): from pointing at the reading direction's end
/// when shut (a half turn in RTL) to pointing down when open.
pub(super) fn chevron_angle(v: f32) -> f32 {
    let closed = if mandara_i18n::language().is_rtl() { std::f32::consts::PI } else { 0.0 };
    closed + (std::f32::consts::FRAC_PI_2 - closed) * v
}

/// The probe canvas measuring its relative parent's natural height into
/// `height`, refreshing the window when the measurement lands (the
/// installer's card measure). Laid out absolutely over the body region;
/// it never affects layout.
fn probe(height: Rc<Cell<f32>>) -> AnyElement {
    canvas(
        move |bounds, window, _| {
            let h = f32::from(bounds.size.height);
            if (height.get() - h).abs() > MEASURE_EPSILON_PX {
                height.set(h);
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

/// Wraps a disclosure body for morphing, given its [`touch`] snapshot:
/// at rest open the body sits in flow at its natural height; while
/// morphing it is clipped to the spring's share of its measured height
/// and reveals (fades and rises) over the morph's second part. `None`
/// when shut and settled — the caller builds `body` only when
/// [`RevealSnap::shows`] holds, so a closed disclosure costs no build.
pub(super) fn wrap_body(snap: &RevealSnap, body: AnyElement) -> Option<AnyElement> {
    if !snap.shows() {
        return None;
    }
    let region = div().relative().flex().flex_col().child(body).child(probe(snap.height.clone()));
    if snap.open && snap.value == 1.0 && !snap.animating {
        return Some(region.into_any_element());
    }
    let reveal = reveal_progress(snap.value);
    let h = (snap.value.max(0.0) * snap.height.get()).max(0.0);
    Some(
        div()
            .relative()
            .overflow_hidden()
            .h(px(h))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px((1.0 - reveal) * REVEAL_RISE_PX))
                    .opacity(reveal)
                    .child(region),
            )
            .into_any_element(),
    )
}

impl StudioView {
    /// Stable, untranslated page and tab identity for a fold. Matching group
    /// titles on different Bars tabs must not share saved expansion state.
    pub(super) fn fold_key(&self, name: &str) -> String {
        if self.section == crate::registry::Section::Bars { format!("Bars/{}/{name}", self.bars_tab.slug()) }
        else if self.section == crate::registry::Section::LoginScreen && self.auth_tab == super::auth_page::AuthTab::Lock { format!("LockScreen/{name}") }
        else { format!("{:?}/{name}", self.section) }
    }

    /// Whether the fold `key` on this page is open: your choice, else its
    /// default (the page's first settings group opens).
    pub(super) fn fold_open(&self, key: &str) -> bool {
        let default = self.fold_keys.iter().find(|(k, _)| k == key).is_some_and(|(_, open)| *open);
        !self.query.is_empty() || self.ui.fold_state(key).unwrap_or(default)
    }

    /// A collapsible section; `body` is only built while it's open.
    pub(super) fn fold(&mut self, name: &str, head: FoldHead, p: &MandaraPalette, cx: &mut Context<Self>, body: impl FnOnce(&mut Self, &mut Context<Self>) -> AnyElement) -> AnyElement {
        let key = self.fold_key(name);
        self.fold_at(key, head, p, cx, body)
    }

    /// Registers an explicit fold identity and builds its body only while
    /// it shows (open, or morphing shut). Clear `fold_keys` once per
    /// render, then call in display order: registration decides the
    /// first-open default and the expand/collapse toolbar targets.
    pub(super) fn fold_at(&mut self, key: String, head: FoldHead, p: &MandaraPalette, cx: &mut Context<Self>, body: impl FnOnce(&mut Self, &mut Context<Self>) -> AnyElement) -> AnyElement {
        let first_group = !head.closed && !self.fold_keys.iter().any(|(_, open)| *open);
        self.fold_keys.push((key.clone(), first_group));
        let open = self.fold_open(&key);
        // The morph fraction drives the chevron's turn, the indicator's
        // tint and the preview line's fold alongside the body's height.
        let snap = touch(cx, &key, open);
        let v = snap.value;
        let vc = snap.clamped();
        let toggle_key = key.clone();
        let header = div()
            .id(SharedString::from(format!("fold-{key}")))
            .min_h(px(M3_ROW_MIN_H_PX))
            .mx(px(M3_FOLD_BODY_INSET_PX))
            .my(px(M3_FOLD_BODY_INSET_PX))
            .px(px(SPACE_12_PX))
            .py(px(SPACE_10_PX))
            .row()
            .items_center()
            .gap(px(SPACE_12_PX))
            .cursor_pointer()
            // Concentric with the card: the inner radius is the outer one
            // less the inset, so the two curves share a centre and no corner
            // pokes out square.
            .rounded(px(mandara_ui::style::concentric(SHAPE_XL_PX, M3_FOLD_BODY_INSET_PX)))
            .hover(|el| el.bg(p.on_surface.with_alpha(ALPHA_6).hsla()))
            .active(|el| el.rounded(px(SHAPE_MD_PX)))
            // The indicator is a round pressable: a pill seat that turns from
            // outline to tonal as the fold opens (the morph fraction).
            .child(
                div()
                    .flex_none()
                    .size(px(DIM_32_PX))
                    .rounded_full()
                    .bg(p.surface_container_high.mix(p.primary_container, vc).hsla())
                    .row()
                    .items_center()
                    .justify_center()
                    // The indicator is one chevron that turns a quarter (a
                    // half in RTL) as the fold opens, not two glyphs.
                    .child(
                        gpui::svg()
                            .path("icons/chevron-right.svg")
                            .size(px(ICON_16_PX))
                            .text_color(p.on_surface_variant.mix(p.primary, vc).hsla())
                            .with_transformation(gpui::Transformation::rotate(gpui::radians(chevron_angle(v)))),
                    ),
            )
            .when_some(head.icon, |el, icon| el.child(icon))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_3_PX))
                    .child(div().text_size(px(M3_TITLE_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.on_surface.hsla()).child(mandara_ui::bidi::paragraph(head.title)))
                    // The preview folds away as the body grows: its line of
                    // height (plus the column gap above it) is lent to the
                    // morph, `20 * (1 - v)` in all — the gap at rest open.
                    .when(!head.preview.is_empty(), |el| {
                        el.child(
                            div()
                                .overflow_hidden()
                                .h(px(LEADING_17_PX * (1.0 - vc)))
                                .mb(px(-SPACE_3_PX * vc))
                                .child(div().truncate().text_size(px(TEXT_12_5_PX)).line_height(px(LEADING_17_PX)).text_color(p.on_surface_variant.hsla()).child(head.preview)),
                        )
                    }),
            )
            .children(head.trailing)
            .children(head.badge.map(|b| super::expressive::badge(b, p.primary_container, p.primary)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let now = !this.fold_open(&toggle_key);
                this.ui.sections.insert(toggle_key.clone(), now);
                crate::ui_state::save(&this.ui);
                cx.notify();
            }));
        // The body is built only while it shows; at rest shut it costs
        // nothing (see `wrap_body`).
        let content = snap.shows().then(|| {
            wrap_body(
                &snap,
                div()
                    .mx(px(M3_FOLD_BODY_INSET_PX))
                    .mb(px(M3_FOLD_BODY_INSET_PX))
                    .rounded(px(mandara_ui::style::concentric(SHAPE_XL_PX, M3_FOLD_BODY_INSET_PX)))
                    .bg(p.surface_container.hsla())
                    .p(px(SPACE_6_PX))
                    .child(body(self, cx))
                    .into_any_element(),
            )
        });
        // Shaped and lifted in the card designs of Themes → Components.
        div()
            // Not a *clipping* surface: every child is inset by the fold's
            // margin, so nothing reaches the corners and the card needs no
            // rounded content mask over them.
            .card_surface(SHAPE_XL_PX, Fill(p.surface_container_low, None), Vec::new(), p)
            .row()
            .flex_col()
            .child(header)
            // The open body is a tonal inset, one step up from the card, so
            // the fold's contents read as a sheet laid inside it.
            .children(content.flatten())
            .into_any_element()
    }

    /// "Expand all · Collapse all" for the page just built (`None` with few
    /// folds, and in search results, where everything is open anyway).
    pub(super) fn fold_toolbar(&mut self, p: &MandaraPalette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.fold_keys.len() < TOOLBAR_MIN_FOLDS || !self.query.is_empty() {
            return None;
        }
        let all_open = self.fold_keys.iter().all(|(k, _)| self.fold_open(k));
        let all_closed = self.fold_keys.iter().all(|(k, _)| !self.fold_open(k));
        let link = |id: &'static str, label: SharedString, glyph: &'static str, enabled: bool| {
            div()
                .id(id)
                .h(px(DIM_30_PX))
                .px(px(SPACE_12_PX))
                .rounded_full()
                .row()
                .items_center()
                .gap(px(SPACE_6_PX))
                .text_size(px(TEXT_12_5_PX))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if enabled { p.on_surface.hsla() } else { p.on_surface_variant.with_alpha(ALPHA_50).hsla() })
                .when(enabled, |el| el.cursor_pointer().hover(|s| s.bg(p.on_surface.with_alpha(ALPHA_8).hsla())))
                .child(icon(glyph, ICON_14_PX, if enabled { p.on_surface_variant } else { p.on_surface_variant.with_alpha(ALPHA_50) }))
                .child(label)
        };
        let set_all = |open: bool| {
            move |this: &mut Self, _: &ClickEvent, _: &mut gpui::Window, cx: &mut Context<Self>| {
                for (k, _) in this.fold_keys.clone() {
                    this.ui.sections.insert(k, open);
                }
                crate::ui_state::save(&this.ui);
                cx.notify();
            }
        };
        Some(
            div()
                .row()
                .items_center()
                .gap(px(SPACE_4_PX))
                .child(link("folds-expand", t("Expand all").into(), "arrow-down", !all_open).when(!all_open, |el| el.on_click(cx.listener(set_all(true)))))
                .child(link("folds-collapse", t("Collapse all").into(), "arrow-up", !all_closed).when(!all_closed, |el| el.on_click(cx.listener(set_all(false)))))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_name_the_first_settings_and_count_the_rest() {
        assert_eq!(preview_of(["Height", "Opacity"]), "Height, Opacity");
        assert_eq!(preview_of(["A", "B", "C", "D", "E", "F"]), "A, B, C, D and 2 more");
        assert_eq!(preview_of(Vec::<&str>::new()), "");
    }

    /// Steps `anim` at 144 Hz until it settles (or `seconds` pass),
    /// collecting every value it passes through.
    fn settle(anim: &mut RevealAnim, open: bool, profile: &MotionProfile) -> Vec<f32> {
        anim.retarget(open);
        let mut values = Vec::new();
        for _ in 0..144 * 3 {
            if !anim.value.step_in(1.0 / 144.0, profile) {
                break;
            }
            values.push(anim.value.value());
        }
        values.push(anim.value.value());
        assert!(!anim.pending(), "settles within three seconds");
        values
    }

    #[test]
    fn a_seated_disclosure_opens_and_settles_and_shuts_without_overshoot_below_zero() {
        let profile = MotionProfile::default();
        let mut anim = RevealAnim::seated(false);
        assert_eq!(anim.value.value(), 0.0);
        assert!(!anim.pending());

        let opening = settle(&mut anim, true, &profile);
        assert_eq!(anim.value.value(), 1.0);
        assert!(opening.iter().all(|v| *v >= 0.0), "opening never dips shut: {opening:?}");

        let closing = settle(&mut anim, false, &profile);
        assert_eq!(anim.value.value(), 0.0);
        assert!(closing.iter().all(|v| *v >= 0.0), "closing lands shut without swinging back open: {closing:?}");
        assert!(closing.windows(2).all(|w| w[1] <= w[0] + f32::EPSILON), "closing never grows back: {closing:?}");
    }

    #[test]
    fn interrupting_a_morph_keeps_its_velocity() {
        let profile = MotionProfile::default();
        let mut anim = RevealAnim::seated(false);
        anim.retarget(true);
        for _ in 0..10 {
            anim.value.step_in(1.0 / 144.0, &profile);
        }
        let (pos, vel) = (anim.value.value(), anim.value.velocity()[0]);
        assert!(vel > 0.0, "still opening");
        anim.retarget(false);
        assert_eq!(anim.value.value(), pos);
        assert_eq!(anim.value.velocity()[0], vel, "reversing keeps the momentum");
    }

    #[test]
    fn reduced_motion_snaps_in_one_step() {
        let reduce = MotionProfile { reduce: true, ..Default::default() };
        let mut anim = RevealAnim::seated(false);
        anim.retarget(true);
        assert!(!anim.value.step_in(1.0 / 144.0, &reduce), "no further frames");
        assert_eq!(anim.value.value(), 1.0);
        assert!(!anim.pending());
    }

    #[test]
    fn the_body_reveals_over_the_second_part_of_the_morph() {
        assert_eq!(reveal_progress(0.0), 0.0);
        assert_eq!(reveal_progress(REVEAL_START), 0.0);
        assert_eq!(reveal_progress(1.0), 1.0);
        assert_eq!(reveal_progress(1.2), 1.0, "an overshoot is fully revealed");
        let mid = reveal_progress(0.625);
        assert!((mid - 0.5).abs() < 1e-6, "the window's middle reveals halfway: {mid}");
    }

    #[test]
    fn a_seated_open_disclosure_is_not_pending_and_a_shut_one_shows_nothing() {
        let mut anim = RevealAnim::seated(true);
        assert!(!anim.pending());
        anim.retarget(false);
        assert!(anim.pending(), "the frame after the toggle is owed");
    }
}
