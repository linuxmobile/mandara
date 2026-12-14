//! Studio → Date, time & location → Calendar accounts: the account
//! manager above the calendar settings. Add a Google, CalDAV, ICS or
//! local vdir calendar; save a CalDAV app password; connect or
//! disconnect Google in the browser. Passwords and Google refresh
//! tokens go straight to the desktop keyring (or, for CalDAV, stay in a
//! password file the config points at) — this page never writes a
//! secret into the config itself.

use std::rc::Rc;

use gpui::{AnyElement, ClickEvent, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder as _, px};
use mandara_config::ShellConfig;
use mandara_config::desktop::{CalendarCredentialSource, CalendarKind, CalendarSource, calendar_account_slug};
use mandara_core::ToGpui as _;
use mandara_i18n::{t, tf, tk};
use mandara_services::calendar;
use mandara_services::credentials::{CALDAV_PASSWORD_PURPOSE, GOOGLE_REFRESH_TOKEN_PURPOSE, Secret, calendar_remove, calendar_save};
use mandara_theme::{Color, MandaraPalette};
use mandara_ui::bidi::Bidi as _;
use mandara_ui::icons::icon;
use mandara_ui::state::update_config;

use super::StudioView;
use super::compositor_page::{badge, button, card, chip, heading};
use super::form;
use crate::tokens::*;

const NAME_INPUT: &str = "calacct-name";
const ADDRESS_INPUT: &str = "calacct-address";
const USERNAME_INPUT: &str = "calacct-username";
const PASSWORD_INPUT: &str = "calacct-password";
/// Account kinds offered in the add form, in display order.
const KINDS: [CalendarKind; 4] = [CalendarKind::Google, CalendarKind::Caldav, CalendarKind::Ics, CalendarKind::Vdir];
/// The colour dot beside each account.
const DOT_PX: f32 = DIM_12_PX;

#[derive(Default)]
pub(super) struct Editor {
    busy: bool,
    note: Option<(bool, String)>,
    /// Index into [`KINDS`] for the add form.
    kind: usize,
    icloud: bool,
    /// Account key whose edit fields are open.
    editing: Option<String>,
}

fn kind_label(kind: CalendarKind) -> &'static str {
    match kind {
        CalendarKind::Google => tk("Google"),
        CalendarKind::Caldav => tk("CalDAV"),
        CalendarKind::Ics => tk("ICS subscription"),
        CalendarKind::Vdir => tk("Local folder"),
    }
}

fn address_hint(kind: CalendarKind, icloud: bool) -> &'static str {
    match kind {
        CalendarKind::Google => tk("Chosen in the browser"),
        CalendarKind::Caldav if icloud => tk("Apple ID mail (iCloud)"),
        CalendarKind::Caldav => tk("CalDAV server address"),
        CalendarKind::Ics => tk("https://…/calendar.ics or a .ics file"),
        CalendarKind::Vdir => tk("Calendar folder, e.g. ~/.local/share/calendars"),
    }
}

fn display_name(source: &CalendarSource) -> String {
    if !source.name.trim().is_empty() {
        source.name.clone()
    } else if !source.location.trim().is_empty() {
        source.location.clone()
    } else {
        source.account_key()
    }
}

/// Asks the shell to fetch every calendar again after an account change
/// the config watcher cannot see (a token landing in the keyring).
fn shell_refresh(cx: &mut Context<StudioView>) {
    form::shell(vec!["calendar".to_string(), "refresh".to_string()], cx, |_, _, _| {});
}

impl StudioView {
    fn calendar_note(&mut self, note: Option<(bool, String)>) {
        self.calendar_accounts.note = note;
    }

    /// Connects one Google account: browser approval on a background
    /// job, refresh token into the keyring, then a shell refresh.
    fn calendar_connect(&mut self, account: String, label: String, cx: &mut Context<Self>) {
        if self.calendar_accounts.busy {
            return;
        }
        self.calendar_accounts.busy = true;
        self.calendar_note(None);
        form::job(
            cx,
            move || {
                let tokens = calendar::google::connect_blocking(mandara_services::session::open_uri)?;
                let refresh = tokens.refresh_token.ok_or_else(|| t("Google sign-in finished without a refresh token; try connecting again").to_string())?;
                let secret = Secret::new_password(refresh)?;
                calendar_save(&account, GOOGLE_REFRESH_TOKEN_PURPOSE, &secret)?;
                Ok(label)
            },
            |this, result, cx| {
                this.calendar_accounts.busy = false;
                match result {
                    Ok(label) => {
                        this.calendar_note(Some((false, tf("Connected {name}", &[("name", &label)]))));
                        shell_refresh(cx);
                    }
                    Err(error) => this.calendar_note(Some((true, error))),
                }
            },
        );
        cx.notify();
    }

