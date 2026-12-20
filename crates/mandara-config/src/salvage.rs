//! Reading a config file value by value.
//!
//! A value this version can't read (a typo, or a setting a newer version
//! wrote before a rollback) is contained to its own setting: it takes the
//! setting's previous value or its default, and everything else in the
//! file still applies. Saving writes the file's own text of such a value
//! back while you haven't changed that setting, so upgrading again finds
//! it there.
//!
//! None of this runs for a file that reads as a whole: that takes one parse,
//! as before.

use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};

use toml::{Table, Value};

use crate::ShellConfig;

/// One step of a path into the file.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    Key(String),
    /// A list entry: its position, and its identity (an `id` or `name`
    /// field, as preference patches address entries) when it has one.
    Item {
        index: usize,
        id: Option<(&'static str, String)>,
    },
}

/// A value in the file that this version couldn't read.
#[derive(Clone, Debug, PartialEq)]
pub struct Repair {
    steps: Vec<Step>,
    /// The value as the file has it.
    raw: Value,
    /// Nothing took its place: the setting reads as its default, or the
    /// list entry was left out. Otherwise the previous value was kept.
    removed: bool,
}

impl Repair {
    /// The setting as a dotted path (`bars.main.layout`); list entries by
    /// identity (`desktop.widgets.items[clock-1]`) or position (`[2]`).
    pub fn path(&self) -> String {
        let mut out = String::new();
        for step in &self.steps {
            match step {
                Step::Key(key) => {
                    if !out.is_empty() {
                        out.push('.');
                    }
                    out.push_str(key);
                }
                Step::Item { id: Some((_, id)), .. } => {
                    out.push('[');
                    out.push_str(id);
                    out.push(']');
                }
                Step::Item { index, id: None } => {
                    out.push('[');
                    out.push_str(&index.to_string());
                    out.push(']');
                }
            }
        }
        out
    }

    /// The file's own text of the value.
    pub fn raw(&self) -> &Value {
        &self.raw
    }
}

/// A file read value by value: the config (before migrations) and what
/// had to be repaired to read it.
pub struct Salvaged {
    pub config: ShellConfig,
    pub repairs: Vec<Repair>,
    /// The file as a table, when anything was repaired.
    pub(crate) file: Option<Table>,
}

/// Reads `text` as a config, containing every value this version can't
/// read to its own setting. A repaired value takes its value in `base` (the
/// config in use) when that has the setting, else its default. Only text
/// that isn't TOML at all is an error.
pub fn salvage(text: &str, base: Option<&ShellConfig>) -> Result<Salvaged, toml::de::Error> {
    if let Ok(config) = toml::from_str::<ShellConfig>(text) {
        return Ok(Salvaged {
            config,
            repairs: Vec::new(),
            file: None,
        });
    }
    let found: Table = toml::from_str(text)?;
    let mut salvaged = contain(found.clone(), base)?;
    if !salvaged.repairs.is_empty() {
        salvaged.file = Some(found);
    }
    Ok(salvaged)
}

/// [`salvage`] of a file already read as a TOML table. An error when the
/// sections that read alone don't read together: then nothing is claimed
/// to be contained, and the file is refused as a whole.
pub(crate) fn contain(
    found: Table,
    base: Option<&ShellConfig>,
) -> Result<Salvaged, toml::de::Error> {
    let base = base.and_then(|base| crate::profiles::to_table(base).ok());
    let mut work = Work {
        section: String::new(),
        base: base.as_ref(),
        repairs: Vec::new(),
    };
    let mut out = Table::new();
    for (section, value) in found {
        if fits(&section, &value) {
            out.insert(section, value);
            continue;
        }
        work.section.clone_from(&section);
        let mut root = value.clone();
        let mut raw = vec![Step::Key(section.clone())];
        if work.refine(&mut root, &mut Vec::new(), &mut raw) {
            out.insert(section, root);
            continue;
        }
        // Nothing smaller holds the problem: the whole section goes back.
        let fallback = work.fallback(&raw).filter(|value| fits(&section, value));
        work.record(&raw, value, fallback.is_none());
        if let Some(value) = fallback {
            out.insert(section, value);
        }
    }
    // Sections are independent fields, so sections that fit alone fit
    // together; if that ever stops being true the file must not read as
    // the defaults.
    let config = Value::Table(out).try_into()?;
    Ok(Salvaged {
        config,
        repairs: work.repairs,
        file: None,
    })
}

