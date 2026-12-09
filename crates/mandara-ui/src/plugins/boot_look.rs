//! Boot look: restyle the boot menu (GRUB, Limine, rEFInd) and the boot
//! splash (Plymouth) with curated open-source themes or your own SVG / PNG
//! (Studio → Themes → Boot, and `boot status|list|install|import|apply|
//! restore`, registered with `system_admin`). Opt-in: switched off,
//! Mandara reads and changes nothing about how the machine boots.
//!
//! Every change goes through `mandara_services::boot`: a plan you see
//! first (`--dry-run`), your approval, backups, the tools' own checkers
//! and one-step Restore.
//!
//! Its panel (`panel open boot-look`) is a read-only stage of that look: a
//! preview of the boot screen built from what this machine boots with, and
//! the facts grouped under it. Changing anything stays in Studio → Themes →
//! Boot, so the panel has no write path of its own.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;

use gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled, Window, div,
    prelude::FluentBuilder as _, px,
};
use mandara_core::{ToGpui, oklab_gradient};
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry};
use mandara_services::boot::detect::{self, Detection, Loader};
use mandara_services::boot::image::{Options, Position, Spinner};
use mandara_services::boot::plan::{self, Approved, LimineStyle, Request, SplashChoice, Staged};
use mandara_services::boot::theme::Kind;
use mandara_services::boot::{catalog, helper, stage};
use mandara_theme::{Color, MandaraPalette};
use serde_json::{Value, json};

use super::fn_view;
use super::panel_fx::{ViewSet, chip, readable, rim};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::tabular_nums;
use crate::icons::icon;
use crate::kit::{icon_button, text, tokens};

pub const ID: &str = "boot-look";
/// Resolution used when none is given (GRUB and Limine menus, the splash).
pub const DEFAULT_SCREEN: (u32, u32) = (1920, 1080);

pub fn register(r: &mut PluginRegistry) {
    r.register(
        PluginManifest::builtin(ID, tk("Boot look"), tk("Restyle the boot menu and the boot splash with popular themes or your own image, with a plan preview, backups and one-step restore"), None).opt_in(),
        |window, cx, panel_cx| {
            let size_cell = Rc::new(Cell::new(gpui::size(px(PANEL_W), px(PANEL_H_LOADING))));
            let view = View { size_cell: size_cell.clone(), panel: panel_cx };
            let panel = fn_view(None, move |palette, window, cx| view.render(palette, window, cx), window, cx);
            PluginInstance { panel: Some(PanelSpec { view: panel, size: size_cell }), ..PluginInstance::empty() }
        },
    );
}

/// Runs `f` on a worker thread and returns the channel its JSON arrives on.
fn job_rx(f: impl FnOnce() -> Result<Value, String> + Send + 'static) -> async_channel::Receiver<Result<String, String>> {
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new().name("mandara-boot".into()).spawn(move || {
        let _ = tx.send_blocking(f().map(|v| match v {
            Value::String(s) => s,
            other => serde_json::to_string_pretty(&other).unwrap_or_default(),
        }));
    });
    rx
}

/// Runs `f` on a worker thread; the command resolves to its JSON.
fn job(f: impl FnOnce() -> Result<Value, String> + Send + 'static) -> Output {
    Output::Pending(job_rx(f))
}

/// `--name value` / `--flag` options after the positional words.
#[derive(Default, Debug, PartialEq)]
pub struct Flags {
    pub words: Vec<String>,
    pub values: Vec<(String, String)>,
    pub switches: Vec<String>,
}

/// Options that take a value.
const VALUED: [&str; 10] = ["--gfxmode", "--background", "--accent", "--spinner", "--scale", "--position", "--screen", "--menu", "--wallpaper", "--branding"];

pub fn flags(raw: &str) -> Result<Flags, String> {
    let mut out = Flags::default();
    let mut it = raw.split_whitespace();
    while let Some(w) = it.next() {
        if VALUED.contains(&w) {
            let v = it.next().ok_or_else(|| tf("{option} needs a value", &[("option", &w)]))?;
            out.values.push((w.to_string(), v.to_string()));
        } else if w.starts_with("--") {
            out.switches.push(w.to_string());
        } else {
            out.words.push(w.to_string());
        }
    }
    Ok(out)
}

impl Flags {
    fn get(&self, name: &str) -> Option<&str> {
        self.values.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    fn has(&self, name: &str) -> bool {
        self.switches.iter().any(|s| s == name)
    }
}

fn rgb(s: &str) -> Result<[u8; 3], String> {
    let s = s.trim_start_matches('#');
    let ok = s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit());
    let byte = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or(0);
    if ok { Ok([byte(0), byte(2), byte(4)]) } else { Err(tf("{value} isn't a colour like 0b1026", &[("value", &s)])) }
}

fn size(s: &str) -> Result<(u32, u32), String> {
    s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).filter(|_| plan::resolution_ok(s)).ok_or_else(|| tf("{value} isn't a resolution like 1920x1080", &[("value", &s)]))
}

