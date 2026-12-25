pub(crate) mod dashboard_access;
mod handle_inertia_requests;

use laravel::auth::Auth;
use laravel::db;
use laravel::http::{Method, Next, Request, Response, middleware};
use laravel::prelude::{IntoResponse, Json, OrAbort, Redirect, StatusCode};

use crate::http::handlers::promotion_requests::normalize_position;
use crate::http::login_devices;
use crate::models::UserRh;

pub use handle_inertia_requests::HandleInertiaRequests;
pub(crate) use handle_inertia_requests::{can_access, hidden_menu_ids, normalize_division, normalize_role};

pub(crate) async fn account_completion_message(id: u64) -> laravel::Result<Option<&'static str>> {
    // Alta only has a switch identity for the programmer. Its profile lives in Roxwood.
    if id == 5 && crate::http::unit_scope::hospital() == "alta" {
        return Ok(None);
    }
    let id = id as i32;
    let row = db::query!(
        "SELECT position,tanggal_lahir_ic IS NOT NULL AS has_birth,
         nullif(btrim(file_kontrak_kerja),'') IS NOT NULL AS has_contract,
         specialist_degrees FROM user_rh WHERE id={id}"
    )
    .select_one()
    .await?
    .or_abort(404)?;
    let position: Option<String> = row.try_get("position")?;
    let position = normalize_position(position.as_deref().unwrap_or_default());
    if !row.try_get::<bool>("has_birth")? {
        return Ok(Some(
            "Tanggal lahir IC sesuai KTP wajib diisi terlebih dahulu sebelum mengakses halaman dashboard.",
        ));
    }
    if position != "trainee" && !row.try_get::<bool>("has_contract")? {
        return Ok(Some(
            "Kontrak kerja wajib diunggah terlebih dahulu sebelum mengakses halaman dashboard.",
        ));
    }
    let degrees: Option<String> = row.try_get("specialist_degrees")?;
    if position == "specialist"
        && degrees
            .as_deref()
            .and_then(crate::actions::medical_codes::specialist_degrees)
            .is_none()
    {
        return Ok(Some(
            "Dokter spesialis wajib mengisi gelar spesialis di Setting Akun sebelum membuka halaman dashboard.",
        ));
    }
    Ok(None)
}

fn requires_complete_account(path: &str) -> bool {
    (path == "/dashboard" || path.starts_with("/dashboard/"))
        && path != "/dashboard/heartbeat"
        && !matches!(
            path,
            "/dashboard/setting_akun.php"
                | "/dashboard/setting_akun_action.php"
                | "/dashboard/setting_akun_quick_save.php"
                | "/dashboard/setting_akun_delete_document.php"
        )
        && path != "/dashboard/account-settings"
        && !path.starts_with("/dashboard/account-settings/")
}

fn requires_active_duty(path: &str, method: &Method) -> bool {
    if *method == Method::POST
        && (path == "/dashboard/medical-records"
            || path
                .strip_prefix("/dashboard/medical-records/")
                .and_then(|rest| rest.split_once('/'))
                .is_some_and(|(id, action)| id.parse::<i32>().is_ok() && matches!(action, "update" | "delete")))
    {
        return false;
    }
    let path = match path {
        "/dashboard/rekam_medis.php" | "/dashboard/rekam_medis_edit.php" => return false,
        "/dashboard/rekam_medis_view.php" => "/dashboard/medical-records",
        "/dashboard/specialist_operation_records.php"
        | "/dashboard/specialist_operation_recap_export.php"
        | "/dashboard/specialist_operation_validation_action.php" => "/dashboard/specialist-operations",
        _ => crate::http::handlers::legacy_dashboard::PAGES
            .iter()
            .find(|(legacy, _)| *legacy == path)
            .map_or(path, |(_, destination)| *destination),
    };
    if path == "/dashboard/medical-records/create"
        || path
            .strip_prefix("/dashboard/medical-records/")
            .and_then(|rest| rest.strip_suffix("/edit"))
            .is_some_and(|id| id.parse::<i32>().is_ok())
    {
        return false;
    }
    [
        "/dashboard/medical-services",
        "/dashboard/medical-records",
        "/dashboard/medical-center-records",
        "/dashboard/plastic-surgeries",
        "/dashboard/dispatcher",
        "/dashboard/pharmacy-summary",
        "/dashboard/consumers",
        "/dashboard/medical-ranking",
        "/dashboard/web-work-hours",
        "/dashboard/cooperation-settings",
        "/dashboard/cooperation-history",
        "/dashboard/medical-regulations",
        "/dashboard/pharmacy-packages",
        "/dashboard/letter-monitoring",
        "/dashboard/heli-certificates",
        "/dashboard/specialist-operations",
    ]
    .iter()
    .any(|prefix| path == *prefix || path.strip_prefix(*prefix).is_some_and(|rest| rest.starts_with('/')))
}

