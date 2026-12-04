use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::authorization::can_view_medical_center_monitor;
use crate::integrations::medical_center::pull_snapshot;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreMedicalCenterPull {
    #[validate(required, max_length(40))]
    action: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<StoreMedicalCenterPull>,
) -> laravel::Result<Redirect> {
    if !can_view_medical_center_monitor(Some(&user.full_name), user.division.as_deref()) {
        laravel::abort!(403, "Akses pull Medical Center ditolak.");
    }

    let (input, _) = input.into_parts();
    if input.action != "manual_pull" {
        return Ok(
            Redirect::to("/dashboard/medical_center_records_monitor.php").with("error", "Aksi pull tidak valid.")
        );
    }

    match pull_snapshot().await {
        Ok(report) => Ok(Redirect::to("/dashboard/medical_center_records_monitor.php").with(
            "status",
            format!(
                "Medical Center pull {}: halaman={}, diterima={}, tersimpan={}, dihapus={}, dilewati={}",
                report.status,
                report.pages_fetched,
                report.records_received,
                report.records_stored,
                report.records_deleted,
                report.records_skipped
            ),
        )),
        Err(_) => Ok(Redirect::to("/dashboard/medical_center_records_monitor.php")
            .with("error", "Medical Center pull gagal; detail disamarkan.")),
    }
}
