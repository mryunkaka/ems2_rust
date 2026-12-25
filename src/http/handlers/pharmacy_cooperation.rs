use laravel::db::{self, AnyTransaction};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Clone, Serialize)]
pub struct CooperationStatus {
    pub cooperation_id: i32,
    pub member_id: i32,
    pub institution_name: String,
    pub period_type: String,
    pub period_key: String,
    pub claim_scope: String,
    pub eligible_package_ids: Vec<i32>,
    pub used_package_ids: Vec<i32>,
}

impl CooperationStatus {
    pub fn claims(&self, package_id: i32) -> bool {
        self.eligible_package_ids.contains(&package_id) && !self.used_package_ids.contains(&package_id)
    }
}

pub async fn status(
    tx: &mut AnyTransaction<'_>,
    unit: &str,
    citizen_id: &str,
    lock: bool,
    excluding_sale: i32,
) -> laravel::Result<Option<CooperationStatus>> {
    let member = db::query!(
        tx,
        r#"WITH clock AS (
             SELECT coalesce((SELECT created_at FROM sales WHERE id={excluding_sale}),
                             CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') AS local_time
           )
           SELECT c.id::integer AS cooperation_id,m.id::integer AS member_id,
                  c.institution_name,c.period_type,coalesce(c.notes,'') AS notes,
                  CASE c.period_type
                    WHEN 'weekly' THEN to_char(clock.local_time,'IYYY-"W"IW')
                    WHEN 'monthly' THEN to_char(clock.local_time,'YYYY-MM')
                    ELSE to_char(clock.local_time,'YYYY-MM-DD')
                  END AS period_key
           FROM general_affair_cooperations c CROSS JOIN clock
           JOIN general_affair_cooperation_members m ON m.cooperation_id=c.id
           WHERE lower(c.unit_code)=lower({unit}) AND c.is_active=1 AND m.is_active=1
             AND upper(btrim(m.citizen_id))={citizen_id}
           ORDER BY c.id DESC,m.id DESC LIMIT 1"#
    )
    .select_one()
    .await?;
    let Some(member) = member else { return Ok(None) };
    let cooperation_id: i32 = member.try_get("cooperation_id")?;
    let member_id: i32 = member.try_get("member_id")?;
    let notes: String = member.try_get("notes")?;
    let period_key: String = member.try_get("period_key")?;
    let scope = notes
        .lines()
        .filter_map(|line| match line.trim().to_ascii_lowercase().as_str() {
            "[claim_scope:per_person]" => Some("per_person"),
            "[claim_scope:per_institution]" => Some("per_institution"),
            _ => None,
        })
        .last()
        .unwrap_or("per_person");
    if lock {
        let key = format!("pharmacy-cooperation:{cooperation_id}:{period_key}");
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({key},0))")
            .statement()
            .await?;
    }
    let packages = db::query!(
        tx,
        r#"SELECT p.id::integer AS id, EXISTS(
              SELECT 1 FROM sales s WHERE s.package_id=p.id
                AND s.cooperation_id={cooperation_id} AND s.cooperation_claimed_free=1
                AND s.cooperation_period_key={period_key} AND s.id<>{excluding_sale}
                AND ({scope}='per_institution' OR s.cooperation_member_id={member_id})
           ) AS used
           FROM general_affair_cooperation_packages cp JOIN packages p ON p.id=cp.package_id
           WHERE cp.cooperation_id={cooperation_id} AND lower(coalesce(p.unit_code,'roxwood'))=lower({unit})
           ORDER BY p.id"#
    )
    .select()
    .await?;
    let mut eligible_package_ids = Vec::new();
    let mut used_package_ids = Vec::new();
    for package in packages {
        let id: i32 = package.try_get("id")?;
        eligible_package_ids.push(id);
        if package.try_get::<bool>("used")? {
            used_package_ids.push(id);
        }
    }
    Ok(Some(CooperationStatus {
        cooperation_id,
        member_id,
        institution_name: member.try_get("institution_name")?,
        period_type: member.try_get("period_type")?,
        period_key,
        claim_scope: scope.to_owned(),
        eligible_package_ids,
        used_package_ids,
    }))
}

pub async fn lookup(unit: &str, citizen_id: &str) -> laravel::Result<Option<CooperationStatus>> {
    db::transaction(async |tx| status(tx, unit, citizen_id, false, 0).await).await
}

