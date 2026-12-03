//! Bringing a card into view once it has been laid out: the settings of a
//! widget a deep link names, or a window rule you just added. The card
//! records its own bounds while it renders, and the page moves the scroll a
//! couple of frames later — a scroll asked for in the same frame would use
//! the page height from before the card existed.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Bounds, Context, Pixels, point, px};

use crate::tokens::SPACE_12_PX;

/// Frames to wait before scrolling, so the card has been laid out.
const FRAMES: u8 = 2;
/// Give up after this many frames: what we wanted to show was removed.
const GIVE_UP: u8 = 60;
/// The pause between those frames (a background timer cannot be shorter
/// without turning into a busy loop).
const SETTLE: Duration = Duration::from_millis(32);
/// Space kept between the viewport top and the card.
const MARGIN_PX: f32 = SPACE_12_PX;

/// A card to scroll to: where it drew, and the frames waited so far.
#[derive(Clone, Default)]
pub(super) struct Anchor {
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    frames: Option<u8>,
}

impl Anchor {
    /// Asks for a scroll to this anchor once it has been laid out.
    pub(super) fn request(&mut self) {
        self.bounds.set(None);
        self.frames = Some(0);
    }

    /// Where the card drew: set from its own `canvas`.
    pub(super) fn place(&self) -> Rc<Cell<Option<Bounds<Pixels>>>> {
        self.bounds.clone()
    }
}

impl super::StudioView {
    /// Moves the page so the card `anchor` names sits at the top of the
    /// viewport, a few frames after the request and only if it shows.
    pub(super) fn anchor_scroll(&mut self, anchor: &mut Anchor, cx: &mut Context<Self>) {
        let Some(frames) = anchor.frames else { return };
        let viewport = self.content_scroll.bounds();
        match anchor.bounds.get() {
            Some(b) if frames >= FRAMES && viewport.size.height > px(0.0) => {
                let offset = self.content_scroll.offset();
                let max = self.content_scroll.max_offset();
                let y = (offset.y - (b.top() - viewport.top()) + px(MARGIN_PX)).min(px(0.0)).max(-max.y);
                self.content_scroll.set_offset(point(offset.x, y));
                anchor.frames = None;
                cx.notify();
            }
            _ if frames >= GIVE_UP => anchor.frames = None,
            _ => {
                anchor.frames = Some(frames.saturating_add(1));
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SETTLE).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
        }
    }
}
