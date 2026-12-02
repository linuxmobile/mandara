//! `cargo xtask resource-check <BIN> [config.toml]`: the resource budget of
//! a Mandara binary (docs/releasing.md, "Resource budget").
//!
//! Runs the shell in a throw-away headless compositor session — its own runtime
//! dir, session bus and XDG dirs, and a dead system bus so nothing reaches
//! the real NetworkManager / logind — lets it settle, then checks resident
//! memory, anonymous memory, threads, idle CPU and that no OpenGL driver was
//! loaded on a Vulkan machine. Exit status 1 when over budget.
//!
//! The compositor is MangoWM by default; `--compositor umbriel` runs the same
//! binary under Umbriel instead (`RESOURCE_CHECK_COMPOSITOR` does the same),
//! for comparing the shell across compositors. Both are wlroots sessions, so
//! the isolation is identical.
//!
//! The budgets were calibrated on the design machine (discrete RX 9070 XT,
//! 41–51 MiB resident). Resident size is *not* portable: the same binary on an
//! AMD iGPU maps ~50 MiB of Vulkan driver and shader compiler, so a machine
//! with an integrated GPU reads 90 MiB higher with identical shell behaviour.
//! Anonymous memory, threads and idle CPU are the portable gates; read RSS
//! against `RSS_MAX_KIB` for your own machine (docs/releasing.md).
//!
//! Budgets (override through the environment): `RSS_MAX_KIB`,
//! `ANON_MAX_KIB`, `THREADS_MAX`, `CPU_MAX_PCT`. `SETTLE_SECS` (default 180)
//! and `CPU_SECS` (60). Needs the chosen compositor and `dbus-daemon`;
//! `WLR_RENDER_DRM_DEVICE` picks the GPU. `MESA_CACHE` (default
//! `~/.cache/mandara-resource-check`) keeps the shader cache.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Duration;

use crate::headless::{self, DEAD_SYSTEM_BUS, SESSION_VARS};
use crate::proc::{self, Lifetime};
use crate::{EXIT_FAILURE, Result};

/// Default budgets, overridable through the environment.
const RSS_MAX_KIB: &str = "65536";
const ANON_MAX_KIB: &str = "28672";
const THREADS_MAX: &str = "32";
const CPU_MAX_PCT: &str = "0.5";
/// Seconds the shell settles before measuring.
const SETTLE_SECS: &str = "180";
/// Seconds over which idle CPU is averaged.
const CPU_SECS: &str = "60";
/// The headless output: 4K at 144 Hz, scale 1.5.
const OUTPUT: (u32, u32, u32, f64) = (3840, 2160, 144, 1.5);

/// Output size override for the headless session, `WIDTHxHEIGHT[@REFRESH]`.
///
/// The default is a 4K panel, which is what the budget was set against; smaller
/// outputs measure how much of the resident size is surface allocation rather
/// than the shell's own state.
const OUTPUT_SPEC: &str = "RESOURCE_CHECK_OUTPUT";

/// Output scale override for the headless session.
const OUTPUT_SCALE: &str = "RESOURCE_CHECK_SCALE";

/// Which compositor host the session, when `--compositor` is not passed.
const COMPOSITOR_ENV: &str = "RESOURCE_CHECK_COMPOSITOR";

/// The compositors this check can host the shell in. Both are wlroots
/// compositors, so a headless backend isolates the session the same way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Host {
    Mango,
    Umbriel,
}