/// "Use my image" options from command flags.
pub fn image_options(f: &Flags) -> Result<Options, String> {
    let mut o = Options::default();
    if let Some(v) = f.get("--background") {
        o.background = rgb(v)?;
    }
    if let Some(v) = f.get("--accent") {
        o.accent = rgb(v)?;
    }
    if let Some(v) = f.get("--spinner") {
        o.spinner = Spinner::parse(v).ok_or_else(|| tf("{value} isn't ring, dots or none", &[("value", &v)]))?;
    }
    if let Some(v) = f.get("--scale") {
        o.scale = v.parse().map_err(|_| tf("{value} isn't a number", &[("value", &v)]))?;
    }
    if let Some(v) = f.get("--position") {
        o.position = Position::parse(v).ok_or_else(|| tf("{value} isn't center or upper", &[("value", &v)]))?;
    }
    if f.has("--fill") {
        o.fill = Some(true);
    }
    if f.has("--place") {
        o.fill = Some(false);
    }
    Ok(o.clamped())
}

/// The staged theme a spec names: a catalog id[/variant] or a staged folder
/// name.
fn staged_theme(spec: &str, kind: Kind, env: &stage::Env) -> Result<Staged, String> {
    if let Some((t, v)) = catalog::resolve(spec).filter(|(t, _)| t.kind == kind || (kind == Kind::Grub && t.kind == Kind::Refind)) {
        let k = t.kind;
        return stage::staged(env, k, v.install).map(|dir| Staged { name: v.install.to_string(), dir, include: v.include.map(str::to_string) }).ok_or_else(|| tf("{theme} isn't downloaded yet (run `mandara msg boot install {spec}`)", &[("theme", &t.name), ("spec", &spec)]));
    }
    for k in [kind, Kind::Refind] {
        if let Some(dir) = stage::staged(env, k, spec) {
            let include = (k == Kind::Refind).then(|| catalog::by_install(spec).and_then(|(_, v)| v.include).unwrap_or("theme.conf").to_string());
            return Ok(Staged { name: spec.to_string(), dir, include });
        }
    }
    Err(tf("{theme} isn't downloaded or imported (see `mandara msg boot list`)", &[("theme", &spec)]))
}

/// The request `boot apply <target> <what> [options]` asks for.
pub fn request(target: &str, f: &Flags, det: &Detection, env: &stage::Env, palette: impl Fn(&str) -> Option<mandara_theme::MandaraPalette>) -> Result<Request, String> {
    let what = f.words.first().map(String::as_str).unwrap_or_default();
    match target {
        "menu" => {
            if what.is_empty() {
                return Err(tf("Expected a theme, e.g. {example}", &[("example", &"boot apply menu vimix/2k")]));
            }
            let gfxmode = match f.get("--gfxmode") {
                Some(g) => Some(size(g).map(|_| g.to_string())?),
                None => catalog::resolve(what).and_then(|(_, v)| match v.id {
                    "2k" => Some("2560x1440".to_string()),
                    "4k" => Some("3840x2160".to_string()),
                    "1080p" => Some("1920x1080".to_string()),
                    _ => None,
                }),
            };
            let theme = staged_theme(what, Kind::Grub, env)?;
            Ok(Request::MenuTheme { gfxmode: if theme.include.is_some() { None } else { gfxmode }, theme })
        }
        "splash" => {
            if what.is_empty() {
                return Err(tf("Expected a theme, e.g. {example}", &[("example", &"boot apply splash adi1090x/rings")]));
            }
            let installed = det.plymouth.as_ref().is_some_and(|p| p.installed.iter().any(|n| n == what));
            // A theme you downloaded or made wins over a package's of the same name.
            match staged_theme(what, Kind::Plymouth, env) {
                Ok(s) => Ok(Request::Splash { theme: SplashChoice::Staged(s) }),
                Err(_) if installed => Ok(Request::Splash { theme: SplashChoice::Installed { name: what.to_string() } }),
                Err(e) => Err(e),
            }
        }
        "limine" => {
            let id = if what.is_empty() { "mandara-corniche" } else { what };
            let p = palette(id).ok_or_else(|| tf("{theme} isn't a Mandara theme (see `mandara themes`)", &[("theme", &id)]))?;
            let wallpaper = match f.get("--wallpaper") {
                Some("image") => Some(env.wallpaper()).filter(|w| w.is_file()).ok_or_else(|| tf("Make the wallpaper first: {command}", &[("command", &"mandara msg boot import <image>")]))?.into(),
                Some(path) => Some(PathBuf::from(path)),
                None => None,
            };
            let mut style = LimineStyle::from_palette(&p, wallpaper);
            if let Some(b) = f.get("--branding") {
                style.branding = Some(b.replace('_', " "));
            }
            Ok(Request::LimineStyle { style })
        }
        other => Err(tf("Unknown target {target}; expected menu, splash or limine", &[("target", &other)])),
    }
}

fn plan_json(det: &Detection, plan: &plan::Plan) -> Value {
    json!({
        "bootloader": det.in_use.map(Loader::name),
        "steps": plan.steps.iter().map(|s| json!({ "do": mandara_i18n::tr(s.label()), "detail": s.detail(), "changes": !s.read_only() })).collect::<Vec<_>>(),
        "notes": plan.notes.iter().map(|n| mandara_i18n::tr(n.text()).to_string()).collect::<Vec<_>>(),
        "digest": plan.digest(),
    })
}

