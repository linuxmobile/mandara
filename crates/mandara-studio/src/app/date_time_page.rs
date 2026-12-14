//! Studio → Date, Time & Location: the system clock first (time zone,
//! network time and the mismatch warning, `time_card.rs`), then the
//! registry's own groups: clock formats, calendar and reminders, location
//! and weather.
//!
//! M3E: the clock hero is the page's one expressive moment; below it every
//! group is a calm fold on the shape ladder, so the page reads as a short
//! table of contents.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};
use mandara_config::ShellConfig;
use mandara_theme::MandaraPalette;
use mandara_ui::bidi::Bidi as _;

use super::StudioView;
use crate::registry::{self, Section};
use crate::tokens::*;

impl StudioView {
    /// Date, time & location: the system clock, then every setting of the
    /// section (`rows()` groups them exactly as the registry does).
    pub(super) fn date_time_page(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let hero = super::time_card::element(cx);
        let accounts = self.calendar_accounts_editor(cfg, p, cx);
        let rows = self.rows(registry::in_section(Section::DateTime), cfg, p, cx);
        div().row().flex_col().gap(px(GROUP_SECTION_GAP_PX)).child(hero).child(accounts).child(rows).into_any_element()
    }
}
