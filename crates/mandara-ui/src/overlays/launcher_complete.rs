//! Tab completion for command lines in the launcher: the command's own words
//! first, then each argument — from the argument's choices, the values the
//! shell knows live (`display brightness` → the outputs and a percentage,
//! `record screen` → the displays) and the examples in the command catalog
//! written for the same command line.

use gpui::App;
use mandara_plugins::{ArgKind, ArgSpec};

/// One command, as completion sees it.
pub struct Completable {
    pub path: &'static str,
    pub args: Vec<ArgSpec>,
    pub examples: Vec<&'static str>,
}

/// What Tab inserts: `start..end` (in chars) becomes `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// The prefixes that mark a command line (`/theme dark`, `>media play`).
const PREFIXES: [char; 2] = ['/', '>'];

/// A word of the query and where it sits (char range).
struct Word {
    text: String,
    start: usize,
    end: usize,
}

/// Every whitespace-separated word with its char range, past the prefix.
fn words(query: &str) -> Vec<Word> {
    let chars: Vec<char> = query.chars().collect();
    let mut i = usize::from(chars.first().is_some_and(|c| PREFIXES.contains(c)));
    let mut out = Vec::new();
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let start = i;
        while i < chars.len() && !chars[i].is_whitespace() {
            i += 1;
        }
        out.push(Word { text: chars[start..i].iter().collect(), start, end: i });
    }
    out
}

/// The Tab step for `query` with the caret at its end, or `None` when there
/// is nothing to finish (Tab then keeps its other jobs).
///
/// `live` supplies values the shell knows for an argument (a display name,
/// a theme), given the argument's position and the words typed after the
/// command path; it is asked only for arguments completion reaches.
pub fn step(query: &str, caret: usize, commands: &[Completable], selected: Option<&str>, live: &dyn Fn(&ArgSpec, &str, usize, &[&str]) -> Vec<String>) -> Option<Step> {
    if caret != query.chars().count() {
        return None;
    }
    let trailing_space = query.chars().last().is_some_and(|c| c.is_whitespace());
    let slash = query.trim_start().starts_with(PREFIXES);
    let words = words(query);
    let typed: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
    if typed.is_empty() {
        return None;
    }
    // The highlighted result names the command the person means: complete
    // that one, even where several commands answer the typed words.
    let focused: Vec<&Completable> = selected.and_then(|path| commands.iter().find(|c| c.path == path)).filter(|c| follows(&typed, trailing_space, c)).into_iter().collect();
    // A single highlighted command needs no tie-break: the person pointed
    // at it.
    let unique = !focused.is_empty() || slash;
    let scope: Vec<&Completable> = match focused.is_empty() {
        true => commands.iter().collect(),
        false => focused,
    };

    // A command the typed words name completely: the next word is an argument.
    let mut covered: Option<(&Completable, Vec<&str>)> = None;
    for command in &scope {
        let command = *command;
        let path: Vec<&str> = command.path.split_whitespace().collect();
        if path.is_empty() || path.len() > typed.len() || !path.iter().zip(&typed).all(|(p, t)| p.eq_ignore_ascii_case(t)) {
            continue;
        }
        if covered.as_ref().is_none_or(|(_, best)| path.len() > best.len()) {
            covered = Some((command, path));
        }
    }
    if let Some((command, path)) = covered {
        let length = path.len();
        if typed.len() == length && !trailing_space {
            // The path is complete: Tab ends its last word and opens the
            // arguments (`display brightness` → `display brightness `).
            let last = words.last()?;
            return command.args.first().map(|_| Step { start: last.start, end: last.end, text: format!("{} ", last.text) });
        }
        let index = if trailing_space { typed.len() - length } else { typed.len() - length - 1 };
        let partial = if trailing_space { "" } else { typed[typed.len() - 1] };
        let spec = command.args.get(index)?;
        let typed_args = &typed[length..];
        let candidates = candidates(spec, command.path, index, typed_args, &command.examples, live);
        return pick(&candidates, partial).map(|text| insert(&words, trailing_space, caret, &text));
    }

    // Complete the next word of a command's path (`display bri` →
    // `display brightness `). Outside a command line only a single command
    // continuing the typed words counts, so browsing still moves with Tab.
    let head = if trailing_space { typed.len() } else { typed.len() - 1 };
    let partial = if trailing_space { "" } else { typed.get(head).copied().unwrap_or_default() };
    if partial.is_empty() && head == 0 {
        return None;
    }
    let mut next: Vec<String> = Vec::new();
    for command in &scope {
        let command = *command;
        let path: Vec<&str> = command.path.split_whitespace().collect();
        if path.len() <= head || !path.iter().take(head).zip(&typed).all(|(p, t)| p.eq_ignore_ascii_case(t)) {
            continue;
        }
        if let Some(word) = path.get(head) {
            push(&mut next, word);
        }
    }
    let narrowed: Vec<String> = match partial.is_empty() {
        true => next,
        false => next.into_iter().filter(|word| word.to_lowercase().starts_with(&partial.to_lowercase())).collect(),
    };
    // Outside a command line only an unambiguous continuation counts, so
    // browsing the results still moves with Tab.
    if narrowed.is_empty() || (!unique && narrowed.len() != 1) {
        return None;
    }
    pick(&narrowed, partial).map(|text| insert(&words, trailing_space, caret, &text))
}