impl Host {
    fn parse(name: &str) -> Result<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "mango" | "mangowm" => Ok(Host::Mango),
            "umbriel" => Ok(Host::Umbriel),
            other => Err(format!("{other}: host must be mango or umbriel")),
        }
    }

    fn program(self) -> &'static str {
        match self {
            Host::Mango => "mango",
            Host::Umbriel => "umbriel",
        }
    }

    fn desktop(self) -> &'static str {
        match self {
            Host::Mango => "mango",
            Host::Umbriel => "Umbriel",
        }
    }

    /// Whether `RESOURCE_CHECK_OUTPUT` reaches this host's headless output.
    ///
    /// Umbriel's headless backend applies its own mode (1280x720) and its IPC
    /// takes no mode for it, so the size override cannot be honoured there.
    fn honours_output(self) -> bool {
        matches!(self, Host::Mango)
    }
}
/// The compositor's renderer and GPU unless the environment picks others.
const DEFAULT_RENDERER: &str = "gles2";
const DEFAULT_DRM_DEVICE: &str = "/dev/dri/renderD128";
/// Log lines shown when the shell exits early.
const LOG_TAIL: usize = 20;
/// Mode of the private runtime dir.
const RUNTIME_MODE: u32 = 0o700;
/// Percent.
const PERCENT: f64 = 100.0;
/// Largest mappings listed when the resident size is over budget.
const MAPPINGS_SHOWN: usize = 6;
/// What a mapping without a path is called in the breakdown.
const ANON_MAPPING: &str = "[anon]";

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| default.to_string())
}

/// Creates a fresh directory `<base>.<unique>`.
fn unique_dir(base: &str) -> Result<PathBuf> {
    let pid = std::process::id();
    for n in 0u32.. {
        let dir = PathBuf::from(format!("{base}.{pid}{n}"));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        }
    }
    unreachable!("u32 range exhausted")
}

/// Splits arguments into positional ones and `--flag value` / `--flag=value`
/// pairs. Unknown flags are refused so a typo cannot silently change nothing.
fn split_flags(args: &[String]) -> Result<(Vec<String>, BTreeMap<String, String>)> {
    const FLAGS: [&str; 1] = ["compositor"];
    let mut positional = Vec::new();
    let mut flags = BTreeMap::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let Some(flag) = arg.strip_prefix("--") else {
            positional.push(arg.clone());
            continue;
        };
        let (name, value) = match flag.split_once('=') {
            Some((name, value)) => (name, value.to_string()),
            None => (flag, rest.next().cloned().ok_or_else(|| format!("--{flag}: a value follows it"))?),
        };
        if !FLAGS.contains(&name) {
            return Err(format!("--{name}: unknown flag"));
        }
        flags.insert(name.to_string(), value);
    }
    Ok((positional, flags))
}

/// Resident kilobytes per mapping, most expensive first, from an `smaps` dump.
///
/// Names collapse to the file, or `[anon]` for anonymous mappings, so the
/// output answers "where did the resident size go" without a profiler.
fn mapping_totals(smaps: &str) -> Vec<(u64, String)> {
    let mut totals: BTreeMap<String, u64> = BTreeMap::new();
    let mut current = ANON_MAPPING.to_string();
    for line in smaps.lines() {
        if let Some(name) = mapping_header(line) {
            current = name;
            continue;
        }
        if let Some(kib) = line.strip_prefix("Rss:").and_then(|k| k.split_whitespace().next()).and_then(|k| k.parse::<u64>().ok()) {
            *totals.entry(current.clone()).or_default() += kib;
        }
    }
    let mut rows: Vec<(u64, String)> = totals.into_iter().map(|(name, kib)| (kib, name)).collect();
    rows.sort_by(|a, b| b.cmp(a));
    rows
}

/// The mapping name when `line` is an `smaps` header (`RANGE PERMS … PATH`).
fn mapping_header(line: &str) -> Option<String> {
    let mut fields = line.split_whitespace();
    let range = fields.next()?;
    let (start, end) = range.split_once('-')?;
    let hex = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit());
    if !hex(start) || !hex(end) {
        return None;
    }
    // range is consumed; skip perms, offset, dev and inode.
    Some(fields.nth(4).map_or_else(|| ANON_MAPPING.to_string(), |p| p.rsplit('/').next().unwrap_or(p).to_string()))
}

/// The headless output, from the environment when it is set.
fn output() -> Result<(u32, u32, u32, f64)> {
    let spec = env_or(OUTPUT_SPEC, &format!("{}x{}@{}", OUTPUT.0, OUTPUT.1, OUTPUT.2));
    let scale = env_or(OUTPUT_SCALE, &OUTPUT.3.to_string());
    parse_output(&spec, &scale)
}

