use laravel::db::{self, AnyTransaction};

fn abbreviation(value: &str) -> String {
    let normalized: String = value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                ' '
            }
        })
        .collect();
    let words: Vec<_> = normalized
        .split_whitespace()
        .filter(|word| {
            !matches!(
                *word,
                "AND" | "OF" | "THE" | "FOR" | "TO" | "DAN" | "DI" | "KE" | "DE" | "LA"
            )
        })
        .collect();
    match words.as_slice() {
        [] => normalized
            .split_whitespace()
            .next()
            .unwrap_or("SR")
            .chars()
            .take(3)
            .collect(),
        [word] => word.chars().take(3).collect(),
        _ => words.iter().take(6).filter_map(|word| word.chars().next()).collect(),
    }
}

fn roman(month: i32) -> &'static str {
    ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII"]
        .get((month - 1) as usize)
        .copied()
        .unwrap_or("I")
}

pub fn normalize(code: &str) -> String {
    code.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

pub async fn lock(tx: &mut AnyTransaction<'_>, kind: &str) -> laravel::Result<()> {
    db::query!(
        tx,
        "SELECT pg_advisory_xact_lock(hashtext('letter-code'),hashtext({kind}))"
    )
    .select_one()
    .await?;
    Ok(())
}

pub async fn available(tx: &mut AnyTransaction<'_>, kind: &str, code: &str, id: Option<i64>) -> laravel::Result<bool> {
    let row = db::query!(
        tx,
        r#"WITH history AS (
        SELECT 'incoming' AS kind,id,letter_code AS code FROM incoming_letters
        UNION ALL SELECT 'outgoing',id,outgoing_code FROM outgoing_letters
        UNION ALL SELECT 'minutes',id,minutes_code FROM meeting_minutes
        UNION ALL SELECT 'files',id,file_code FROM secretary_file_records
        UNION ALL SELECT 'visits',id,agenda_code FROM secretary_visit_agendas
        UNION ALL SELECT 'coordination',id,coordination_code FROM secretary_internal_coordinations
        UNION ALL SELECT 'confidential',id,register_code FROM secretary_confidential_letters
      ) SELECT NOT EXISTS(SELECT 1 FROM history WHERE kind={kind} AND upper(code)=upper({code})
        AND ({id}::bigint IS NULL OR id<>{id}::bigint)) AS available"#
    )
    .select_one()
    .await?
    .expect("letter code availability");
    Ok(row.try_get("available")?)
}

pub async fn generate(
    tx: &mut AnyTransaction<'_>,
    kind: &str,
    prefix: &str,
    date: Option<&str>,
    institution: &str,
    reserve: bool,
) -> laravel::Result<String> {
    if reserve {
        lock(tx, kind).await?;
    }
    let row = db::query!(
        tx,
        r#"WITH letter_history AS (
        SELECT 'incoming' AS kind,letter_code AS code,submitted_at::date AS day FROM incoming_letters
        UNION ALL SELECT 'outgoing',outgoing_code,created_at::date FROM outgoing_letters
        UNION ALL SELECT 'minutes',minutes_code,meeting_date FROM meeting_minutes
        UNION ALL SELECT 'files',file_code,document_date FROM secretary_file_records
        UNION ALL SELECT 'visits',agenda_code,visit_date FROM secretary_visit_agendas
        UNION ALL SELECT 'coordination',coordination_code,coordination_date FROM secretary_internal_coordinations
        UNION ALL SELECT 'confidential',register_code,letter_date FROM secretary_confidential_letters
      ), selected_day AS (
        SELECT coalesce({date}::date,(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date) AS day
      ) SELECT extract(month FROM d.day)::integer AS month,extract(year FROM d.day)::integer AS year,
        greatest(count(h.code),coalesce(max(substring(h.code from '^([0-9]{{3,9}})/')::bigint),0))+1 AS sequence
      FROM selected_day d LEFT JOIN letter_history h ON h.kind={kind}
        AND h.day >= date_trunc('month',d.day)::date
        AND h.day < (date_trunc('month',d.day)+interval '1 month')::date
      GROUP BY d.day"#
    )
    .select_one()
    .await?
    .expect("letter sequence");
    let month: i32 = row.try_get("month")?;
    let year: i32 = row.try_get("year")?;
    let sequence: i64 = row.try_get("sequence")?;
    Ok(format!(
        "{sequence:03}/{prefix}-{}/RH/{}/{year}",
        abbreviation(institution),
        roman(month)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_institution_and_month_like_ems2() {
        assert_eq!(abbreviation("Roxwood Hospital"), "RH");
        assert_eq!(abbreviation("Department of Health"), "DH");
        assert_eq!(abbreviation("Roxwood"), "ROX");
        assert_eq!(abbreviation(""), "SR");
        assert_eq!(roman(12), "XII");
        assert_eq!(normalize(" 001 / sk-rh "), "001/SK-RH");
    }
}
