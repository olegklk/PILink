// PI Link — Project manager.
//
// Manages the list of recently opened projects (working directories
// for the PI agent).  Persists to ~/.pi-link/config.json.
//
// On first launch (no config) there is no default project — the user
// must enter a path via the on-screen keyboard before the PI agent
// can be started.

use std::collections::HashMap;
use std::path::PathBuf;

const MAX_RECENT: usize = 10;
const CONFIG_DIR: &str = ".pi-link";
const CONFIG_FILE: &str = "config.json";

// ── Config JSON (hand-parsed, no serde) ────────────────────────────────

#[derive(Clone, Debug)]
struct ProjectConfig {
    default_project: Option<String>,
    recent_projects: Vec<String>,
    /// If true, the app stops every harness it spawned when exiting.
    /// Defaults to true so a normal exit leaves no orphan relays.
    stop_harness_on_exit: bool,
    /// Per-project default model: project_path → "provider:model_id".
    /// When the user selects a model in Dashboard, it is saved here for
    /// the current project path.  On reconnect the saved model is restored.
    project_models: HashMap<String, String>,
}

impl Default for ProjectConfig {
    fn default() -> Self {
        Self {
            default_project: None,
            recent_projects: Vec::new(),
            stop_harness_on_exit: true,
            project_models: HashMap::new(),
        }
    }
}

impl ProjectConfig {
    fn from_json(json: &str) -> Self {
        let default_project = json_str_field(json, "default_project");
        let recent_projects = json_str_array(json, "recent_projects");
        let stop_harness_on_exit = json_bool_field(json, "stop_harness_on_exit").unwrap_or(true);
        let project_models = json_str_map(json, "project_models");
        Self {
            default_project,
            recent_projects,
            stop_harness_on_exit,
            project_models,
        }
    }

    fn to_json(&self) -> String {
        let mut s = String::from("{\n");

        match &self.default_project {
            Some(p) => s.push_str(&format!("  \"default_project\": \"{}\",", json_escape(p))),
            None => s.push_str("  \"default_project\": null,"),
        }
        s.push('\n');

        s.push_str(&format!(
            "  \"stop_harness_on_exit\": {},\n",
            self.stop_harness_on_exit
        ));

        s.push_str("  \"recent_projects\": [\n");
        for (i, p) in self.recent_projects.iter().enumerate() {
            s.push_str(&format!("    \"{}\"", json_escape(p)));
            if i + 1 < self.recent_projects.len() {
                s.push(',');
            }
            s.push('\n');
        }
        s.push_str("  ],\n");

        // project_models: { "path": "provider:model", ... }
        s.push_str("  \"project_models\": {\n");
        let entries: Vec<_> = self.project_models.iter().collect();
        for (i, (k, v)) in entries.iter().enumerate() {
            s.push_str(&format!(
                "    \"{}\": \"{}\"",
                json_escape(k),
                json_escape(v)
            ));
            if i + 1 < entries.len() {
                s.push(',');
            }
            s.push('\n');
        }
        s.push_str("  }\n");

        s.push('}');
        s
    }
}

/// Project manager — tracks recent project paths and the currently
/// selected default project.
pub struct ProjectManager {
    config: ProjectConfig,
    config_path: PathBuf,
}

impl ProjectManager {
    pub fn new() -> Self {
        let config_dir = dirs_home().join(CONFIG_DIR);
        let config_path = config_dir.join(CONFIG_FILE);
        let config = Self::load_config(&config_path);
        Self {
            config,
            config_path,
        }
    }

    /// Path to the currently active project (the default).
    pub fn current_project_path(&self) -> Option<&str> {
        self.config.default_project.as_deref()
    }

    /// Display name of the current project (last path component).
    pub fn current_project_name(&self) -> String {
        self.config
            .default_project
            .as_deref()
            .map(|p| {
                PathBuf::from(p)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(p)
                    .to_string()
            })
            .unwrap_or_else(|| "No project".to_string())
    }

    /// Return the list of recent projects (most recent first).
    pub fn recent_projects(&self) -> &[String] {
        &self.config.recent_projects
    }

