//! Checks that the documentation links hold together and that shipped files can be removed again.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn files(dir: &str) -> Vec<String> {
    fs::read_dir(root().join(dir)).unwrap().flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().into()).collect()
}

/// GitHub's anchor for a Markdown heading.
fn anchor(heading: &str) -> String {
    heading.trim().to_lowercase().chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')).map(|c| if c == ' ' { '-' } else { c }).collect()
}

fn anchors(path: &Path) -> Vec<String> {
    fs::read_to_string(path).unwrap().lines().filter(|l| l.starts_with('#')).map(|l| anchor(l.trim_start_matches('#'))).collect()
}

fn links(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for (open, close) in [("](", ')'), ("src=\"", '"'), ("href=\"", '"')] {
        out.extend(text.split(open).skip(1).filter_map(|s| s.split(close).next()));
    }
    out
}

#[test]
fn documentation_links_resolve() {
    let shipped: Vec<String> = ["README.md", "CHANGELOG.md"].into_iter().map(String::from).chain(files("docs").into_iter().map(|f| format!("docs/{f}"))).collect();
    let repo_only = ["CONTRIBUTING.md", "AGENTS.md", "packaging/README.md"].map(String::from);
    for page in shipped.iter().chain(&repo_only) {
        let path = root().join(page);
        let text = fs::read_to_string(&path).unwrap();
        for link in links(&text).into_iter().filter(|l| !l.starts_with("https://")) {
            let (file, frag) = link.split_once('#').unwrap_or((link, ""));
            let target = if file.is_empty() { path.clone() } else { path.parent().unwrap().join(file) };
            assert!(target.is_file(), "{page}: broken link {link}");
            if shipped.contains(page) {
                let rel = target.canonicalize().unwrap();
                let rel = rel.strip_prefix(root().canonicalize().unwrap()).unwrap().to_string_lossy().replace('\\', "/");
                assert!(rel.starts_with("docs/") || shipped.contains(&rel), "{page}: {link} is not shipped");
            }
            if !frag.is_empty() {
                assert!(anchors(&target).iter().any(|a| a == frag), "{page}: missing heading {link}");
            }
        }
    }
}

#[test]
fn uninstaller_removes_every_shipped_document() {
    let nsi = fs::read_to_string(root().join("packaging/windows/installer.nsi")).unwrap();
    let all = files("docs").into_iter().chain(files("docs/images").into_iter().map(|f| format!("images\\{f}")));
    for f in all {
        assert!(nsi.contains(&format!("Delete \"$INSTDIR\\docs\\{f}\"")), "installer.nsi never removes docs\\{f}");
    }
}