/// Whether `value` reads as the config's `section`. A trial holds just that
/// section (every section has its own defaults), so it costs that section,
/// not the whole config.
fn fits(section: &str, value: &Value) -> bool {
    Value::Table(Table::from_iter([(section.to_string(), value.clone())]))
        .try_into::<ShellConfig>()
        .is_ok()
}

struct Work<'a> {
    /// The top-level section being repaired.
    section: String,
    /// The config in use, as a table: where repaired values come from.
    base: Option<&'a Table>,
    repairs: Vec<Repair>,
}

impl Work<'_> {
    fn fits(&self, root: &Value) -> bool {
        fits(&self.section, root)
    }

    /// The config in use's value at `raw`, a path into the file.
    fn fallback(&self, raw: &[Step]) -> Option<Value> {
        self.in_use(raw).or_else(|| closed(raw))
    }

    /// The config in use's value at `raw`.
    fn in_use(&self, raw: &[Step]) -> Option<Value> {
        let (first, rest) = raw.split_first()?;
        let Step::Key(section) = first else {
            return None;
        };
        let mut value = self.base?.get(section)?;
        for step in rest {
            value = match step {
                Step::Key(key) => value.as_table()?.get(key)?,
                Step::Item { id: Some(id), .. } => find(value.as_array()?, id)?,
                // An entry without identity may be any of the base's.
                Step::Item { id: None, .. } => return None,
            };
        }
        Some(value.clone())
    }

    fn record(&mut self, raw: &[Step], value: Value, removed: bool) {
        self.repairs.push(Repair {
            steps: raw.to_vec(),
            raw: value,
            removed,
        });
    }

    /// Repairs as little under `nav` as makes the section fit. `nav` walks
    /// the section being built; `raw` is the same place in the file.
    ///
    /// Called with the file's value at `nav` and a section that doesn't
    /// fit. `false` when nothing below `nav` holds the problem (the value
    /// itself has to go), with the file's value still in place.
    fn refine(&mut self, root: &mut Value, nav: &mut Vec<Step>, raw: &mut Vec<Step>) -> bool {
        match at(root, nav).cloned() {
            Some(Value::Table(table)) if !table.is_empty() => {
                self.refine_table(root, nav, raw, table)
            }
            Some(Value::Array(items)) if !items.is_empty() => {
                self.refine_array(root, nav, raw, items)
            }
            _ => false,
        }
    }

    fn refine_table(
        &mut self,
        root: &mut Value,
        nav: &mut Vec<Step>,
        raw: &mut Vec<Step>,
        table: Table,
    ) -> bool {
        // Every key at its fallback first.
        let fallbacks: Vec<Option<Value>> = table
            .keys()
            .map(|key| {
                raw.push(Step::Key(key.clone()));
                let fallback = self.fallback(raw);
                raw.pop();
                fallback
            })
            .collect();
        let stripped: Table = table
            .keys()
            .zip(&fallbacks)
            .filter_map(|(key, value)| Some((key.clone(), value.clone()?)))
            .collect();
        // The file's keys the entry needs before it reads at all (a kind
        // tag, required fields), each kept as the file has it ([`skeletons`]).
        // Everything else is then contained key by key.
        let mut skeleton = None;
        for picked in skeletons(table.len()) {
            let mut trial = stripped.clone();
            for (index, (key, value)) in table.iter().enumerate() {
                if picked.keeps(index) {
                    trial.insert(key.clone(), value.clone());
                }
            }
            set(root, nav, Value::Table(trial));
            if self.fits(root) {
                skeleton = Some(picked);
                break;
            }
        }
        let Some(skeleton) = skeleton else {
            set(root, nav, Value::Table(table));
            return false;
        };
        // Then the file's other values back one by one.
        for (index, ((key, value), fallback)) in table.into_iter().zip(fallbacks).enumerate() {
            if skeleton.keeps(index) {
                continue;
            }
            put(root, nav, &key, Some(value.clone()));
            if self.fits(root) {
                continue;
            }
            nav.push(Step::Key(key.clone()));
            raw.push(Step::Key(key.clone()));
            let contained = self.refine(root, nav, raw);
            if !contained {
                self.record(raw, value, fallback.is_none());
            }
            nav.pop();
            raw.pop();
            if !contained {
                put(root, nav, &key, fallback);
            }
        }
        true
    }

    fn refine_array(
        &mut self,
        root: &mut Value,
        nav: &mut Vec<Step>,
        raw: &mut Vec<Step>,
        items: Vec<Value>,
    ) -> bool {
        set(root, nav, Value::Array(Vec::new()));
        if !self.fits(root) {
            // A fixed-length list: it goes back as a whole.
            set(root, nav, Value::Array(items));
            return false;
        }
        let ids = identities(&items);
        let guarded = runs_commands(raw);
        for (index, (item, id)) in items.into_iter().zip(ids).enumerate() {
            raw.push(Step::Item { index, id });
            let position = push(root, nav, item.clone());
            if !self.fits(root) {
                nav.push(Step::Item {
                    index: position,
                    id: None,
                });
                let before = self.repairs.len();
                let mut contained = self.refine(root, nav, raw);
                if contained && guarded && self.repairs.len() > before {
                    // A value it had to guess (a default) could widen when
                    // it runs, and one kept from the entry in use could go
                    // with the file's command where neither ran it: the
                    // entry in use takes its place whole, or none does.
                    self.repairs.truncate(before);
                    contained = false;
                }
                nav.pop();
                if !contained {
                    pop(root, nav);
                    // The entry the config in use has under the same identity.
                    let mut replaced = false;
                    if let Some(previous) = self.fallback(raw) {
                        push(root, nav, previous);
                        replaced = self.fits(root);
                        if !replaced {
                            pop(root, nav);
                        }
                    }
                    self.record(raw, item, !replaced);
                }
            }
            raw.pop();
        }
        true
    }
}