    /// Select a project — sets it as default, moves it to the top of
    /// the recent list.
    pub fn select_project(&mut self, path: &str) {
        let path = path.trim().to_string();
        if path.is_empty() {
            return;
        }

        // Remove duplicates
        self.config.recent_projects.retain(|p| p != &path);
        self.config.recent_projects.insert(0, path.clone());
        self.config.recent_projects.truncate(MAX_RECENT);
        self.config.default_project = Some(path);
        let _ = self.save();
    }

    /// Whether harnesses spawned by this app should be stopped on exit.
    pub fn stop_harness_on_exit(&self) -> bool {
        self.config.stop_harness_on_exit
    }

    /// Toggle the stop-on-exit lifecycle setting (persisted).
    pub fn set_stop_harness_on_exit(&mut self, on: bool) {
        self.config.stop_harness_on_exit = on;
        let _ = self.save();
    }

    /// Remove a project from the recent list (but keep default if it
    /// was the removed one — caller should pick a new one).
    pub fn remove_project(&mut self, path: &str) {
        self.config.recent_projects.retain(|p| p != path);
        if self.config.default_project.as_deref() == Some(path) {
            self.config.default_project = self.config.recent_projects.first().cloned();
        }
        // Also remove per-project model mapping
        self.config.project_models.remove(path);
        let _ = self.save();
    }

    /// Merge directories discovered from PI agent session storage with
    /// the existing recent projects list.
    ///
    /// - Discovered dirs (absolute paths, most recent first) are added
    ///   to the front of the list if not already present.
    /// - User-added paths that aren't in the discovered list are kept
    ///   (the user may have added them manually).
    /// - The default project (if set) stays at position 0.
    /// - Truncates to MAX_RECENT and persists.
    pub fn merge_discovered_dirs(&mut self, discovered: &[String]) {
        if discovered.is_empty() {
            return;
        }

        let default_proj = self.config.default_project.clone();

        // Collect user-added paths (in recent_projects but not in discovered).
        let discovered_set: std::collections::HashSet<&str> =
            discovered.iter().map(|s| s.as_str()).collect();
        let user_added: Vec<String> = self
            .config
            .recent_projects
            .iter()
            .filter(|p| !discovered_set.contains(p.as_str()))
            .cloned()
            .collect();

        // Build new list: discovered first, then user-added.
        let mut new_list: Vec<String> = discovered.to_vec();
        for p in user_added {
            if !new_list.contains(&p) {
                new_list.push(p);
            }
        }

        // If default project is set, ensure it's at position 0.
        if let Some(ref def) = default_proj {
            new_list.retain(|p| p != def);
            new_list.insert(0, def.clone());
        }

        new_list.truncate(MAX_RECENT);
        self.config.recent_projects = new_list;
        let _ = self.save();
    }

    /// Shorten a path for display by replacing the home directory prefix
    /// with `~`.  E.g. `/Users/oleg/Projects/foo` → `~/Projects/foo`.
    pub fn display_path(path: &str) -> String {
        if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
            if path.starts_with(&home) {
                let rest = &path[home.len()..];
                if rest.is_empty() {
                    return "~".to_string();
                }
                if rest.starts_with('/') {
                    return format!("~{}", rest);
                }
            }
        }
        path.to_string()
    }

    /// Save the selected model as the default for a project path.
    /// `provider` and `model_id` are stored as "provider:model_id".
    pub fn set_model_for_project(&mut self, path: &str, provider: &str, model_id: &str) {
        let key = format!("{}:{}", provider, model_id);
        self.config.project_models.insert(path.to_string(), key);
        let _ = self.save();
    }

    /// Retrieve the saved model for a project path.
    /// Returns `(provider, model_id)` if found.
    pub fn model_for_project(&self, path: &str) -> Option<(String, String)> {
        let combined = self.config.project_models.get(path)?;
        let (provider, model_id) = combined.split_once(':')?;
        Some((provider.to_string(), model_id.to_string()))
    }

    // ── Persistence ──

    fn config_dir(&self) -> PathBuf {
        self.config_path.parent().unwrap().to_path_buf()
    }

    fn load_config(path: &PathBuf) -> ProjectConfig {
        match std::fs::read_to_string(path) {
            Ok(content) => ProjectConfig::from_json(&content),
            Err(_) => ProjectConfig::default(),
        }
    }

    fn save(&self) -> std::io::Result<()> {
        let dir = self.config_dir();
        std::fs::create_dir_all(&dir)?;
        std::fs::write(&self.config_path, self.config.to_json())?;
        Ok(())
    }
}

