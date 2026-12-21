//! Desktop-entry `Exec` parsing: argument splitting, field-code removal and
//! the program name an entry really launches.

use std::collections::HashMap;

/// Splits a desktop entry `Exec` value into arguments per the Desktop Entry
/// spec, dropping field codes.
pub fn exec_args(exec: &str) -> Vec<String> {
    let exec = unescape_string(exec);
    let mut args: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_arg = false;
    let mut quoted = false;
    let mut escaped = false;
    for r in exec.chars() {
        if escaped {
            cur.push(r);
            escaped = false;
        } else if quoted && r == '\\' {
            escaped = true;
        } else if r == '"' {
            quoted = !quoted;
            in_arg = true;
        } else if !quoted && (r == ' ' || r == '\t' || r == '\n') {
            if in_arg {
                args.push(std::mem::take(&mut cur));
            }
            cur.clear();
            in_arg = false;
        } else {
            cur.push(r);
            in_arg = true;
        }
    }
    if in_arg {
        args.push(cur);
    }

    args.into_iter()
        .filter(|arg| !is_field_code(arg))
        .map(|arg| arg.replace("%%", "%"))
        .collect()
}

/// `^%[fFuUdDnNickvm]$`: an argument that is only a field code.
fn is_field_code(arg: &str) -> bool {
    let mut chars = arg.chars();
    matches!((chars.next(), chars.next(), chars.next()), (Some('%'), Some(code), None) if "fFuUdDnNickvm".contains(code))
}

