//! One lazy bounded slot for image exports (panel screenshots).

pub(crate) mod jobs;

use gpui::{App, Global};

#[derive(Default)]
struct Exports(jobs::Gate);
impl Global for Exports {}

/// Panel screenshots share one image-producing slot.
pub(crate) fn acquire(cx: &mut App) -> Option<jobs::Lease> {
    cx.default_global::<Exports>().0.acquire()
}