/// The `boot status` reply: what this machine boots with and the backups
/// Boot look kept. The panel reads the same facts.
fn status_value() -> Result<Value, String> {
    let det = detect::detect_now();
    let backups: Vec<Value> = helper::records(&mandara_services::boot::Sys::real()).iter().map(|r| json!({ "id": r.id, "what": r.what, "state": r.state })).collect();
    Ok(json!({ "detected": det, "backups": backups }))
}

/// `boot status|list|install|import|apply|restore`.
pub fn register_commands(r: &mut PluginRegistry) {
    r.command(
        ID,
        CommandSpec::new_output("boot status", tk("Which bootloader and splash this machine uses, where their files are, and the backups Boot look kept"), |_, _| Ok(job(status_value))),
    );
    r.command(
        ID,
        CommandSpec::new_output("boot list", tk("The boot theme catalog (licence, pinned download, downloaded) and the splash themes installed here"), |a, _| {
            let only = a.get(0).map(str::to_string);
            Ok(job(move || {
                let env = stage::Env::current();
                let det = detect::detect_now();
                let kinds: &[Kind] = match only.as_deref() {
                    Some("menu") => &[Kind::Grub, Kind::Refind],
                    Some("splash") => &[Kind::Plymouth],
                    _ => &[Kind::Grub, Kind::Refind, Kind::Plymouth],
                };
                let themes: Vec<Value> = catalog::CATALOG
                    .iter()
                    .filter(|t| kinds.contains(&t.kind))
                    .map(|t| {
                        let variants: Vec<Value> = t.variants.iter().map(|v| json!({ "id": format!("{}/{}", t.id, v.id), "installs_as": v.install, "downloaded": stage::staged(&env, t.kind, v.install).is_some(), "download_bytes": v.asset.size, "url": v.asset.url, "sha256": v.asset.sha256 })).collect();
                        json!({ "id": t.id, "name": t.name, "for": t.kind, "author": t.author, "license": t.license, "homepage": t.homepage, "stars": t.stars, "variants": variants })
                    })
                    .collect();
                Ok(json!({ "bootloader": det.in_use.map(Loader::name), "catalog": themes, "splash_installed": det.plymouth.map(|p| p.installed).unwrap_or_default() }))
            }))
        })
        .arg(ArgSpec::optional("what", ArgKind::Enum, tk("menu or splash (default: both)")).choices(&["menu", "splash"])),
    );
    r.command(
        ID,
        CommandSpec::new_output("boot install", tk("Download a catalog boot theme, check its pinned SHA-256 and prepare it in Mandara's cache (nothing on the system changes until you apply it)"), |a, _| {
            let spec = a.get(0).ok_or("expected a theme id, e.g. vimix/2k (see `boot list`)")?.to_string();
            let (theme, variant) = catalog::resolve(&spec).ok_or_else(|| format!("unknown boot theme {spec:?} (see `boot list`)"))?;
            Ok(job(move || {
                let s = stage::stage_catalog(theme, variant, &stage::Env::current(), &|_| {}, &AtomicBool::new(false))?;
                Ok(json!({ "staged": s.name, "dir": s.dir, "apply": format!("mandara msg boot apply {} {spec}", if theme.kind == Kind::Plymouth { "splash" } else { "menu" }) }))
            }))
        })
        .arg(ArgSpec::required("id", ArgKind::String, tk("catalog id[/variant]")))
        .example("boot install adi1090x/rings"),
    );
    r.command(
        ID,
        CommandSpec::new_output("boot import", tk("Prepare a theme from an archive, a folder or an https link (unverified: add --yes), or make a splash, a GRUB theme and a Limine wallpaper from your SVG or PNG"), |a, _| {
            let f = flags(&a.rest(0))?;
            let source = f.words.first().cloned().ok_or("expected a file, folder or https link")?;
            let is_image = ["svg", "png", "jpg", "jpeg", "webp"].iter().any(|x| source.to_ascii_lowercase().ends_with(&format!(".{x}"))) && !source.starts_with("https://");
            let yes = f.has("--yes");
            if is_image {
                let opts = image_options(&f)?;
                let screen = f.get("--screen").map(size).transpose()?.unwrap_or(DEFAULT_SCREEN);
                let menu = f.get("--menu").map(size).transpose()?.unwrap_or(DEFAULT_SCREEN);
                return Ok(job(move || {
                    let made = stage::from_image(std::path::Path::new(&source), &opts, screen, menu, &stage::Env::current())?;
                    Ok(json!({ "splash": made.splash.name, "grub": made.grub.name, "limine_wallpaper": made.wallpaper, "apply": ["mandara msg boot apply splash mandara-splash", "mandara msg boot apply menu mandara-image", "mandara msg boot apply limine <theme> --wallpaper image"] }))
                }));
            }
            Ok(job(move || {
                let got = stage::import(&source, &stage::Env::current(), yes, &AtomicBool::new(false))?;
                Ok(json!({ "staged": got.staged.name, "for": got.kind, "dir": got.staged.dir }))
            }))
        })
        .arg(ArgSpec::required("source", ArgKind::String, tk("archive, folder, https link or image, then options: --yes, --background RRGGBB, --accent RRGGBB, --spinner ring|dots|none, --scale 0.1–0.8, --position center|upper, --fill, --screen WxH, --menu WxH")))
        .example("boot import ~/Pictures/logo.svg --background 0b1026 --spinner ring"),
    );
    r.command(
        ID,
        CommandSpec::new_output("boot apply", tk("Apply a prepared boot menu theme, splash or Limine look with your approval: backs up every file, checks with the tools' own checkers and can be restored; --dry-run shows the plan only"), |a, _| {
            let target = a.get(0).ok_or("expected menu, splash or limine")?.to_string();
            let f = flags(&a.rest(1))?;
            Ok(job(move || {
                let env = stage::Env::current();
                let det = detect::detect_now();
                let req = request(&target, &f, &det, &env, |id| mandara_theme::catalog::find(id).map(|t| t.palette(true)))?;
                let plan = plan::build(&det, &req, None)?;
                if f.has("--dry-run") {
                    return Ok(plan_json(&det, &plan));
                }
                let approved = Approved { digest: plan.digest(), request: req };
                let path = stage::write_request(&env, &approved)?;
                let out = stage::run_admin(&["apply", &path.display().to_string()]);
                let _ = std::fs::remove_file(&path);
                let out = out?;
                if out.ok { Ok(json!({ "applied": true, "backup": out.backup, "message": out.message })) } else { Err(out.message) }
            }))
        })
        .arg(ArgSpec::required("target", ArgKind::Enum, tk("menu, splash or limine")).choices(&["menu", "splash", "limine"]))
        .arg(ArgSpec::optional("theme", ArgKind::String, tk("theme (catalog id[/variant], a prepared or installed name, or a Mandara theme for limine), then --dry-run, --gfxmode WxH, --wallpaper image|PATH, --branding TEXT")))
        .example("boot apply menu vimix/2k --dry-run"),
    );
    r.command(
        ID,
        CommandSpec::new_output("boot restore", tk("Put back what a Boot look apply changed (default: the latest), with your approval; --dry-run lists the files"), |a, _| {
            let f = flags(&a.rest(0))?;
            let id = f.words.first().cloned().unwrap_or_else(|| "latest".into());
            if !(id == "latest" || helper::valid_id(&id)) {
                return Err(tf("{id} isn't a backup (see `boot status`)", &[("id", &id)]));
            }
            Ok(job(move || {
                let sys = mandara_services::boot::Sys::real();
                let record = if id == "latest" { helper::latest(&sys) } else { helper::records(&sys).into_iter().find(|r| r.id == id) }.ok_or("There is nothing to restore")?;
                if f.has("--dry-run") {
                    return Ok(json!({ "backup": record.id, "what": record.what, "files": record.files.iter().map(|f| &f.path).collect::<Vec<_>>(), "folders_removed": record.dirs.iter().map(|d| &d.path).collect::<Vec<_>>(), "rebuilt": record.regenerate.iter().map(|s| s.detail()).collect::<Vec<_>>() }));
                }
                let out = stage::run_admin(&["restore", &record.id])?;
                if out.ok { Ok(json!({ "restored": out.backup, "message": out.message })) } else { Err(out.message) }
            }))
        })
        .arg(ArgSpec::optional("backup", ArgKind::String, tk("latest (default) or a backup id from `boot status`, then --dry-run")))
        .example("boot restore latest --dry-run"),
    );
}