/// Parses `WIDTHxHEIGHT[@REFRESH]` and a scale.
///
/// A zero width or height is refused: layer surfaces are never sized from 0
/// (it is a viewport protocol error), so a typo must not reach the compositor.
fn parse_output(spec: &str, scale: &str) -> Result<(u32, u32, u32, f64)> {
    let invalid = || format!("{OUTPUT_SPEC}={spec} {OUTPUT_SCALE}={scale}: expected WIDTHxHEIGHT[@REFRESH] and a positive scale");
    let (size, refresh) = spec.split_once('@').map_or((spec, None), |(s, r)| (s, Some(r)));
    let (w, h) = size.split_once('x').ok_or_else(invalid)?;
    let w: u32 = w.trim().parse().map_err(|_| invalid())?;
    let h: u32 = h.trim().parse().map_err(|_| invalid())?;
    let refresh = match refresh {
        Some(r) => r.trim().parse().map_err(|_| invalid())?,
        None => OUTPUT.2,
    };
    let scale: f64 = scale.trim().parse().map_err(|_| invalid())?;
    if w == 0 || h == 0 || refresh == 0 || !scale.is_finite() || scale <= 0.0 {
        return Err(invalid());
    }
    Ok((w, h, refresh, scale))
}

/// The session's children and directories, torn down on drop (also on
/// error paths). Children also die with this process (`Lifetime::Bound`).
struct Session {
    work: PathBuf,
    runtime: PathBuf,
    children: Vec<Child>,
}

impl Drop for Session {
    fn drop(&mut self) {
        for child in self.children.iter_mut().rev() {
            proc::stop_child(child);
        }
        let _ = std::fs::remove_dir_all(&self.work);
        let _ = std::fs::remove_dir_all(&self.runtime);
    }
}

/// `resource-check` entry point.
pub fn resource_check(args: &[String]) -> Result<()> {
    if !run(args)? {
        std::process::exit(EXIT_FAILURE);
    }
    Ok(())
}

