use std::fs;
use std::path::{Path, PathBuf};

use laravel::prelude::*;

#[derive(serde::Serialize)]
struct DeploymentStatus {
    ok: bool,
    branch: Option<String>,
    commit: String,
}

#[derive(serde::Serialize)]
struct DeploymentError {
    ok: bool,
    message: &'static str,
}

pub async fn show() -> Response {
    let result = std::env::current_dir()
        .ok()
        .and_then(|root| read_deployment_status(&root));

    match result {
        Some((branch, commit)) => Json(DeploymentStatus {
            ok: true,
            branch,
            commit,
        })
        .with_header("cache-control", "no-store, no-cache, must-revalidate, max-age=0")
        .with_header("pragma", "no-cache")
        .into_response(),
        None => Json(DeploymentError {
            ok: false,
            message: "Checkout Git tidak ditemukan atau commit belum dapat dibaca.",
        })
        .with_status(503)
        .with_header("cache-control", "no-store, no-cache, must-revalidate, max-age=0")
        .with_header("pragma", "no-cache")
        .into_response(),
    }
}

fn read_deployment_status(root: &Path) -> Option<(Option<String>, String)> {
    let git_dir = git_directory(root)?;
    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();

    if is_commit(head) {
        return Some((None, head.to_ascii_lowercase()));
    }

    let reference = head.strip_prefix("ref:")?.trim();
    let branch = reference.strip_prefix("refs/heads/")?.to_owned();
    if branch.is_empty() {
        return None;
    }

    let reference_path = git_dir.join(reference);
    if let Ok(candidate) = fs::read_to_string(&reference_path) {
        let candidate = candidate.trim();
        if is_commit(candidate) {
            return Some((Some(branch), candidate.to_ascii_lowercase()));
        }
    }

    let packed_refs = fs::read_to_string(git_dir.join("packed-refs")).ok()?;
    for line in packed_refs.lines() {
        let mut fields = line.split_whitespace();
        let Some(candidate) = fields.next() else {
            continue;
        };
        let Some(name) = fields.next() else {
            continue;
        };
        if name == reference && is_commit(candidate) {
            return Some((Some(branch), candidate.to_ascii_lowercase()));
        }
    }

    None
}

fn git_directory(root: &Path) -> Option<PathBuf> {
    let git_path = root.join(".git");
    if git_path.is_dir() {
        return Some(git_path);
    }

    let pointer = fs::read_to_string(git_path).ok()?;
    let target = pointer.trim().strip_prefix("gitdir:")?.trim();
    if target.is_empty() {
        return None;
    }

    let path = Path::new(target);
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    resolved.is_dir().then_some(resolved)
}

fn is_commit(value: &str) -> bool {
    (40..=64).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "ems2-deployment-status-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn reads_branch_head_without_exposing_repository_paths() {
        let root = fixture();
        let git_dir = root.join(".git");
        fs::create_dir_all(git_dir.join("refs/heads")).unwrap();
        fs::write(git_dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        let commit = "a".repeat(40);
        fs::write(git_dir.join("refs/heads/main"), format!("{commit}\n")).unwrap();

        assert_eq!(read_deployment_status(&root), Some((Some("main".to_owned()), commit)));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn resolves_worktree_git_file_and_packed_refs() {
        let root = fixture();
        let git_dir = root.join(".git-worktree");
        fs::create_dir_all(&git_dir).unwrap();
        fs::write(root.join(".git"), "gitdir: .git-worktree\n").unwrap();
        fs::write(git_dir.join("HEAD"), "ref: refs/heads/release\n").unwrap();
        let commit = "b".repeat(64);
        fs::write(
            git_dir.join("packed-refs"),
            format!("# pack-refs with: peeled fully-peeled\n{commit} refs/heads/release\n"),
        )
        .unwrap();

        assert_eq!(
            read_deployment_status(&root),
            Some((Some("release".to_owned()), commit))
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_missing_and_malformed_git_metadata() {
        let root = fixture();
        assert_eq!(read_deployment_status(&root), None);
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(root.join(".git/packed-refs"), "bad refs/heads/main\n").unwrap();
        assert_eq!(read_deployment_status(&root), None);
        fs::remove_dir_all(root).unwrap();
    }
}