pub async fn legacy_member(unit: &str, citizen_id: &str) -> laravel::Result<Value> {
    let Some(status) = lookup(unit, citizen_id).await? else {
        return Ok(json!({"success":true,"is_cooperation_member":false,"member":null}));
    };
    let cooperation_id = status.cooperation_id;
    let member_id = status.member_id;
    let scope = status.claim_scope.as_str();
    let key = status.period_key.as_str();
    let member = db::query!(r#"SELECT coalesce(c.notes,'') AS notes,coalesce(m.member_name,'') AS member_name,
        m.citizen_id,c.unit_code,
        to_char(CASE c.period_type WHEN 'weekly' THEN date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
          WHEN 'monthly' THEN date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
          ELSE date_trunc('day',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') END,'YYYY-MM-DD HH24:MI:SS') AS start_at,
        to_char(CASE c.period_type WHEN 'weekly' THEN date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + interval '7 days - 1 second'
          WHEN 'monthly' THEN date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + interval '1 month - 1 second'
          ELSE date_trunc('day',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + interval '1 day - 1 second' END,'YYYY-MM-DD HH24:MI:SS') AS end_at,
        CASE c.period_type WHEN 'weekly' THEN to_char(date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),'DD Mon YYYY') || ' - ' ||
          to_char(date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + interval '6 days','DD Mon YYYY')
          WHEN 'monthly' THEN to_char(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta','FMMonth YYYY')
          ELSE to_char(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta','DD Mon YYYY') END AS label
        FROM general_affair_cooperations c JOIN general_affair_cooperation_members m ON m.cooperation_id=c.id
        WHERE c.id={cooperation_id} AND m.id={member_id}"#).select_one().await?;
    let Some(member) = member else {
        return Ok(json!({"success":true,"is_cooperation_member":false,"member":null}));
    };
    let rows = db::query!(
        r#"SELECT p.id,p.name,p.price,coalesce(p.bandage_qty,0) AS bandage_qty,
        coalesce(p.ifaks_qty,0) AS ifaks_qty,coalesce(p.painkiller_qty,0) AS painkiller_qty,
        coalesce((SELECT to_char(max(s.created_at),'YYYY-MM-DD HH24:MI:SS') FROM sales s
          WHERE s.package_id=p.id AND s.cooperation_claimed_free=1 AND s.cooperation_period_key={key}
          AND (({scope}='per_institution' AND s.cooperation_id={cooperation_id})
            OR ({scope}='per_person' AND s.cooperation_member_id={member_id}))), '') AS last_claim_at
        FROM general_affair_cooperation_packages cp JOIN packages p ON p.id=cp.package_id
        WHERE cp.cooperation_id={cooperation_id} AND lower(coalesce(p.unit_code,'roxwood'))=lower({unit})
        ORDER BY p.name,p.id"#
    )
    .select()
    .await?;
    let mut packages = Vec::new();
    let mut quantities = [0_i64; 3];
    for row in rows {
        let id: i32 = row.try_get("id")?;
        let bandage: i32 = row.try_get("bandage_qty")?;
        let ifaks: i32 = row.try_get("ifaks_qty")?;
        let painkiller: i32 = row.try_get("painkiller_qty")?;
        quantities[0] += i64::from(bandage.max(0));
        quantities[1] += i64::from(ifaks.max(0));
        quantities[2] += i64::from(painkiller.max(0));
        let last: String = row.try_get("last_claim_at")?;
        packages.push(
            json!({"id":id,"name":row.try_get::<String>("name")?,"price":row.try_get::<i32>("price")?,
            "bandage_qty":bandage,"ifaks_qty":ifaks,"painkiller_qty":painkiller,
            "claimed_in_period":!last.is_empty(),"last_claim_at":last}),
        );
    }
    let raw_notes: String = member.try_get("notes")?;
    let mut notes = Vec::new();
    let mut configured = [0_i64; 3];
    for line in raw_notes.lines() {
        let trimmed = line.trim();
        if matches!(
            trimmed.to_ascii_lowercase().as_str(),
            "[claim_scope:per_person]"
                | "[claim_scope:per_institution]"
                | "[calculation_mode:manual]"
                | "[calculation_mode:per_member_auto]"
        ) {
            continue;
        }
        let mut metadata = false;
        for (i, field) in ["bandage_qty", "ifaks_qty", "painkiller_qty"].iter().enumerate() {
            let lower = trimmed.to_ascii_lowercase();
            if let Some(number) = lower
                .strip_prefix(&format!("[{field}:"))
                .and_then(|v| v.strip_suffix(']'))
                .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
            {
                configured[i] = number.parse::<i64>().unwrap_or(i64::MAX);
                metadata = true;
                break;
            }
        }
        if !metadata {
            notes.push(line);
        }
    }
    if configured.iter().all(|n| *n == 0) {
        configured = quantities;
    }
    let label = match status.period_type.as_str() {
        "weekly" => "Per Minggu",
        "monthly" => "Per Bulan",
        _ => "Per Hari",
    };
    Ok(json!({"success":true,"is_cooperation_member":true,"member":{
        "cooperation_id":cooperation_id,"member_id":member_id,"institution_name":status.institution_name,
        "period_type":status.period_type,"period_label":label,
        "period_meta":{"type":status.period_type,"key":status.period_key,"label":member.try_get::<String>("label")?,
            "start":member.try_get::<String>("start_at")?,"end":member.try_get::<String>("end_at")?},
        "notes":notes.join("\n").trim(),"claim_scope":scope,
        "claim_scope_label":if scope=="per_institution" {"Per Instansi"} else {"Per Orang"},
        "member_name":member.try_get::<String>("member_name")?,"citizen_id":member.try_get::<String>("citizen_id")?,
        "unit_code":member.try_get::<String>("unit_code")?,
        "medicine_qtys":{"bandage_qty":configured[0],"ifaks_qty":configured[1],"painkiller_qty":configured[2]},
        "eligible_package_ids":status.eligible_package_ids,"used_package_ids":status.used_package_ids,"packages":packages
    }}))
}
