use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const NAMES: [&str; 2] = ["patp.toml", ".patp"];

pub struct Config {
    pub root: PathBuf,
    sections: HashMap<String, HashMap<String, String>>,
}

thread_local! {
    static CONFIG: RefCell<Option<Option<Config>>> = const { RefCell::new(None) };
}

fn with_config<T>(read: impl FnOnce(Option<&Config>) -> T) -> T {
    CONFIG.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Some(load());
        }
        read(slot.as_ref().and_then(|config| config.as_ref()))
    })
}

pub fn reload() {
    CONFIG.with(|cell| *cell.borrow_mut() = None);
}

/// Stands in for patp.toml on this thread. Thread-local like the config itself,
/// so parallel tests cannot see each other's.
#[cfg(test)]
pub fn use_text(text: &str) {
    let config = Config {
        root: PathBuf::new(),
        sections: parse(text),
    };
    CONFIG.with(|cell| *cell.borrow_mut() = Some(Some(config)));
}

fn load() -> Option<Config> {
    let mut dir = std::env::current_dir().ok()?;
    loop {
        for name in NAMES {
            let path = dir.join(name);
            if path.is_file() {
                let text = std::fs::read_to_string(&path).ok()?;
                return Some(Config {
                    root: dir,
                    sections: parse(&text),
                });
            }
        }
        if !dir.pop() {
            return None;
        }
    }
}

pub fn project_root() -> Option<PathBuf> {
    let start = std::env::current_dir().ok()?;
    let marked = ["Anchor.toml", "Cargo.toml", ".git"]
        .iter()
        .find_map(|marker| start.ancestors().find(|dir| dir.join(marker).exists()));
    root().or_else(|| marked.map(PathBuf::from)).or(Some(start))
}

pub fn parse(text: &str) -> HashMap<String, HashMap<String, String>> {
    let mut sections: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut current = String::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = name.trim().to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"').trim_matches('\'');
        sections
            .entry(current.clone())
            .or_default()
            .insert(key.trim().trim_matches('"').to_string(), value.to_string());
    }
    sections
}

pub fn value(section: &str, key: &str) -> Option<String> {
    with_config(|config| config?.sections.get(section)?.get(key).cloned())
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// User-wide settings (custom RPCs), separate from the per-workspace patp.toml.
pub fn global_path() -> PathBuf {
    home().join(".config/panic/config.toml")
}

// ponytail: re-read on every call, cache it if the menu ever feels slow.
pub fn global(section: &str) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(global_path()).unwrap_or_default();
    let mut entries: Vec<_> = parse(&text).remove(section).unwrap_or_default().into_iter().collect();
    entries.sort();
    entries
}

pub fn set_global(section: &str, key: &str, value_text: &str) -> std::io::Result<()> {
    let path = global_path();
    std::fs::create_dir_all(path.parent().unwrap_or(&path))?;
    write_entry(&path, section, key, Some(value_text)).map(drop)
}

/// Returns whether the key existed.
pub fn remove_global(section: &str, key: &str) -> std::io::Result<bool> {
    write_entry(&global_path(), section, key, None)
}

pub fn root() -> Option<PathBuf> {
    with_config(|config| Some(config?.root.clone()))
}

pub fn idl_dir() -> PathBuf {
    let base = project_root().unwrap_or_default();
    match value("", "idl_dir") {
        Some(dir) => base.join(dir),
        None => base.join("target/idl"),
    }
}

pub fn idl_path(program: &str) -> Option<PathBuf> {
    Some(root()?.join(value("idl", program)?))
}

pub fn append_entry(section: &str, key: &str, value_text: &str) -> std::io::Result<()> {
    // Tests run inside this workspace, whose patp.toml is the user's own.
    if cfg!(test) {
        return Ok(());
    }
    let Some(root) = project_root() else { return Ok(()) };
    let path = NAMES
        .iter()
        .map(|name| root.join(name))
        .find(|path| path.is_file())
        .unwrap_or_else(|| root.join("patp.toml"));
    write_entry(&path, section, key, Some(value_text)).map(drop)
}

/// Sets `key` in `[section]`, or removes it when `value_text` is None. Returns whether the key existed.
fn write_entry(path: &Path, section: &str, key: &str, value_text: Option<&str>) -> std::io::Result<bool> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let header = format!("[{section}]");
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut existed = false;

    match lines.iter().position(|line| line.trim() == header) {
        Some(start) => {
            let end = lines[start + 1..]
                .iter()
                .position(|line| line.trim().starts_with('['))
                .map(|offset| start + 1 + offset)
                .unwrap_or(lines.len());
            if let Some(existing) = lines[start + 1..end].iter().position(|line| {
                line.split('=')
                    .next()
                    .is_some_and(|k| k.trim().trim_matches('"') == key)
            }) {
                existed = true;
                match value_text {
                    Some(value) => lines[start + 1 + existing] = format!("{key} = \"{value}\""),
                    None => drop(lines.remove(start + 1 + existing)),
                }
            } else if let Some(value) = value_text {
                lines.insert(end, format!("{key} = \"{value}\""));
            }
        }
        None if value_text.is_none() => return Ok(false),
        None => {
            if !lines.last().is_some_and(|line| line.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(header);
            lines.push(format!("{key} = \"{}\"", value_text.unwrap_or_default()));
        }
    }

    if existed || value_text.is_some() {
        std::fs::write(path, format!("{}\n", lines.join("\n")))?;
        reload();
    }
    Ok(existed)
}

pub fn error_label(program: &str, code: u32) -> Option<(String, String)> {
    let text = value(&format!("errors.{program}"), &code.to_string())?;
    if text.trim().is_empty() {
        return None;
    }
    Some(match text.split_once(':') {
        Some((name, message)) => (name.trim().to_string(), message.trim().to_string()),
        None => (text.trim().to_string(), String::new()),
    })
}

pub fn record_error_stub(program: &str, code: u32) {
    if value(&format!("errors.{program}"), &code.to_string()).is_some() {
        return;
    }
    let _ = append_entry(&format!("errors.{program}"), &code.to_string(), "");
}

pub fn record_flavor(program: &str, flavor: &str) {
    if value("idl.kind", program).as_deref() == Some(flavor) {
        return;
    }
    let _ = append_entry("idl.kind", program, flavor);
}

#[cfg(test)]
mod tests {
    #[test]
    fn entries_are_set_replaced_and_removed_by_exact_key() {
        let path = std::env::temp_dir().join("panic-write-entry-test.toml");
        let _ = std::fs::remove_file(&path);
        super::write_entry(&path, "rpc", "mainnet", Some("https://a")).unwrap();
        super::write_entry(&path, "rpc", "main", Some("https://b")).unwrap();
        super::write_entry(&path, "rpc", "main", Some("https://c")).unwrap();
        assert!(!super::write_entry(&path, "rpc", "missing", None).unwrap());
        assert!(super::write_entry(&path, "rpc", "mainnet", None).unwrap());
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(super::parse(&text)["rpc"].len(), 1);
        assert_eq!(super::parse(&text)["rpc"]["main"], "https://c");
        let _ = std::fs::remove_file(&path);
    }
}