/// Applies the spec's string-value escapes (`\s \n \t \r \\`).
pub(crate) fn unescape_string(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'\\' || i + 1 == bytes.len() {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        i += 1;
        match bytes[i] {
            b's' => out.push(b' '),
            b'n' => out.push(b'\n'),
            b't' => out.push(b'\t'),
            b'r' => out.push(b'\r'),
            b'\\' => out.push(b'\\'),
            other => {
                out.push(b'\\');
                out.push(other);
            }
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Wrappers that run the next argument as the app itself.
fn pass_through(name: &str) -> bool {
    matches!(name, "env" | "nohup" | "setsid" | "prime-run" | "gamemoderun" | "mangohud")
}

/// `env` options whose value is a separate argument.
fn env_value_flag(arg: &str) -> bool {
    matches!(arg, "-u" | "--unset" | "-C" | "--chdir")
}

/// Programs that run something named elsewhere: shells, interpreters,
/// runtimes, privilege and container launchers, URL openers.
const LAUNCHERS: &[&str] = &[
    "sh",
    "bash",
    "dash",
    "zsh",
    "ksh",
    "csh",
    "tcsh",
    "fish",
    "ash",
    "busybox",
    "python",
    "pypy",
    "perl",
    "ruby",
    "node",
    "nodejs",
    "deno",
    "bun",
    "java",
    "javaw",
    "gjs",
    "cjs",
    "lua",
    "luajit",
    "php",
    "tclsh",
    "wish",
    "mono",
    "dotnet",
    "electron",
    "wine",
    "wine64",
    "proton",
    "flatpak",
    "flatpak-spawn",
    "snap",
    "appimage-run",
    "appimagelauncher",
    "appimagelauncherd",
    "steam",
    "lutris",
    "sudo",
    "pkexec",
    "doas",
    "gksu",
    "gksudo",
    "kdesu",
    "kdesudo",
    "run0",
    "distrobox",
    "distrobox-enter",
    "toolbox",
    "podman",
    "docker",
    "gtk-launch",
    "gtk4-launch",
    "kioclient",
    "kioclient5",
    "kioclient6",
    "kde-open",
    "kde-open5",
    "kde-open6",
    "xdg-open",
    "gio",
    "exo-open",
    "dex",
    "uwsm",
    "uwsm-app",
    "app2unit",
    "systemd-run",
    "x-terminal-emulator",
    "xdg-terminal-exec",
];

/// Whether `name` is a launcher, optionally with a version suffix
/// (`python3.12`, `electron28`, `gtk4-launch`).
fn is_launcher(name: &str) -> bool {
    LAUNCHERS.iter().any(|base| name.strip_prefix(base).is_some_and(version_tail))
}

fn strip_version(s: &str) -> Option<&str> {
    let mut chars = s.char_indices();
    let (_, first) = chars.next()?;
    if !first.is_ascii_digit() {
        return None;
    }
    let mut end = first.len_utf8();
    for (i, c) in chars {
        if c.is_ascii_digit() || c == '.' {
            end = i + c.len_utf8();
        } else {
            break;
        }
    }
    Some(&s[end..])
}

/// `(?:[0-9][0-9.]*)?(?:-[0-9][0-9.]*)?$`.
fn version_tail(rest: &str) -> bool {
    let rest = strip_version(rest).unwrap_or(rest);
    match rest.strip_prefix('-') {
        Some(after) => strip_version(after).is_some_and(str::is_empty),
        None => rest.is_empty(),
    }
}

/// Whether `file` is named for its format, not the app.
fn is_script_ext(file: &str) -> bool {
    let ext = crate::xdg::dirs::ext_path(file).to_lowercase();
    matches!(ext.as_str(), ".sh" | ".bash" | ".py" | ".pl" | ".rb" | ".js" | ".jar" | ".exe" | ".bat" | ".appimage")
}

/// Returns the basename of the program an `Exec` value starts, seeing
/// through env-style wrappers.
///
/// Returns `""` when the program is a launcher whose name says nothing about
/// the app, or when the entry opens something inside it (a positional
/// argument such as a module, document or URL, or a Chromium web app) rather
/// than the program itself.
pub fn exec_program(exec: &str) -> String {
    let mut args = exec_args(exec);
    while !args.is_empty() {
        let name = crate::xdg::dirs::base_path(&args[0]);
        if !pass_through(&name) {
            break;
        }
        args.remove(0);
        while !args.is_empty() {
            let arg = args[0].clone();
            if env_value_flag(&arg) {
                let take = 2.min(args.len());
                args.drain(0..take);
                continue;
            }
            if arg.starts_with("-S") || arg.starts_with("--split-string") {
                return String::new();
            }
            if arg.starts_with('-') || (name == "env" && arg.contains('=')) {
                args.remove(0);
                continue;
            }
            break;
        }
    }
    let Some(first) = args.first() else {
        return String::new();
    };
    if first.is_empty() {
        return String::new();
    }
    let name = crate::xdg::dirs::base_path(first);
    if name == "." || name == "/" || is_launcher(&name) || is_script_ext(&name) {
        return String::new();
    }
    for arg in args.iter().skip(1) {
        let positional = !arg.is_empty() && !arg.starts_with('-');
        if positional || arg.contains("://") || arg.starts_with("--app-id=") || arg.starts_with("--app=") {
            return String::new();
        }
    }
    name
}

/// Lists the names an entry's windows may report as their app ID:
/// `StartupWMClass`, its lowercase form, and the `Exec` program's basename.
pub fn window_names(keys: &HashMap<String, String>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    fn add(names: &mut Vec<String>, name: &str) {
        let name = name.trim();
        if name.is_empty() || name.contains('/') || name.contains(' ') || name.contains('\t') {
            return;
        }
        if !names.iter().any(|have| have == name) {
            names.push(name.to_string());
        }
    }
    let class = unescape_string(keys.get("StartupWMClass").map(String::as_str).unwrap_or(""));
    if !class.is_empty() {
        add(&mut names, &class);
        add(&mut names, &class.to_lowercase());
    }
    add(&mut names, &exec_program(keys.get("Exec").map(String::as_str).unwrap_or("")));
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_args_splits_and_drops_field_codes() {
        let cases: [(&str, Vec<&str>); 6] = [
            ("/usr/share/code/code --unity-launch %F", vec!["/usr/share/code/code", "--unity-launch"]),
            ("\"/opt/My App/my-app\" --flag=\"a b\" %U", vec!["/opt/My App/my-app", "--flag=a b"]),
            (r#"app "say \"hi\"" "\$HOME" "\\\\x" 100%% %i %c %k"#, vec!["app", "say \"hi\"", "$HOME", r"\x", "100%"]),
            (r#""app\sname" --x"#, vec!["app name", "--x"]),
            ("app \"\"", vec!["app", ""]),
            ("", vec![]),
        ];
        for (exec, want) in cases {
            assert_eq!(exec_args(exec), want, "ExecArgs({exec:?})");
        }
    }

    #[test]
    fn exec_program_sees_through_wrappers() {
        let cases: [(&str, &str); 32] = [
            ("/usr/share/code/code --unity-launch %F", "code"),
            ("code --new-window %F", "code"),
            ("\"/opt/My App/my-app\" %U", "my-app"),
            ("env BAMF_DESKTOP_FILE_HINT=/x.desktop GDK_BACKEND=x11 foo %U", "foo"),
            ("/usr/bin/env -u WAYLAND_DISPLAY -i LANG=C /usr/bin/bar", "bar"),
            ("env gamemoderun mangohud baz", "baz"),
            ("env -S \"foo --x\"", ""),
            ("env FOO=1", ""),
            ("flatpak run --branch=stable org.example.App @@u %U @@", ""),
            ("/usr/bin/flatpak run org.example.App", ""),
            ("sh -c \"exec foo\"", ""),
            ("bash /opt/foo/run.sh", ""),
            ("python3 -m foo", ""),
            ("python3.12 /usr/bin/foo", ""),
            ("java -jar /opt/foo.jar", ""),
            ("electron28 /usr/lib/foo", ""),
            ("gjs -m /usr/share/foo/main.js", ""),
            ("pkexec /usr/bin/gparted", ""),
            ("sudo foo", ""),
            ("distrobox-enter -n box -- code", ""),
            ("toolbox run code", ""),
            ("systemsettings kcm_proxy", ""),
            ("gnome-control-center wifi", ""),
            ("gtk-launch foo", ""),
            ("xdg-open https://example.com", ""),
            ("steam steam://rungameid/570", ""),
            ("/opt/google/chrome/google-chrome --profile-directory=Default --app-id=abcdef", ""),
            ("/home/u/Apps/Foo-1.2-x86_64.AppImage %U", ""),
            ("/opt/foo/start.sh", ""),
            // Extra cases for the regex-free matcher.
            ("python3.12-2 -m foo", ""),
            ("gtk4-launch foo", ""),
            ("foo --flag value", ""),
        ];
        for (exec, want) in cases {
            assert_eq!(exec_program(exec), want, "ExecProgram({exec:?})");
        }
        assert_eq!(exec_program(""), "");
    }

    #[test]
    fn window_names_lists_and_dedupes() {
        let mut keys = HashMap::new();
        keys.insert("Exec".to_string(), "/usr/share/code/code %F".to_string());
        keys.insert("StartupWMClass".to_string(), "com.microsoft.VSCode".to_string());
        assert_eq!(window_names(&keys), vec!["com.microsoft.VSCode", "com.microsoft.vscode", "code"]);

        let mut keys = HashMap::new();
        keys.insert("Exec".to_string(), "code %F".to_string());
        keys.insert("StartupWMClass".to_string(), "code".to_string());
        assert_eq!(window_names(&keys), vec!["code"]);

        let mut keys = HashMap::new();
        keys.insert("StartupWMClass".to_string(), "Home Assistant".to_string());
        assert!(window_names(&keys).is_empty());
    }
}