/// Most keys a table can have for [`skeletons`] to try pairs of them:
/// tables that need a pair (a tagged entry with one required field) are
/// small.
const PAIRED_KEYS: usize = 24;

/// A set of a table's keys, by position, kept as the file has them.
#[derive(Debug, PartialEq)]
enum Skeleton {
    /// Every key but this one.
    AllBut(usize),
    /// Just these.
    Only(Vec<usize>),
}

impl Skeleton {
    fn keeps(&self, index: usize) -> bool {
        match self {
            Self::AllBut(left_out) => index != *left_out,
            Self::Only(keys) => keys.contains(&index),
        }
    }
}

/// The sets of a table's `count` keys tried, in turn, as the keys it needs
/// before it reads at all, most first so the file's own kind and fields win
/// over the value in use: every key but one, then (in a table of at most
/// [`PAIRED_KEYS`] keys) each pair, each key alone, and none. About `2 *
/// count` sets past that size, so an entry that never reads (a kind this
/// version doesn't know) costs a bounded number of trials.
fn skeletons(count: usize) -> impl Iterator<Item = Skeleton> {
    let small = count <= PAIRED_KEYS;
    let all_but_one = (0..count).filter(move |_| count > 1).map(Skeleton::AllBut);
    // With three keys, the pairs are all of them but one; with two, so are
    // the single keys.
    let pairs = (0..count)
        .filter(move |_| small && count > 3)
        .flat_map(move |one| (one + 1..count).map(move |two| Skeleton::Only(vec![one, two])));
    let singles = (0..count).filter(move |_| count > 2).map(|one| Skeleton::Only(vec![one]));
    all_but_one.chain(pairs).chain(singles).chain(std::iter::once(Skeleton::Only(Vec::new())))
}