/// Whether the typed words are the start of `command`'s path (its last word
/// may still be half-typed).
fn follows(typed: &[&str], trailing_space: bool, command: &Completable) -> bool {
    let path: Vec<&str> = command.path.split_whitespace().collect();
    let head = if trailing_space { typed.len() } else { typed.len().saturating_sub(1) };
    head <= path.len() && path.iter().take(head).zip(typed).all(|(p, t)| p.eq_ignore_ascii_case(t))
}

/// The replacement for the word being typed (or an insertion at the caret
/// after a space), with a space after the finished value.
fn insert(words: &[Word], trailing_space: bool, caret: usize, text: &str) -> Step {
    let text = format!("{text} ");
    match words.last().filter(|_| !trailing_space) {
        Some(word) => Step { start: word.start, end: word.end, text },
        None => Step { start: caret, end: caret, text },
    }
}

/// The first value that answers `partial`, the value itself when it already
/// matches (Tab then only adds the space that moves on).
fn pick(candidates: &[String], partial: &str) -> Option<String> {
    if partial.is_empty() {
        return candidates.first().cloned();
    }
    candidates.iter().find(|c| c.eq_ignore_ascii_case(partial)).or_else(|| candidates.iter().find(|c| c.to_lowercase().starts_with(&partial.to_lowercase()))).cloned()
}

fn push(out: &mut Vec<String>, value: &str) {
    if !value.is_empty() && !out.iter().any(|v| v.eq_ignore_ascii_case(value)) {
        out.push(value.to_string());
    }
}

/// What argument `index` of `path` may be: the spec's choices, on / off for
/// a switch, the shell's live values, then the catalog's own examples that
/// agree with what is typed.
fn candidates(spec: &ArgSpec, path: &str, index: usize, typed: &[&str], examples: &[&str], live: &dyn Fn(&ArgSpec, &str, usize, &[&str]) -> Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    match spec.kind {
        ArgKind::Enum => {
            for choice in &spec.choices {
                push(&mut out, choice);
            }
        }
        ArgKind::Bool => {
            push(&mut out, "on");
            push(&mut out, "off");
        }
        _ => {}
    }
    for value in live(spec, path, index, typed) {
        push(&mut out, &value);
    }
    for example in examples {
        if let Some(word) = example_word(example, path, index, typed) {
            push(&mut out, &word);
        }
    }
    out
}

/// The argument `index` of an example line written for `path`
/// (`display brightness all 60` → `all`), when the example agrees with the
/// arguments already typed and the half-typed one.
fn example_word(example: &str, path: &str, index: usize, typed: &[&str]) -> Option<String> {
    let words: Vec<&str> = example.split_whitespace().collect();
    let length = path.split_whitespace().count();
    if words.len() <= length + index || !words.iter().take(length).zip(path.split_whitespace()).all(|(w, p)| w.eq_ignore_ascii_case(p)) {
        return None;
    }
    let agrees = words[length..length + index].iter().zip(&typed[..index.min(typed.len())]).all(|(w, t)| w.eq_ignore_ascii_case(t));
    let word = words.get(length + index)?;
    let partial = typed.get(index).copied().unwrap_or_default();
    (agrees && word.to_lowercase().starts_with(&partial.to_lowercase())).then(|| (*word).to_string())
}

