use freedesktop_desktop_entry::{DesktopEntry, Iter};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub mimetypes: Vec<String>,
}

#[derive(Default)]
pub struct DesktopEntryManager {
    entries: HashMap<String, AppEntry>,
}

impl DesktopEntryManager {
    /// `dirs` are `applications` dirs, highest priority first.
    pub fn load(dirs: &[PathBuf], locales: &[String]) -> Self {
        let mut entries = HashMap::new();
        let mut seen = HashSet::new();
        // One dir at a time: Iter's order across several paths is not a precedence guarantee.
        for dir in dirs {
            for entry in Iter::new(std::iter::once(dir.clone())).entries(Some(locales)) {
                let Ok(rel) = entry.path.strip_prefix(dir) else {
                    continue;
                };
                // Spec: subdirectory separators become '-' in the desktop file ID.
                let id = rel.to_string_lossy().replace('/', "-");
                // A Hidden entry still shadows lower-priority ones: that is how users delete apps.
                if !seen.insert(id.clone()) || entry.desktop_entry("Hidden") == Some("true") {
                    continue;
                }
                let Some(name) = entry.name(locales).map(|n| n.into_owned()) else {
                    continue;
                };
                let mimetypes = mimetypes_of(&entry);
                entries.insert(id.clone(), AppEntry { id, name, mimetypes });
            }
        }
        Self { entries }
    }

    pub fn apps(&self) -> Vec<&AppEntry> {
        let mut apps: Vec<_> = self
            .entries
            .values()
            .filter(|e| !e.mimetypes.is_empty())
            .collect();
        apps.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        apps
    }

    pub fn get(&self, id: &str) -> Option<&AppEntry> {
        self.entries.get(id)
    }

    pub fn is_installed(&self, id: &str) -> bool {
        self.entries.contains_key(id)
    }

    pub fn main_types(&self) -> Vec<String> {
        let mut types: Vec<String> = self
            .apps()
            .iter()
            .flat_map(|a| &a.mimetypes)
            .filter_map(|m| m.split('/').next())
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .collect();
        types.sort();
        types.dedup();
        types
    }
}

fn mimetypes_of(entry: &DesktopEntry) -> Vec<String> {
    entry
        .mime_type()
        .into_iter()
        .flatten()
        .filter(|m| !m.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_dir() -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("pick_def_app-de-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_entry(dir: &Path, file: &str, name: &str, extra: &str) {
        fs::create_dir_all(dir.join(file).parent().unwrap()).unwrap();
        fs::write(
            dir.join(file),
            format!("[Desktop Entry]\nType=Application\nName={name}\nExec=true\n{extra}\n"),
        )
        .unwrap();
    }

    fn load(dirs: &[&Path]) -> DesktopEntryManager {
        let dirs: Vec<PathBuf> = dirs.iter().map(|d| d.to_path_buf()).collect();
        DesktopEntryManager::load(&dirs, &[])
    }

    #[test]
    fn user_dir_overrides_system() {
        let (a, b) = (temp_dir(), temp_dir());
        write_entry(&a, "foo.desktop", "User", "MimeType=text/plain;");
        write_entry(&b, "foo.desktop", "System", "MimeType=text/plain;");
        let m = load(&[&a, &b]);
        assert_eq!(m.get("foo.desktop").unwrap().name, "User");
    }

    #[test]
    fn hidden_entry_is_skipped() {
        let a = temp_dir();
        write_entry(&a, "foo.desktop", "Foo", "Hidden=true\nMimeType=text/plain;");
        let m = load(&[&a]);
        assert!(m.get("foo.desktop").is_none());
        assert!(!m.is_installed("foo.desktop"));
    }

    #[test]
    fn hidden_user_entry_shadows_system() {
        let (a, b) = (temp_dir(), temp_dir());
        write_entry(&a, "foo.desktop", "User", "Hidden=true");
        write_entry(&b, "foo.desktop", "System", "MimeType=text/plain;");
        assert!(!load(&[&a, &b]).is_installed("foo.desktop"));
    }

    #[test]
    fn no_mimetype_entry_installed_but_not_listed() {
        let a = temp_dir();
        write_entry(&a, "foo.desktop", "Foo", "");
        let m = load(&[&a]);
        assert!(m.is_installed("foo.desktop"));
        assert!(m.apps().is_empty());
    }

    #[test]
    fn same_name_different_ids_both_kept() {
        let a = temp_dir();
        write_entry(&a, "a.desktop", "Viewer", "MimeType=image/png;");
        write_entry(&a, "b.desktop", "Viewer", "MimeType=image/png;");
        assert_eq!(load(&[&a]).apps().len(), 2);
    }

    #[test]
    fn nested_dir_id_uses_dash() {
        let a = temp_dir();
        write_entry(&a, "wine/foo.desktop", "Foo", "MimeType=text/plain;");
        let m = load(&[&a]);
        assert!(m.is_installed("wine-foo.desktop"));
        assert!(!m.is_installed("foo.desktop"));
    }

    #[test]
    fn main_types_sorted_unique() {
        let a = temp_dir();
        write_entry(&a, "a.desktop", "A", "MimeType=image/png;image/jpeg;text/plain;");
        assert_eq!(load(&[&a]).main_types(), ["image", "text"]);
    }
}
