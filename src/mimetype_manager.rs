use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const DEFAULTS_SECTION: &str = "[Default Applications]";

pub struct XdgDirs {
    pub config_home: PathBuf,
    pub config_dirs: Vec<PathBuf>,
    pub data_home: PathBuf,
    pub data_dirs: Vec<PathBuf>,
    pub desktops: Vec<String>,
}

impl XdgDirs {
    pub fn from_env() -> Result<Self, String> {
        Self::from_vars(|k| std::env::var(k).ok())
    }

    fn from_vars(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let get = |k: &str| get(k).filter(|v| !v.is_empty());
        let home = PathBuf::from(get("HOME").ok_or("HOME is not set")?);
        // The spec says relative paths are invalid and must be ignored.
        let dir = |k: &str, default: PathBuf| {
            get(k)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or(default)
        };
        let list = |k: &str, default: &str| -> Vec<PathBuf> {
            let paths: Vec<PathBuf> = get(k)
                .unwrap_or_default()
                .split(':')
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .collect();
            if paths.is_empty() {
                default.split(':').map(PathBuf::from).collect()
            } else {
                paths
            }
        };
        Ok(Self {
            config_home: dir("XDG_CONFIG_HOME", home.join(".config")),
            config_dirs: list("XDG_CONFIG_DIRS", "/etc/xdg"),
            data_home: dir("XDG_DATA_HOME", home.join(".local/share")),
            data_dirs: list("XDG_DATA_DIRS", "/usr/local/share:/usr/share"),
            desktops: get("XDG_CURRENT_DESKTOP")
                .unwrap_or_default()
                .split(':')
                .filter(|d| !d.is_empty())
                .map(str::to_lowercase)
                .collect(),
        })
    }

    pub fn mimeapps_files(&self) -> Vec<PathBuf> {
        let config = std::iter::once(&self.config_home)
            .chain(&self.config_dirs)
            .cloned();
        let data = self.application_dirs();
        config
            .chain(data)
            .flat_map(|dir| self.mimeapps_in(&dir))
            .collect()
    }

    pub fn application_dirs(&self) -> Vec<PathBuf> {
        std::iter::once(&self.data_home)
            .chain(&self.data_dirs)
            .map(|d| d.join("applications"))
            .collect()
    }

    fn mimeapps_in(&self, dir: &Path) -> Vec<PathBuf> {
        self.desktops
            .iter()
            .map(|d| dir.join(format!("{d}-mimeapps.list")))
            .chain(std::iter::once(dir.join("mimeapps.list")))
            .collect()
    }
}

fn line_body(line: &str) -> &str {
    line.trim_end_matches(['\n', '\r'])
}

fn is_header(body: &str) -> bool {
    let body = body.trim();
    body.starts_with('[') && body.ends_with(']')
}

fn key_of(body: &str) -> Option<&str> {
    let body = body.trim_start();
    if body.starts_with('#') {
        return None;
    }
    body.split_once('=').map(|(k, _)| k.trim())
}

fn parse_defaults(content: &str) -> HashMap<String, Vec<String>> {
    let mut defaults = HashMap::new();
    let mut in_defaults = false;
    for line in content.lines() {
        if is_header(line) {
            in_defaults = line.trim() == DEFAULTS_SECTION;
        } else if in_defaults && let Some((key, value)) = line.split_once('=') {
            if key.trim_start().starts_with('#') {
                continue;
            }
            let ids = value
                .split(';')
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(String::from)
                .collect();
            defaults.entry(key.trim().to_string()).or_insert(ids);
        }
    }
    defaults
}