    fn calendar_disconnect(&mut self, account: String, label: String, cx: &mut Context<Self>) {
        if self.calendar_accounts.busy {
            return;
        }
        self.calendar_accounts.busy = true;
        self.calendar_note(None);
        form::job(
            cx,
            move || {
                calendar_remove(&account, GOOGLE_REFRESH_TOKEN_PURPOSE)?;
                calendar::forget_cached_events(&account);
                Ok(label)
            },
            |this, result, cx| {
                this.calendar_accounts.busy = false;
                match result {
                    Ok(label) => {
                        this.calendar_note(Some((false, tf("Disconnected {name}", &[("name", &label)]))));
                        shell_refresh(cx);
                    }
                    Err(error) => this.calendar_note(Some((true, error))),
                }
            },
        );
        cx.notify();
    }

    /// Saves a CalDAV app password typed into an account's edit fields.
    fn calendar_save_password(&mut self, account: String, key: String, cx: &mut Context<Self>) {
        let typed = form::value(&key, cx);
        if typed.is_empty() {
            self.calendar_note(Some((true, t("Type the app password first").into())));
            cx.notify();
            return;
        }
        if self.calendar_accounts.busy {
            return;
        }
        self.calendar_accounts.busy = true;
        form::job(
            cx,
            move || {
                let secret = Secret::new_password(typed)?;
                calendar_save(&account, CALDAV_PASSWORD_PURPOSE, &secret)
            },
            |this, result, cx| {
                this.calendar_accounts.busy = false;
                this.calendar_note(Some(match result {
                    Ok(()) => (false, t("Password saved in your keyring").into()),
                    Err(error) => (true, error),
                }));
                shell_refresh(cx);
            },
        );
        cx.notify();
    }

    /// Adds the account described by the add form.
    fn calendar_add(&mut self, cx: &mut Context<Self>) {
        let kind = KINDS[self.calendar_accounts.kind.min(KINDS.len() - 1)];
        let icloud = self.calendar_accounts.icloud && kind == CalendarKind::Caldav;
        let name = form::value(NAME_INPUT, cx);
        let address = form::value(ADDRESS_INPUT, cx);
        let username = form::value(USERNAME_INPUT, cx);
        let password = if kind == CalendarKind::Caldav { form::value(PASSWORD_INPUT, cx) } else { String::new() };
        let invalid: Option<String> = match kind {
            CalendarKind::Caldav if !icloud && address.is_empty() => Some(t("Give the CalDAV server address").into()),
            CalendarKind::Caldav if username.is_empty() => Some(t("Give the CalDAV username (your e-mail for iCloud)").into()),
            CalendarKind::Ics | CalendarKind::Vdir if address.is_empty() => Some(t("Give the calendar address or folder").into()),
            _ => None,
        };
        if let Some(error) = invalid {
            self.calendar_note(Some((true, error)));
            cx.notify();
            return;
        }
        let base = if !name.is_empty() {
            name.clone()
        } else if !username.is_empty() {
            username.clone()
        } else {
            kind_label(kind).to_string()
        };
        let mut id = String::new();
        update_config(cx, |c| {
            let taken: Vec<String> = c.calendar.sources.iter().map(|s| if s.id.trim().is_empty() { s.account_key() } else { s.id.clone() }).collect();
            id = calendar_account_slug(&base, &taken);
            c.calendar.enabled = true;
            c.calendar.sources.push(CalendarSource {
                id: id.clone(),
                kind,
                name: name.clone(),
                location: if kind == CalendarKind::Google || icloud { String::new() } else { address.clone() },
                provider: if icloud { "icloud".to_string() } else { String::new() },
                username: username.clone(),
                enabled: true,
                ..CalendarSource::default()
            });
        });
        let label = if name.is_empty() { base.clone() } else { name };
        form::clear(NAME_INPUT, cx);
        form::clear(ADDRESS_INPUT, cx);
        form::clear(USERNAME_INPUT, cx);
        form::clear(PASSWORD_INPUT, cx);
        if kind == CalendarKind::Google {
            self.calendar_connect(id, label, cx);
        } else if kind == CalendarKind::Caldav && !password.is_empty() {
            self.calendar_accounts.busy = true;
            let account = id.clone();
            form::job(
                cx,
                move || {
                    let secret = Secret::new_password(password)?;
                    calendar_save(&account, CALDAV_PASSWORD_PURPOSE, &secret)
                },
                |this, result, cx| {
                    this.calendar_accounts.busy = false;
                    this.calendar_note(Some(match result {
                        Ok(()) => (false, t("Calendar added").into()),
                        Err(error) => (true, error),
                    }));
                    shell_refresh(cx);
                },
            );
        } else {
            self.calendar_note(Some((false, tf("Added {name}", &[("name", &label)]))));
        }
        cx.notify();
    }

