//! Lets go of a plugin page's state the moment its plugin is switched off
//! or removed, not when the page next renders.

use gpui::{App, Context};
use mandara_config::PluginsConfig;
use mandara_plugins::PluginRegistry;

use super::StudioView;

type Release = fn(&mut StudioView, &mut Context<StudioView>);

/// Each plugin whose page keeps state, and how to let go of it.
const RELEASES: [(&str, Release); 6] = [
    (mandara_ui::plugins::displays::ID, StudioView::release_displays),
    (mandara_ui::plugins::input_devices::ID, StudioView::release_input),
    (mandara_ui::plugins::default_apps::ID, StudioView::release_default_apps),
    (mandara_ui::powerctl::hooks::ID, StudioView::release_automations),
    (mandara_ui::plugins::users::ID, StudioView::release_users),
    (mandara_ui::plugins::compositor::ID, StudioView::release_compositor),
];

const _: () = assert!(RELEASES.len() <= u32::BITS as usize, "one bit per entry");

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Seen {
    on: u32,
    offs: [u64; RELEASES.len()],
}

impl Seen {
    pub(super) fn now(cx: &App) -> Self {
        Self::of(&mandara_ui::state::config(cx).read(cx).get().plugins, cx.try_global::<PluginRegistry>())
    }

    fn of(plugins: &PluginsConfig, registry: Option<&PluginRegistry>) -> Self {
        let mut seen = Self::default();
        for (i, (id, _)) in RELEASES.iter().enumerate() {
            if enabled(id, plugins, registry) {
                seen.on |= 1 << i;
            }
            seen.offs[i] = plugins.switch_offs(id);
        }
        seen
    }

    fn switched_off(self, now: Self) -> u32 {
        let counted = self.offs.iter().zip(now.offs).enumerate().filter(|(_, (then, now))| *now > **then).fold(0, |bits, (i, _)| bits | 1 << i);
        (self.on & !now.on) | counted
    }
}

fn enabled(id: &str, plugins: &PluginsConfig, registry: Option<&PluginRegistry>) -> bool {
    registry.map_or_else(|| !plugins.disabled.iter().any(|d| d == id) && !plugins.is_removed(id), |r| r.is_enabled(id, plugins))
}

impl StudioView {
    pub(super) fn release_switched_off(&mut self, cx: &mut Context<Self>) {
        let now = Seen::now(cx);
        let off = self.plugins_seen.switched_off(now);
        self.plugins_seen = now;
        for (i, (_, release)) in RELEASES.iter().enumerate() {
            if off & 1 << i != 0 {
                release(self, cx);
            }
        }
    }
}
