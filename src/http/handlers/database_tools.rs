use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use hmac::{Hmac, KeyInit, Mac};
use laravel::auth::Authenticated;
use laravel::db;
use laravel::hash::{self, Password};
use laravel::http::{Download, UploadedFile};
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

use crate::http::handlers::operations::admin;
use crate::models::UserRh;

const MAGIC: &[u8] = b"EMS2PG1";
const SQL_MAGIC: &str = "-- EMS2PGSQL1 ";
const MAX_BYTES: usize = 128 * 1024 * 1024;
const MAX_SQL_BYTES: usize = 512 * 1024 * 1024;
static BUSY: AtomicBool = AtomicBool::new(false);
type Signature = Hmac<Sha256>;

fn key() -> Option<Vec<u8>> {
    std::env::var("EMS_DATABASE_BACKUP_KEY")
        .ok()
        .filter(|s| s.len() >= 32)
        .map(String::into_bytes)
}
fn container() -> Option<String> {
    let name = std::env::var("EMS_DATABASE_CONTAINER").unwrap_or_else(|_| "ems2-rust-postgres".into());
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    Some(name)
}
async fn fingerprint() -> laravel::Result<(String, String)> {
    let row=db::query!("SELECT current_database() AS name,coalesce(string_agg(migration,',' ORDER BY id),'') AS migrations FROM migrations").select_one().await?.unwrap();
    let name: String = row.try_get("name")?;
    let migrations: String = row.try_get("migrations")?;
    let digest = Sha256::digest(format!("{}:{migrations}", crate::http::unit_scope::hospital()).as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    Ok((name, digest))
}
fn docker(name: &str, script: &str) -> Command {
    let mut cmd = Command::new("docker");
    let scope = if crate::http::unit_scope::hospital() == "alta" {
        "-U ems_alta --schema=alta"
    } else {
        "-U ems_rox --schema=public"
    };
    let command = if crate::http::unit_scope::isolated() && script.starts_with("exec pg_dump ") {
        script.replace("-U \"$POSTGRES_USER\"", &format!("{scope} --enable-row-security"))
    } else {
        script.to_owned()
    };
    cmd.args(["exec", "-i", name, "sh", "-c", &command]);
    cmd
}
fn matches_database(container: &str, expected: &str) -> bool {
    docker(container,"exec psql -X -A -t -v ON_ERROR_STOP=1 -U \"$POSTGRES_USER\" -d \"$POSTGRES_DB\" -c 'SELECT current_database()'")
        .output().is_ok_and(|o|o.status.success() && String::from_utf8_lossy(&o.stdout).trim()==expected)
}
fn dump(container: &str) -> Option<Vec<u8>> {
    let o = docker(
        container,
        "exec pg_dump -U \"$POSTGRES_USER\" -d \"$POSTGRES_DB\" --format=custom --no-owner --no-acl",
    )
    .output()
    .ok()?;
    (o.status.success() && o.stdout.len() < MAX_BYTES - 128).then_some(o.stdout)
}

fn dump_sql(container: &str) -> Option<Vec<u8>> {
    let output = docker(
        container,
        "exec pg_dump -U \"$POSTGRES_USER\" -d \"$POSTGRES_DB\" --format=plain --clean --if-exists --no-owner --no-acl",
    )
    .output()
    .ok()?;
    (output.status.success() && output.stdout.len() < MAX_SQL_BYTES - 256).then_some(output.stdout)
}

fn sign_sql(key: &[u8], schema: &str, sql: &[u8]) -> Option<Vec<u8>> {
    let mut mac = Signature::new_from_slice(key).ok()?;
    mac.update(SQL_MAGIC.as_bytes());
    mac.update(schema.as_bytes());
    mac.update(sql);
    let signature = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let mut bytes = format!("{SQL_MAGIC}{schema} {signature}\n").into_bytes();
    bytes.extend_from_slice(sql);
    Some(bytes)
}

fn verify_sql<'a>(key: &[u8], schema: &str, bytes: &'a [u8]) -> Option<&'a [u8]> {
    if bytes.len() > MAX_SQL_BYTES {
        return None;
    }
    let newline = bytes.iter().position(|b| *b == b'\n')?;
    if newline > 200 {
        return None;
    }
    let header = std::str::from_utf8(&bytes[..newline]).ok()?.strip_prefix(SQL_MAGIC)?;
    let (stored_schema, signature) = header.split_once(' ')?;
    if stored_schema != schema || signature.len() != 64 {
        return None;
    }
    let signature = (0..64)
        .step_by(2)
        .map(|i| u8::from_str_radix(signature.get(i..i + 2)?, 16).ok())
        .collect::<Option<Vec<_>>>()?;
    let sql = &bytes[newline + 1..];
    let mut mac = Signature::new_from_slice(key).ok()?;
    mac.update(SQL_MAGIC.as_bytes());
    mac.update(schema.as_bytes());
    mac.update(sql);
    mac.verify_slice(&signature).ok()?;
    Some(sql)
}
fn sign(key: &[u8], schema: &str, dump: &[u8]) -> Option<Vec<u8>> {
    let mut mac = Signature::new_from_slice(key).ok()?;
    mac.update(MAGIC);
    mac.update(schema.as_bytes());
    mac.update(dump);
    let sig = mac.finalize().into_bytes();
    let mut bytes = Vec::with_capacity(MAGIC.len() + 64 + sig.len() + dump.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(schema.as_bytes());
    bytes.extend_from_slice(&sig);
    bytes.extend_from_slice(dump);
    Some(bytes)
}
fn verify<'a>(key: &[u8], schema: &str, bytes: &'a [u8]) -> Option<&'a [u8]> {
    let start = MAGIC.len() + 64 + 32;
    if bytes.len() < start + 5
        || bytes.len() > MAX_BYTES
        || !bytes.starts_with(MAGIC)
        || &bytes[MAGIC.len()..MAGIC.len() + 64] != schema.as_bytes()
        || &bytes[start..start + 5] != b"PGDMP"
    {
        return None;
    }
    let mut mac = Signature::new_from_slice(key).ok()?;
    mac.update(MAGIC);
    mac.update(schema.as_bytes());
    mac.update(&bytes[start..]);
    mac.verify_slice(&bytes[MAGIC.len() + 64..start]).ok()?;
    Some(&bytes[start..])
}
fn audit(actor: u64, action: &str) -> std::io::Result<()> {
    let path = std::path::Path::new("storage/logs/database-tools-audit.log");
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    writeln!(options.open(path)?, "{time} actor={actor} action={action}")
}
const BACKUP_DIRECTORY: &str = "storage/app/private/database-backups";