/// Values the shell knows right now for an argument, by what the argument
/// is for: the monitors, the plugins, the themes, the languages, a few
/// percentages and durations. `index` and `typed` (the words after the
/// command path) add values a name cannot say, like a recording's display.
pub fn live(spec: &ArgSpec, command: &str, index: usize, typed: &[&str], cx: &App) -> Vec<String> {
    let displays = || crate::outputs::geometries(cx).into_iter().map(|o| o.name).collect();
    let listed = |values: &[&str]| values.iter().map(|v| (*v).to_string()).collect();
    // A recording names its display after `screen`, though the argument is
    // called `source`: position is the only thing that says it.
    if command == "record" {
        let word = |i: usize| typed.get(i).copied().unwrap_or_default();
        match (word(0), index) {
            ("screen", 1) => return displays(),
            ("start", 1) => return listed(&["screen", "region", "window"]),
            ("start", 2) if word(1).eq_ignore_ascii_case("screen") => return displays(),
            ("mic", 1) => return listed(&["on", "off", "toggle"]),
            _ => {}
        }
    }
    match spec.name {
        "output" | "monitor" | "display" | "screen" => displays(),
        "plugin" => cx.global::<mandara_plugins::PluginRegistry>().manifests().map(|m| m.id.clone()).collect(),
        "theme" => mandara_theme::catalog::all().into_iter().map(|t| t.id).collect(),
        "locale" | "language" => mandara_i18n::Lang::ALL.into_iter().map(|l| l.code().to_string()).collect(),
        "percent" | "level" => ["0", "25", "50", "75", "100"].iter().map(|v| (*v).to_string()).collect(),
        "minutes" | "seconds" => ["5", "10", "15", "30", "60"].iter().map(|v| (*v).to_string()).collect(),
        "days" => ["1", "3", "7", "30"].iter().map(|v| (*v).to_string()).collect(),
        "pointer" if command.starts_with("config ") => config_pointers(cx),
        _ => Vec::new(),
    }
}

/// How deep a config setting's pointer may go (`/plugin/settings/id/key`).
const POINTER_DEPTH: usize = 5;
/// The most pointers offered: a whole config is a few hundred leaves.
const POINTER_LIMIT: usize = 400;