fn run(args: &[String]) -> Result<bool> {
    let usage = || "usage: cargo xtask resource-check BIN [config.toml] [--compositor mango|umbriel]".to_string();
    let (positional, flags) = split_flags(args)?;
    let bin = std::fs::canonicalize(positional.first().ok_or_else(usage)?).map_err(|e| format!("{}: {e}", positional[0]))?;
    let config = positional.get(1).map(PathBuf::from);
    let host = Host::parse(&flags.get("compositor").cloned().unwrap_or_else(|| env_or(COMPOSITOR_ENV, "mango")))?;
    let rss_max = env_or("RSS_MAX_KIB", RSS_MAX_KIB);
    let anon_max = env_or("ANON_MAX_KIB", ANON_MAX_KIB);
    let threads_max = env_or("THREADS_MAX", THREADS_MAX);
    let cpu_max = env_or("CPU_MAX_PCT", CPU_MAX_PCT);
    let settle: u64 = env_or("SETTLE_SECS", SETTLE_SECS).parse().map_err(|e| format!("SETTLE_SECS: {e}"))?;
    let cpu_secs: u64 = env_or("CPU_SECS", CPU_SECS).parse().map_err(|e| format!("CPU_SECS: {e}"))?;

    // Mesa's shader cache persists between runs: a cold cache makes the
    // driver start extra disk-cache threads (10 instead of 4) that a real
    // session, whose cache is warm, never has. Run twice after a driver
    // update.
    let home = std::env::var("HOME").map_err(|_| "HOME is not set")?;
    let cache_home = std::env::var("XDG_CACHE_HOME").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| format!("{home}/.cache"));
    let mesa_cache = env_or("MESA_CACHE", &format!("{cache_home}/mandara-resource-check"));
    std::fs::create_dir_all(&mesa_cache).map_err(|e| format!("{mesa_cache}: {e}"))?;

    // The Wayland socket path must stay under 108 bytes: a short runtime dir.
    let tmp = std::env::var("TMPDIR").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/tmp".into());
    let work = unique_dir(&format!("{tmp}/mandara-rc"))?;
    let runtime = match unique_dir("/tmp/mrc") {
        Ok(r) => r,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&work);
            return Err(e);
        }
    };
    let mut session = Session { work: work.clone(), runtime: runtime.clone(), children: Vec::new() };
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(RUNTIME_MODE)).map_err(|e| e.to_string())?;
    let h = work.join("home");
    for d in ["config/mandara", "config/mango", "data", "cache", "state"] {
        std::fs::create_dir_all(h.join(d)).map_err(|e| e.to_string())?;
    }
    if let Some(config) = &config {
        std::fs::copy(config, h.join("config/mandara/config.toml")).map_err(|e| format!("{}: {e}", config.display()))?;
    }
    let (w, hgt, refresh, scale) = output()?;
    let compositor_conf = h.join(match host {
        Host::Mango => "config/mango/config.conf",
        Host::Umbriel => "config/umbriel/umbriel.toml",
    });
    if let Some(dir) = compositor_conf.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let conf = match host {
        Host::Mango => headless::monitor_rule(w, hgt, refresh, scale) + "\n",
        Host::Umbriel => String::new(),
    };
    std::fs::write(&compositor_conf, conf).map_err(|e| e.to_string())?;
    if !host.honours_output() {
        println!("note {} ignores the output override: its headless backend picks the mode", host.program());
    }
    let bus_conf = work.join("bus.conf");
    std::fs::write(&bus_conf, headless::bus_config(&runtime)).map_err(|e| e.to_string())?;

    let env: BTreeMap<&str, String> = BTreeMap::from([
        ("MESA_SHADER_CACHE_DIR", mesa_cache.clone()),
        ("HOME", path_str(&h)),
        ("XDG_CONFIG_HOME", path_str(&h.join("config"))),
        ("XDG_DATA_HOME", path_str(&h.join("data"))),
        ("XDG_CACHE_HOME", path_str(&h.join("cache"))),
        ("XDG_STATE_HOME", path_str(&h.join("state"))),
        ("XDG_RUNTIME_DIR", path_str(&runtime)),
        ("DBUS_SYSTEM_BUS_ADDRESS", DEAD_SYSTEM_BUS.to_string()),
        ("DBUS_SESSION_BUS_ADDRESS", headless::bus_address(&runtime)),
        ("XDG_CURRENT_DESKTOP", host.desktop().to_string()),
    ]);
    let command = |program: &Path| {
        let mut cmd = Command::new(program);
        for var in SESSION_VARS {
            cmd.env_remove(var);
        }
        cmd.envs(&env);
        cmd
    };

    let mut dbus = command(Path::new("dbus-daemon"));
    dbus.arg(format!("--config-file={}", bus_conf.display())).arg("--nofork");
    session.children.push(proc::spawn(&mut dbus, &work.join("dbus.log"), Lifetime::Bound)?);
    let bus_socket = runtime.join(headless::BUS_SOCKET);
    if !proc::wait_until(headless::COMPOSITOR_TIMEOUT, || bus_socket.exists()) {
        return Err(format!("dbus-daemon did not start:\n{}", proc::tail(&work.join("dbus.log"), LOG_TAIL)));
    }

    let log = work.join(format!("{}.log", host.program()));
    let mut compositor = command(Path::new(host.program()));
    compositor
        .env("WLR_RENDERER", env_or("WLR_RENDERER", DEFAULT_RENDERER))
        .env("WLR_RENDER_DRM_DEVICE", env_or("WLR_RENDER_DRM_DEVICE", DEFAULT_DRM_DEVICE))
        .env("WLR_BACKENDS", "headless")
        .env("WLR_LIBINPUT_NO_DEVICES", "1")
        .env("WLR_HEADLESS_OUTPUTS", "1")
        .arg("-c")
        .arg(&compositor_conf);
    session.children.push(proc::spawn(&mut compositor, &log, Lifetime::Bound)?);
    let _ = proc::wait_until(headless::COMPOSITOR_TIMEOUT, || headless::wayland_socket(&runtime).is_some());
    let Some(wayland) = headless::wayland_socket(&runtime) else {
        return Err(format!("{} did not start (is it installed?):\n{}", host.program(), proc::tail(&log, LOG_TAIL)));
    };
    // MangoWM hands its instance signature to the shell's IPC; Umbriel is found
    // through its socket in the runtime dir.
    let mango_sock = headless::mango_socket(&runtime);
    if host == Host::Mango && mango_sock.is_none() {
        return Err(format!("mango did not start:\n{}", proc::tail(&log, LOG_TAIL)));
    }

    let mut shell = command(&bin);
    shell.env("WAYLAND_DISPLAY", wayland.file_name().unwrap_or_default()).arg("run");
    if let Some(sock) = mango_sock {
        shell.env("MANGO_INSTANCE_SIGNATURE", sock);
    }
    let shell_log = work.join("shell.log");
    session.children.push(proc::spawn(&mut shell, &shell_log, Lifetime::Bound)?);
    let shell = session.children.last_mut().expect("just pushed");
    let pid = i32::try_from(shell.id()).map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_secs(settle));
    if !matches!(shell.try_wait(), Ok(None)) {
        println!("shell exited:");
        println!("{}", proc::tail(&shell_log, LOG_TAIL));
        return Ok(false);
    }

    let rollup = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).unwrap_or_default();
    let rss = rollup_kib(&rollup, "Rss");
    let anon = rollup_kib(&rollup, "Anonymous");
    let threads = std::fs::read_dir(format!("/proc/{pid}/task")).map(|d| d.count()).unwrap_or(0);
    let maps = std::fs::read_to_string(format!("/proc/{pid}/maps")).unwrap_or_default();
    let gl = maps.lines().filter(|l| l.contains("libgallium") || l.contains("_dri.so")).count();
    let t0 = proc::cpu_ticks(pid).unwrap_or(0);
    std::thread::sleep(Duration::from_secs(cpu_secs));
    let t1 = proc::cpu_ticks(pid).unwrap_or(t0);
    let hz = rustix::param::clock_ticks_per_second() as f64;
    let cpu = format!("{:.2}", t1.saturating_sub(t0) as f64 * PERCENT / hz / cpu_secs.max(1) as f64);

    let mut ok = true;
    ok &= check("rss_kib", &rss, &rss_max);
    ok &= check("anon_kib", &anon, &anon_max);
    ok &= check("threads", &threads.to_string(), &threads_max);
    ok &= check("idle_cpu_pct", &cpu, &cpu_max);
    if maps.contains("libvulkan") && gl > 0 {
        println!("FAIL a Vulkan renderer also loaded the OpenGL driver ({gl} mappings)");
        ok = false;
    } else {
        println!("ok   no OpenGL driver mapped");
    }
    if !ok {
        let file_backed = rss.parse::<u64>().unwrap_or(0).saturating_sub(anon.parse().unwrap_or(0));
        println!("rss {} KiB, anonymous {} KiB, file-backed (driver, shaders, fonts) {} KiB", rss, anon, file_backed);
        println!("note resident size is not portable: the driver's mappings differ per GPU, anonymous memory and threads do not");
        println!("largest mappings:");
        for (kib, name) in mapping_totals(&std::fs::read_to_string(format!("/proc/{pid}/smaps")).unwrap_or_default())
            .into_iter()
            .take(MAPPINGS_SHOWN)
        {
            println!("{kib:>7} KiB {name}");
        }
        println!("threads by name:");
        for (count, name) in thread_names(pid) {
            println!("{count:>7} {name}");
        }
    }
    drop(session);
    Ok(ok)
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// A `Key:  N kB` line of `smaps_rollup` (empty when absent).
fn rollup_kib(rollup: &str, key: &str) -> String {
    rollup
        .lines()
        .find_map(|l| {
            let mut f = l.split_whitespace();
            (f.next()? == format!("{key}:")).then(|| f.next().map(String::from)).flatten()
        })
        .unwrap_or_default()
}

