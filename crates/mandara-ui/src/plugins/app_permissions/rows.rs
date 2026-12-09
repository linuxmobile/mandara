//! App labels and the search index are built once per installed-app snapshot.

use gpui::SharedString;
use super::InstalledApp;

/// Up to two initials of an app's name, for its monogram seat.
pub(super) fn initials(name: &str) -> String {
    name.split_whitespace().take(2).filter_map(|part| part.chars().next()).flat_map(char::to_uppercase).collect()
}

pub(super) struct Row {
    pub app: InstalledApp,
    pub id: SharedString,
    pub name: SharedString,
    pub subtitle: SharedString,
    pub initials: SharedString,
    search: String,
}
impl Row {
    pub fn new(app: InstalledApp) -> Self {
        let id = format!("permission-app-{}-{}", app.id, app.installation).into();
        let name = app.name.clone().into();
        // The installation is shown as its own pill in the row.
        let subtitle = app.id.clone().into();
        let initials = initials(&app.name);
        let search = format!("{} {} {}", app.name, app.id, app.installation).to_lowercase();
        Self { app, id, name, subtitle, initials: initials.into(), search }
    }
    pub fn matches(&self, query: &str) -> bool { self.search.contains(query) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn searches_reach_every_app_and_keep_its_installation_identity() {
        let row = Row::new(InstalledApp { id: "io.github.example.Music".into(), name: "Music Box".into(), installation: "user".into() });
        assert!(row.matches("music"));
        assert!(row.matches("io.github.example"));
        assert!(row.matches("user"));
        assert!(!row.matches("system"));
        assert_eq!(row.initials.as_ref(), "MB");
    }
}