/// Every setting's JSON pointer in the live config (`/bar/height`,
/// `/theme/mode`), for `config get` and `config set`.
fn config_pointers(cx: &App) -> Vec<String> {
    let Ok(value) = serde_json::to_value(&*crate::state::config(cx).read(cx).snapshot()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    collect_pointers(&value, "", 0, &mut out);
    out
}

fn collect_pointers(value: &serde_json::Value, prefix: &str, depth: usize, out: &mut Vec<String>) {
    if depth > POINTER_DEPTH || out.len() >= POINTER_LIMIT {
        return;
    }
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                let escaped = key.replace('~', "~0").replace('/', "~1");
                collect_pointers(child, &format!("{prefix}/{escaped}"), depth + 1, out);
            }
        }
        _ => out.push(prefix.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(name: &'static str, kind: ArgKind, description: &'static str) -> ArgSpec {
        ArgSpec::required(name, kind, description)
    }

    fn commands() -> Vec<Completable> {
        vec![
            Completable {
                path: "display brightness",
                args: vec![spec("output", ArgKind::String, "connector or all"), spec("percent", ArgKind::Number, "1-100")],
                examples: vec!["display brightness all 60"],
            },
            Completable {
                path: "display monitors",
                args: Vec::new(),
                examples: vec!["display monitors"],
            },
            Completable {
                path: "theme set",
                args: vec![spec("id", ArgKind::Enum, "theme").choices(&["corniche-dusk", "pharos-ink"])],
                examples: vec!["theme set corniche-dusk"],
            },
            Completable {
                path: "notifications dnd",
                args: vec![spec("state", ArgKind::Bool, "on / off")],
                examples: vec!["notifications dnd on"],
            },
            Completable {
                path: "record",
                args: vec![
                    spec("action", ArgKind::Enum, "what to do").choices(&["start", "screen", "region", "window", "mic"]),
                    spec("source", ArgKind::String, "start: screen, region or window; screen: a display name; mic: on, off or toggle"),
                ],
                examples: vec!["record start", "record screen DP-2"],
            },
        ]
    }

    fn live_values(arg: &ArgSpec, _: &str, index: usize, typed: &[&str]) -> Vec<String> {
        // What the shell's live values do for a recording: a display after `screen`.
        if typed.first() == Some(&"screen") && index == 1 {
            return vec!["DP-1".into(), "HDMI-A-1".into()];
        }
        match arg.name {
            "output" => vec!["DP-1".into(), "HDMI-A-1".into()],
            "percent" => vec!["0".into(), "50".into(), "100".into()],
            _ => Vec::new(),
        }
    }

    fn run(query: &str) -> Option<Step> {
        step(query, query.chars().count(), &commands(), None, &live_values)
    }

    /// Tab with the highlighted result naming `path`.
    fn run_selected(query: &str, path: &str) -> Option<Step> {
        step(query, query.chars().count(), &commands(), Some(path), &live_values)
    }

    #[test]
    fn tab_finishes_a_half_typed_command() {
        assert_eq!(run("display bri").map(|s| s.text), Some("brightness ".into()));
        assert_eq!(run("display brightness").map(|s| s.text), Some("brightness ".into()));
    }

    #[test]
    fn tab_offers_the_live_outputs_then_a_percentage() {
        assert_eq!(run("display brightness ").map(|s| s.text), Some("DP-1 ".into()));
        assert_eq!(run("display brightness H").map(|s| s.text), Some("HDMI-A-1 ".into()));
        assert_eq!(run("display brightness DP-1").map(|s| s.text), Some("DP-1 ".into()));
        assert_eq!(run("display brightness DP-1 ").map(|s| s.text), Some("0 ".into()));
    }

    #[test]
    fn enum_choices_and_switches_complete() {
        assert_eq!(run("theme set ").map(|s| s.text), Some("corniche-dusk ".into()));
        assert_eq!(run("notifications dnd ").map(|s| s.text), Some("on ".into()));
    }

    #[test]
    fn the_catalog_examples_fill_in_what_nothing_else_knows() {
        // `all` is only known from the command's own example line.
        let query = "display brightness a";
        let step = run(query).expect("a completion");
        assert_eq!(step.text, "all ");
    }

    #[test]
    fn live_values_see_the_argument_position_and_the_words_typed() {
        assert_eq!(run("record screen ").map(|s| s.text), Some("DP-1 ".into()));
        assert_eq!(run("record screen H").map(|s| s.text), Some("HDMI-A-1 ".into()));
    }

    #[test]
    fn an_example_only_completes_the_command_line_it_was_written_for() {
        // `record screen DP-2` says nothing about `record region`...
        assert_eq!(run("record region "), None);
        // ...while it still fills in the display after `screen`.
        assert_eq!(run("record screen D").map(|s| s.text), Some("DP-1 ".into()));
    }

    #[test]
    fn a_word_that_is_no_command_is_left_alone() {
        assert_eq!(run("firefox"), None);
        assert_eq!(run("display DP-1"), None);
    }

    #[test]
    fn a_command_line_completes_the_next_word_even_among_many() {
        assert_eq!(run("/display ").map(|s| s.text), Some("brightness ".into()));
    }

    #[test]
    fn the_highlighted_command_is_finished_word_by_word() {
        // What the launcher shows for `displ`: the brightness command, whose
        // arguments follow one Tab at a time.
        assert_eq!(run_selected("displ", "display brightness").map(|s| s.text), Some("display ".into()));
        assert_eq!(run_selected("display ", "display brightness").map(|s| s.text), Some("brightness ".into()));
        assert_eq!(run_selected("display brightness ", "display brightness").map(|s| s.text), Some("DP-1 ".into()));
        // A highlighted command the typed words no longer follow is ignored.
        assert_eq!(run_selected("firefox", "display brightness"), None);
    }

    #[test]
    fn one_word_completes_when_only_one_command_answers_it() {
        assert_eq!(run("displ").map(|s| s.text), Some("display ".into()));
        // A complete first word only gains the space that starts its arguments.
        assert_eq!(run("theme").map(|s| s.text), Some("theme ".into()));
        assert_eq!(run("theme se").map(|s| s.text), Some("set ".into()));
    }

    #[test]
    fn the_caret_must_sit_at_the_end() {
        assert_eq!(step("display bri", 5, &commands(), None, &live_values), None);
    }

    #[test]
    fn config_settings_complete_as_pointers() {
        let value = serde_json::json!({ "bar": { "height": 28, "position": "top" }, "odd/key": 1 });
        let mut pointers = Vec::new();
        collect_pointers(&value, "", 0, &mut pointers);
        assert!(pointers.contains(&"/bar/height".to_string()));
        assert!(pointers.contains(&"/bar/position".to_string()));
        assert!(pointers.contains(&"/odd~1key".to_string()));
    }
}