// ── Panel ────────────────────────────────────────────────────────────────
//
// Material 3 Expressive: the preview of the boot screen is the hero (one
// tonal card), the facts are grouped rows without dividers, and the header's
// glyph seat carries the one strong tone. Everything here is read-only; the
// filled action opens Studio → Themes → Boot.

const PANEL_W: f32 = 356.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Outer cards: their Material Expressive radius and padding, and the gap
/// between a card's parts.
const CARD_RADIUS: f32 = 20.0;
const CARD_PAD: f32 = tokens::LG;
const CARD_GAP: f32 = tokens::SM;
/// The grouped facts card: tighter padding and the gap between its rows.
const GROUP_PAD: f32 = tokens::MD;
const GROUP_GAP: f32 = tokens::SM;
/// Radius of a nested block (an icon seat, the preview screen).
const INNER_RADIUS: f32 = tokens::MD + 2.0;
/// A seat's glyph as a share of the seat's side.
const SEAT_GLYPH_SHARE: f32 = 0.48;

/// The header: its height, glyph seat and the gap to the titles.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = tokens::MD;
/// A fact row: its height, icon seat and label gap.
const ROW_H: f32 = 48.0;
const ROW_SEAT: f32 = 36.0;
const ROW_GAP: f32 = tokens::SM;

/// The preview screen inside the hero card: its height, padding, and the
/// angle of the tonal gradient that stands for the screen.
const SCREEN_H: f32 = 136.0;
const SCREEN_PAD: f32 = tokens::LG;
const SCREEN_ANGLE_DEG: f32 = 180.0;
/// The stage's text leading: tight, so the boot screen stays one calm block.
const STAGE_LEADING: f32 = 1.2;
/// The waiting dots under the preview: their size, gap, count and the alpha
/// of the ones not leading.
const SPINNER_DOT: f32 = 6.0;
const SPINNER_GAP: f32 = tokens::XS;
const SPINNER_DOTS: usize = 3;
const SPINNER_REST_ALPHA: f32 = 0.32;
/// The loading stage's placeholder bars: the big line's width and height,
/// the supporting line's, and the alpha of both.
const SKELETON_BIG: (f32, f32) = (120.0, 14.0);
const SKELETON_SMALL: (f32, f32) = (76.0, 8.0);
const SKELETON_ALPHA: f32 = 0.08;

