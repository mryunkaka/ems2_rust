use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::authorization::can_access_pharmacy_recap;
use crate::http::handlers::auth;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct DeletePharmacySales {
    #[validate(required, min_items(1), max_items(100), distinct, each(min_value(1)))]
    sale_ids: Vec<i64>,
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    session: Session,
    input: ValidRequest<DeletePharmacySales>,
) -> laravel::Result<Redirect> {
    if !can_access_pharmacy_recap(user.position.as_deref()) || auth::user_is_on_cuti(user.id).await? {
        laravel::abort!(403, "Akses penghapusan transaksi ditolak.");
    }

    let (input, _) = input.into_parts();
    let unit = if user.can_view_all_units.unwrap_or(false) {
        session
            .get::<String>("ems_active_unit")
            .map(|value| auth::normalize_unit(&value))
            .unwrap_or_else(|| auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood")))
    } else {
        auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
    };
    let medic_name = user.full_name;
    let has_unit_column: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'sales' AND COLUMN_NAME = 'unit_code'"
    )
    .scalar()
    .await?
    .unwrap_or_default();

    let ids = input.sale_ids;
    let owner_filter = col("medic_name").eq(medic_name.as_str());
    let unit_filter = col("unit_code").eq(unit);
    let deleted = if has_unit_column > 0 {
        db::table("sales")
            .filter(col("id").is_in(&ids) & owner_filter & unit_filter)
            .delete()
            .await?
    } else {
        db::table("sales")
            .filter(col("id").is_in(&ids) & owner_filter)
            .delete()
            .await?
    };

    if deleted == 0 {
        return Ok(Redirect::to("/dashboard/rekap_farmasi.php")
            .with("error", "Tidak ada transaksi milik Anda yang dapat dihapus."));
    }

    let user_id = user.id;
    let description = format!("Menghapus {deleted} transaksi");
    let _ = laravel::db::query!(
        "INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description) VALUES ('delete', {user_id}, {medic_name}, {description})"
    )
    .insert()
    .await;

    Ok(Redirect::to("/dashboard/rekap_farmasi.php").with("status", format!("{deleted} transaksi berhasil dihapus.")))
}