/// Switches that let commands run on their own: one this version can't
/// read, with no value in use to keep (a first start), is off rather than
/// at its default (on).
const FAILS_CLOSED: [[&str; 2]; 1] = [["hooks", "enabled"]];

/// The value a switch in [`FAILS_CLOSED`] takes when it can't be read.
fn closed(raw: &[Step]) -> Option<Value> {
    FAILS_CLOSED
        .iter()
        .any(|switch| {
            raw.len() == switch.len()
                && raw.iter().zip(switch).all(|(step, key)| matches!(step, Step::Key(have) if have == key))
        })
        .then_some(Value::Boolean(false))
}

/// Lists whose entries run a command on their own (an idle behaviour, an
/// event hook): an entry with a value this version can't read keeps the
/// entry in use under its identity, or is left out. A default in its place
/// (any power source, an enabled switch, another event) could run the
/// command where it never ran before.
pub(crate) const RUNS_COMMANDS: [[&str; 2]; 2] = [["idle", "behaviors"], ["hooks", "rules"]];

fn runs_commands(raw: &[Step]) -> bool {
    RUNS_COMMANDS.iter().any(|list| {
        raw.len() == list.len()
            && raw.iter().zip(list).all(|(step, key)| matches!(step, Step::Key(have) if have == key))
    })
}

/// Each entry's identity, as preference patches address entries: its `id`,
/// else its `name` (the first field any entry sets), when it is set, as
/// loading keeps it (a padded one is trimmed, so a save would no longer
/// find it) and no other entry's comes to the same once trimmed. An entry
/// without one is never matched with another: its list is carried over as
/// a whole, and a repaired value is never put into a different entry.
/// A field that gives every entry an identity wins over one that doesn't.
pub(crate) fn identities(items: &[Value]) -> Vec<Option<(&'static str, String)>> {
    let by = |field: &'static str| {
        // A blank or missing one is no identity, for that entry alone.
        let ids: Vec<Option<&str>> = items
            .iter()
            .map(|item| item.get(field).and_then(Value::as_str).filter(|id| !id.trim().is_empty()))
            .collect();
        if ids.iter().all(Option::is_none) {
            return None;
        }
        let shared = |id: &str| ids.iter().flatten().filter(|other| other.trim() == id).count() > 1;
        Some(
            ids.iter()
                .map(|id| id.filter(|id| id.trim() == *id && !shared(id)).map(|id| (field, id.to_string())))
                .collect::<Vec<_>>(),
        )
    };
    let fields: Vec<_> = ["id", "name"].into_iter().filter_map(by).collect();
    fields
        .iter()
        .find(|ids| ids.iter().all(Option::is_some))
        .or(fields.first())
        .cloned()
        .unwrap_or_else(|| vec![None; items.len()])
}

/// The one entry of `items` with this identity: none when two have it (the
/// list it is looked up in may not tell its entries apart).
fn find<'v>(items: &'v [Value], id: &(&'static str, String)) -> Option<&'v Value> {
    find_index(items, id).map(|at| &items[at])
}

fn find_index(items: &[Value], (field, id): &(&'static str, String)) -> Option<usize> {
    unique_at(items, field, id)
}

/// The position of the one entry of `items` whose `field` is `id`.
fn unique_at(items: &[Value], field: &str, id: &str) -> Option<usize> {
    let has = |item: &Value| item.get(field).and_then(Value::as_str) == Some(id);
    let at = items.iter().position(has)?;
    (!items[at + 1..].iter().any(has)).then_some(at)
}

/// The one entry of `items` whose `field` is `id`.
pub(crate) fn entry<'v>(items: &'v [Value], field: &str, id: &str) -> Option<&'v Value> {
    unique_at(items, field, id).map(|at| &items[at])
}

/// [`entry`], to change it.
pub(crate) fn entry_mut<'v>(items: &'v mut [Value], field: &str, id: &str) -> Option<&'v mut Value> {
    let at = unique_at(items, field, id)?;
    Some(&mut items[at])
}

