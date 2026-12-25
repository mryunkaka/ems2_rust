use futures_util::{StreamExt, stream};
use laravel::console::{Console, command};
use laravel::db;

use crate::http::handlers::pharmacy_summary::{MdtLookupError, lookup_mdt_citizen, normalize_mdt_birth_date};

/// Import consumer profile details from the authenticated MDT API.
#[command("sync:consumer-profiles")]
pub async fn sync_consumer_profiles(
    /// Import a single consumer Citizen ID instead of the complete consumer list.
    #[arg(long)]
    citizen_id: Option<String>,
    /// Maximum number of Citizen IDs to import in this run.
    #[arg(long)]
    limit: Option<usize>,
    /// Number of concurrent MDT profile lookups.
    #[arg(long, default_value_t = 4)]
    concurrency: usize,
    console: &mut Console,
) -> laravel::Result<()> {
    let citizen_filter = citizen_id.unwrap_or_default().trim().to_ascii_uppercase();
    let rows = db::query!(
        r#"SELECT DISTINCT UPPER(BTRIM(consumer_name)) AS citizen_id,
                           MD5(UPPER(BTRIM(consumer_name))) AS sort_key
           FROM sales
           WHERE COALESCE(unit_code, 'roxwood') = 'roxwood'
             AND BTRIM(consumer_name) ~ '^[A-Za-z0-9]{{6,20}}$'
             AND ({citizen_filter} = '' OR UPPER(BTRIM(consumer_name)) = {citizen_filter})
             AND (
                 {citizen_filter} <> '' OR NOT EXISTS (
                     SELECT 1 FROM consumer_profiles AS profiles
                     WHERE profiles.citizen_id = UPPER(BTRIM(sales.consumer_name))
                       AND profiles.name IS NOT NULL
                       AND profiles.date_of_birth IS NOT NULL
                       AND profiles.phone_number IS NOT NULL
                       AND profiles.gender IS NOT NULL
                       AND profiles.fingerprint IS NOT NULL
                       AND profiles.job IS NOT NULL
                 )
             )
           ORDER BY sort_key"#
    )
    .select()
    .await?;
    let mut citizen_ids = rows
        .into_iter()
        .map(|row| row.try_get::<String>("citizen_id"))
        .collect::<laravel::Result<Vec<_>>>()?;
    if let Some(limit) = limit {
        citizen_ids.truncate(limit);
    }
    if citizen_ids.is_empty() {
        console.info("No consumer Citizen IDs need syncing.");
        return Ok(());
    }

    let total = citizen_ids.len();
    let concurrency = concurrency.clamp(1, 16);
    console.info(format!(
        "Looking up {total} consumer profiles in MDT ({concurrency} at a time)."
    ));

    let lookups = stream::iter(citizen_ids.into_iter().map(|citizen_id| async move {
        let result = lookup_with_retry(&citizen_id).await;
        (citizen_id, result)
    }))
    .buffer_unordered(concurrency);
    tokio::pin!(lookups);

    let mut processed = 0usize;
    let mut synced = 0usize;
    let mut not_found = 0usize;
    let mut unavailable = 0usize;
    let mut auth_expired = false;

    while let Some((citizen_id, result)) = lookups.next().await {
        processed += 1;
        match result {
            Ok(Some(profile)) => {
                let birth_date = profile.birth_date.as_deref().and_then(normalize_mdt_birth_date);
                db::query!(
                    r#"INSERT INTO consumer_profiles (
                           citizen_id, name, date_of_birth, phone_number, gender,
                           fingerprint, job, last_synced_at, created_at, updated_at
                       ) VALUES (
                           {citizen_id}, {profile.name}, {birth_date}::date, {profile.phone_number},
                           {profile.gender}, {profile.fingerprint}, {profile.job},
                           CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
                       )
                       ON CONFLICT (citizen_id) DO UPDATE SET
                           name = COALESCE(EXCLUDED.name, consumer_profiles.name),
                           date_of_birth = COALESCE(EXCLUDED.date_of_birth, consumer_profiles.date_of_birth),
                           phone_number = COALESCE(EXCLUDED.phone_number, consumer_profiles.phone_number),
                           gender = COALESCE(EXCLUDED.gender, consumer_profiles.gender),
                           fingerprint = COALESCE(EXCLUDED.fingerprint, consumer_profiles.fingerprint),
                           job = COALESCE(EXCLUDED.job, consumer_profiles.job),
                           last_synced_at = CURRENT_TIMESTAMP,
                           updated_at = CURRENT_TIMESTAMP"#
                )
                .statement()
                .await?;
                synced += 1;
            }
            Ok(None) => not_found += 1,
            Err(MdtLookupError::AuthenticationRequired) => {
                auth_expired = true;
                break;
            }
            Err(MdtLookupError::Unavailable) => unavailable += 1,
        }
        if processed % 25 == 0 || processed == total {
            console.info(format!(
                "Processed {processed}/{total}; synced {synced}, not found {not_found}, unavailable {unavailable}."
            ));
        }
    }

    if auth_expired {
        console.error(format!("MDT authentication expired after {processed} lookups. Successfully synced profiles are saved; sign in to MDT and rerun the command."));
    } else {
        console.success(format!(
            "MDT consumer sync finished: {synced} synced, {not_found} not found, {unavailable} unavailable."
        ));
    }

    Ok(())
}

async fn lookup_with_retry(
    citizen_id: &str,
) -> Result<Option<crate::http::handlers::pharmacy_summary::MdtProfile>, MdtLookupError> {
    const ATTEMPTS: usize = 3;
    let mut result = Err(MdtLookupError::Unavailable);

    for attempt in 0..ATTEMPTS {
        result = match tokio::time::timeout(std::time::Duration::from_secs(8), lookup_mdt_citizen(citizen_id)).await {
            Ok(Err(MdtLookupError::AuthenticationRequired)) => {
                return Err(MdtLookupError::AuthenticationRequired);
            }
            Ok(result) => result,
            Err(_) => Err(MdtLookupError::Unavailable),
        };

        if !matches!(result, Err(MdtLookupError::Unavailable)) || attempt + 1 == ATTEMPTS {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500 * (attempt as u64 + 1))).await;
    }

    result
}