#[middleware]
pub async fn ensure_active_account(auth: Auth<UserRh>, request: Request, next: Next) -> laravel::Result<Response> {
    if crate::http::unit_scope::isolated() {
        let hospital = crate::http::unit_scope::hospital();
        let wrong_unit = url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
            .any(|(key, value)| (key == "unit" || key == "unit_code") && !value.is_empty() && value != hospital);
        if wrong_unit || request.header("x-ems-hospital").is_some_and(|value| value != hospital) {
            return Ok((
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({"message":"Unit berbeda. Muat ulang halaman rumah sakit Anda."})),
            )
                .into_response());
        }
    }
    let device = login_devices::parse(request.cookie(login_devices::COOKIE).as_deref());
    let mut user = auth.user().await?;
    if user.is_none() {
        if let Some((id, hash)) = &device {
            if login_devices::valid(*id, hash).await? {
                if let Some(account) = UserRh::find(*id as u64).await? {
                    if account.is_active != 0 && account.is_verified != 0 {
                        auth.login(&account).await?;
                        user = Some(account);
                    }
                }
            }
        }
    }
    if let Some(user) = user {
        let id = user.id as i32;
        let registered = db::query!("SELECT user_id FROM login_devices WHERE user_id={id}")
            .select_one()
            .await?
            .is_some();
        let valid_device = if registered || (crate::http::unit_scope::isolated() && id == 5) {
            match device {
                Some((device_id, hash)) if device_id == id => login_devices::valid(id, &hash).await?,
                _ => false,
            }
        } else {
            true
        };
        let wrong_hospital = crate::http::unit_scope::isolated()
            && crate::http::unit_scope::normalize_unit(user.unit_code.as_deref().unwrap_or(""))
                != crate::http::unit_scope::hospital();
        if user.is_active == 0 || user.is_verified == 0 || !valid_device || wrong_hospital {
            auth.logout().await?;
            if request.path() == "/auth/check_session.php" {
                return Ok(Json(serde_json::json!({ "valid": false })).into_response());
            }
            return Ok(Redirect::to("/login")
                .without_cookie(login_devices::COOKIE)
                .into_response());
        }
        if requires_complete_account(request.path()) {
            if let Some(message) = account_completion_message(user.id).await? {
                if request.wants_json() {
                    return Ok((StatusCode::FORBIDDEN, Json(serde_json::json!({ "message": message }))).into_response());
                }
                return Ok(Redirect::to("/dashboard/account-settings")
                    .with("status", message)
                    .into_response());
            }
        }
        // These GET aliases only redirect. Their handler explains missing Roxy permissions.
        let roxy_redirect = request.method() == Method::GET
            && matches!(
                request.path(),
                "/dashboard/ai_assistant_knowledge.php" | "/dashboard/ai_assistant_monitoring.php"
            );
        if !roxy_redirect && let Some(page) = dashboard_access::resource(request.path()) {
            let access = dashboard_access::Access::load(&user).await?;
            if !access.permits(page) {
                if request.wants_json() || request.method() != Method::GET || !request.path().starts_with("/dashboard/")
                {
                    return Ok((
                        StatusCode::FORBIDDEN,
                        Json(serde_json::json!({
                            "message": "Akses ditolak untuk peran, divisi, atau unit Anda."
                        })),
                    )
                        .into_response());
                }
                return Ok(Redirect::to("/dashboard")
                    .with("status", "Akses halaman ditolak untuk peran, divisi, atau unit Anda.")
                    .into_response());
            }
        }
        if requires_active_duty(request.path(), request.method()) {
            let on_leave = db::query!(
                "SELECT coalesce(cuti_status='active' AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date
                  BETWEEN cuti_start_date AND cuti_end_date,false) AS on_leave FROM user_rh WHERE id={id}"
            )
            .select_one()
            .await?
            .map(|row| row.try_get::<bool>("on_leave"))
            .transpose()?
            .unwrap_or(false);
            if on_leave {
                if request.wants_json() {
                    laravel::abort!(403);
                }
                return Ok(Redirect::to("/dashboard/leave-requests")
                    .with("status", "Anda tidak dapat mengakses halaman ini karena sedang cuti.")
                    .into_response());
            }
        }
    }
    Ok(next.run(request).await)
}