/// The value at `nav` (positions are into the section being built).
fn at<'v>(mut value: &'v Value, nav: &[Step]) -> Option<&'v Value> {
    for step in nav {
        value = match step {
            Step::Key(key) => value.as_table()?.get(key)?,
            Step::Item { index, .. } => value.as_array()?.get(*index)?,
        };
    }
    Some(value)
}

fn at_mut<'v>(mut value: &'v mut Value, nav: &[Step]) -> Option<&'v mut Value> {
    for step in nav {
        value = match step {
            Step::Key(key) => value.as_table_mut()?.get_mut(key)?,
            Step::Item { index, .. } => value.as_array_mut()?.get_mut(*index)?,
        };
    }
    Some(value)
}

fn set(root: &mut Value, nav: &[Step], value: Value) {
    if let Some(slot) = at_mut(root, nav) {
        *slot = value;
    }
}

/// Sets (or, with `None`, removes) `key` of the table at `nav`.
fn put(root: &mut Value, nav: &[Step], key: &str, value: Option<Value>) {
    if let Some(table) = at_mut(root, nav).and_then(Value::as_table_mut) {
        match value {
            Some(value) => table.insert(key.to_string(), value),
            None => table.remove(key),
        };
    }
}

/// Appends to the list at `nav`; returns the new entry's position.
fn push(root: &mut Value, nav: &[Step], value: Value) -> usize {
    at_mut(root, nav)
        .and_then(Value::as_array_mut)
        .map_or(0, |items| {
            items.push(value);
            items.len() - 1
        })
}

fn pop(root: &mut Value, nav: &[Step]) {
    if let Some(items) = at_mut(root, nav).and_then(Value::as_array_mut) {
        items.pop();
    }
}

/// The repaired values a save carries over, from `repairs` of `file`: an
/// entry of a list without identities can't be told apart from its
/// neighbours, so such a list is carried over whole (while it is
/// unchanged), as the file has it.
pub(crate) fn preserved(file: &Table, repairs: &[Repair]) -> Vec<Repair> {
    let mut units: Vec<Repair> = Vec::with_capacity(repairs.len());
    for repair in repairs {
        let anonymous = repair
            .steps
            .iter()
            .position(|step| matches!(step, Step::Item { id: None, .. }));
        let unit = match anonymous {
            Some(list) => {
                let steps = &repair.steps[..list];
                let Some(raw) = lookup(file, steps) else {
                    continue;
                };
                Repair {
                    steps: steps.to_vec(),
                    raw: raw.clone(),
                    removed: false,
                }
            }
            None => repair.clone(),
        };
        if !units.iter().any(|known| known.steps == unit.steps) {
            units.push(unit);
        }
    }
    // A list carried over whole goes back first ([`restore`]): a unit
    // inside it, put back before it, would make the list differ from the
    // one read and keep the whole list from being written back.
    let whole = whole_lists(repairs);
    units.sort_by_key(|unit| !whole.contains(&unit.steps));
    units
}

/// The lists `repairs` carry over whole: those with an entry that has no
/// identity.
fn whole_lists(repairs: &[Repair]) -> Vec<Vec<Step>> {
    repairs
        .iter()
        .filter_map(|repair| {
            let list = repair.steps.iter().position(|step| matches!(step, Step::Item { id: None, .. }))?;
            Some(repair.steps[..list].to_vec())
        })
        .collect()
}