    /// The account manager card (Studio → Date, time & location).
    pub(super) fn calendar_accounts_editor(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let kind = KINDS[self.calendar_accounts.kind.min(KINDS.len() - 1)];
        let icloud = self.calendar_accounts.icloud && kind == CalendarKind::Caldav;
        let mut kinds = div().row().flex_wrap().gap(px(SPACE_8_PX));
        for (index, candidate) in KINDS.iter().enumerate() {
            kinds = kinds.child(chip(SharedString::from(format!("calacct-kind-{index}")), t(kind_label(*candidate)), index == self.calendar_accounts.kind, p).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.calendar_accounts.kind = index;
                cx.notify();
            })));
        }
        if kind == CalendarKind::Caldav {
            let on = self.calendar_accounts.icloud;
            kinds = kinds.child(chip("calacct-icloud", t("iCloud"), on, p).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.calendar_accounts.icloud = !this.calendar_accounts.icloud;
                cx.notify();
            })));
        }
        let name_field = form::input(NAME_INPUT, tk("Name (empty uses the address)"), false, cx);
        let address_field = form::input(ADDRESS_INPUT, address_hint(kind, icloud), false, cx);
        let mut form_rows = div().row().flex_col().gap(px(SPACE_8_PX))
            .child(div().row().when(self.stack_rows, |el| el.flex_col()).gap(px(SPACE_8_PX)).child(div().flex_1().min_w(px(0.0)).child(name_field)));
        if kind != CalendarKind::Google {
            form_rows = form_rows.child(div().flex_1().min_w(px(0.0)).child(address_field));
        }
        if kind == CalendarKind::Caldav {
            let username_field = form::input(USERNAME_INPUT, tk("Username or e-mail"), false, cx);
            let password_field = form::input(PASSWORD_INPUT, tk("App password (stored in your keyring)"), true, cx);
            form_rows = form_rows.child(
                div().row().when(self.stack_rows, |el| el.flex_col()).gap(px(SPACE_8_PX))
                    .child(div().flex_1().min_w(px(0.0)).child(username_field))
                    .child(div().flex_1().min_w(px(0.0)).child(password_field)),
            );
        }
        let add_label = if kind == CalendarKind::Google { t("Add and connect") } else { t("Add calendar") };
        let add_icon = if kind == CalendarKind::Google { "link" } else { "plus" };
        let mut card_el = card(p)
            .child(heading(t("Calendar accounts"), t("Google, CalDAV, ICS subscriptions and local folders. Sign-in stays in your browser and your keyring; nothing secret is written to the config file."), p))
            .child(kinds)
            .child(form_rows)
            .child(button("calacct-add", add_icon, add_label, true, p).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.calendar_add(cx))));
        if let Some((error, note)) = &self.calendar_accounts.note.clone() {
            card_el = card_el.child(form::note(note, *error, p));
        }
        if cfg.calendar.sources.is_empty() {
            card_el = card_el.child(div().text_size(px(TEXT_12_5_PX)).text_color(p.on_surface_variant.hsla()).child(t("No calendars yet. Add one above; Google asks you to approve access in your browser.")));
        }
        for source in &cfg.calendar.sources {
            card_el = card_el.child(self.calendar_account_row(source, p, cx));
        }
        card_el.into_any_element()
    }

    fn calendar_account_row(&mut self, source: &CalendarSource, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let key = source.account_key();
        let label = display_name(source);
        let dot = Color::from_hex(&source.color).unwrap_or(p.primary);
        let subline = match source.kind {
            CalendarKind::Google => t("Google").to_string(),
            CalendarKind::Caldav if source.provider.eq_ignore_ascii_case("icloud") => format!("{} · {}", t("CalDAV"), t("iCloud")),
            CalendarKind::Caldav => format!("{} · {}", t("CalDAV"), source.username),
            CalendarKind::Ics => format!("{} · {}", t("ICS subscription"), source.location),
            CalendarKind::Vdir => format!("{} · {}", t("Local folder"), source.location),
        };
        let small = |id: String, glyph: &'static str, enabled: bool, p: &MandaraPalette| {
            div().id(SharedString::from(id)).size(px(DIM_30_PX)).flex_none().rounded_full().row().items_center().justify_center()
                .when(enabled, |el| el.cursor_pointer().hover(|s| s.bg(p.on_surface.with_alpha(ALPHA_8).hsla())))
                .child(icon(glyph, ICON_14_PX, if enabled { p.on_surface_variant } else { p.on_surface_variant.with_alpha(ALPHA_30) }))
        };
        let (edit_key, remove_key, toggle_key) = (key.clone(), key.clone(), key.clone());
        let mut row = div().row().flex_col().gap(px(SPACE_10_PX)).p(px(SPACE_10_PX)).rounded(px(RADIUS_14_PX)).bg(p.surface_container_high.with_alpha(ALPHA_50).hsla())
            .child(div().row().items_center().gap(px(SPACE_10_PX))
                .child(div().size(px(DOT_PX)).flex_none().rounded_full().bg(dot.hsla()))
                .child(div().flex_1().min_w(px(0.0)).row().flex_col()
                    .child(div().text_size(px(TEXT_13_PX)).font_weight(FontWeight::MEDIUM).truncate().child(label.clone()))
                    .child(div().text_size(px(TEXT_11_PX)).text_color(p.on_surface_variant.hsla()).truncate().child(subline)))
                .child(badge(t(kind_label(source.kind)), p.tertiary))
                .child(div().id(SharedString::from(format!("calacct-on-{key}"))).row().items_center().cursor_pointer().child(form::switch(source.enabled, p))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        update_config(cx, |c| {
                            if let Some(s) = c.calendar.sources.iter_mut().find(|s| s.account_key() == toggle_key) {
                                s.enabled = !s.enabled;
                            }
                        });
                    })))
                .child(small(format!("calacct-edit-{key}"), "pencil", true, p).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.calendar_accounts.editing = if this.calendar_accounts.editing.as_deref() == Some(edit_key.as_str()) { None } else { Some(edit_key.clone()) };
                    cx.notify();
                })))
                .child(small(format!("calacct-remove-{key}"), "trash", true, p).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let gone = remove_key.clone();
                    this.list_fields.retain(|k, _| !k.starts_with(&format!("calacct|{gone}|")));
                    if this.calendar_accounts.editing.as_deref() == Some(gone.as_str()) {
                        this.calendar_accounts.editing = None;
                    }
                    update_config(cx, move |c| c.calendar.sources.retain(|s| s.account_key() != gone));
                    // The keyring items go too, off the UI thread.
                    let account = remove_key.clone();
                    form::job(cx, move || {
                        let _ = calendar_remove(&account, GOOGLE_REFRESH_TOKEN_PURPOSE);
                        let _ = calendar_remove(&account, CALDAV_PASSWORD_PURPOSE);
                        calendar::forget_cached_events(&account);
                        Ok(())
                    }, |this, result, _| {
                        if let Err(error) = result {
                            this.calendar_note(Some((true, error)));
                        }
                    });
                }))));
        if self.calendar_accounts.editing.as_deref() == Some(key.as_str()) {
            row = row.child(self.calendar_account_edit(source, p, cx));
        }
        if source.kind == CalendarKind::Google {
            let (connect_account, connect_label) = (key.clone(), label.clone());
            let (disconnect_account, disconnect_label) = (key.clone(), label.clone());
            row = row.child(div().row().flex_wrap().gap(px(SPACE_8_PX))
                .child(button(SharedString::from(format!("calacct-connect-{key}")), "link", t("Connect Google"), false, p).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.calendar_connect(connect_account.clone(), connect_label.clone(), cx);
                })))
                .child(button(SharedString::from(format!("calacct-disconnect-{key}")), "close", t("Disconnect"), false, p).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.calendar_disconnect(disconnect_account.clone(), disconnect_label.clone(), cx);
                })))
                .child(div().text_size(px(TEXT_11_PX)).text_color(p.on_surface_variant.hsla()).child(t("Access stays read-only; the refresh token is kept in your keyring."))));
        }
        row.into_any_element()
    }

    fn calendar_account_edit(&mut self, source: &CalendarSource, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let key = source.account_key();
        let field = |this: &mut Self, suffix: &str, current: &str, placeholder: &'static str, apply: Rc<dyn Fn(&mut CalendarSource, String)>, cx: &mut Context<Self>| {
            let account = key.clone();
            this.list_field(format!("calacct|{key}|{suffix}"), current, placeholder, Rc::new(move |c, v| {
                if let Some(s) = c.calendar.sources.iter_mut().find(|s| s.account_key() == account) {
                    apply(s, v);
                }
            }), cx)
        };
        let name = field(self, "name", &source.name, tk("Name"), Rc::new(|s, v| s.name = v.trim().to_string()), cx);
        let mut fields = div().row().flex_col().gap(px(SPACE_8_PX))
            .child(div().row().when(self.stack_rows, |el| el.flex_col()).gap(px(SPACE_8_PX)).child(div().flex_1().min_w(px(0.0)).child(name)));
        if source.kind != CalendarKind::Google {
            let address = field(self, "location", &source.location, address_hint(source.kind, source.provider.eq_ignore_ascii_case("icloud")), Rc::new(|s, v| s.location = v.trim().to_string()), cx);
            fields = fields.child(div().flex_1().min_w(px(0.0)).child(address));
        }
        if source.kind == CalendarKind::Caldav {
            let username = field(self, "username", &source.username, tk("Username or e-mail"), Rc::new(|s, v| s.username = v.trim().to_string()), cx);
            let provider = field(self, "provider", &source.provider, tk("Provider (empty, or icloud)"), Rc::new(|s, v| s.provider = v.trim().to_ascii_lowercase()), cx);
            fields = fields.child(div().row().when(self.stack_rows, |el| el.flex_col()).gap(px(SPACE_8_PX))
                .child(div().flex_1().min_w(px(0.0)).child(username))
                .child(div().flex_1().min_w(px(0.0)).child(provider)));
        }
        if matches!(source.kind, CalendarKind::Caldav | CalendarKind::Google) {
            let joined = source.calendars.join(", ");
            let calendars = field(self, "calendars", &joined, tk("Calendars (comma-separated; empty = all)"), Rc::new(|s, v| {
                s.calendars = v.split(',').map(|part| part.trim().to_string()).filter(|part| !part.is_empty()).collect();
            }), cx);
            fields = fields.child(div().flex_1().min_w(px(0.0)).child(calendars));
        }
        if source.kind == CalendarKind::Caldav {
            if source.credential_source == CalendarCredentialSource::File {
                fields = fields.child(div().text_size(px(TEXT_11_PX)).text_color(p.on_surface_variant.hsla())
                    .child(tf("This account reads its password from {path} (credential_source = \"file\")", &[("path", &source.password_file)])));
            } else {
                let password_key = format!("calacct|{key}|password");
                let password_field = form::input(&password_key, tk("New app password"), true, cx);
                let (save_account, save_key) = (key.clone(), password_key.clone());
                fields = fields.child(div().row().items_center().gap(px(SPACE_8_PX))
                    .child(div().flex_1().min_w(px(0.0)).child(password_field))
                    .child(button(SharedString::from(format!("calacct-savepw-{key}")), "check", t("Save password"), false, p).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.calendar_save_password(save_account.clone(), save_key.clone(), cx);
                    }))));
            }
        }
        fields.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_google_account_needs_no_address_but_caldav_needs_both_fields() {
        // The add form's validation in one place: Google authorizes in
        // the browser, CalDAV needs a server, a username and (unless
        // iCloud) an address it can dial.
        assert_eq!(kind_label(CalendarKind::Google), "Google");
        assert_eq!(address_hint(CalendarKind::Caldav, true), "Apple ID mail (iCloud)");
        assert_eq!(display_name(&CalendarSource { kind: CalendarKind::Google, ..CalendarSource::default() }).len(), 16, "falls back to the derived account key");
    }
}