/// Sets each key in every `[Default Applications]` section, appending missing keys to the
/// first one (or a new one). Every other byte passes through unchanged.
pub fn edit_defaults(content: &str, pairs: &[(&str, &str)]) -> String {
    let eol = if content.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut lines: Vec<String> = content.split_inclusive('\n').map(String::from).collect();
    let mut found = HashSet::new();
    let mut in_defaults = false;
    let mut in_first_defaults = false;
    let mut insert_at = None;

    for (i, line) in lines.iter_mut().enumerate() {
        let body = line_body(line);
        if is_header(body) {
            in_defaults = body.trim() == DEFAULTS_SECTION;
            in_first_defaults = in_defaults && insert_at.is_none();
            if in_first_defaults {
                insert_at = Some(i + 1);
            }
            continue;
        }
        if !in_defaults {
            continue;
        }
        // Insert after the section's last non-blank line so trailing blank lines stay before the next header.
        if in_first_defaults && !body.trim().is_empty() {
            insert_at = Some(i + 1);
        }
        if let Some(key) = key_of(body)
            && let Some((k, v)) = pairs.iter().find(|(k, _)| *k == key)
        {
            let ending = &line[body.len()..];
            *line = format!("{k}={v}{ending}");
            found.insert(*k);
        }
    }

    let mut missing = Vec::new();
    for (k, v) in pairs {
        if found.insert(k) {
            missing.push(format!("{k}={v}{eol}"));
        }
    }
    if missing.is_empty() {
        return lines.concat();
    }

    let at = match insert_at {
        Some(at) => at,
        None => {
            missing.insert(0, format!("{DEFAULTS_SECTION}{eol}"));
            lines.len()
        }
    };
    if at > 0 && !lines[at - 1].ends_with('\n') {
        lines[at - 1].push_str(eol);
    }
    lines.splice(at..at, missing);
    lines.concat()
}

pub struct MimeApps {
    dirs: XdgDirs,
    files: Vec<(PathBuf, HashMap<String, Vec<String>>)>,
}

impl MimeApps {
    pub fn load(dirs: XdgDirs) -> Self {
        let mut apps = Self {
            dirs,
            files: Vec::new(),
        };
        apps.reload();
        apps
    }

    fn reload(&mut self) {
        self.files = self
            .dirs
            .mimeapps_files()
            .into_iter()
            .filter_map(|path| {
                let content = fs::read_to_string(&path).ok()?;
                Some((path, parse_defaults(&content)))
            })
            .collect();
    }

    fn ids(&self, path: &Path, mime: &str) -> Option<&Vec<String>> {
        self.files.iter().find(|(p, _)| p == path)?.1.get(mime)
    }

    /// First installed id in priority order, else the first raw id from the highest-priority file.
    pub fn default_for(&self, mime: &str, installed: impl Fn(&str) -> bool) -> Option<String> {
        let mut fallback = None;
        for ids in self.files.iter().filter_map(|(_, d)| d.get(mime)) {
            if let Some(id) = ids.iter().find(|id| installed(id)) {
                return Some(id.clone());
            }
            if fallback.is_none() {
                fallback = ids.first().cloned();
            }
        }
        fallback
    }

    /// Writes to the highest-priority user file already defining each key, else
    /// `$XDG_CONFIG_HOME/mimeapps.list`, so a desktop-specific file can't shadow the write.
    pub fn set_defaults(&mut self, mimes: &[String], id: &str) -> Result<(), SaveError> {
        self.reload();
        let fallback = self.dirs.config_home.join("mimeapps.list");
        let targets = self.dirs.mimeapps_in(&self.dirs.config_home);
        let mut groups: Vec<(PathBuf, Vec<(&str, &str)>)> =
            targets.iter().map(|t| (t.clone(), Vec::new())).collect();
        for mime in mimes {
            let target = targets
                .iter()
                .find(|t| self.ids(t, mime).is_some())
                .unwrap_or(&fallback);
            let group = groups.iter_mut().find(|(t, _)| t == target).unwrap();
            group.1.push((mime, id));
        }

        let mut saved = Vec::new();
        let mut result = Ok(());
        for (target, pairs) in groups.iter().filter(|(_, p)| !p.is_empty()) {
            if let Err(error) = write_defaults(target, pairs) {
                result = Err(SaveError {
                    saved,
                    failed: target.clone(),
                    error,
                });
                break;
            }
            saved.push(target.clone());
        }
        self.reload();
        result
    }
}

