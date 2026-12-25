use laravel::db;

use crate::models::UserRh;

pub async fn authorize(user: &UserRh, exclude_trainee: bool) -> laravel::Result<bool> {
    let id = user.id as i32;
    let row = db::query!(
        r#"SELECT position, COALESCE(can_view_all_units,0) AS all_units,
      cuti_status='active' AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date
        BETWEEN cuti_start_date AND cuti_end_date AS on_leave
      FROM user_rh WHERE id={id}"#
    )
    .select_one()
    .await?
    .expect("authenticated user");
    let position: Option<String> = row.try_get("position")?;
    let on_leave: Option<bool> = row.try_get("on_leave")?;
    let all_units: i16 = row.try_get("all_units")?;
    if user.role.trim().eq_ignore_ascii_case("staff")
        || on_leave.unwrap_or(false)
        || (exclude_trainee
            && position
                .as_deref()
                .is_some_and(|p| p.trim().eq_ignore_ascii_case("trainee")))
    {
        laravel::abort!(403);
    }
    Ok(all_units == 1)
}
