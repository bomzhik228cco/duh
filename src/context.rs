//! Everything that gets sent to the model.

use std::collections::VecDeque;
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Project files whose contents are useful and unlikely to hold secrets.
const MANIFESTS: &[&str] = &[
    "Makefile", "justfile", "CMakeLists.txt", "meson.build", "Cargo.toml",
    "package.json", "pyproject.toml", "go.mod", "PKGBUILD",
];
/// Directories that are listed by name but not opened.
const NOISY: &[&str] = &["node_modules", "target", "venv", "__pycache__", "build", "dist"];
const PREFIXES: &[&str] = &["sudo", "doas", "env", "time", "command", "nohup"];

pub fn head(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn tail(s: &str, max: usize) -> String {
    let skip = s.chars().count().saturating_sub(max);
    s.chars().skip(skip).collect()
}

/// Inside tmux we can read the error off the screen without re-running anything.
pub fn tmux_output(cmd: &str) -> Option<String> {
    env::var_os("TMUX")?;
    let mut tmux = Command::new("tmux");
    tmux.args(["capture-pane", "-p", "-J", "-S", "-100"]);
    if let Ok(pane) = env::var("TMUX_PANE") {
        tmux.args(["-t", &pane]);
    }
    let out = tmux.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = text.trim_end().lines().collect();
    // Only keep what follows the failed command, not the rest of the screen.
    let start = lines
        .iter()
        .rposition(|l| l.trim_end().ends_with(cmd))
        .or_else(|| lines.iter().rposition(|l| l.contains(cmd)))?;
    Some(tail(&lines[start..].join("\n"), 4000))
}

pub fn rerun_output(cmd: &str) -> Option<String> {
    let script = "timeout -k 2 15 fish -c \"$1\" 2>&1 | tail -c 4000";
    let out = Command::new("sh")
        .args(["-c", script, "sh", cmd])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Edit distance where swapping two neighbours counts as one typo.
fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut d = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=b.len() {
        d[0][j] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

/// If the program isn't installed, suggest the closest names found in $PATH.
fn similar_programs(cmd: &str) -> Option<(String, Vec<String>)> {
    let program = cmd
        .split_whitespace()
        .find(|w| !PREFIXES.contains(w) && !w.starts_with('-') && !w.contains('='))?;
    if program.contains('/') {
        return None;
    }
    let limit = if program.chars().count() <= 3 { 1 } else { 2 };
    let path = env::var_os("PATH")?;
    let mut found = Vec::new();
    for entry in env::split_paths(&path)
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flatten()
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == program {
            return None;
        }
        let d = distance(program, &name);
        if d <= limit {
            found.push((d, name));
        }
    }
    found.sort();
    found.dedup();
    let names: Vec<String> = found.into_iter().take(10).map(|(_, n)| n).collect();
    (!names.is_empty()).then(|| (program.to_string(), names))
}

fn entries(dir: &Path) -> Vec<(String, bool)> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut list: Vec<(String, bool)> = read
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path().is_dir()))
        .collect();
    list.sort();
    list
}

fn names(dir: &Path, max: usize) -> String {
    entries(dir)
        .into_iter()
        .take(max)
        .map(|(n, is_dir)| if is_dir { n + "/" } else { n })
        .collect::<Vec<_>>()
        .join("  ")
}

/// Two levels, breadth first, so one big folder can't hide the top level.
fn tree(root: &Path, max: usize) -> String {
    let mut out = Vec::new();
    let mut queue = VecDeque::from([(PathBuf::new(), 0)]);
    while let Some((rel, depth)) = queue.pop_front() {
        for (name, is_dir) in entries(&root.join(&rel)) {
            if out.len() >= max {
                out.push("(truncated)".to_string());
                return out.join("\n");
            }
            let path = rel.join(&name);
            let slash = if is_dir { "/" } else { "" };
            out.push(format!("{}{slash}", path.display()));
            if is_dir && depth == 0 && !name.starts_with('.') && !NOISY.contains(&name.as_str()) {
                queue.push_back((path, 1));
            }
        }
    }
    out.join("\n")
}

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status
        .success()
        .then(|| head(String::from_utf8_lossy(&out.stdout).trim(), 1500))
}

/// For paths in the command that don't exist, list the closest folder that does.
fn missing_paths(cmd: &str) -> Vec<String> {
    let home = env::var("HOME").unwrap_or_default();
    cmd.split_whitespace()
        .skip(1)
        .map(|t| t.trim_matches(|c| c == '"' || c == '\''))
        .filter(|t| t.contains('/') && !t.starts_with('-') && !t.contains("://"))
        .filter_map(|t| {
            let full = match t.strip_prefix("~/") {
                Some(rest) => Path::new(&home).join(rest),
                None => PathBuf::from(t),
            };
            if full.exists() {
                return None;
            }
            let found = full
                .ancestors()
                .skip(1)
                .find(|p| p.is_dir())
                .unwrap_or(Path::new("."));
            Some(format!("`{t}` not found. {} contains: {}", found.display(), names(found, 60)))
        })
        .take(3)
        .collect()
}

fn analyze(cmd: &str) -> String {
    let mut s = format!("\n## Directory tree\n{}\n", tree(Path::new("."), 200));
    s += &format!("\n## Parent directory\n{}\n", names(Path::new(".."), 60));
    for note in missing_paths(cmd) {
        s += &format!("\n{note}\n");
    }
    if let Some(status) = git(&["status", "--short", "--branch"]) {
        s += &format!("\n## git status\n{status}\n");
        if let Some(b) = git(&["branch", "-a", "--format=%(refname:short)"]).filter(|x| !x.is_empty()) {
            s += &format!("\n## git branches\n{b}\n");
        }
        if let Some(r) = git(&["remote"]).filter(|x| !x.is_empty()) {
            s += &format!("\n## git remotes\n{r}\n");
        }
    }
    let mut budget = 6000usize;
    for name in MANIFESTS {
        // is_file() keeps us from blocking on a pipe or device with this name
        if budget == 0 || !Path::new(name).is_file() {
            continue;
        }
        let mut buf = Vec::new();
        let read = fs::File::open(name).and_then(|f| f.take(1500).read_to_end(&mut buf));
        if read.is_ok() {
            let text = head(&String::from_utf8_lossy(&buf), budget);
            budget -= text.chars().count();
            s += &format!("\n## {name}\n{text}\n");
        }
    }
    s
}

fn os_name() -> String {
    fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                .map(|v| v.trim_matches('"').to_string())
        })
        .unwrap_or_else(|| "Linux".into())
}

pub fn build(cmd: &str, status: &str, hint: &str, output: Option<&str>, deep: bool) -> String {
    let cwd = env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let mut s = format!("OS: {}\nWorking directory: {cwd}\n", os_name());
    if !cmd.is_empty() {
        s += &format!("Last command: {cmd}\nExit status: {status}\n");
    }
    if !hint.is_empty() {
        s += &format!("User hint: {hint}\n");
    }
    if let Some((program, close)) = similar_programs(cmd) {
        s += &format!("`{program}` is not in PATH. Similar installed programs: {}\n", close.join(", "));
    }
    if let Some(out) = output.filter(|o| !o.trim().is_empty()) {
        s += &format!("\n## Terminal output\n{}\n", out.trim_end());
    }
    if deep {
        s += &analyze(cmd);
    }
    s
}
