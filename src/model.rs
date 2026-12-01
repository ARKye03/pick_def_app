use crate::desktop_entries::AppEntry;
use fuzzy_matcher::FuzzyMatcher;
use fuzzy_matcher::skim::SkimMatcherV2;
use std::collections::{BTreeSet, HashSet};

pub fn visible_apps<'a>(
    apps: &[&'a AppEntry],
    query: &str,
    enabled: &HashSet<String>,
) -> Vec<&'a AppEntry> {
    let matcher = SkimMatcherV2::default();
    let mut shown: Vec<&AppEntry> = apps
        .iter()
        .copied()
        .filter(|a| query.is_empty() || matcher.fuzzy_match(&a.name, query).is_some())
        .filter(|a| {
            a.mimetypes
                .iter()
                .any(|m| m.split('/').next().is_some_and(|t| enabled.contains(t)))
        })
        .collect();
    shown.sort_by(|a, b| (a.name.to_lowercase(), &a.id).cmp(&(b.name.to_lowercase(), &b.id)));
    shown
}

#[derive(Default)]
pub struct Checks {
    owner: Option<String>,
    checked: BTreeSet<String>,
}

impl Checks {
    /// `None` (selection lost, e.g. list refiltered) keeps the checks.
    pub fn select(&mut self, app: Option<&str>) {
        if let Some(app) = app
            && self.owner.as_deref() != Some(app)
        {
            self.owner = Some(app.to_string());
            self.checked.clear();
        }
    }

    pub fn toggle(&mut self, mime: &str, on: bool) {
        if on {
            self.checked.insert(mime.to_string());
        } else {
            self.checked.remove(mime);
        }
    }

    pub fn set_all(&mut self, mimes: &[String], on: bool) {
        for m in mimes {
            self.toggle(m, on);
        }
    }

    pub fn checked(&self) -> &BTreeSet<String> {
        &self.checked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, mimes: &str) -> AppEntry {
        AppEntry {
            id: id.into(),
            name: name.into(),
            mimetypes: mimes.split(';').map(String::from).collect(),
        }
    }

    fn names(apps: Vec<&AppEntry>) -> Vec<&str> {
        apps.into_iter().map(|a| a.name.as_str()).collect()
    }

    fn enabled(types: &[&str]) -> HashSet<String> {
        types.iter().map(|t| t.to_string()).collect()
    }

    #[test]
    fn chip_off_hides_app() {
        let a = app("a.desktop", "A", "image/png");
        assert!(visible_apps(&[&a], "", &enabled(&["text"])).is_empty());
    }

    #[test]
    fn chip_any_type_enough() {
        let a = app("a.desktop", "A", "image/png;text/plain");
        assert_eq!(names(visible_apps(&[&a], "", &enabled(&["text"]))), ["A"]);
    }

    #[test]
    fn fuzzy_query_filters() {
        let f = app("f.desktop", "Firefox", "text/html");
        let m = app("m.desktop", "mpv", "text/html");
        let got = visible_apps(&[&f, &m], "ffx", &enabled(&["text"]));
        assert_eq!(names(got), ["Firefox"]);
    }

    #[test]
    fn sorted_case_insensitive() {
        let b = app("b.desktop", "beta", "text/plain");
        let a = app("a.desktop", "Alpha", "text/plain");
        let got = visible_apps(&[&b, &a], "", &enabled(&["text"]));
        assert_eq!(names(got), ["Alpha", "beta"]);
    }

    #[test]
    fn checks_survive_reselect_of_same_app() {
        let mut c = Checks::default();
        c.select(Some("a"));
        c.toggle("x", true);
        c.select(None);
        c.select(Some("a"));
        assert_eq!(c.checked(), &BTreeSet::from(["x".to_string()]));
    }

    #[test]
    fn checks_reset_on_other_app() {
        let mut c = Checks::default();
        c.select(Some("a"));
        c.toggle("x", true);
        c.select(None);
        c.select(Some("b"));
        assert!(c.checked().is_empty());
    }

    #[test]
    fn set_all_toggles_many() {
        let mut c = Checks::default();
        let mimes = ["x".to_string(), "y".to_string()];
        c.set_all(&mimes, true);
        assert_eq!(c.checked().len(), 2);
        c.set_all(&mimes[..1], false);
        assert_eq!(c.checked(), &BTreeSet::from(["y".to_string()]));
    }
}