/// Writes the file's text of each repaired value ([`preserved`]) back into
/// `out` (the config being saved) where you haven't changed that setting:
/// where `out` still equals `saved`, the config as read from the file.
/// Returns the values it wrote back, which the saved file holds again.
///
/// A list carried over whole goes first ([`preserved`]): once it is back,
/// the units inside it find their values differ from the ones read and are
/// left as they are. When you changed the list, it doesn't go back, and
/// each value with its own identity in it still goes back on its own.
pub(crate) fn restore(out: &mut Table, saved: &Table, units: &[Repair]) -> Vec<Repair> {
    let mut written = Vec::new();
    for unit in units {
        let Some((last, parent)) = unit.steps.split_last() else {
            continue;
        };
        let (raw, removed) = (&unit.raw, unit.removed);
        let before = lookup_table(saved, parent);
        let wrote = match last {
            Step::Key(key) => match table_mut(out, parent) {
                Some(target) if target.get(key) == before.and_then(|table| table.get(key)) => {
                    target.insert(key.clone(), raw.clone());
                    true
                }
                _ => false,
            },
            Step::Item { index, id: Some(id) } => {
                let Some(items) = list_mut(out, parent) else {
                    continue;
                };
                let (field, name) = id;
                let taken = items.iter().any(|item| item.get(*field).and_then(Value::as_str) == Some(name.as_str()));
                match find_index(items, id) {
                    // Left out when read: it goes back where it was, unless
                    // an entry has its identity now.
                    None if removed && !taken => {
                        items.insert((*index).min(items.len()), raw.clone());
                        true
                    }
                    Some(at) if !removed => {
                        let previous = lookup_list(saved, parent).and_then(|list| find(list, id));
                        let unchanged = previous == Some(&items[at]);
                        if unchanged {
                            items[at] = raw.clone();
                        }
                        unchanged
                    }
                    _ => false,
                }
            }
            Step::Item { id: None, .. } => false,
        };
        if wrote {
            written.push(unit.clone());
        }
    }
    written
}

/// The value at `steps` in a table shaped like the file (entries by identity).
fn lookup<'v>(table: &'v Table, steps: &[Step]) -> Option<&'v Value> {
    let (first, rest) = steps.split_first()?;
    let Step::Key(key) = first else {
        return None;
    };
    let mut value = table.get(key)?;
    for step in rest {
        value = match step {
            Step::Key(key) => value.as_table()?.get(key)?,
            Step::Item { id: Some(id), .. } => find(value.as_array()?, id)?,
            Step::Item { id: None, .. } => return None,
        };
    }
    Some(value)
}

fn lookup_table<'v>(table: &'v Table, steps: &[Step]) -> Option<&'v Table> {
    if steps.is_empty() {
        return Some(table);
    }
    lookup(table, steps)?.as_table()
}

fn lookup_list<'v>(table: &'v Table, steps: &[Step]) -> Option<&'v Vec<Value>> {
    lookup(table, steps)?.as_array()
}

/// The table at `steps` in `out`. A table the config being saved doesn't
/// have is never made up: a section only an older version wrote (the
/// single `[bar]`, moved into `[bars]` on load) would come back to life.
fn table_mut<'v>(out: &'v mut Table, steps: &[Step]) -> Option<&'v mut Table> {
    if steps.is_empty() {
        return Some(out);
    }
    let (last, parent) = steps.split_last()?;
    let value = match last {
        Step::Key(key) => table_mut(out, parent)?.get_mut(key)?,
        Step::Item { id: Some(id), .. } => {
            let items = list_mut(out, parent)?;
            let at = find_index(items, id)?;
            &mut items[at]
        }
        Step::Item { id: None, .. } => return None,
    };
    value.as_table_mut()
}

fn list_mut<'v>(out: &'v mut Table, steps: &[Step]) -> Option<&'v mut Vec<Value>> {
    let (Step::Key(key), parent) = steps.split_last()? else {
        return None;
    };
    table_mut(out, parent)?.get_mut(key)?.as_array_mut()
}

/// Most distinct values [`first_report`] remembers; later ones are always
/// reported (a file is never that broken in practice).
const REPORTED_LIMIT: usize = 512;

/// Whether `what` (a setting and its value) is reported for the first time
/// in this process. A value kept in the file is repaired on every read, and
/// the log should say so once.
pub fn first_report(what: &str) -> bool {
    static REPORTED: Mutex<Option<HashSet<u64>>> = Mutex::new(None);
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    what.hash(&mut hasher);
    let key = hasher.finish();
    let mut reported = REPORTED.lock().unwrap_or_else(PoisonError::into_inner);
    let reported = reported.get_or_insert_with(HashSet::new);
    if reported.contains(&key) {
        return false;
    }
    if reported.len() < REPORTED_LIMIT {
        reported.insert(key);
    }
    true
}


