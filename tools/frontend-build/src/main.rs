use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    if let Err(error) = bundle_frontend() {
        eprintln!("frontend packaging failed: {error}");
        std::process::exit(1);
    }
}

fn bundle_frontend() -> io::Result<()> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| io::Error::other("cannot resolve repository root"))?
        .to_path_buf();
    let frontend = root.join("frontend");
    let bundle_dir = root.join("target/ems2-dioxus-bundle");
    let dioxus_public = frontend.join("target/dx/ems2-ui/release/web/public");

    if bundle_dir.exists() {
        fs::remove_dir_all(&bundle_dir)?;
    }
    fs::create_dir_all(&bundle_dir)?;
    if dioxus_public.exists() {
        fs::remove_dir_all(&dioxus_public)?;
    }

    let status = Command::new("dx")
        .current_dir(&frontend)
        .args(["bundle", "--platform", "web", "--release", "--out-dir"])
        .arg(&bundle_dir)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!("dx bundle exited with {status}")));
    }

    let source = bundle_dir.join("public");
    if !source.join("index.html").is_file() || !source.join("assets").is_dir() {
        return Err(io::Error::other("Dioxus bundle is missing index.html or assets"));
    }

    let public_dir = root.join("public");
    let staged = public_dir.join(".dioxus-next");
    let destination = public_dir.join("dioxus");
    if staged.exists() {
        fs::remove_dir_all(&staged)?;
    }
    copy_directory(&source, &staged)?;
    if destination.exists() {
        fs::remove_dir_all(&destination)?;
    }
    fs::rename(&staged, &destination)?;
    println!("Installed Dioxus web assets at {}", destination.display());
    Ok(())
}

fn copy_directory(source: &Path, destination: &Path) -> io::Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let source_path = entry.path();
        let destination_path = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_directory(&source_path, &destination_path)?;
        } else {
            fs::copy(source_path, destination_path)?;
        }
    }
    Ok(())
}
