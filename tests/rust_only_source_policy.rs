use std::fs;
use std::path::{Path, PathBuf};

const SOURCE_ROOTS: &[&str] = &["src", "frontend/src", "tools", "tests"];
const FORBIDDEN_EXTENSIONS: &[&str] = &["php", "js", "jsx", "mjs", "cjs", "ts", "tsx", "wgsl", "html", "htm"];
const FORBIDDEN_MANIFESTS: &[&str] = &[
    "composer.json",
    "composer.lock",
    "package.json",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    "pnpm-lock.yaml",
];
const GENERATED_OR_EXTERNAL_DIRECTORIES: &[&str] = &[".git", "node_modules", "target", "vendor"];

#[test]
fn runtime_and_test_sources_are_rust_only() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut violations = Vec::new();

    for source_root in SOURCE_ROOTS {
        let directory = root.join(source_root);
        assert!(directory.is_dir(), "source root missing: {}", directory.display());
        scan_directory(&directory, &mut violations);
    }

    for manifest in FORBIDDEN_MANIFESTS {
        let path = root.join(manifest);
        if path.exists() {
            violations.push(path);
        }
        let frontend_path = root.join("frontend").join(manifest);
        if frontend_path.exists() {
            violations.push(frontend_path);
        }
    }

    assert!(
        violations.is_empty(),
        "runtime, frontend, tools, and tests must not contain PHP, Node, JavaScript, TypeScript, WGSL, or handwritten HTML sources/manifests:\n{}",
        violations
            .iter()
            .map(|path| path.strip_prefix(&root).unwrap_or(path).display().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    );
}

fn scan_directory(directory: &Path, violations: &mut Vec<PathBuf>) {
    let entries =
        fs::read_dir(directory).unwrap_or_else(|error| panic!("cannot scan {}: {error}", directory.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|error| panic!("cannot read source entry: {error}"));
        let path = entry.path();
        let filename = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        let file_type = entry
            .file_type()
            .unwrap_or_else(|error| panic!("cannot inspect {}: {error}", path.display()));
        if file_type.is_dir() {
            if GENERATED_OR_EXTERNAL_DIRECTORIES.contains(&filename) {
                continue;
            }
            scan_directory(&path, violations);
            continue;
        }
        if !file_type.is_file() {
            continue;
        }

        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if FORBIDDEN_MANIFESTS.contains(&filename) || FORBIDDEN_EXTENSIONS.contains(&extension.as_str()) {
            violations.push(path);
        }
    }
}
