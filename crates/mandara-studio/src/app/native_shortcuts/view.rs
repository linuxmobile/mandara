//! Native shortcut list, keyboard navigation and field editor.

use super::*;

impl StudioView {
    pub(super) fn compositor_shortcuts(
        &mut self,
        cfg: &ShellConfig,
        p: &MandaraPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if window.is_visible() {
            self.native_shortcuts.visible = true;
            self.native_scan(cfg, cx);
        }
        if self.native_shortcuts.search.is_none() {
            let view = cx.entity().downgrade();
            self.native_shortcuts.search = Some(cx.new(|cx| {
                TextField::new(
                    self.native_shortcuts.query.clone(),
                    t("Search shortcuts"),
                    true,
                    Rc::new(move |text, _, cx| {
                        let _ = view.update(cx, |view, cx| {
                            view.native_shortcuts.query = text;
                            view.native_shortcuts.refilter();
                            cx.notify();
                        });
                    }),
                    cx,
                )
            }));
        }
        if self.native_shortcuts.list_focus.is_none() {
            self.native_shortcuts.list_focus = Some(cx.focus_handle().tab_index(0).tab_stop(true));
        }
        let details = self.native_details(p, cx);
        let layout = workspace_layout(self.page.column_w, self.native_shortcuts.draft.is_some());
        let split = layout == WorkspaceLayout::Split;
        let state = &self.native_shortcuts;
        let mono = mandara_ui::fonts::fonts(cx).mono.clone();
        let search_bar = search_pill(state.search.as_ref().unwrap().clone(), p);
        let round_action = |id: &'static str, glyph: &'static str| -> gpui::Stateful<gpui::Div> {
            div()
                .id(id)
                .size(px(M3_TOUCH_TARGET_PX))
                .flex_none()
                .rounded_full()
                .row()
                .items_center()
                .justify_center()
                .child(icon(glyph, ICON_17_PX, p.on_surface_variant))
        };
        let mut content = div()
            .w_full()
            .flex_1()
            .min_h(px(0.0))
            .min_w(px(0.0))
            .row()
            .flex_col()
            .gap(px(SPACE_14_PX))
            .child(
                div()
                    .w_full()
                    .min_w(px(0.0))
                    .row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(SPACE_8_PX))
                    .child(search_bar)
                    .child(
                        round_action("native-help", "info")
                            .tooltip(compositor_page::tip(
                                t("Edit individual values in your compositor's shortcuts. Save keeps a backup, checks the configuration and applies the change. Computed bindings stay read-only."),
                                p,
                            )),
                    )
                    .child(
                        round_action("native-refresh", "refresh")
                            .cursor_pointer()
                            .hover(|s| s.bg(p.on_surface.with_alpha(ALPHA_8).hsla()))
                            .active(|s| s.rounded(px(SHAPE_MD_PX)))
                            .tooltip(compositor_page::tip(t("Refresh"), p))
                            .on_click(cx.listener(|view, _, _, cx| {
                                if !view.native_shortcuts.busy {
                                    view.native_shortcuts.requests.refresh();
                                    let cfg = mandara_ui::state::config(cx).read(cx).snapshot();
                                    view.native_scan(&cfg, cx);
                                    cx.notify();
                                }
                            })),
                    )
                    .when(state.undo.is_some(), |el| {
                        let enabled = state.available_undo().is_some();
                        let reason = if state.draft.is_some() {
                            t("Save or cancel this edit before using Undo.")
                        } else {
                            t("Saving shortcuts…")
                        };
                        el.child(
                            button("native-undo", "undo", t("Undo"), false, p)
                                .tab_stop(enabled)
                                .when(!enabled, |button| {
                                    button.opacity(ALPHA_40).aria_description(reason)
                                })
                                .tooltip(compositor_page::tip(
                                    if enabled { t("Undo") } else { reason },
                                    p,
                                ))
                                .on_click(cx.listener(|view, _, _, cx| view.native_save(true, cx))),
                        )
                    }),
            );
        if let Some((success, message)) = &state.message {
            let tone = if *success {
                p.success_emerald
            } else {
                p.urgent_coral
            };
            content = content.child(
                div()
                    .w_full()
                    .px(px(SPACE_14_PX))
                    .py(px(SPACE_10_PX))
                    .rounded(px(SHAPE_LG_PX))
                    .bg(tone.with_alpha(ALPHA_12).hsla())
                    .row()
                    .items_center()
                    .gap(px(SPACE_8_PX))
                    .child(icon(
                        if *success { "check" } else { "alert" },
                        ICON_15_PX,
                        tone,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(TEXT_12_5_PX))
                            .text_color(p.on_surface.hsla())
                            .child(message.clone()),
                    ),
            );
        }
        if state.busy {
            content = content.child(status_pill("refresh", t("Saving shortcuts…"), p));
        }
        if state.loading {
            content = content.child(status_pill(
                "refresh",
                t("Reading compositor shortcuts…"),
                p,
            ));
        }
        let mut workspace = div()
            .w_full()
            .flex_1()
            .min_h(px(0.0))
            .min_w(px(0.0))
            .row()
            .gap(px(SPACE_14_PX))
            .when(!split, |el| el.flex_col());
        if let Some(data) = state.data.clone() {
            for (file, error) in &data.session.scan.errors {
                content = content.child(
                    div()
                        .w_full()
                        .px(px(SPACE_12_PX))
                        .py(px(SPACE_8_PX))
                        .rounded(px(SHAPE_LG_PX))
                        .bg(p.urgent_coral.with_alpha(ALPHA_10).hsla())
                        .text_size(px(TEXT_12_PX))
                        .text_color(p.urgent_coral.hsla())
                        .child(format!("{}: {error}", file.display())),
                );
            }
            let filtered = state.filtered.clone();
            let count = filtered.len();
            content = content.child(source_caption(
                "folder",
                data.source_label.clone(),
                &mono,
                count,
                p,
            ));
            if count == 0 && !state.loading && layout != WorkspaceLayout::Editor {
                workspace = workspace.child(shortcuts_empty(&state.query, p));
            }
            if count > 0 && layout != WorkspaceLayout::Editor {
                let palette = p.clone();
                let view = cx.entity().downgrade();
                let locked =
                    state.draft.as_ref().is_some_and(|draft| draft.dirty(cx)) || state.busy;
                let cursor = state.cursor;
                let selected = state.draft.is_some()
                    || state
                        .list_focus
                        .as_ref()
                        .is_some_and(|focus| focus.is_focused(window));
                let group_focus = state.list_focus.as_ref().unwrap().clone();
                workspace = workspace.child(
                    div()
                        .id("native-shortcut-list")
                        .relative()
                        .flex_1()
                        .min_h(px(0.0))
                        .overflow_hidden()
                        .p(px(SPACE_6_PX))
                        .rounded(px(SHAPE_XL_PX))
                        .border_2()
                        .border_color(gpui::transparent_black())
                        .bg(p.surface_container_low.hsla())
                        .w_full()
                        .min_w(px(0.0))
                        .track_focus(&group_focus)
                        .tab_index(0)
                        .focus_visible(|style| style.border_color(p.primary.hsla()))
                        .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                            group_focus.focus(window, cx)
                        })
                        .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, window, cx| {
                            let key = &event.keystroke;
                            if key.modifiers.control || key.modifiers.alt || key.modifiers.platform
                            {
                                return;
                            }
                            let state = &mut view.native_shortcuts;
                            if state.busy
                                || state.draft.as_ref().is_some_and(|draft| draft.dirty(cx))
                            {
                                return;
                            }
                            if key.key == "enter" || key.key == "return" {
                                if let Some(&index) = state.filtered.get(state.cursor) {
                                    view.native_select(index, window, cx);
                                }
                                cx.stop_propagation();
                            } else if let Some(next) = row_target(
                                state.cursor,
                                state.filtered.len(),
                                (f32::from(
                                    state.scroll.0.borrow().base_handle.bounds().size.height,
                                ) / ROW_HEIGHT)
                                    .floor() as usize,
                                &key.key,
                            ) {
                                state.cursor = next;
                                state
                                    .scroll
                                    .scroll_to_item(next, gpui::ScrollStrategy::Nearest);
                                cx.notify();
                                cx.stop_propagation();
                            }
                        }))
                        .child(
                            uniform_list("native-shortcut-rows", count, move |range, _, _| {
                                range
                                    .map(|at| {
                                        let index = filtered[at];
                                        let row = &data.rows[index];
                                        let binding = &data.session.scan.sources[row.source]
                                            .bindings[row.binding];
                                        let view = view.clone();
                                        let drawn = data.clone();
                                        let p = &palette;
                                        let current = selected && at == cursor;
                                        let mut binding_row = BindingRow::new(
                                            ("native-row", index),
                                            chord_caps(&row.chord, &mono, p),
                                            div()
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .text_ellipsis()
                                                .text_size(px(TEXT_13_5_PX))
                                                .font_weight(FontWeight::MEDIUM)
                                                .child(row.action.clone()),
                                        )
                                        .meta(
                                            div()
                                                .font_family(mono.clone())
                                                .text_size(px(TEXT_11_PX))
                                                .text_color(p.on_surface_variant.hsla())
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .text_ellipsis()
                                                .child(row.location.clone()),
                                        )
                                        .selected(current);
                                        if row.clashes {
                                            binding_row =
                                                binding_row.tone(p.warning_amber).trailing(
                                                    div()
                                                        .id(("native-clash", index))
                                                        .size(px(ROW_SEAT_PX))
                                                        .flex_none()
                                                        .rounded_full()
                                                        .bg(p
                                                            .warning_amber
                                                            .with_alpha(ALPHA_14)
                                                            .hsla())
                                                        .row()
                                                        .items_center()
                                                        .justify_center()
                                                        .tooltip(compositor_page::tip(
                                                            t("Also used by Mandara"),
                                                            p,
                                                        ))
                                                        .child(icon(
                                                            "alert",
                                                            ICON_15_PX,
                                                            p.warning_amber,
                                                        )),
                                                );
                                        }
                                        if let Some(reason) = binding.read_only {
                                            binding_row = binding_row.trailing(
                                                div()
                                                    .id(("native-readonly", index))
                                                    .size(px(ROW_SEAT_PX))
                                                    .flex_none()
                                                    .rounded_full()
                                                    .bg(p.surface_container_high.hsla())
                                                    .row()
                                                    .items_center()
                                                    .justify_center()
                                                    .tooltip(compositor_page::tip(
                                                        tr(reason),
                                                        p,
                                                    ))
                                                    .child(icon(
                                                        "lock",
                                                        ICON_14_PX,
                                                        p.on_surface_variant,
                                                    )),
                                            );
                                        }
                                        div()
                                            .w_full()
                                            .h(px(ROW_HEIGHT))
                                            .row()
                                            .items_center()
                                            .p(px(SPACE_3_PX))
                                            .child(binding_row.render(p).cursor_pointer().on_click(
                                                move |_, window, cx| {
                                                    if !locked {
                                                        let _ = view.update(cx, |view, cx| {
                                                            if view
                                                                .native_shortcuts
                                                                .data
                                                                .as_ref()
                                                                .is_some_and(|current| {
                                                                    Rc::ptr_eq(current, &drawn)
                                                                })
                                                            {
                                                                view.native_select(
                                                                    index, window, cx,
                                                                )
                                                            }
                                                        });
                                                    }
                                                },
                                            ))
                                    })
                                    .collect::<Vec<_>>()
                            })
                            .w_full()
                            .with_sizing_behavior(ListSizingBehavior::Auto)
                            .h_full()
                            .min_h(px(0.0))
                            .track_scroll(&state.scroll),
                        )
                        .child(mandara_ui::scrollbar::overlay_scrollbar(
                            &state.scroll.0.borrow().base_handle,
                            &mandara_ui::scrollbar::keyed_state("native-shortcuts"),
                            p,
                        )),
                );
            }
        }
        let details = div()
            .id("native-details")
            .min_h(px(0.0))
            .overflow_hidden()
            .row()
            .flex_col()
            .p(px(SPACE_20_PX))
            .rounded(px(SHAPE_XL_PX))
            .bg(p.surface_container_low.hsla())
            .when(split, |el| el.w(px(DETAILS_WIDTH)).h_full().flex_shrink_0())
            .when(!split, |el| el.flex_1().h_full().w_full())
            .child(details);
        if layout != WorkspaceLayout::List {
            workspace = workspace.child(details);
        }
        content.child(workspace).into_any_element()
    }
}