/// The primary action: its height and glyph.
const ACTION_H: f32 = 44.0;
const ACTION_ICON: f32 = 16.0;
/// The retry button beside a failed read.
const RETRY_BTN: f32 = 36.0;

/// Studio's page for the boot look (`mandara studio themes boot`).
const STUDIO_BOOT: &str = "themes/boot";

/// Hero card height: its padding around the screen.
const HERO_H: f32 = CARD_PAD * 2.0 + SCREEN_H;
/// The facts card height: three rows.
const ROWS_H: f32 = GROUP_PAD * 2.0 + ROW_H * 3.0 + GROUP_GAP * 2.0;
/// The panel's height before the read lands (header and the stage).
const PANEL_H_LOADING: f32 = PAD * 2.0 + HEADER_H + GAP + HERO_H;

/// A wrapped note line's leading and height, how many characters fit a line
/// (a conservative average across scripts) and the most lines reserved.
const NOTE_LEADING: f32 = 1.5;
const NOTE_LINE_H: f32 = 18.0;
const NOTE_CHARS_PER_LINE: f32 = 30.0;
const NOTE_MAX_LINES: usize = 5;
/// Longest error text the panel draws (what [`NOTE_MAX_LINES`] reserves).
const ERROR_MAX_CHARS: usize = 150;

/// What the panel knows about this machine's boot, read from the same
/// `boot status` reply the command returns.
#[derive(Clone, Debug, Default, PartialEq)]
struct Boot {
    /// Why the bootloader is unknown, when it is.
    evidence: String,
    /// The bootloader in use (`grub`, `limine`, `refind`, `systemd-boot`).
    loader: Option<String>,
    plymouth: bool,
    /// The Plymouth theme in effect.
    splash: Option<String>,
    screen: Option<(u32, u32)>,
    /// GRUB's menu is configured never to show.
    menu_hidden: bool,
    /// GRUB's theme in effect.
    menu_theme: Option<String>,
    /// Backups Boot look kept, newest first.
    backups: usize,
    latest: Option<String>,
}

impl Boot {
    /// Reads the panel's facts from a `boot status` reply.
    fn from_status(status: &Value) -> Self {
        fn text(v: Option<&Value>) -> Option<String> {
            v.and_then(Value::as_str).map(str::to_string)
        }
        fn flag(v: Option<&Value>) -> Option<bool> {
            v.and_then(Value::as_bool)
        }
        let nothing = Value::Null;
        let det = status.get("detected").unwrap_or(&nothing);
        let backups = status.get("backups").and_then(Value::as_array);
        Self {
            evidence: text(det.get("evidence")).unwrap_or_default(),
            loader: text(det.get("in_use")),
            plymouth: det.get("plymouth").is_some_and(|v| !v.is_null()),
            splash: text(det.pointer("/plymouth/current")),
            screen: det.get("screen").and_then(Value::as_array).and_then(|a| Some((a.first()?.as_u64()? as u32, a.get(1)?.as_u64()? as u32))),
            menu_hidden: flag(det.pointer("/grub/current/menu_hidden")).unwrap_or(false),
            menu_theme: text(det.pointer("/grub/current/theme")),
            backups: backups.map_or(0, |b| b.len()),
            latest: backups.and_then(|b| b.first()).and_then(|b| text(b.get("id"))),
        }
    }

    fn is_systemd_boot(&self) -> bool {
        self.loader.as_deref() == Some("systemd-boot")
    }
}

/// The panel's read of `boot status`: one background run when it first
/// shows (and again on Retry), dropped with the panel.
#[derive(Clone, Default)]
enum Load {
    #[default]
    Loading,
    Ready(Boot),
    Failed(String),
}

#[derive(Default)]
struct Live {
    load: Load,
    /// A read was started (done, running, or failed).
    started: bool,
    views: ViewSet,
}

thread_local! {
    static LIVE: Rc<RefCell<Live>> = Rc::new(RefCell::new(Live::default()));
}

fn live() -> Rc<RefCell<Live>> {
    LIVE.with(|l| l.clone())
}

/// Starts the background read unless one already ran or is running.
fn start_load(l: &Rc<RefCell<Live>>, cx: &mut App) {
    {
        let mut lb = l.borrow_mut();
        if lb.started {
            return;
        }
        lb.started = true;
        lb.load = Load::Loading;
    }
    let rx = job_rx(status_value);
    let state = l.clone();
    cx.spawn(async move |cx| {
        let result = rx.recv().await;
        let views = {
            let mut lb = state.borrow_mut();
            lb.load = match result {
                Ok(Ok(reply)) => serde_json::from_str::<Value>(&reply).map(|v| Load::Ready(Boot::from_status(&v))).unwrap_or_else(|e| Load::Failed(e.to_string())),
                Ok(Err(error)) => Load::Failed(error),
                Err(_) => Load::Failed(t("Couldn't load this").to_string()),
            };
            lb.views.clone()
        };
        views.notify_async(cx);
    })
    .detach();
}