fn write_defaults(target: &Path, pairs: &[(&str, &str)]) -> io::Result<()> {
    // Resolve symlinks so the link itself survives the rename.
    let is_link = fs::symlink_metadata(target).is_ok_and(|m| m.file_type().is_symlink());
    if is_link && !target.exists() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "symlink target does not exist",
        ));
    }
    let path = if target.exists() {
        fs::canonicalize(target)?
    } else {
        target.to_path_buf()
    };
    let (content, perms) = match fs::read_to_string(&path) {
        Ok(content) => (content, Some(fs::metadata(&path)?.permissions())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (String::new(), None),
        Err(e) => return Err(e),
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    let written = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(edit_defaults(&content, pairs).as_bytes())?;
        if let Some(perms) = perms {
            file.set_permissions(perms)?;
        }
        file.sync_all()?;
        fs::rename(&tmp, &path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

#[derive(Debug)]
pub struct SaveError {
    pub saved: Vec<PathBuf>,
    pub failed: PathBuf,
    pub error: io::Error,
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "Could not write {}: {}",
            self.failed.display(),
            self.error
        )?;
        if !self.saved.is_empty() {
            let saved: Vec<String> = self.saved.iter().map(|p| p.display().to_string()).collect();
            write!(f, " (saved: {})", saved.join(", "))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_dir() -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("pick_def_app-ma-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn dirs(root: &Path) -> XdgDirs {
        let dirs = XdgDirs {
            config_home: root.join("config"),
            config_dirs: vec![root.join("etc")],
            data_home: root.join("data"),
            data_dirs: vec![],
            desktops: vec!["hyprland".into()],
        };
        fs::create_dir_all(&dirs.config_home).unwrap();
        fs::create_dir_all(&dirs.config_dirs[0]).unwrap();
        dirs
    }

    #[test]
    fn xdg_defaults_when_unset() {
        let x = XdgDirs::from_vars(|k| (k == "HOME").then(|| "/h".to_string())).unwrap();
        assert_eq!(x.config_home, PathBuf::from("/h/.config"));
        assert_eq!(x.config_dirs, vec![PathBuf::from("/etc/xdg")]);
        assert_eq!(x.data_home, PathBuf::from("/h/.local/share"));
        assert_eq!(
            x.data_dirs,
            vec![
                PathBuf::from("/usr/local/share"),
                PathBuf::from("/usr/share")
            ]
        );
        assert!(x.desktops.is_empty());
    }

    #[test]
    fn xdg_requires_home_and_ignores_empty_vars() {
        assert!(XdgDirs::from_vars(|_| None).is_err());
        let x = XdgDirs::from_vars(|k| match k {
            "HOME" => Some("/h".into()),
            "XDG_CONFIG_HOME" => Some(String::new()),
            "XDG_CURRENT_DESKTOP" => Some("Hyprland:GNOME".into()),
            _ => None,
        })
        .unwrap();
        assert_eq!(x.config_home, PathBuf::from("/h/.config"));
        assert_eq!(x.desktops, vec!["hyprland", "gnome"]);
    }

    #[test]
    fn files_in_spec_order() {
        let x = XdgDirs::from_vars(|k| match k {
            "HOME" => Some("/h".into()),
            "XDG_CURRENT_DESKTOP" => Some("Hyprland".into()),
            _ => None,
        })
        .unwrap();
        let files = x.mimeapps_files();
        assert_eq!(
            files[..4],
            [
                PathBuf::from("/h/.config/hyprland-mimeapps.list"),
                PathBuf::from("/h/.config/mimeapps.list"),
                PathBuf::from("/etc/xdg/hyprland-mimeapps.list"),
                PathBuf::from("/etc/xdg/mimeapps.list"),
            ]
        );
        assert_eq!(
            files[4..6],
            [
                PathBuf::from("/h/.local/share/applications/hyprland-mimeapps.list"),
                PathBuf::from("/h/.local/share/applications/mimeapps.list"),
            ]
        );
        assert_eq!(files.len(), 10);
        assert_eq!(
            x.application_dirs(),
            vec![
                PathBuf::from("/h/.local/share/applications"),
                PathBuf::from("/usr/local/share/applications"),
                PathBuf::from("/usr/share/applications"),
            ]
        );
    }

    #[test]
    fn edit_replaces_key_only() {
        let input = "# c\n[Added Associations]\ntext/plain=a.desktop;\n[Default Applications]\ntext/plain = old.desktop\n";
        let expected = "# c\n[Added Associations]\ntext/plain=a.desktop;\n[Default Applications]\ntext/plain=new.desktop\n";
        assert_eq!(
            edit_defaults(input, &[("text/plain", "new.desktop")]),
            expected
        );
    }

    #[test]
    fn edit_replaces_every_occurrence() {
        let input = "[Default Applications]\na=1\n[X]\nk=v\n[Default Applications]\na=2\n";
        let expected = "[Default Applications]\na=n\n[X]\nk=v\n[Default Applications]\na=n\n";
        assert_eq!(edit_defaults(input, &[("a", "n")]), expected);
    }

    #[test]
    fn edit_inserts_into_existing_section() {
        let input = "[Default Applications]\na=1\n\n[Added Associations]\nb=2\n";
        let expected = "[Default Applications]\na=1\nb=new\n\n[Added Associations]\nb=2\n";
        assert_eq!(edit_defaults(input, &[("b", "new")]), expected);
    }

    #[test]
    fn edit_inserts_into_section_at_eof_without_newline() {
        assert_eq!(
            edit_defaults("[Default Applications]\na=1", &[("b", "2")]),
            "[Default Applications]\na=1\nb=2\n"
        );
    }

    #[test]
    fn edit_creates_section() {
        assert_eq!(
            edit_defaults("[Added Associations]\nb=2", &[("a", "1")]),
            "[Added Associations]\nb=2\n[Default Applications]\na=1\n"
        );
        assert_eq!(
            edit_defaults("", &[("a", "1")]),
            "[Default Applications]\na=1\n"
        );
    }

    #[test]
    fn edit_preserves_crlf() {
        let input = "# c\r\n[Default Applications]\r\na=1\r\n[X]\r\nk=v\r\n";
        let out = edit_defaults(input, &[("a", "2"), ("b", "3")]);
        assert_eq!(
            out,
            "# c\r\n[Default Applications]\r\na=2\r\nb=3\r\n[X]\r\nk=v\r\n"
        );
        let out = edit_defaults("[X]\r\nk=v\r\n", &[("a", "1")]);
        assert!(
            out.split_inclusive('\n').all(|l| l.ends_with("\r\n")),
            "{out:?}"
        );
    }

    fn two_files(root: &Path) -> XdgDirs {
        let x = dirs(root);
        fs::write(
            x.config_home.join("mimeapps.list"),
            "[Default Applications]\ntext/plain=gone.desktop;\n",
        )
        .unwrap();
        fs::write(
            x.config_dirs[0].join("mimeapps.list"),
            "[Default Applications]\ntext/plain=b.desktop\n",
        )
        .unwrap();
        x
    }

    #[test]
    fn default_skips_uninstalled_then_falls_through() {
        let m = MimeApps::load(two_files(&temp_dir()));
        assert_eq!(
            m.default_for("text/plain", |id| id == "b.desktop"),
            Some("b.desktop".to_string())
        );
    }

    #[test]
    fn default_raw_id_when_none_installed() {
        let m = MimeApps::load(two_files(&temp_dir()));
        assert_eq!(
            m.default_for("text/plain", |_| false),
            Some("gone.desktop".to_string())
        );
    }

    #[test]
    fn default_none_when_unset() {
        let m = MimeApps::load(two_files(&temp_dir()));
        assert_eq!(m.default_for("image/png", |_| true), None);
    }

    #[test]
    fn set_writes_to_desktop_file_that_has_key() {
        let x = dirs(&temp_dir());
        let desktop = x.config_home.join("hyprland-mimeapps.list");
        let main = x.config_home.join("mimeapps.list");
        let main_content = "# keep\n[Default Applications]\nimage/png=v.desktop\n";
        fs::write(&desktop, "[Default Applications]\ntext/plain=old.desktop\n").unwrap();
        fs::write(&main, main_content).unwrap();
        let mut m = MimeApps::load(x);
        m.set_defaults(&["text/plain".into()], "new.desktop")
            .unwrap();
        assert_eq!(
            fs::read_to_string(&desktop).unwrap(),
            "[Default Applications]\ntext/plain=new.desktop\n"
        );
        assert_eq!(fs::read_to_string(&main).unwrap(), main_content);
        assert_eq!(
            m.default_for("text/plain", |_| true),
            Some("new.desktop".into())
        );
    }

    #[test]
    fn set_defaults_to_mimeapps_list() {
        let x = dirs(&temp_dir());
        let main = x.config_home.join("mimeapps.list");
        let mut m = MimeApps::load(x);
        m.set_defaults(&["text/plain".into()], "x.desktop").unwrap();
        assert_eq!(
            fs::read_to_string(&main).unwrap(),
            "[Default Applications]\ntext/plain=x.desktop\n"
        );
    }

    #[test]
    fn set_defaults_rechecks_disk_for_target() {
        let x = dirs(&temp_dir());
        let desktop = x.config_home.join("hyprland-mimeapps.list");
        let mut m = MimeApps::load(x);
        fs::write(&desktop, "[Default Applications]\ntext/plain=old.desktop\n").unwrap();
        m.set_defaults(&["text/plain".into()], "new.desktop").unwrap();
        assert_eq!(
            fs::read_to_string(&desktop).unwrap(),
            "[Default Applications]\ntext/plain=new.desktop\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn dangling_symlink_is_refused() {
        let x = dirs(&temp_dir());
        let link = x.config_home.join("mimeapps.list");
        let missing = x.config_home.join("missing.list");
        std::os::unix::fs::symlink(&missing, &link).unwrap();
        let mut m = MimeApps::load(x);
        let err = m.set_defaults(&["text/plain".into()], "x.desktop").unwrap_err();
        assert_eq!(err.failed, link);
        assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert!(!missing.exists());
    }

    #[cfg(unix)]
    #[test]
    fn write_through_symlink_keeps_link() {
        let x = dirs(&temp_dir());
        let link = x.config_home.join("mimeapps.list");
        let real = x.config_home.join("real.list");
        fs::write(&real, "[Default Applications]\n").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let mut m = MimeApps::load(x);
        m.set_defaults(&["text/plain".into()], "x.desktop").unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::read_to_string(&real).unwrap(),
            "[Default Applications]\ntext/plain=x.desktop\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn set_reports_partial_failure() {
        use std::os::unix::fs::PermissionsExt;
        let root = temp_dir();
        let x = dirs(&root);
        let desktop = x.config_home.join("hyprland-mimeapps.list");
        let locked = root.join("locked");
        fs::create_dir_all(&locked).unwrap();
        let real = locked.join("mimeapps.list");
        fs::write(&desktop, "[Default Applications]\ntext/plain=old.desktop\n").unwrap();
        fs::write(&real, "").unwrap();
        let link = x.config_home.join("mimeapps.list");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();

        let mut m = MimeApps::load(x);
        let result = m.set_defaults(&["text/plain".into(), "text/html".into()], "x.desktop");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();

        let err = result.unwrap_err();
        assert_eq!(err.saved, vec![desktop.clone()]);
        assert_eq!(err.failed, link);
        assert!(err.to_string().contains(&link.display().to_string()));
        assert_eq!(fs::read_to_string(&real).unwrap(), "");
        assert!(
            fs::read_to_string(&desktop)
                .unwrap()
                .contains("text/plain=x.desktop")
        );
    }
}