/// A quiet status line: a glyph seat and what is in flight.
fn status_pill(
    glyph: &'static str,
    text: impl Into<SharedString>,
    p: &MandaraPalette,
) -> AnyElement {
    div()
        .w_full()
        .px(px(SPACE_14_PX))
        .py(px(SPACE_10_PX))
        .rounded(px(SHAPE_LG_PX))
        .bg(p.surface_container_low.hsla())
        .row()
        .items_center()
        .gap(px(SPACE_8_PX))
        .text_size(px(TEXT_12_5_PX))
        .text_color(p.on_surface_variant.hsla())
        .child(icon(glyph, ICON_15_PX, p.primary))
        .child(text.into())
        .into_any_element()
}

/// The list's empty state: no results for a search, or nothing to list yet.
fn shortcuts_empty(query: &str, p: &MandaraPalette) -> AnyElement {
    let (title, caption, glyph) = if query.trim().is_empty() {
        (
            t("No shortcuts found in your compositor config.").to_string(),
            t("Press Refresh to try again").to_string(),
            "keyboard",
        )
    } else {
        (
            tf("No shortcut matches “{query}”", &[("query", &query)]),
            t("No shortcuts found").to_string(),
            "search",
        )
    };
    empty_state(glyph, title, caption, p)
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .into_any_element()
}