/// Reads again after a failure (the failed read is done by then), showing
/// the loading stage at once.
fn retry(l: &Rc<RefCell<Live>>, cx: &mut App) {
    l.borrow_mut().started = false;
    start_load(l, cx);
    let views = l.borrow().views.clone();
    views.notify(cx);
}

struct View {
    size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>,
    /// The panel's morph progress, for the staggered entrance.
    panel: PanelCx,
}

impl View {
    fn render(&self, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
        let l = live();
        l.borrow().views.track(window);
        start_load(&l, cx);
        let load = l.borrow().load.clone();
        let (support, body_h, note) = match &load {
            Load::Loading => (t("Looking at how this machine boots…").to_string(), HERO_H, None),
            Load::Failed(error) => {
                let note = crate::kit::ellipsize(error, ERROR_MAX_CHARS);
                (t("Couldn't load this").to_string(), note_h(&note), Some(note))
            }
            Load::Ready(_) => (t("Your boot").to_string(), HERO_H + GAP + ROWS_H + GAP + ACTION_H, None),
        };
        self.size_cell.set(gpui::size(px(PANEL_W), px(PAD * 2.0 + HEADER_H + GAP + body_h)));
        div()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .child(crate::kit::reveal(&self.panel, 0, panel_header(support, palette)))
            .child(crate::kit::reveal(
                &self.panel,
                1,
                match &load {
                    Load::Loading => loading_stage(palette),
                    Load::Failed(_) => error_card(note.as_deref().unwrap_or_default(), palette),
                    Load::Ready(boot) => ready_body(boot, palette),
                },
            ))
            .into_any_element()
    }
}

/// The header: a glyph seat in the one strong tone, the title and the
/// supporting line.
fn panel_header(support: String, palette: &MandaraPalette) -> Div {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(seat("power", HEADER_SEAT, palette.primary_container, readable(palette.primary, palette)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(palette.on_surface.hsla()).child(t("Boot look")))
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(support)),
        )
}

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in `ink`
/// at [`SEAT_GLYPH_SHARE`] of its side.
fn seat(glyph: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(glyph, side * SEAT_GLYPH_SHARE, ink))
}

/// A tonal card: the shared card designs over a flat palette fill, without
/// the glass sheen (the same calm surface the dashboard panels use).
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(palette), palette)
}

/// The panel's content once the read landed: the hero stage, the grouped
/// facts and the way into Studio.
fn ready_body(boot: &Boot, palette: &MandaraPalette) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(GAP))
        .child(stage_card(boot, palette))
        .child(facts_card(boot, palette))
        .child(studio_action(palette))
        .into_any_element()
}

/// The screen the preview is drawn on: a tonal gradient with the stage's own
/// padding, so both states share one silhouette.
fn screen_shell(palette: &MandaraPalette) -> Div {
    div()
        .h(px(SCREEN_H))
        .w_full()
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .p(px(SCREEN_PAD))
        .flex()
        .flex_col()
        .bg(oklab_gradient(SCREEN_ANGLE_DEG, palette.surface_dim, palette.surface_base))
}

/// The stage's top line: a Preview chip and, when known, the screen's size.
fn stage_top(resolution: Option<String>, palette: &MandaraPalette) -> Div {
    div()
        .row()
        .items_center()
        .justify_between()
        .child(chip("image", t("Preview"), readable(palette.primary, palette), palette))
        .when_some(resolution, |el, r| {
            el.child(div().font_features(tabular_nums()).text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(ltr_isolate(&r)))
        })
}

/// The stage's middle: the boot screen's big line, its supporting line and
/// the waiting dots.
fn stage_center(big: String, small: String, live: bool, palette: &MandaraPalette) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(CARD_GAP))
        .child(div().text_size(px(text::HEADLINE)).line_height(gpui::relative(STAGE_LEADING)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(big))
        .child(div().text_size(px(text::BODY_S)).line_height(gpui::relative(STAGE_LEADING)).text_color(palette.on_surface_variant.hsla()).child(small))
        .child(spinner(live, palette))
}

/// The boot's waiting dots: the leading one lit once there is something.
fn spinner(live: bool, palette: &MandaraPalette) -> Div {
    let rest = palette.on_surface_variant.with_alpha(SPINNER_REST_ALPHA);
    div().row().items_center().gap(px(SPINNER_GAP)).children((0..SPINNER_DOTS).map(move |i| {
        let ink = if i == 0 && live { palette.primary } else { rest };
        div().size(px(SPINNER_DOT)).rounded_full().bg(ink.hsla())
    }))
}

/// The hero while the facts load: the screen with placeholder bars, no text
/// pretending to be a value.
fn loading_stage(palette: &MandaraPalette) -> AnyElement {
    let bar = |(w, h): (f32, f32)| div().w(px(w)).h(px(h)).rounded_full().bg(palette.on_surface.with_alpha(SKELETON_ALPHA).hsla());
    tonal_card(palette.surface_container_low, palette)
        .p(px(CARD_PAD))
        .child(
            screen_shell(palette).child(stage_top(None, palette)).child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(CARD_GAP))
                    .child(bar(SKELETON_BIG))
                    .child(bar(SKELETON_SMALL))
                    .child(spinner(false, palette)),
            ),
        )
        .into_any_element()
}