// ── Helpers ─────────────────────────────────────────────────────────────

fn dirs_home() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < '\x20' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Extract a top-level string field from JSON.
fn json_str_field(json: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{}\"", key);
    let pos = json.find(&pattern)?;
    let after = &json[pos + pattern.len()..];
    let after_colon = after.trim_start().strip_prefix(':')?.trim_start();
    if after_colon.starts_with('"') {
        let inner = &after_colon[1..];
        let mut end = 0;
        let mut escape = false;
        for (i, c) in inner.char_indices() {
            if escape {
                escape = false;
                continue;
            }
            match c {
                '\\' => escape = true,
                '"' => {
                    end = i;
                    break;
                }
                _ => {}
            }
        }
        Some(inner[..end].to_string())
    } else {
        None
    }
}

/// Extract a top-level boolean field from JSON.
fn json_bool_field(json: &str, key: &str) -> Option<bool> {
    let pattern = format!("\"{}\"", key);
    let pos = json.find(&pattern)?;
    let after = &json[pos + pattern.len()..];
    let after_colon = after.trim_start().strip_prefix(':')?.trim_start();
    if after_colon.starts_with("true") {
        Some(true)
    } else if after_colon.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

/// Extract a top-level object of string→string from JSON.
/// Parses `"key": { "k1": "v1", "k2": "v2", ... }`.
fn json_str_map(json: &str, key: &str) -> HashMap<String, String> {
    let pattern = format!("\"{}\"", key);
    let Some(pos) = json.find(&pattern) else {
        return HashMap::new();
    };
    let after = &json[pos + pattern.len()..];
    let after_colon = match after.trim_start().strip_prefix(':') {
        Some(s) => s.trim_start(),
        None => return HashMap::new(),
    };
    if !after_colon.starts_with('{') {
        return HashMap::new();
    }

    let mut result = HashMap::new();
    let mut chars = after_colon[1..].chars().peekable();
    loop {
        // Skip whitespace and commas
        while let Some(&c) = chars.peek() {
            if c == ' ' || c == '\n' || c == '\r' || c == '\t' || c == ',' {
                chars.next();
            } else {
                break;
            }
        }
        match chars.peek() {
            Some(&'}') | None => break,
            Some(&'"') => {
                // Parse key
                chars.next(); // consume opening "
                let mut k = String::new();
                let mut escape = false;
                for c in chars.by_ref() {
                    if escape {
                        k.push(c);
                        escape = false;
                        continue;
                    }
                    match c {
                        '\\' => escape = true,
                        '"' => break,
                        _ => k.push(c),
                    }
                }
                // Skip colon and whitespace
                while let Some(&c) = chars.peek() {
                    if c == ' ' || c == '\n' || c == '\r' || c == '\t' || c == ':' {
                        chars.next();
                    } else {
                        break;
                    }
                }
                // Parse value
                if chars.peek() == Some(&'"') {
                    chars.next();
                    let mut v = String::new();
                    let mut escape = false;
                    for c in chars.by_ref() {
                        if escape {
                            v.push(c);
                            escape = false;
                            continue;
                        }
                        match c {
                            '\\' => escape = true,
                            '"' => break,
                            _ => v.push(c),
                        }
                    }
                    result.insert(k, v);
                }
            }
            _ => break,
        }
    }
    result
}

/// Extract a top-level array of strings from JSON.
fn json_str_array(json: &str, key: &str) -> Vec<String> {
    let pattern = format!("\"{}\"", key);
    let Some(pos) = json.find(&pattern) else {
        return Vec::new();
    };
    let after = &json[pos + pattern.len()..];
    let after_colon = match after.trim_start().strip_prefix(':') {
        Some(s) => s.trim_start(),
        None => return Vec::new(),
    };
    if !after_colon.starts_with('[') {
        return Vec::new();
    }

    let mut results = Vec::new();
    let mut chars = after_colon[1..].chars().peekable();
    loop {
        // Skip whitespace and commas
        while let Some(&c) = chars.peek() {
            if c == ' ' || c == '\n' || c == '\r' || c == '\t' || c == ',' {
                chars.next();
            } else {
                break;
            }
        }
        match chars.peek() {
            Some(&']') | None => break,
            Some(&'"') => {
                chars.next(); // consume opening "
                let mut s = String::new();
                let mut escape = false;
                for c in chars.by_ref() {
                    if escape {
                        s.push(c);
                        escape = false;
                        continue;
                    }
                    match c {
                        '\\' => escape = true,
                        '"' => break,
                        _ => s.push(c),
                    }
                }
                results.push(s);
            }
            _ => break,
        }
    }
    results
}

// ── Tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_roundtrip() {
        let cfg = ProjectConfig {
            default_project: Some("/home/user/project".to_string()),
            recent_projects: vec![
                "/home/user/project".to_string(),
                "/home/user/other".to_string(),
            ],
            stop_harness_on_exit: true,
            project_models: HashMap::new(),
        };
        let json = cfg.to_json();
        let cfg2 = ProjectConfig::from_json(&json);
        assert_eq!(cfg2.default_project, cfg.default_project);
        assert_eq!(cfg2.recent_projects, cfg.recent_projects);
    }

    #[test]
    fn test_config_null_default() {
        let json = r#"{
  "default_project": null,
  "recent_projects": [
    "/a/b"
  ]
}"#;
        let cfg = ProjectConfig::from_json(json);
        assert_eq!(cfg.default_project, None);
        assert_eq!(cfg.recent_projects, vec!["/a/b"]);
        // missing field defaults to true
        assert!(cfg.stop_harness_on_exit);
    }

    #[test]
    fn test_stop_harness_on_exit_roundtrip() {
        let cfg = ProjectConfig {
            default_project: None,
            recent_projects: vec![],
            stop_harness_on_exit: false,
            project_models: HashMap::new(),
        };
        let back = ProjectConfig::from_json(&cfg.to_json());
        assert!(!back.stop_harness_on_exit);
    }

    #[test]
    fn test_json_escape_path() {
        assert_eq!(json_escape("/home/user/proj"), "/home/user/proj");
        assert_eq!(json_escape(r#"a"b"#), r#"a\"b"#);
    }

    #[test]
    fn test_display_path_replaces_home() {
        // Set HOME for the test
        std::env::set_var("HOME", "/home/testuser");
        assert_eq!(
            ProjectManager::display_path("/home/testuser/Projects/foo"),
            "~/Projects/foo"
        );
        assert_eq!(ProjectManager::display_path("/home/testuser"), "~");
        assert_eq!(ProjectManager::display_path("/other/path"), "/other/path");
    }

    #[test]
    fn test_merge_discovered_dirs_adds_new() {
        let mut pm = ProjectManager::new();
        // Start with one existing project
        pm.select_project("/home/user/existing");
        // Discover two new dirs
        let discovered = vec![
            "/home/user/discovered1".to_string(),
            "/home/user/discovered2".to_string(),
        ];
        pm.merge_discovered_dirs(&discovered);
        let projects = pm.recent_projects();
        // Default project stays first
        assert_eq!(projects[0], "/home/user/existing");
        // Discovered dirs follow
        assert!(projects.contains(&"/home/user/discovered1".to_string()));
        assert!(projects.contains(&"/home/user/discovered2".to_string()));
    }

    #[test]
    fn test_merge_discovered_dirs_keeps_user_added() {
        let mut pm = ProjectManager::new();
        pm.select_project("/home/user/manual");
        // Discover different dirs (manual is not among them)
        let discovered = vec!["/home/user/from_sessions".to_string()];
        pm.merge_discovered_dirs(&discovered);
        let projects = pm.recent_projects();
        // User-added path is kept
        assert!(projects.contains(&"/home/user/manual".to_string()));
        // Discovered path is added
        assert!(projects.contains(&"/home/user/from_sessions".to_string()));
    }

    #[test]
    fn test_merge_discovered_dirs_no_duplicates() {
        let mut pm = ProjectManager::new();
        pm.select_project("/home/user/shared");
        // Same dir is in discovered list
        let discovered = vec!["/home/user/shared".to_string()];
        pm.merge_discovered_dirs(&discovered);
        let count = pm
            .recent_projects()
            .iter()
            .filter(|p| p.as_str() == "/home/user/shared")
            .count();
        assert_eq!(count, 1);
    }
}