#[derive(Serialize)]
struct BackupFile {
    name: String,
    size: u64,
    created_at_ms: u64,
}

fn backup_timestamp(name: &str) -> Option<u128> {
    let stamp = if let Some(stem) = name.strip_suffix(".sql") {
        stem.strip_prefix("export-sql-")?
    } else {
        let stem = name.strip_suffix(".emsbackup")?;
        stem.strip_prefix("export-")
            .or_else(|| stem.strip_prefix("before-restore-"))?
    };
    if stamp.is_empty() || !stamp.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    stamp.parse().ok()
}

fn backups(directory: &Path) -> Vec<BackupFile> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            if !entry.file_type().ok()?.is_file() {
                return None;
            }
            let name = entry.file_name().into_string().ok()?;
            let stamp = backup_timestamp(&name)?;
            let size = entry.metadata().ok()?.len();
            Some((
                stamp,
                BackupFile {
                    name,
                    size,
                    created_at_ms: (stamp / 1_000_000).try_into().ok()?,
                },
            ))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files.into_iter().take(20).map(|(_, file)| file).collect()
}

fn save_backup(directory: &Path, kind: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(directory)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o700))?;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(std::io::Error::other)?
        .as_nanos();
    let extension = if kind == "export-sql" { "sql" } else { "emsbackup" };
    let path = directory.join(format!("{kind}-{stamp}.{extension}"));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path)?;
    if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        let _ = std::fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    admin(&user).await?;
    let ready = key().is_some() && container().is_some();
    let backups = backups(Path::new(BACKUP_DIRECTORY));
    Ok(inertia::render("DatabaseTools", props! {ready, backups}))
}
pub async fn export(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Download> {
    admin(&user).await?;
    let Some(key) = key() else {
        laravel::abort!(503);
    };
    let Some(container) = container() else {
        laravel::abort!(503);
    };
    let (name, schema) = fingerprint().await?;
    let result = tokio::task::spawn_blocking(move || {
        if !matches_database(&container, &name) {
            return None;
        }
        let bytes = sign(&key, &schema, &dump(&container)?)?;
        save_backup(Path::new(BACKUP_DIRECTORY), "export", &bytes).ok()?;
        Some(bytes)
    })
    .await
    .map_err(|_| laravel::Error::msg("Ekspor gagal."))?;
    let Some(bytes) = result else {
        laravel::abort!(503);
    };
    let _ = audit(user.id, "export");
    Ok(Download::new("ems2-postgresql.emsbackup", bytes))
}

pub async fn export_sql(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Download> {
    admin(&user).await?;
    let Some(key) = key() else {
        laravel::abort!(503);
    };
    let Some(container) = container() else {
        laravel::abort!(503);
    };
    let (name, schema) = fingerprint().await?;
    let bytes = tokio::task::spawn_blocking(move || {
        if !matches_database(&container, &name) {
            return None;
        }
        let bytes = sign_sql(&key, &schema, &dump_sql(&container)?)?;
        save_backup(Path::new(BACKUP_DIRECTORY), "export-sql", &bytes).ok()?;
        Some(bytes)
    })
    .await
    .map_err(|_| laravel::Error::msg("Ekspor SQL gagal."))?;
    let Some(bytes) = bytes else {
        laravel::abort!(503);
    };
    let _ = audit(user.id, "export-sql");
    Ok(Download::new("ems2-postgresql.sql", bytes))
}
pub async fn download(
    Authenticated(user): Authenticated<UserRh>,
    Params(name): Params<String>,
) -> laravel::Result<Download> {
    admin(&user).await?;
    if backup_timestamp(&name).is_none() {
        laravel::abort!(404);
    }
    let path = Path::new(BACKUP_DIRECTORY).join(&name);
    let Ok(metadata) = std::fs::symlink_metadata(&path) else {
        laravel::abort!(404);
    };
    let limit = if name.ends_with(".sql") {
        MAX_SQL_BYTES
    } else {
        MAX_BYTES
    };
    if !metadata.file_type().is_file() || metadata.len() > limit as u64 {
        laravel::abort!(404);
    }
    let Ok(bytes) = std::fs::read(path) else {
        laravel::abort!(404);
    };
    audit(user.id, "download").map_err(|_| laravel::Error::msg("Audit unduhan gagal."))?;
    Ok(Download::new(name, bytes))
}

#[laravel::input]
#[validate(authenticated)]
pub struct RestoreInput {
    file: UploadedFile,
    #[validate(required)]
    confirmation: String,
    #[validate(required)]
    pin: Password,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyRestoreInput {
    #[validate(required)]
    action: String,
    sql_file: UploadedFile,
    #[validate(required)]
    confirm_replace: String,
    #[validate(required)]
    pin: Password,
}

pub async fn legacy_restore(
    Authenticated(user): Authenticated<UserRh>,
    Valid(f): Valid<LegacyRestoreInput>,
) -> laravel::Result<Redirect> {
    admin(&user).await?;
    if f.action != "import" || f.confirm_replace != "GANTI SELURUH DATABASE" {
        invalid!(confirm_replace => "Konfirmasi impor tidak valid.");
    }
    restore_database(
        user,
        RestoreInput {
            file: f.sql_file,
            confirmation: "GANTI DATABASE".into(),
            pin: f.pin,
        },
    )
    .await
}

pub fn legacy_download_path(name: &str) -> Option<String> {
    backup_timestamp(name).map(|_| format!("/dashboard/database-tools/backups/{name}"))
}

pub async fn restore(
    Authenticated(user): Authenticated<UserRh>,
    Valid(f): Valid<RestoreInput>,
) -> laravel::Result<Redirect> {
    restore_database(user, f).await
}

async fn restore_database(user: UserRh, f: RestoreInput) -> laravel::Result<Redirect> {
    admin(&user).await?;
    if f.confirmation != "GANTI DATABASE" || !hash::check(&f.pin, &user.password).await {
        invalid!(confirmation => "Konfirmasi atau PIN tidak cocok.");
    }
    let Some(key) = key() else {
        laravel::abort!(503);
    };
    let Some(container) = container() else {
        laravel::abort!(503);
    };
    let bytes = match f.file.bytes().await {
        Ok(b) => b,
        Err(_) => {
            laravel::abort!(422);
        }
    };
    let (name, schema) = fingerprint().await?;
    let is_sql = bytes.starts_with(SQL_MAGIC.as_bytes());
    if (is_sql && verify_sql(&key, &schema, &bytes).is_none()) || (!is_sql && verify(&key, &schema, &bytes).is_none()) {
        invalid!(file => "Cadangan tidak valid atau versi migrasi berbeda.");
    }
    if BUSY
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        invalid!(file => "Pemulihan lain sedang berjalan.");
    }
    let actor = user.id;
    let result=tokio::task::spawn_blocking(move || -> bool {
        struct Guard; impl Drop for Guard {fn drop(&mut self){BUSY.store(false,Ordering::Release);}}
        let _guard=Guard;
        let archive = if is_sql { verify_sql(&key, &schema, &bytes) } else { verify(&key, &schema, &bytes) };
        let Some(archive)=archive else {return false;};
        if !matches_database(&container,&name) {return false;}
        let Some(before)=dump(&container).and_then(|d|sign(&key,&schema,&d)) else {return false;};
        if save_backup(Path::new(BACKUP_DIRECTORY), "before-restore", &before).is_err()
            || audit(actor, "restore-start").is_err() { return false; }
        let mut command = if is_sql {
            docker(&container, "exec psql -X -U \"$POSTGRES_USER\" -d \"$POSTGRES_DB\" --single-transaction -v ON_ERROR_STOP=1 -f -")
        } else {
            docker(&container,"exec pg_restore -U \"$POSTGRES_USER\" -d \"$POSTGRES_DB\" --clean --if-exists --single-transaction --exit-on-error --no-owner --no-acl")
        };
        let Ok(mut child)=command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {return false;};
        let written=child.stdin.take().is_some_and(|mut input|input.write_all(archive).is_ok());
        let success=child.wait().is_ok_and(|s|s.success()) && written;
        let _=audit(actor,if success {"restore-success"} else {"restore-failed"});
        success
    }).await.map_err(|_|laravel::Error::msg("Pemulihan gagal."))?;
    if !result {
        invalid!(file => "Pemulihan gagal. Periksa audit dan cadangan sebelum pemulihan.");
    }
    Ok(Redirect::to("/dashboard/database-tools").with("status", "Database berhasil dipulihkan."))
}

#[cfg(test)]
mod tests {
    use super::{backup_timestamp, backups, save_backup, sign, sign_sql, verify, verify_sql};

    #[test]
    fn backup_history_only_lists_supported_regular_files() {
        let directory = std::env::temp_dir().join(format!(
            "ems2-backup-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = save_backup(&directory, "export", b"backup").unwrap();
        std::fs::write(directory.join("untrusted.sql"), b"ignored").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&path, directory.join("export-123.emsbackup")).unwrap();
        let files = backups(&directory);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].size, 6);
        assert!(backup_timestamp("../export-123.emsbackup").is_none());
        assert!(backup_timestamp("export-123.emsbackup/other").is_none());
        assert!(backup_timestamp("before-restore-123.emsbackup").is_some());
        assert!(backup_timestamp("export-sql-123.sql").is_some());
        assert!(backup_timestamp("../export-sql-123.sql").is_none());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn backups_reject_tampering_wrong_keys_and_schema_changes() {
        let key = b"a test key with enough bytes for signing";
        let schema = "a".repeat(64);
        let signed = sign(key, &schema, b"PGDMP test archive").unwrap();
        assert_eq!(verify(key, &schema, &signed).unwrap(), b"PGDMP test archive");
        assert!(verify(b"another key", &schema, &signed).is_none());
        assert!(verify(key, &"b".repeat(64), &signed).is_none());
        let mut damaged = signed;
        *damaged.last_mut().unwrap() ^= 1;
        assert!(verify(key, &schema, &damaged).is_none());
    }

    #[test]
    fn sql_exports_are_readable_and_reject_modified_or_foreign_dumps() {
        let key = b"a test key with enough bytes for signing";
        let schema = "a".repeat(64);
        let sql = b"CREATE TABLE example (id integer);\n";
        let mut signed = sign_sql(key, &schema, sql).unwrap();
        assert!(signed.ends_with(sql));
        assert_eq!(verify_sql(key, &schema, &signed).unwrap(), sql);
        assert!(verify_sql(b"another key", &schema, &signed).is_none());
        assert!(verify_sql(key, &"b".repeat(64), &signed).is_none());
        assert!(verify_sql(key, &schema, sql).is_none());
        *signed.last_mut().unwrap() ^= 1;
        assert!(verify_sql(key, &schema, &signed).is_none());
    }
}