/// The hero: the boot screen as this machine has it, on one tonal stage.
fn stage_card(boot: &Boot, palette: &MandaraPalette) -> AnyElement {
    let big = if boot.plymouth { t("Splash") } else { t("Boot menu") };
    let small = match (&boot.splash, boot.plymouth) {
        (Some(theme), _) => tf("Plymouth · {theme}", &[("theme", theme)]),
        (None, true) => t("Default").to_string(),
        (None, false) => t("No Plymouth").to_string(),
    };
    let resolution = boot.screen.map(|(w, h)| format!("{w}×{h}"));
    tonal_card(palette.surface_container_low, palette)
        .p(px(CARD_PAD))
        .child(screen_shell(palette).child(stage_top(resolution, palette)).child(stage_center(big.to_string(), small, true, palette)))
        .into_any_element()
}

/// The facts, grouped in one card: the menu, the splash and the backups.
fn facts_card(boot: &Boot, palette: &MandaraPalette) -> AnyElement {
    tonal_card(palette.surface_container_low, palette)
        .p(px(GROUP_PAD))
        .flex()
        .flex_col()
        .gap(px(GROUP_GAP))
        .child(menu_row(boot, palette))
        .child(splash_row(boot, palette))
        .child(backups_row(boot, palette))
        .into_any_element()
}

fn menu_row(boot: &Boot, palette: &MandaraPalette) -> Div {
    let support = if boot.loader.is_none() {
        let why = if boot.evidence.is_empty() { t("Unknown") } else { boot.evidence.as_str() };
        Some(tf("Mandara can't tell which bootloader starts this machine ({why}), so the menu can't be changed safely. The splash still can.", &[("why", &why)]))
    } else if boot.is_systemd_boot() {
        Some(t("systemd-boot has no themes or colours, so only the splash can change.").to_string())
    } else if boot.menu_hidden {
        Some(t("GRUB's menu is hidden on this system (GRUB_TIMEOUT_STYLE=hidden or GRUB_TIMEOUT=0): the theme shows when you hold Shift or press Esc while it starts.").to_string())
    } else {
        boot.menu_theme.clone()
    };
    let trailing = if boot.loader.is_none() {
        chip("alert", t("Unknown"), readable(palette.warning_amber, palette), palette)
    } else if boot.menu_theme.is_some() {
        chip("check", t("Installed"), readable(palette.success_emerald, palette), palette)
    } else {
        chip("monitor", t("Default"), palette.on_surface_variant, palette)
    };
    fact_row("monitor", t("Boot menu"), support, trailing, palette)
}

fn splash_row(boot: &Boot, palette: &MandaraPalette) -> Div {
    let support = match (&boot.splash, boot.plymouth) {
        (Some(theme), _) => tf("Plymouth · {theme}", &[("theme", theme)]),
        (None, true) => t("Default").to_string(),
        (None, false) => t("No Plymouth").to_string(),
    };
    let trailing = if boot.plymouth {
        chip("check", t("Installed"), readable(palette.success_emerald, palette), palette)
    } else {
        chip("close", t("Not installed"), palette.on_surface_variant, palette)
    };
    fact_row("image", t("Splash"), Some(support), trailing, palette)
}

fn backups_row(boot: &Boot, palette: &MandaraPalette) -> Div {
    let support = boot.latest.clone().unwrap_or(t("Nothing to show").to_string());
    let trailing = if boot.backups > 0 {
        chip("undo", boot.backups.to_string(), palette.primary, palette)
    } else {
        chip("minus", t("None"), palette.on_surface_variant, palette)
    };
    fact_row("undo", t("Backups"), Some(support), trailing, palette)
}

/// One fact: its seat, a title and supporting line, and a trailing value.
fn fact_row(glyph: &'static str, title: &'static str, support: Option<String>, trailing: impl IntoElement, palette: &MandaraPalette) -> Div {
    div()
        .h(px(ROW_H))
        .row()
        .items_center()
        .gap(px(ROW_GAP))
        .child(seat(glyph, ROW_SEAT, palette.surface_container_high, palette.on_surface_variant))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).truncate().child(title))
                .when_some(support, |el, s| el.child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(s))),
        )
        .child(trailing)
}

/// The one filled action: every change happens on Studio's Boot page.
fn studio_action(palette: &MandaraPalette) -> AnyElement {
    let fill = palette.primary;
    let ink = palette.on_primary;
    let hover = fill.mix(ink, crate::kit::alpha::HOVER_FILLED);
    div()
        .id("boot-studio")
        .focusable()
        .tab_index(0)
        .h(px(ACTION_H))
        .w_full()
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .justify_center()
        .gap(px(tokens::SM))
        .cursor_pointer()
        .bg(fill.hsla())
        .text_color(ink.hsla())
        .text_size(px(text::BODY))
        .font_weight(FontWeight::SEMIBOLD)
        .hover(move |s| s.bg(hover.hsla()))
        .child(icon("sliders", ACTION_ICON, ink))
        .child(t("Open in Studio"))
        .on_click(|_, _, cx| crate::state::open_studio_at(Some(STUDIO_BOOT.into()), cx))
        .into_any_element()
}