/// Prints one budget line; false when `value` is over `max`.
fn check(name: &str, value: &str, max: &str) -> bool {
    let num = |s: &str| s.parse::<f64>().unwrap_or(0.0);
    if num(value) > num(max) {
        println!("FAIL {name} {value} > {max}");
        false
    } else {
        println!("ok   {name} {value} (budget {max})");
        true
    }
}

/// Thread names with trailing digits stripped, counted, most frequent first.
fn thread_names(pid: i32) -> Vec<(usize, String)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for t in std::fs::read_dir(format!("/proc/{pid}/task")).into_iter().flatten().flatten() {
        let comm = std::fs::read_to_string(t.path().join("comm")).unwrap_or_default();
        *counts.entry(strip_digits(comm.trim_end_matches('\n')).to_string()).or_default() += 1;
    }
    let mut rows: Vec<(usize, String)> = counts.into_iter().map(|(n, c)| (c, n)).collect();
    rows.sort_by(|a, b| b.cmp(a));
    rows
}

fn strip_digits(name: &str) -> &str {
    name.trim_end_matches(|c: char| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rollup_fields() {
        let rollup = "55d0-7ffd ---p 00000000 00:00 0 [rollup]\nRss:              41200 kB\nPss:  30000 kB\nAnonymous:        19000 kB\n";
        assert_eq!(rollup_kib(rollup, "Rss"), "41200");
        assert_eq!(rollup_kib(rollup, "Anonymous"), "19000");
        assert_eq!(rollup_kib(rollup, "Swap"), "");
    }

    #[test]
    fn budget_comparison_is_numeric() {
        assert!(check("idle_cpu_pct", "0.12", "0.5"));
        assert!(!check("threads", "33", "32"));
        assert!(check("threads", "32", "32"));
    }

    #[test]
    fn output_is_parsed_or_refused() {
        assert_eq!(parse_output("1920x1080@60", "1").unwrap(), (1920, 1080, 60, 1.0));
        assert_eq!(parse_output("1280x720", "2").unwrap(), (1280, 720, OUTPUT.2, 2.0));
        for bad in ["1920", "0x1080", "1920x0", "1920x1080@0", "-1x1080"] {
            assert!(parse_output(bad, "1").is_err(), "{bad} must be refused");
        }
        assert!(parse_output("1920x1080", "0").is_err());
        assert!(parse_output("1920x1080", "nan").is_err());
    }

    #[test]
    fn flags_are_split_from_positional_arguments() {
        let args: Vec<String> = ["bin", "conf.toml", "--compositor", "umbriel"].iter().map(|s| s.to_string()).collect();
        let (positional, flags) = split_flags(&args).unwrap();
        assert_eq!(positional, ["bin", "conf.toml"]);
        assert_eq!(flags.get("compositor").map(String::as_str), Some("umbriel"));
        let eq: Vec<String> = ["bin", "--compositor=umbriel"].iter().map(|s| s.to_string()).collect();
        assert_eq!(split_flags(&eq).unwrap().1.get("compositor").map(String::as_str), Some("umbriel"));
        assert!(split_flags(&["bin".to_string(), "--compositor".to_string()]).is_err());
        assert!(split_flags(&["bin".to_string(), "--nope".to_string(), "x".to_string()]).is_err());
    }

    #[test]
    fn hosts_are_named_and_reject_the_rest() {
        assert_eq!(Host::parse("mango").unwrap(), Host::Mango);
        assert_eq!(Host::parse(" UMBRIEL ").unwrap(), Host::Umbriel);
        assert!(Host::parse("sway").is_err());
        assert!(Host::Mango.honours_output());
        assert!(!Host::Umbriel.honours_output());
    }

    #[test]
    fn mappings_are_summed_by_file() {
        let smaps = "55d0-7ffd r-xp 00000000 08:01 1234 /usr/bin/mandara\nRss: 100 kB\nAnonHugePages: 0 kB\n\
70d0-7ffd r--p 00000000 08:01 5678 /usr/lib/libvulkan.so\nRss: 900 kB\n\
80d0-7ffd rw-p 00000000 00:00 0\nRss: 40 kB\n\
81d0-7ffd rw-p 00000000 00:00 0\nRss: 2 kB\n";
        let rows = mapping_totals(smaps);
        assert_eq!(rows[0], (900, "libvulkan.so".to_string()));
        assert_eq!(rows[1], (100, "mandara".to_string()));
        assert_eq!(rows[2], (42, ANON_MAPPING.to_string()));
    }

    #[test]
    fn thread_names_lose_trailing_digits() {
        assert_eq!(strip_digits("tokio-worker12"), "tokio-worker");
        assert_eq!(strip_digits("gdrv0"), "gdrv");
        assert_eq!(strip_digits("main"), "main");
    }
}