/// The read failed: what happened, in full, and a way to try again.
fn error_card(error: &str, palette: &MandaraPalette) -> AnyElement {
    tonal_card(palette.surface_container_low, palette)
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(CARD_GAP))
        .child(
            div()
                .h(px(ROW_H))
                .row()
                .items_center()
                .gap(px(ROW_GAP))
                .child(seat("alert", ROW_SEAT, palette.surface_container_high, readable(palette.warning_amber, palette)))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).child(t("Couldn't load this")))
                .child(icon_button("boot-panel-retry", "refresh", RETRY_BTN, palette.primary, Some(palette.surface_container_high), |_, cx| retry(&live(), cx))),
        )
        .child(div().text_size(px(text::BODY_S)).line_height(gpui::relative(NOTE_LEADING)).text_color(palette.on_surface_variant.hsla()).child(error.to_string()))
        .into_any_element()
}

/// Estimated lines of a note at [`NOTE_CHARS_PER_LINE`].
fn note_lines(body: &str) -> usize {
    ((body.chars().count() as f32 / NOTE_CHARS_PER_LINE).ceil() as usize).clamp(1, NOTE_MAX_LINES)
}

/// The error card's height for a note: its padding, title row, the gap and
/// the wrapped lines, so the sized panel never cuts the reason off.
fn note_h(body: &str) -> f32 {
    CARD_PAD * 2.0 + ROW_H + CARD_GAP + note_lines(body) as f32 * NOTE_LINE_H
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_split_words_values_and_switches() {
        let f = flags("logo.svg --background 0b1026 --dry-run --spinner dots").unwrap();
        assert_eq!(f.words, ["logo.svg"]);
        assert_eq!(f.get("--background"), Some("0b1026"));
        assert!(f.has("--dry-run") && !f.has("--yes"));
        assert!(flags("--scale").is_err());
        let o = image_options(&flags("--background #101418 --scale 9 --position upper --spinner none").unwrap()).unwrap();
        assert_eq!((o.background, o.scale, o.position, o.spinner), ([0x10, 0x14, 0x18], 0.8, Position::Upper, Spinner::None));
        assert!(image_options(&flags("--background red").unwrap()).is_err());
        assert!(image_options(&flags("--spinner swirl").unwrap()).is_err());
        assert!(size("1920x1080").is_ok() && size("19x10").is_err() && size("big").is_err());
    }

    #[test]
    fn apply_requests_follow_what_is_prepared() {
        let dir = tempfile::tempdir().unwrap();
        let env = stage::Env::under(dir.path());
        let det = Detection::unsupported();
        let none = |_: &str| None;
        assert!(request("menu", &flags("vimix/2k").unwrap(), &det, &env, none).unwrap_err().contains("isn't downloaded"));
        let staged = env.stage(Kind::Grub).join("mandara-vimix-2k");
        std::fs::create_dir_all(&staged).unwrap();
        let Request::MenuTheme { theme, gfxmode } = request("menu", &flags("vimix/2k").unwrap(), &det, &env, none).unwrap() else { panic!() };
        assert_eq!((theme.name.as_str(), gfxmode.as_deref()), ("mandara-vimix-2k", Some("2560x1440")), "the theme's own resolution");
        let Request::MenuTheme { gfxmode, .. } = request("menu", &flags("mandara-vimix-2k --gfxmode 1920x1080").unwrap(), &det, &env, none).unwrap() else { panic!() };
        assert_eq!(gfxmode.as_deref(), Some("1920x1080"));
        assert!(request("limine", &flags("nope").unwrap(), &det, &env, none).is_err());
        let p = mandara_theme::catalog::builtin()[0].palette(true);
        let Request::LimineStyle { style } = request("limine", &flags("x --branding My_Machine").unwrap(), &det, &env, |_| Some(p.clone())).unwrap() else { panic!() };
        assert_eq!(style.branding.as_deref(), Some("My Machine"));
        assert!(request("kernel", &flags("x").unwrap(), &det, &env, none).is_err());
    }

    /// The panel reads the facts it draws from the very reply `boot status`
    /// returns: the splash in effect, the screen, the menu theme and the
    /// newest backup.
    #[test]
    fn the_panel_reads_boot_status() {
        let status = json!({
            "detected": {
                "supported": true,
                "in_use": "grub",
                "evidence": "EFI variable",
                "plymouth": { "current": "rings", "installed": ["rings"], "in_initramfs": true },
                "screen": [2560, 1440],
                "grub": { "current": { "menu_hidden": false, "theme": "/boot/grub/themes/vimix" } }
            },
            "backups": [{ "id": "b1", "what": "menu", "state": "ok" }]
        });
        let boot = Boot::from_status(&status);
        assert_eq!(boot.loader.as_deref(), Some("grub"));
        assert_eq!(boot.splash.as_deref(), Some("rings"));
        assert_eq!(boot.screen, Some((2560, 1440)));
        assert_eq!(boot.menu_theme.as_deref(), Some("/boot/grub/themes/vimix"));
        assert_eq!((boot.backups, boot.latest.as_deref()), (1, Some("b1")));
        assert!(boot.plymouth && !boot.is_systemd_boot());
        // A machine with nothing detected still has a designed state.
        let empty = Boot::from_status(&json!({ "detected": { "supported": false }, "backups": [] }));
        assert_eq!((empty.loader, empty.splash, empty.screen, empty.backups), (None, None, None, 0));
    }
}
