mod button;

use button::{Button, ButtonSize, ButtonVariant};
use dioxus::prelude::*;
use gloo_net::http::Request;
use gloo_timers::future::TimeoutFuture;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[cfg(target_arch = "wasm32")]
fn main() {
    dioxus_web::launch::launch_cfg(
        App,
        dioxus_web::Config::new().history(std::rc::Rc::new(dioxus_web::WebHistory::new(Some(String::new()), true))),
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    launch(App);
}

fn selected_unit() -> &'static str {
    let query = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .unwrap_or_default();
    if query.split(['?', '&']).any(|part| part == "unit=alta") {
        "alta"
    } else {
        "roxwood"
    }
}

fn page_message(id: &str) -> Option<String> {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(id))
        .and_then(|element| element.get_attribute("content"))
}

fn four_digit_pin(value: &str) -> String {
    value.chars().filter(char::is_ascii_digit).take(4).collect()
}

const FOUR_DIGIT_PIN_PATTERN: &str = "[0-9][0-9][0-9][0-9]";

#[cfg(test)]
mod tests {
    use super::{FOUR_DIGIT_PIN_PATTERN, consumer_identifier, consumer_legacy_name, four_digit_pin};

    #[test]
    fn pin_input_filters_to_four_ascii_digits_and_preserves_zero_prefixes() {
        assert_eq!(four_digit_pin("0a1-2345"), "0123");
        assert_eq!(four_digit_pin("００42"), "42");
        assert_eq!(four_digit_pin("0007"), "0007");
        assert_eq!(FOUR_DIGIT_PIN_PATTERN, "[0-9][0-9][0-9][0-9]");
    }

    #[test]
    fn consumer_history_preserves_legacy_name_and_identifier_projection() {
        assert_eq!(consumer_identifier(Some(" rh-39iqlc "), None), "RH39IQLC");
        assert_eq!(consumer_legacy_name(Some("RH39IQLC"), None), "-");
        assert_eq!(consumer_legacy_name(Some(" Mia   Q "), None), "Mia Q");
    }
}

#[component]
fn App() -> Element {
    let pathname = web_sys::window()
        .and_then(|window| window.location().pathname().ok())
        .unwrap_or_default();

    let public_route = matches!(
        pathname.as_str(),
        "/login" | "/register" | "/auth/register.php" | "/pindah.php" | "/public/pindah.php"
    );
    let page = match pathname.as_str() {
        "/pindah.php" | "/public/pindah.php" => rsx! { MigrationNoticePage {} },
        "/dashboard" | "/dashboard/index.php" => rsx! { DashboardPage {} },
        "/forensic/access" | "/dashboard/forensic_private_access_manage.php" => rsx! { ForensicAccessPage {} },
        "/forensic/private-patients" | "/dashboard/forensic_private_patients.php" => {
            rsx! { ForensicPrivatePatientsPage {} }
        }
        "/forensic/visum" | "/dashboard/forensic_visum_results.php" => rsx! { ForensicVisumPage {} },
        "/forensic/archive" | "/dashboard/forensic_archive.php" => rsx! { ForensicArchivePage {} },
        "/inbox" => rsx! { InboxPage {} },
        "/hr/user-availability" | "/dashboard/user_availability.php" => rsx! { UserAvailabilityPage {} },
        "/dashboard/ai_queue_wait.php" => rsx! { AiQueueWaitPage {} },
        "/ai/queue-monitor" | "/dashboard/ai_usage_monitoring.php" => {
            rsx! { AiUsageQueueMonitorPage {} }
        }
        "/pharmacy/recap" | "/dashboard/rekap_farmasi.php" => rsx! { PharmacyRecapPage {} },
        "/consumers" | "/dashboard/konsumen.php" => rsx! { ConsumerSalesPage {} },
        "/medical-center/attendance" | "/dashboard/laporan_absensi.php" => rsx! { AttendanceReportPage {} },
        "/medical-center/monitor" | "/dashboard/medical_center_records_monitor.php" => {
            rsx! { MedicalCenterMonitorPage {} }
        }
        "/medical-services/preview" => rsx! { MedicalServicePreviewPage {} },
        "/medical-records" | "/dashboard/rekam_medis_list.php" => rsx! { MedicalRecordsPage {} },
        "/medical-records/detail" | "/dashboard/rekam_medis_view.php" => rsx! { MedicalRecordDetailPage {} },
        "/medical-records/edit" | "/dashboard/rekam_medis_edit.php" => rsx! { MedicalRecordEditPage {} },
        "/dashboard/gaji.php" | "/salary/recap" => rsx! { SalaryRecapPage {} },
        "/hr/leave-requests" | "/dashboard/pengajuan_cuti_resign.php" => rsx! { LeaveRequestsPage {} },
        "/hr/leave-tracking" | "/dashboard/tracking_cuti_resign.php" => rsx! { LeaveTrackingPage {} },
        "/hr/leave-history" | "/dashboard/history_cuti_resign.php" => rsx! { LeaveHistoryPage {} },
        "/account/documents" => rsx! { ProfileDocumentsPage {} },
        "/register" | "/auth/register.php" => rsx! { RegistrationPage {} },
        _ => rsx! { LoginPage {} },
    };
    rsx! {
        {page}
        if !public_route { BirthdayTodayModal {} }
    }
}

#[component]
fn MigrationNoticePage() -> Element {
    const PORTAL_URL: &str = "https://roxwoodhospitalime.my.id/";

    rsx! {
        document::Title { "Website Roxwood Pindah" }
        document::Meta { name: "description", content: "Informasi resmi perpindahan portal Roxwood Hospital." }
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "migration-notice-page",
            section { class: "migration-notice-shell",
                aside { class: "migration-notice-hero",
                    span { class: "migration-notice-badge", "Informasi Resmi" }
                    div { class: "migration-notice-brand",
                        div { class: "migration-notice-mark", "R" }
                        div {
                            small { "Roxwood Hospital" }
                            h1 { "Website Sudah Pindah" }
                        }
                    }
                    p { class: "migration-notice-copy", "Portal lama tidak lagi dipakai sebagai akses utama. Untuk masuk ke website terbaru, gunakan domain baru yang sudah disiapkan." }
                    div { class: "migration-notice-hero-card",
                        span { "Domain Baru" }
                        strong { "roxwoodhospitalime.my.id" }
                    }
                    div { class: "migration-notice-hero-card",
                        span { "Cara Akses" }
                        p { "Klik tombol di sisi kanan untuk membuka portal baru secara manual." }
                    }
                }
                section { class: "migration-notice-panel",
                    span { class: "migration-notice-eyebrow", "Informasi Perpindahan" }
                    h2 { "Lanjut ke Website Baru Roxwood" }
                    p { class: "migration-notice-lead", "Alamat website telah diperbarui. Silakan gunakan tautan resmi berikut untuk membuka portal terbaru. Halaman ini sengaja tidak melakukan redirect otomatis." }
                    div { class: "notice notice--warning", "Domain lama hanya dipakai sebagai halaman pemberitahuan. Jika Anda menyimpan bookmark atau shortcut sebelumnya, arahkan ke domain baru agar akses berikutnya lebih cepat." }
                    div { class: "migration-notice-stats",
                        div { class: "migration-notice-stat", span { "Status" } strong { "Portal Baru Siap Digunakan" } }
                        div { class: "migration-notice-stat migration-notice-stat--green", span { "Akses" } strong { "Klik Manual oleh Pengguna" } }
                    }
                    div { class: "migration-notice-link-box",
                        span { "Tautan Resmi" }
                        a { href: PORTAL_URL, target: "_blank", rel: "noopener noreferrer", "{PORTAL_URL}" }
                        p { "Tautan ini akan membuka website Roxwood pada domain yang baru." }
                    }
                    nav { class: "migration-notice-actions", aria_label: "Tautan ke website Roxwood",
                        a { class: "ru-button ru-button--default ru-button--lg", href: PORTAL_URL, target: "_blank", rel: "noopener noreferrer", "Buka Website Baru" }
                        a { class: "ru-button ru-button--outline ru-button--lg", href: PORTAL_URL, target: "_blank", rel: "noopener noreferrer", "Buka Link Cadangan" }
                    }
                    p { class: "migration-notice-footnote", "Jika website baru tidak terbuka, salin alamat domain di atas lalu buka manual di browser Anda." }
                }
            }
        }
    }
}

#[derive(Clone, Deserialize, PartialEq)]
struct BirthdayNoticeResponse {
    success: bool,
    viewer_id: i64,
    date_key: String,
    items: Vec<BirthdayNoticeItem>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct BirthdayNoticeItem {
    id: i64,
    name: String,
    position: String,
    division: String,
    zodiac: String,
    birthday_label: String,
    age: i64,
    turning_age: i64,
}

#[component]
fn BirthdayTodayModal() -> Element {
    let notices = use_resource(|| load_json::<BirthdayNoticeResponse>("/actions/birthday_notices.php"));
    let mut dismissed = use_signal(|| false);
    let notices_state = notices.read();
    let Some(Ok(data)) = notices_state.as_ref() else {
        return rsx! {};
    };
    if !data.success || data.items.is_empty() || *dismissed.read() {
        return rsx! {};
    }
    let storage_key = format!("ems-birthday-modal:{}:{}", data.viewer_id, data.date_key);
    let already_seen = web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item(&storage_key).ok().flatten())
        .as_deref()
        == Some("1");
    if already_seen {
        return rsx! {};
    }
    let close_key = storage_key.clone();
    let close_key_backdrop = storage_key;
    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        div {
            class: "consumer-identity-overlay",
            role: "dialog",
            "aria-modal": "true",
            "aria-labelledby": "birthday-notices-title",
            onclick: move |_| {
                if let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten()) {
                    let _ = storage.set_item(&close_key_backdrop, "1");
                }
                dismissed.set(true);
            },
            section {
                class: "consumer-identity-modal inbox-modal",
                onclick: move |event| event.stop_propagation(),
                header { class: "content-header",
                    div {
                        p { class: "login-eyebrow", "EMS2 • KABAR TIM" }
                        h2 { id: "birthday-notices-title", "Ulang Tahun Hari Ini" }
                        p { class: "content-copy", "Daftar ulang tahun anggota aktif hari ini." }
                    }
                    Button {
                        button_type: "button",
                        variant: ButtonVariant::Outline,
                        size: ButtonSize::Sm,
                        aria_label: "Tutup daftar ulang tahun",
                        onclick: move |_| {
                            if let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten()) {
                                let _ = storage.set_item(&close_key, "1");
                            }
                            dismissed.set(true);
                        },
                        "Tutup"
                    }
                }
                div { class: "consumer-identity-grid",
                    for item in data.items.iter() {
                        article { key: "{item.id}", class: "consumer-identity-card",
                            h3 { "{item.name}" }
                            p { class: "content-copy", "{item.position} • {item.division}" }
                            p { class: "content-copy", "{item.birthday_label}" }
                            p { class: "content-copy",
                                if item.turning_age > 0 { "Hari ini ulang tahun ke-{item.turning_age}." }
                                else if item.age > 0 { "Usia saat ini {item.age} tahun." }
                                else { "Hari ini sedang berulang tahun." }
                                " Nuansa zodiaknya {item.zodiac}."
                            }
                        }
                    }
                }
            }
        }
    }
}

async fn load_json<T: DeserializeOwned>(path: &'static str) -> Result<T, String> {
    Request::get(path)
        .send()
        .await
        .map_err(|_| "Data belum dapat dimuat.".to_owned())?
        .json::<T>()
        .await
        .map_err(|_| "Data belum dapat dimuat.".to_owned())
}

#[derive(Clone, Deserialize, PartialEq)]
struct InboxData {
    unread: i64,
    items: Vec<InboxItem>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct InboxItem {
    item_id: i64,
    source_type: String,
    title: String,
    message: String,
    is_read: i64,
    created_at_label: String,
    delete_label: String,
    badge: String,
}

#[derive(Deserialize)]
struct InboxActionResult {
    success: bool,
    message: Option<String>,
}

async fn load_inbox() -> Result<InboxData, String> {
    let response = Request::get("/actions/get_inbox.php")
        .send()
        .await
        .map_err(|_| "Kotak masuk belum dapat dimuat.".to_owned())?;
    if !response.ok() {
        return Err("Kotak masuk belum dapat dimuat.".to_owned());
    }
    response
        .json::<InboxData>()
        .await
        .map_err(|_| "Data kotak masuk tidak valid.".to_owned())
}

async fn send_inbox_action(
    path: &'static str,
    csrf: &str,
    item: Option<&InboxItem>,
    bulk_action: Option<&str>,
) -> Result<(), String> {
    let form = web_sys::FormData::new().map_err(|_| "Permintaan inbox tidak valid.".to_owned())?;
    form.append_with_str("_token", csrf)
        .map_err(|_| "Permintaan inbox tidak valid.".to_owned())?;
    if let Some(item) = item {
        form.append_with_str("item_id", &item.item_id.to_string())
            .map_err(|_| "Permintaan inbox tidak valid.".to_owned())?;
        form.append_with_str("source_type", &item.source_type)
            .map_err(|_| "Permintaan inbox tidak valid.".to_owned())?;
    }
    if let Some(action) = bulk_action {
        form.append_with_str("bulk_action", action)
            .map_err(|_| "Permintaan inbox tidak valid.".to_owned())?;
    }
    let request = Request::post(path)
        .header("X-CSRF-TOKEN", csrf)
        .body(form)
        .map_err(|_| "Permintaan inbox tidak valid.".to_owned())?;
    let response = request
        .send()
        .await
        .map_err(|_| "Aksi inbox gagal terhubung ke server.".to_owned())?;
    if !response.ok() {
        return Err("Aksi inbox belum berhasil.".to_owned());
    }
    let result = response
        .json::<InboxActionResult>()
        .await
        .map_err(|_| "Respons aksi inbox tidak valid.".to_owned())?;
    if result.success {
        Ok(())
    } else {
        Err(result
            .message
            .unwrap_or_else(|| "Aksi inbox belum berhasil.".to_owned()))
    }
}

fn current_search() -> String {
    web_sys::window()
        .and_then(|window| window.location().search().ok())
        .unwrap_or_default()
}

fn search_value(key: &str) -> Option<String> {
    current_search().trim_start_matches('?').split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name == key).then(|| value.replace('+', " "))
    })
}

async fn load_attendance() -> Result<AttendanceData, String> {
    let query = current_search();
    let response = Request::get(&format!("/api/ui/attendance-report{query}"))
        .send()
        .await
        .map_err(|_| "Koneksi ke server laporan absensi gagal.".to_owned())?;
    if !response.ok() {
        return Err(response
            .json::<AttendanceError>()
            .await
            .map(|error| error.message)
            .unwrap_or_else(|_| "Data absensi belum dapat dimuat.".to_owned()));
    }
    response
        .json::<AttendanceData>()
        .await
        .map_err(|_| "Data absensi belum dapat dimuat.".to_owned())
}

async fn load_salary() -> Result<SalaryData, String> {
    let query = current_search();
    let response = Request::get(&format!("/api/ui/salary{query}"))
        .send()
        .await
        .map_err(|_| "Koneksi ke server rekap gaji gagal.".to_owned())?;
    if !response.ok() {
        return Err("Data gaji belum dapat dimuat.".to_owned());
    }
    response
        .json::<SalaryData>()
        .await
        .map_err(|_| "Data rekap gaji tidak valid.".to_owned())
}

#[derive(Clone, Deserialize)]
struct SalaryPaymentResult {
    success: bool,
    message: String,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SalaryGenerationResult {
    success: bool,
    message: String,
    periods_created: u64,
    periods_skipped_existing: u64,
    periods_without_sales: u64,
    salary_rows_created: u64,
}

async fn pay_salary(
    csrf: &str,
    salary_id: i64,
    method: &str,
    payee_id: Option<i64>,
    unit: &str,
) -> Result<String, String> {
    let payload = serde_json::json!({
        "salary_id": salary_id,
        "pay_method": method,
        "titip_to": payee_id,
        "unit": unit,
    });
    let request = Request::post("/api/ui/salary/payment")
        .header("X-CSRF-TOKEN", csrf)
        .json(&payload)
        .map_err(|_| "Permintaan pembayaran tidak valid.".to_owned())?;
    let response = request
        .send()
        .await
        .map_err(|_| "Koneksi pembayaran gaji gagal.".to_owned())?;
    let result = response
        .json::<SalaryPaymentResult>()
        .await
        .map_err(|_| "Respons pembayaran tidak valid.".to_owned())?;
    if !response.ok() || !result.success {
        return Err(result.message);
    }
    Ok(result.message)
}

async fn generate_salary(csrf: &str, unit: &str) -> Result<SalaryGenerationResult, String> {
    let request = Request::post("/api/ui/salary/generate")
        .header("X-CSRF-TOKEN", csrf)
        .json(&serde_json::json!({"unit": unit}))
        .map_err(|_| "Permintaan generate gaji tidak valid.".to_owned())?;
    let response = request
        .send()
        .await
        .map_err(|_| "Koneksi generate gaji gagal.".to_owned())?;
    let result = response
        .json::<SalaryGenerationResult>()
        .await
        .map_err(|_| "Respons generate gaji tidak valid.".to_owned())?;
    if !response.ok() || !result.success {
        return Err(result.message);
    }
    Ok(result)
}

async fn post_json_dynamic<T: DeserializeOwned>(
    path: &str,
    csrf_token: &str,
    body: &serde_json::Value,
) -> Result<T, String> {
    let request = Request::post(path).header("X-CSRF-TOKEN", csrf_token);
    let request = request
        .json(body)
        .map_err(|_| "Status kerja sama tidak dapat dimuat.".to_owned())?;
    request
        .send()
        .await
        .map_err(|_| "Status kerja sama tidak dapat dimuat.".to_owned())?
        .json::<T>()
        .await
        .map_err(|_| "Status kerja sama tidak dapat dimuat.".to_owned())
}

#[derive(Clone, Deserialize, PartialEq)]
struct MedicalServicePricePreview {
    success: bool,
    total: i64,
    breakdown: MedicalServicePriceBreakdown,
}

#[derive(Clone, Deserialize, PartialEq)]
struct MedicalServicePriceBreakdown {
    base_price: i64,
    medicine: MedicalServiceMedicineBreakdown,
}

#[derive(Clone, Deserialize, PartialEq)]
struct MedicalServiceMedicineBreakdown {
    count: usize,
    per_item: i64,
    #[serde(rename = "type")]
    medicine_type: String,
    subtotal: i64,
}

#[derive(Clone, Deserialize, PartialEq)]
struct MedicalServiceCreateResponse {
    success: bool,
    message: String,
    total: i64,
}

#[derive(Clone, Deserialize, PartialEq)]
struct MedicalServiceDeleteResponse {
    success: bool,
    #[serde(default)]
    deleted: u64,
    message: String,
}

#[derive(Serialize)]
struct MedicalServiceCreateInput {
    service_type: String,
    service_detail: String,
    operasi_tingkat: String,
    qty: i64,
    is_gunshot: String,
    meds: Vec<String>,
    patient_name: String,
    location: String,
    payment_type: String,
    dpjp_name: String,
    team_names: Vec<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordListResponse {
    success: bool,
    items: Vec<MedicalRecordListItem>,
    total: i64,
    page: i64,
    per_page: i64,
    migration_missing: bool,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordDetailResponse {
    success: bool,
    record: MedicalRecordDetailData,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordDetailData {
    id: i64,
    doctor_id: Option<i64>,
    assistant_ids: Vec<i64>,
    assistant_members: Vec<SearchableMedic>,
    record_code: String,
    patient_name: String,
    patient_citizen_id: Option<String>,
    patient_occupation: Option<String>,
    patient_dob: Option<String>,
    patient_phone: Option<String>,
    patient_gender: Option<String>,
    patient_blood_type: Option<String>,
    patient_address: Option<String>,
    patient_status: Option<String>,
    medical_result_text: String,
    jenis_operasi: Option<String>,
    operasi_type: String,
    doctor_name: Option<String>,
    assistant_names: Option<String>,
    created_by_name: Option<String>,
    created_at: String,
    source_provider: Option<String>,
    visibility_scope: String,
    can_edit: bool,
    can_delete: bool,
    attachments: Vec<MedicalRecordAttachmentData>,
    history: Vec<MedicalRecordHistoryData>,
    remote: Option<RemoteMedicalRecordDetailData>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct RemoteMedicalRecordDetailData {
    record_number: Option<String>,
    location: Option<String>,
    dpjp: MedicalRecordPersonData,
    assistants: Vec<MedicalRecordPersonData>,
    created_by: Option<String>,
    updated_at: Option<String>,
    sections: Vec<MedicalRecordDetailSectionData>,
    photos: Vec<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordPersonData {
    name: String,
    identifier: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordDetailSectionData {
    title: String,
    fields: Vec<MedicalRecordDetailFieldData>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordDetailFieldData {
    label: String,
    value: String,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordAttachmentData {
    label: String,
    path: String,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordHistoryData {
    action: String,
    actor_name_snapshot: Option<String>,
    notes: Option<String>,
    created_at: String,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordListItem {
    id: i64,
    record_code: Option<String>,
    patient_name: String,
    patient_occupation: Option<String>,
    patient_dob: Option<String>,
    patient_gender: Option<String>,
    jenis_operasi: Option<String>,
    operasi_type: Option<String>,
    doctor_name: Option<String>,
    assistant_name: Option<String>,
    created_at: String,
    source_provider: Option<String>,
    can_edit: bool,
    can_delete: bool,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct MedicalServiceSummaryResponse {
    range: String,
    from: String,
    to: String,
    recap: MedicalServiceRecap,
    sales: Vec<MedicalServiceSale>,
    page: u32,
    per_page: u32,
    page_count: u32,
    total_count: i64,
}

#[derive(Clone, Deserialize, PartialEq)]
struct MedicalServiceRecap {
    bandage: i64,
    p3k: i64,
    gauze: i64,
    iodine: i64,
    syringe: i64,
    billing: i64,
    cash: i64,
    total: i64,
    record_count: i64,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct MedicalServiceSale {
    id: i64,
    created_at: String,
    service_type: String,
    service_detail: String,
    patient_name: Option<String>,
    payment_type: Option<String>,
    total: i64,
}

const MEDICAL_SERVICE_MEDICINE_AREAS: [&str; 8] = [
    "Head",
    "Body",
    "Left Arm",
    "Right Arm",
    "Left Leg",
    "Right Leg",
    "Left Foot",
    "Right Foot",
];

async fn calculate_medical_service_price(
    csrf_token: &str,
    service_type: &str,
    service_detail: &str,
    operation_level: &str,
    quantity: i64,
    gunshot: bool,
    medicine_areas: &[String],
) -> Result<MedicalServicePricePreview, String> {
    let body = serde_json::json!({
        "service_type": service_type,
        "service_detail": service_detail,
        "operasi_tingkat": operation_level,
        "qty": quantity,
        "is_gunshot": if gunshot { "1" } else { "0" },
        "meds": medicine_areas,
    });
    let request = Request::post("/api/medical-services/price-preview")
        .header("X-CSRF-TOKEN", csrf_token)
        .json(&body)
        .map_err(|_| "Permintaan kalkulasi harga tidak valid.".to_owned())?;
    let response = request
        .send()
        .await
        .map_err(|_| "Koneksi kalkulasi harga gagal.".to_owned())?;
    if !response.ok() {
        return Err("Harga layanan belum dapat dihitung. Periksa pilihan lalu coba lagi.".to_owned());
    }
    response
        .json::<MedicalServicePricePreview>()
        .await
        .map_err(|_| "Respons harga layanan tidak valid.".to_owned())
}

async fn store_medical_service(
    csrf_token: &str,
    input: &MedicalServiceCreateInput,
) -> Result<MedicalServiceCreateResponse, String> {
    let request = Request::post("/api/medical-services")
        .header("X-CSRF-TOKEN", csrf_token)
        .json(input)
        .map_err(|_| "Data layanan tidak valid.".to_owned())?;
    let response = request
        .send()
        .await
        .map_err(|_| "Koneksi penyimpanan layanan gagal.".to_owned())?;
    if !response.ok() {
        return Err("Layanan gagal disimpan. Periksa kembali isian lalu coba lagi.".to_owned());
    }
    let result = response
        .json::<MedicalServiceCreateResponse>()
        .await
        .map_err(|_| "Respons penyimpanan layanan tidak valid.".to_owned())?;
    if !result.success {
        return Err("Layanan gagal disimpan. Periksa kembali isian lalu coba lagi.".to_owned());
    }
    Ok(result)
}

async fn delete_medical_services(csrf_token: &str, ids: &[i64]) -> Result<MedicalServiceDeleteResponse, String> {
    let request = Request::post("/api/medical-services/delete")
        .header("X-CSRF-TOKEN", csrf_token)
        .json(&serde_json::json!({"ids": ids}))
        .map_err(|_| "Pilihan transaksi tidak valid.".to_owned())?;
    let response = request
        .send()
        .await
        .map_err(|_| "Koneksi penghapusan transaksi gagal.".to_owned())?;
    let result = response
        .json::<MedicalServiceDeleteResponse>()
        .await
        .map_err(|_| "Respons penghapusan transaksi tidak valid.".to_owned())?;
    if !response.ok() || !result.success {
        return Err(result.message);
    }
    Ok(result)
}

async fn load_medical_service_summary(path: &str) -> Result<MedicalServiceSummaryResponse, String> {
    let response = Request::get(path)
        .send()
        .await
        .map_err(|_| "Rekap layanan tidak dapat dimuat.".to_owned())?;
    if !response.ok() {
        return Err("Rekap layanan tidak dapat dimuat.".to_owned());
    }
    response
        .json::<MedicalServiceSummaryResponse>()
        .await
        .map_err(|_| "Respons rekap layanan tidak valid.".to_owned())
}

async fn load_pharmacy_sales() -> Result<PharmacySalesData, String> {
    let query = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .unwrap_or_default();
    let path = format!("/api/ui/pharmacy-sales{query}");
    Request::get(&path)
        .send()
        .await
        .map_err(|_| "Riwayat transaksi belum dapat dimuat.".to_owned())?
        .json::<PharmacySalesData>()
        .await
        .map_err(|_| "Riwayat transaksi belum dapat dimuat.".to_owned())
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct ConsumerSalesData {
    sales: Vec<ConsumerSale>,
    query: String,
    start_date: Option<String>,
    end_date: Option<String>,
    searched: bool,
    import_allowed: bool,
}

#[derive(Clone, Deserialize, PartialEq)]
struct ConsumerImportResult {
    success: bool,
    imported: usize,
    skipped: usize,
    row_errors: Vec<String>,
    message: String,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct ConsumerSale {
    created_at: String,
    consumer_name: Option<String>,
    medic_name: Option<String>,
    medic_jabatan: Option<String>,
    qty_bandage: i64,
    qty_ifaks: i64,
    qty_painkiller: i64,
    total_item: i64,
    price: i64,
    identity_id: Option<i64>,
    citizen_id: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct ConsumerIdentityData {
    master: ConsumerIdentityRecord,
    versions: Vec<ConsumerIdentityVersion>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct ConsumerIdentityRecord {
    first_name: String,
    last_name: String,
    citizen_id: String,
    dob: Option<String>,
    sex: Option<String>,
    nationality: Option<String>,
    image_path: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct ConsumerIdentityVersion {
    first_name: String,
    last_name: String,
    citizen_id: String,
    change_reason: Option<String>,
    created_at: String,
    image_path: Option<String>,
}

async fn load_consumer_sales() -> Result<ConsumerSalesData, String> {
    let query = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .unwrap_or_default();
    Request::get(&format!("/api/ui/consumer-sales{query}"))
        .send()
        .await
        .map_err(|_| "Riwayat konsumen belum dapat dimuat.".to_owned())?
        .json::<ConsumerSalesData>()
        .await
        .map_err(|_| "Riwayat konsumen belum dapat dimuat.".to_owned())
}

fn consumer_identifier(stored: Option<&str>, citizen_id: Option<&str>) -> String {
    citizen_id
        .map(normalize_citizen_id)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            stored
                .filter(|value| looks_like_citizen_id(value))
                .map(normalize_citizen_id)
        })
        .unwrap_or_default()
}

fn consumer_legacy_name(stored: Option<&str>, citizen_id: Option<&str>) -> String {
    let stored = stored
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if stored.is_empty() {
        return "-".to_owned();
    }
    let normalized_stored = normalize_citizen_id(&stored);
    let normalized_citizen_id = normalize_citizen_id(citizen_id.unwrap_or_default());
    if (!normalized_citizen_id.is_empty() && normalized_stored == normalized_citizen_id)
        || looks_like_citizen_id(&stored)
    {
        "-".to_owned()
    } else {
        stored
    }
}

fn dash_if_empty(value: Option<&str>) -> &str {
    value.filter(|value| !value.trim().is_empty()).unwrap_or("-")
}

fn import_button_label(busy: bool) -> &'static str {
    if busy { "Memproses…" } else { "Import data" }
}

fn normalize_citizen_id(value: &str) -> String {
    value
        .trim()
        .to_ascii_uppercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

fn looks_like_citizen_id(value: &str) -> bool {
    let normalized = normalize_citizen_id(value);
    (6..=20).contains(&normalized.len()) && normalized.chars().any(|character| character.is_ascii_alphabetic())
}

#[component]
fn ConsumerSalesPage() -> Element {
    let sales = use_resource(load_consumer_sales);
    let mut identity = use_signal(|| None::<Result<ConsumerIdentityData, String>>);
    let mut identity_open = use_signal(|| false);
    let mut identity_loading = use_signal(|| false);
    let mut import_open = use_signal(|| false);
    let mut import_busy = use_signal(|| false);
    let mut import_result = use_signal(|| None::<Result<ConsumerImportResult, String>>);
    let mut import_medic_query = use_signal(String::new);
    let mut import_medics = use_signal(|| None::<Result<Vec<SearchableMedic>, String>>);
    let mut selected_import_medic = use_signal(|| None::<SearchableMedic>);
    let transaction_form = use_resource(|| load_json::<PharmacySalesFormData>("/api/ui/pharmacy-sales-form"));
    let csrf_token = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let import_search_rows = import_medics
        .read()
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let import_search_failed = matches!(import_medics.read().as_ref(), Some(Err(_)));

    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            section { class: "content-card pharmacy-page",
                header { class: "content-header",
                    div {
                        p { class: "login-eyebrow", "OPERASIONAL • FARMASI" }
                        h1 { "Data Konsumen" }
                        p { class: "content-copy", "Cari transaksi konsumen di unit aktif. Data lama yang masih tersimpan sebagai nama tetap ditampilkan apa adanya." }
                    }
                    a { class: "nav-link", href: "/dashboard", "Kembali ke dashboard" }
                }
                if let Some(Ok(data)) = sales.read().as_ref() {
                    if data.import_allowed {
                        Button { button_type: "button", variant: ButtonVariant::Outline, onclick: move |_| {
                            import_open.set(true);
                            import_result.set(None);
                        }, "Import / Download Excel" }
                    }
                }
                if let Some(Ok(data)) = transaction_form.read().as_ref() {
                    if data.manual_entry_allowed {
                        section { class: "pharmacy-sales-entry",
                            div { class: "content-header",
                                h2 { "Input Farmasi Manual" }
                                p { class: "content-copy", "Input historis hanya tersedia untuk Executive dan General Affair." }
                            }
                            ManualPharmacySalesEntry {
                                packages: data.packages.clone(),
                                csrf_token: csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default(),
                                tx_token: data.manual_tx_token.clone().unwrap_or_default(),
                            }
                        }
                    }
                }
                if let Some(Err(_)) = transaction_form.read().as_ref() {
                    p { class: "notice notice--error", role: "alert", "Form input manual belum dapat dimuat." }
                }
                section { class: "pharmacy-sales",
                    div { class: "content-header",
                        h2 { "Daftar Transaksi Konsumen" }
                    }
                    form { class: "pharmacy-sales-filter consumer-sales-filter", method: "get", action: "/consumers",
                        label { class: "field", "Cari Citizen ID, nama medis, atau data nama lama"
                            input { name: "q", r#type: "search", value: sales.read().as_ref().and_then(|result| result.as_ref().ok()).map(|data| data.query.clone()).unwrap_or_default(), placeholder: "Contoh: CITIZEN ID atau nama medis" }
                        }
                        label { class: "field", "Dari tanggal"
                            input { name: "start_date", r#type: "date", value: sales.read().as_ref().and_then(|result| result.as_ref().ok()).and_then(|data| data.start_date.clone()).unwrap_or_default() }
                        }
                        label { class: "field", "Sampai tanggal"
                            input { name: "end_date", r#type: "date", value: sales.read().as_ref().and_then(|result| result.as_ref().ok()).and_then(|data| data.end_date.clone()).unwrap_or_default() }
                        }
                        Button { button_type: "submit", "Cari" }
                        a { class: "nav-link", href: "/consumers", "Bersihkan" }
                    }
                    if sales.read().is_none() {
                        p { "Memuat transaksi…" }
                    }
                    if let Some(Err(_)) = sales.read().as_ref() {
                        p { class: "notice notice--error", role: "alert", "Riwayat transaksi belum dapat dimuat." }
                    }
                    if let Some(Ok(data)) = sales.read().as_ref() {
                        if !data.searched {
                            p { class: "notice", "Masukkan kata kunci atau rentang tanggal untuk mencari transaksi (maksimal 200 hasil)." }
                        } else if data.sales.is_empty() {
                            p { class: "notice", "Tidak ada transaksi yang cocok dengan filter." }
                        } else {
                            div { class: "pharmacy-sales-table-wrap",
                                table { class: "pharmacy-sales-table consumer-sales-table",
                                    thead { tr {
                                        th { "#" }
                                        th { "Tanggal" }
                                        th { "Citizen ID Konsumen" }
                                        th { "Data Nama Lama" }
                                        th { "Nama Medis" }
                                        th { "Jabatan" }
                                        th { "Bandage" }
                                        th { "IFAK" }
                                        th { "Obat" }
                                        th { "Total Item" }
                                        th { "Total Harga" }
                                    } }
                                    tbody {
                                        for (index, sale) in data.sales.iter().enumerate() {
                                            tr {
                                                td { "{index + 1}" }
                                                td { "{sale.created_at}" }
                                                td {
                                                    if let (Some(identity_id), identifier) = (sale.identity_id, consumer_identifier(sale.consumer_name.as_deref(), sale.citizen_id.as_deref())) {
                                                        if identifier.is_empty() {
                                                            "-"
                                                        } else {
                                                            button { class: "consumer-identity-link", r#type: "button", onclick: move |_| {
                                                                identity_open.set(true);
                                                                identity_loading.set(true);
                                                                identity.set(None);
                                                                spawn(async move {
                                                                    let result = match Request::get(&format!("/api/ui/consumer-identity?id={identity_id}"))
                                                                        .send().await {
                                                                        Ok(response) => response.json::<ConsumerIdentityData>().await.map_err(|_| "Data identitas belum dapat dimuat.".to_owned()),
                                                                        Err(_) => Err("Data identitas belum dapat dimuat.".to_owned()),
                                                                    };
                                                                    identity.set(Some(result));
                                                                    identity_loading.set(false);
                                                                });
                                                            }, "{identifier}" }
                                                        }
                                                    } else {
                                                        "{consumer_identifier(sale.consumer_name.as_deref(), sale.citizen_id.as_deref())}"
                                                    }
                                                }
                                                td { "{consumer_legacy_name(sale.consumer_name.as_deref(), sale.citizen_id.as_deref())}" }
                                                td { "{dash_if_empty(sale.medic_name.as_deref())}" }
                                                td { "{dash_if_empty(sale.medic_jabatan.as_deref())}" }
                                                td { "{sale.qty_bandage}" }
                                                td { "{sale.qty_ifaks}" }
                                                td { "{sale.qty_painkiller}" }
                                                td { "{sale.total_item}" }
                                                td { "{rupiah(sale.price)}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if identity_open() {
                    div { class: "consumer-identity-overlay", role: "presentation", onclick: move |_| identity_open.set(false),
                        section { class: "consumer-identity-modal", role: "dialog", "aria-modal": "true", "aria-label": "Data konsumen", onclick: move |event| event.stop_propagation(),
                            header { class: "content-header",
                                h2 { "Data Konsumen" }
                                button { class: "nav-link", r#type: "button", onclick: move |_| identity_open.set(false), "Tutup" }
                            }
                            if identity_loading() { p { "Memuat data identitas…" } }
                            if let Some(Err(_)) = identity.read().as_ref() { p { class: "notice notice--error", role: "alert", "Data identitas belum dapat dimuat." } }
                            if let Some(Ok(data)) = identity.read().as_ref() {
                                div { class: "consumer-identity-grid",
                                    ConsumerIdentityCard { record: data.master.clone(), history: false }
                                    for version in data.versions.iter() {
                                        ConsumerIdentityVersionCard { record: version.clone() }
                                    }
                                }
                            }
                        }
                    }
                }
                if import_open() {
                    div { class: "consumer-identity-overlay", role: "presentation", onclick: move |_| import_open.set(false),
                        section { class: "consumer-identity-modal consumer-import-modal", role: "dialog", "aria-modal": "true", "aria-label": "Import data konsumen", onclick: move |event| event.stop_propagation(),
                            header { class: "content-header",
                                div { h2 { "Import / Download Excel" } p { class: "content-copy", "Gunakan empat kolom sesuai template. Setiap baris berisi satu transaksi untuk satu paket." } }
                                button { class: "nav-link", r#type: "button", onclick: move |_| import_open.set(false), "Tutup" }
                            }
                            a { class: "nav-link", href: "/actions/download_import_sales_template.php", "Download template XLSX" }
                            form { id: "consumer-import-form", method: "post", enctype: "multipart/form-data", onsubmit: move |event| {
                                event.prevent_default();
                                let csrf = csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default();
                                let selected = selected_import_medic.read().clone();
                                if selected.is_none() || csrf.is_empty() { return; }
                                import_busy.set(true);
                                import_result.set(None);
                                spawn(async move {
                                    use wasm_bindgen::JsCast;
                                    let result = async {
                                        let form = web_sys::window()
                                            .and_then(|window| window.document())
                                            .and_then(|document| document.get_element_by_id("consumer-import-form"))
                                            .ok_or_else(|| "Form import tidak tersedia.".to_owned())?
                                            .dyn_into::<web_sys::HtmlFormElement>()
                                            .map_err(|_| "Form import tidak valid.".to_owned())?;
                                        let form_data = web_sys::FormData::new_with_form(&form)
                                            .map_err(|_| "Data file tidak dapat dibaca.".to_owned())?;
                                        let request = Request::post("/actions/import_sales_excel.php")
                                            .header("X-CSRF-TOKEN", &csrf)
                                            .body(form_data)
                                            .map_err(|_| "Permintaan import tidak valid.".to_owned())?;
                                        request.send().await
                                            .map_err(|_| "Import gagal terhubung ke server.".to_owned())?
                                            .json::<ConsumerImportResult>().await
                                            .map_err(|_| "Server mengembalikan hasil import yang tidak valid.".to_owned())
                                    }.await;
                                    import_result.set(Some(result));
                                    import_busy.set(false);
                                });
                            },
                                label { class: "field", "Nama medis yang menginput"
                                    input { r#type: "search", value: "{import_medic_query}", placeholder: "Ketik minimal dua karakter", autocomplete: "off", oninput: move |event| {
                                        import_medic_query.set(event.value());
                                        import_medics.set(None);
                                        selected_import_medic.set(None);
                                    } }
                                }
                                Button { button_type: "button", variant: ButtonVariant::Outline, disabled: import_medic_query.read().trim().chars().count() < 2, onclick: move |_| {
                                    let query = import_medic_query.read().trim().to_owned();
                                    spawn(async move {
                                        let path = format!("/actions/search_medic.php?q={}", encode_query_component(&query));
                                        let result = async {
                                            let response = Request::get(&path).send().await.map_err(|_| "Pencarian medis tidak tersedia.".to_owned())?;
                                            if !response.ok() { return Err("Pencarian medis tidak tersedia.".to_owned()); }
                                            let payload = response.json::<MedicSearchResponse>().await.map_err(|_| "Respons pencarian medis tidak valid.".to_owned())?;
                                            Ok(payload.medics)
                                        }.await;
                                        if import_medic_query.read().trim() == query { import_medics.set(Some(result)); }
                                    });
                                }, "Cari medis" }
                                if !import_search_rows.is_empty() {
                                    div { class: "pharmacy-manual-medic-results", role: "listbox", aria_label: "Hasil pencarian medis import",
                                        for medic in import_search_rows.clone() {
                                            button { class: "pharmacy-manual-medic-option", r#type: "button", key: "import-{medic.id}", onclick: move |_| {
                                                selected_import_medic.set(Some(medic.clone()));
                                                import_medic_query.set(medic.full_name.clone().unwrap_or_default());
                                                import_medics.set(None);
                                            },
                                                strong { "{medic.full_name.as_deref().unwrap_or_default()}" }
                                                span { "{medic.position.as_deref().unwrap_or_default()}" }
                                            }
                                        }
                                    }
                                }
                                if import_search_failed { p { class: "notice notice--error", role: "alert", "Pencarian medis gagal." } }
                                if let Some(medic) = selected_import_medic.read().as_ref() {
                                    input { name: "medic_name", r#type: "hidden", value: "{medic.full_name.as_deref().unwrap_or_default()}" }
                                    input { name: "medic_position", r#type: "hidden", value: "{medic.position.as_deref().unwrap_or_default()}" }
                                    p { class: "content-copy", role: "status", "Medis dipilih: {medic.full_name.as_deref().unwrap_or_default()}" }
                                }
                                label { class: "field", "File Excel (.xlsx / .xls)"
                                    input { name: "excel_file", r#type: "file", accept: ".xlsx,.xls", required: true }
                                }
                                if let Some(Err(_)) = import_result.read().as_ref() { p { class: "notice notice--error", role: "alert", "Import gagal diproses. Periksa format file dan coba lagi." } }
                                if let Some(Ok(result)) = import_result.read().as_ref() {
                                    p { class: if result.success { "notice notice--success" } else { "notice notice--error" }, role: "status", "{result.message}" }
                                    if !result.row_errors.is_empty() {
                                        ul { class: "consumer-import-errors",
                                            for row_error in result.row_errors.iter() { li { "{row_error}" } }
                                        }
                                    }
                                    if result.imported > 0 {
                                        Button { button_type: "button", onclick: move |_| {
                                            let _ = web_sys::window().and_then(|window| window.location().reload().ok());
                                        }, "Muat ulang daftar transaksi" }
                                    }
                                }
                                Button { button_type: "submit", variant: ButtonVariant::Default, disabled: import_busy() || selected_import_medic.read().is_none(), "{import_button_label(import_busy())}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn ConsumerIdentityCard(record: ConsumerIdentityRecord, history: bool) -> Element {
    rsx! {
        article { class: "consumer-identity-card",
            h3 { if history { "Riwayat Perubahan" } else { "Data Aktif" } }
            if let Some(image) = record.image_path.as_deref() {
                img { class: "consumer-identity-photo", src: "{image}", alt: "Dokumen identitas konsumen" }
            } else {
                p { class: "notice", "Tidak ada foto identitas." }
            }
            p { strong { "Nama: " } "{record.first_name} {record.last_name}" }
            p { strong { "NIK: " } "{record.citizen_id}" }
            p { strong { "Lahir: " } "{dash_if_empty(record.dob.as_deref())}" }
            p { strong { "Kelamin: " } "{dash_if_empty(record.sex.as_deref())}" }
            p { strong { "Negara: " } "{dash_if_empty(record.nationality.as_deref())}" }
        }
    }
}

#[component]
fn ConsumerIdentityVersionCard(record: ConsumerIdentityVersion) -> Element {
    rsx! {
        article { class: "consumer-identity-card",
            h3 { "Riwayat • {record.created_at}" }
            if let Some(image) = record.image_path.as_deref() {
                img { class: "consumer-identity-photo", src: "{image}", alt: "Dokumen identitas historis" }
            } else {
                p { class: "notice", "Tidak ada foto identitas." }
            }
            p { strong { "Nama: " } "{record.first_name} {record.last_name}" }
            p { strong { "NIK: " } "{record.citizen_id}" }
            p { strong { "Alasan: " } "{dash_if_empty(record.change_reason.as_deref())}" }
        }
    }
}

#[component]
fn LoginPage() -> Element {
    let confirm_login = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .is_some_and(|query| query.split(['?', '&']).any(|part| part == "confirm=1"));
    let unit = selected_unit();
    let mut pin = use_signal(String::new);
    let error = page_message("ems2-error");
    let success = page_message("ems2-success");
    let csrf_token = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|error| error.to_string())?
            .text()
            .await
            .map_err(|error| error.to_string())
    });

    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "login-page",
            section { class: "login-card",
                p { class: "login-eyebrow", "EMS2 • ROXWOOD HOSPITAL" }
                h1 { class: "login-title", "Masuk ke EMS2" }
                p { class: "login-copy", "Gunakan nama lengkap dan PIN angka akun Anda untuk melanjutkan." }
                if let Some(message) = &error {
                    p { class: "notice notice--error", role: "alert", "{message}" }
                }
                if let Some(message) = &success {
                    p { class: "notice notice--success", role: "status", "{message}" }
                }
                if confirm_login {
                    div { class: "notice notice--warning", role: "dialog", "aria-modal": "true",
                        h2 { "Perangkat lain terdeteksi" }
                        p { "Akun ini masih aktif di perangkat lain. Jika dilanjutkan, sesi di perangkat sebelumnya akan keluar." }
                        div { class: "confirm-actions",
                            a { class: "nav-link", href: "/login?unit={unit}", "Batal" }
                            form { method: "post", action: "/login/process",
                                input { name: "_token", r#type: "hidden", value: "{csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default()}" }
                                input { name: "force_login", r#type: "hidden", value: "1" }
                                input { name: "login_unit", r#type: "hidden", value: unit }
                                Button { button_type: "submit", variant: ButtonVariant::Warning, "Lanjutkan di perangkat ini" }
                            }
                        }
                    }
                }
                form { class: "login-form", method: "post", action: "/login/process",
                    input { name: "_token", r#type: "hidden", value: "{csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default()}" }
                    label { class: "field",
                        "Nama lengkap"
                        input { name: "full_name", autocomplete: "username", required: true, maxlength: "100" }
                    }
                    label { class: "field",
                        "PIN"
                        input {
                            name: "pin",
                            r#type: "password",
                            placeholder: "PIN angka",
                            inputmode: "numeric",
                            pattern: FOUR_DIGIT_PIN_PATTERN,
                            minlength: "4",
                            autocapitalize: "off",
                            autocorrect: "off",
                            // This is a numeric PIN, not a saved account password. Avoid
                            // browser password-manager autofill replacing it with text.
                            autocomplete: "off",
                            required: true,
                            maxlength: "4",
                            value: "{pin.read()}",
                            oninput: move |event| {
                                pin.set(four_digit_pin(&event.value()));
                            }
                        }
                    }
                    input { name: "login_unit", r#type: "hidden", value: selected_unit() }
                    Button { button_type: "submit", variant: ButtonVariant::Default, size: ButtonSize::Lg, full_width: true, "Masuk" }
                }
                p { class: "register-prompt", "Belum punya akun? "
                    a { href: "/register?unit={unit}", "Daftar pegawai" }
                }
            }
        }
    }
}

#[component]
fn RegistrationPage() -> Element {
    let unit = selected_unit();
    let required_suffix = if unit == "roxwood" { " (wajib)" } else { "" };
    let mut selected_docs = use_signal(|| [false; 10]);
    let mut pin = use_signal(String::new);
    let error = page_message("ems2-error");
    let csrf_token = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });

    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            section { class: "content-card registration-card",
                p { class: "login-eyebrow", "ROXWOOD HOSPITAL" }
                h1 { "Daftar pegawai" }
                p { class: "content-copy", "Akun baru perlu diverifikasi dan diaktifkan manager sebelum dapat digunakan." }
                if let Some(message) = &error {
                    p { class: "notice notice--error", role: "alert", "{message}" }
                }
                form { class: "registration-form", method: "post", action: "/register/process", enctype: "multipart/form-data",
                    input { name: "_token", r#type: "hidden", value: "{csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default()}" }
                    input { name: "unit_code", r#type: "hidden", value: unit }
                    label { class: "field", "Nama lengkap"
                        input { name: "full_name", required: true, maxlength: "100", autocomplete: "name" }
                    }
                    div { class: "form-row",
                        label { class: "field", "PIN 4 digit"
                            input {
                                name: "pin",
                                r#type: "password",
                                required: true,
                                maxlength: "4",
                                inputmode: "numeric",
                                pattern: FOUR_DIGIT_PIN_PATTERN,
                                minlength: "4",
                                autocapitalize: "off",
                                autocorrect: "off",
                                autocomplete: "off",
                                value: "{pin.read()}",
                                oninput: move |event| {
                                    pin.set(four_digit_pin(&event.value()));
                                }
                            }
                        }
                        label { class: "field", "Batch 1–26"
                            input { name: "batch", r#type: "number", required: true, min: "1", max: "26" }
                        }
                    }
                    div { class: "form-row",
                        label { class: "field", "Citizen ID"
                            input { name: "citizen_id", required: true, maxlength: "30", autocomplete: "off" }
                        }
                        label { class: "field", "Nomor HP"
                            input { name: "no_hp_ic", required: true, maxlength: "20", inputmode: "tel", autocomplete: "tel" }
                        }
                    }
                    label { class: "field", "Jenis kelamin"
                        select { name: "jenis_kelamin", required: true,
                            option { value: "", "Pilih" }
                            option { value: "Laki-laki", "Laki-laki" }
                            option { value: "Perempuan", "Perempuan" }
                        }
                    }
                    p { class: "upload-note", "Dokumen JPG atau PNG, maksimal 1 MB per file." }
                    label { class: "upload-field", "KTP{required_suffix}"
                        input { name: "file_ktp", r#type: "file", accept: "image/jpeg,image/png", required: unit == "roxwood" }
                    }
                    label { class: "upload-field", "SKB{required_suffix}"
                        input { name: "file_skb", r#type: "file", accept: "image/jpeg,image/png", required: unit == "roxwood" }
                    }
                    label { class: "upload-field", "SIM (opsional)"
                        input { name: "file_sim", r#type: "file", accept: "image/jpeg,image/png" }
                    }
                    label { class: "upload-field", "KTA (opsional)"
                        input { name: "file_kta", r#type: "file", accept: "image/jpeg,image/png" }
                    }
                    label { class: "upload-field", "Sertifikat Heli (opsional)"
                        input { name: "sertifikat_heli", r#type: "file", accept: "image/jpeg,image/png" }
                    }
                    label { class: "upload-field", "Sertifikat Operasi (opsional)"
                        input { name: "sertifikat_operasi", r#type: "file", accept: "image/jpeg,image/png" }
                    }
                    section { class: "other-documents",
                        h2 { "Dokumen lainnya (opsional)" }
                        for index in 0..10 {
                            div { class: "other-document", key: "other-document-{index}",
                                label { class: "upload-field", "File {index + 1}"
                                    input {
                                        name: "academy_doc_file",
                                        r#type: "file",
                                        accept: "image/jpeg,image/png",
                                        onchange: move |event| {
                                            let has_file = !event.files().is_empty();
                                            selected_docs.with_mut(|documents| documents[index] = has_file);
                                        }
                                    }
                                }
                                if selected_docs.read()[index] {
                                    label { class: "field", "Nama dokumen {index + 1}"
                                        input { name: "academy_doc_name", maxlength: "100", required: true }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "registration-actions",
                        a { class: "nav-link", href: "/login?unit={unit}", "Kembali ke login" }
                        Button { button_type: "submit", disabled: !csrf_token.read().as_ref().is_some_and(|token| token.is_ok()), size: ButtonSize::Lg, "Daftar" }
                    }
                }
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DashboardData {
    user: DashboardUser,
    can_view_medical_center_monitor: bool,
    can_view_pharmacy_recap: bool,
    can_view_salary: bool,
    can_view_attendance_report: bool,
    can_view_ai_queue_monitor: bool,
    can_manage_forensic_access: bool,
    can_view_private_patients: bool,
    can_view_forensic_visum: bool,
    can_view_forensic_archive: bool,
    cuti_info: Option<CutiInfo>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DashboardUser {
    name: String,
    role: String,
    unit: String,
    division: String,
    position: String,
    can_view_all_units: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CutiInfo {
    message: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AiQueueWaitStatus {
    status: String,
    feature_label: String,
    position: Option<i64>,
    waited_seconds: i64,
    estimated_wait_seconds: i64,
    job_running_seconds: i64,
    worker_delayed: bool,
    queue_ahead: Vec<AiQueueWaitEntry>,
    active: Vec<AiQueueWaitEntry>,
    result: Option<serde_json::Value>,
    error: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AiQueueWaitEntry {
    feature_label: String,
    requester_name: String,
    waited_seconds: Option<i64>,
    running_seconds: Option<i64>,
}

#[derive(Deserialize)]
struct AiQueueWorkerResponse {
    ok: bool,
    status: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AiQueueMonitorData {
    available: bool,
    counts: Option<AiQueueMonitorCounts>,
    #[serde(default)]
    active: Vec<AiQueueMonitorJob>,
    #[serde(default)]
    queued: Vec<AiQueueMonitorJob>,
    max_concurrent: Option<i64>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AiQueueMonitorCounts {
    queued: i64,
    running: i64,
    completed: i64,
    failed: i64,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AiQueueMonitorJob {
    requester_name: String,
    feature_label: String,
    task_detail: String,
    started_at: Option<String>,
    queued_at: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AiUsageHistory {
    available: bool,
    request_count: i64,
    total_tokens: i64,
    latest: Option<AiUsageLog>,
    logs: Vec<AiUsageLog>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AiUsageLog {
    id: i64,
    feature_key: String,
    purpose_label: String,
    provider: String,
    model_name: String,
    prompt_tokens: Option<i64>,
    response_tokens: Option<i64>,
    total_tokens: Option<i64>,
    prompt_tokens_estimated: bool,
    response_tokens_estimated: bool,
    total_tokens_estimated: bool,
    success: bool,
    created_by: Option<i64>,
    user_name: String,
    created_at: String,
}

async fn load_ai_queue_wait_status(job_id: i64) -> Result<AiQueueWaitStatus, String> {
    let path = format!("/ajax/ai_queue_status.php?job_id={job_id}");
    let response = Request::get(&path)
        .send()
        .await
        .map_err(|_| "Koneksi status antrean terputus.".to_owned())?;
    let status = response.status();
    if !response.ok() {
        let body = response.text().await.unwrap_or_default();
        let message = serde_json::from_str::<serde_json::Value>(&body).ok().and_then(|value| {
            value
                .get("error")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        });
        return Err(message.unwrap_or_else(|| match status {
            401 => "Sesi berakhir. Masuk kembali untuk melihat status pekerjaan.".to_owned(),
            404 => "Pekerjaan tidak ditemukan.".to_owned(),
            _ => "Status antrean belum dapat dibaca.".to_owned(),
        }));
    }
    response
        .json::<AiQueueWaitStatus>()
        .await
        .map_err(|_| "Respons status antrean tidak valid.".to_owned())
}

async fn load_ai_queue_worker_token() -> Result<String, String> {
    let response = Request::get("/auth/csrf-token")
        .send()
        .await
        .map_err(|_| "Token keamanan antrean belum dapat dimuat.".to_owned())?;
    if !response.ok() {
        return Err("Token keamanan antrean belum dapat dimuat.".to_owned());
    }
    response
        .text()
        .await
        .map(|token| token.trim().to_owned())
        .map_err(|_| "Token keamanan antrean belum dapat dimuat.".to_owned())
}

async fn trigger_ai_queue_worker(token: &str) -> Result<(), String> {
    let response = Request::post("/ajax/ai_queue_work.php")
        .header("X-CSRF-TOKEN", token)
        .send()
        .await
        .map_err(|_| "Worker antrean belum dapat dijangkau.".to_owned())?;
    if !response.ok() {
        return Err("Worker antrean belum dapat memproses pekerjaan.".to_owned());
    }
    let response = response
        .json::<AiQueueWorkerResponse>()
        .await
        .map_err(|_| "Respons worker antrean tidak valid.".to_owned())?;
    if response.ok && matches!(response.status.as_deref(), Some("processed" | "idle")) {
        Ok(())
    } else {
        Err("Worker antrean belum dapat memproses pekerjaan.".to_owned())
    }
}

async fn load_ai_usage_queue_monitor() -> Result<AiQueueMonitorData, String> {
    let response = Request::get("/ajax/ai_usage_queue_status.php")
        .send()
        .await
        .map_err(|_| "Koneksi monitor antrean AI terputus.".to_owned())?;
    if !response.ok() {
        return Err(match response.status() {
            401 => "Sesi login telah berakhir.".to_owned(),
            403 => "Akses monitoring AI ditolak.".to_owned(),
            _ => "Monitor antrean AI belum dapat dimuat.".to_owned(),
        });
    }
    response
        .json::<AiQueueMonitorData>()
        .await
        .map_err(|_| "Respons monitor antrean AI tidak valid.".to_owned())
}

async fn load_ai_usage_history() -> Result<AiUsageHistory, String> {
    let response = Request::get("/ajax/ai_usage_monitoring.php")
        .send()
        .await
        .map_err(|_| "Riwayat penggunaan AI belum dapat dimuat.".to_owned())?;
    if !response.ok() {
        return Err(match response.status() {
            401 => "Sesi login telah berakhir.".to_owned(),
            403 => "Akses monitoring AI ditolak.".to_owned(),
            _ => "Riwayat penggunaan AI belum dapat dimuat.".to_owned(),
        });
    }
    response
        .json::<AiUsageHistory>()
        .await
        .map_err(|_| "Respons riwayat penggunaan AI tidak valid.".to_owned())
}

fn format_queue_duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    if seconds < 60 {
        format!("{seconds} detik")
    } else {
        let minutes = seconds / 60;
        let remainder = seconds % 60;
        if remainder == 0 {
            format!("{minutes} menit")
        } else {
            format!("{minutes} menit {remainder} detik")
        }
    }
}

#[component]
fn AiQueueWaitPage() -> Element {
    let job_id = page_message("ems2-ai-queue-job")
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or_default();
    let next_url = page_message("ems2-ai-queue-next").unwrap_or_default();
    let mut status = use_signal(|| None::<Result<AiQueueWaitStatus, String>>);
    let mut worker_active = use_signal(|| false);
    let _polling = use_future(move || async move {
        let mut delay = 1_800;
        let mut worker_token = None;
        loop {
            let result = load_ai_queue_wait_status(job_id).await;
            let should_trigger_worker = result
                .as_ref()
                .is_ok_and(|job| job.status == "queued" && job.active.is_empty());
            let terminal = result
                .as_ref()
                .is_ok_and(|value| matches!(value.status.as_str(), "completed" | "failed"))
                || result.as_ref().is_err_and(|error| {
                    matches!(
                        error.as_str(),
                        "Sesi berakhir. Masuk kembali untuk melihat status pekerjaan."
                            | "Sesi login telah berakhir."
                            | "Pekerjaan tidak ditemukan."
                    )
                });
            status.set(Some(result));
            if terminal {
                return;
            }
            if should_trigger_worker && worker_token.is_none() {
                worker_token = load_ai_queue_worker_token().await.ok();
            }
            if should_trigger_worker
                && !worker_active()
                && let Some(token) = worker_token.clone()
            {
                worker_active.set(true);
                let mut worker_active = worker_active;
                spawn(async move {
                    let _ = trigger_ai_queue_worker(&token).await;
                    worker_active.set(false);
                });
            }
            TimeoutFuture::new(delay).await;
            delay = (delay as f64 * 1.35).round().min(8_000.0) as u32;
        }
    });

    let state = status.read().clone();
    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page ai-queue-page",
            section { class: "content-card ai-queue-card",
                p { class: "login-eyebrow", "ANTREAN AI ROXWOOD" }
                h1 { "Permintaan Anda sedang diproses" }
                match state {
                    None => rsx! { p { class: "content-copy", role: "status", "Menghubungkan ke antrean…" } },
                    Some(Err(error)) => rsx! { p { class: "notice notice--error", role: "alert", "{error}" } },
                    Some(Ok(job)) => rsx! {
                        p { class: "content-copy", strong { "{job.feature_label}" } }
                        match job.status.as_str() {
                            "queued" => rsx! {
                                p { class: "ai-queue-state", role: "status", "Menunggu giliran di antrean…" }
                                if job.worker_delayed {
                                    p { class: "notice notice--warning", role: "status", "Worker belum mengambil pekerjaan. Halaman sedang mencoba mengaktifkan worker Rust; cron worker tetap menjadi cadangan." }
                                }
                                if let Some(position) = job.position {
                                    p { class: "content-copy", "Posisi antrean: {position}" }
                                }
                                p { class: "content-copy", "Sudah menunggu {format_queue_duration(job.waited_seconds)}. Perkiraan mulai: {format_queue_duration(job.estimated_wait_seconds)}." }
                            },
                            "running" => rsx! {
                                p { class: "ai-queue-state", role: "status", "Model AI sedang bekerja…" }
                                p { class: "content-copy", "Sedang diproses selama {format_queue_duration(job.job_running_seconds)}." }
                            },
                            "completed" => rsx! {
                                p { class: "notice notice--success", role: "status", "Permintaan selesai." }
                                if !next_url.is_empty() {
                                    a { class: "nav-link", href: "{next_url}", "Lanjut ke halaman tujuan" }
                                }
                                if let Some(result) = &job.result {
                                    pre { class: "ai-queue-result", "{serde_json::to_string_pretty(result).unwrap_or_default()}" }
                                }
                            },
                            "failed" => {
                                let message = job
                                    .error
                                    .as_deref()
                                    .unwrap_or("Permintaan tidak berhasil. Silakan coba kembali nanti.");
                                rsx! { p { class: "notice notice--error", role: "alert", "{message}" } }
                            },
                            _ => rsx! { p { class: "content-copy", "Memeriksa status antrean…" } },
                        }
                        if job.worker_delayed {
                            p { class: "notice notice--warning", role: "status", "Worker Rust belum memproses antrean lebih dari satu menit. Periksa konfigurasi scheduler dan log worker." }
                        }
                        if !job.active.is_empty() || !job.queue_ahead.is_empty() {
                            section { class: "ai-queue-active",
                                if !job.active.is_empty() {
                                    h2 { "Penggunaan AI saat ini" }
                                    ul { for item in job.active.iter() {
                                        li { "{item.requester_name} — {item.feature_label} (berjalan {format_queue_duration(item.running_seconds.unwrap_or_default())})" }
                                    } }
                                }
                                if !job.queue_ahead.is_empty() {
                                    h2 { "Menunggu sebelum Anda" }
                                    ul { for item in job.queue_ahead.iter() {
                                        li { "{item.requester_name} — {item.feature_label} (menunggu {format_queue_duration(item.waited_seconds.unwrap_or_default())})" }
                                    } }
                                }
                            }
                        }
                    },
                }
                a { class: "nav-link", href: "/dashboard", "Kembali ke dashboard" }
                p { class: "content-copy", "Status diperbarui otomatis. Halaman dapat dibiarkan terbuka." }
            }
        }
    }
}

#[component]
fn AiUsageQueueMonitorPage() -> Element {
    let mut reload = use_signal(|| 0_u64);
    let mut usage_reload = use_signal(|| 0_u64);
    let mut search = use_signal(String::new);
    let mut page_length = use_signal(|| 25_usize);
    let mut page = use_signal(|| 0_usize);
    let _polling = use_future(move || async move {
        loop {
            TimeoutFuture::new(5_000).await;
            let hidden = web_sys::window()
                .and_then(|window| window.document())
                .is_some_and(|document| document.hidden());
            if !hidden {
                reload.set(reload() + 1);
            }
        }
    });
    let monitor = use_resource(move || {
        let _generation = reload();
        load_ai_usage_queue_monitor()
    });
    let usage = use_resource(move || {
        let _generation = usage_reload();
        load_ai_usage_history()
    });
    let filtered_logs = usage
        .read()
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .map(|history| {
            let query = search.read().trim().to_lowercase();
            history
                .logs
                .iter()
                .filter(|log| {
                    query.is_empty()
                        || log.user_name.to_lowercase().contains(&query)
                        || log.model_name.to_lowercase().contains(&query)
                        || log.provider.to_lowercase().contains(&query)
                        || log.purpose_label.to_lowercase().contains(&query)
                })
                .cloned()
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let page_count = filtered_logs.len().div_ceil(page_length()).max(1);
    let current_page = page().min(page_count - 1);
    let visible_logs = filtered_logs
        .iter()
        .skip(current_page * page_length())
        .take(page_length())
        .cloned()
        .collect::<Vec<_>>();

    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            section { class: "content-card inbox-page",
                header { class: "content-header",
                    div {
                        p { class: "login-eyebrow", "EMS2 • AI" }
                        h1 { "Monitor antrean AI" }
                        p { class: "content-copy", "Pantau pekerjaan yang sedang berjalan dan menunggu tanpa menampilkan referensi internal." }
                    }
                    nav { class: "inbox-page-actions",
                        a { class: "nav-link", href: "/dashboard", "Dashboard" }
                        Button { button_type: "button", variant: ButtonVariant::Outline, onclick: move |_| { reload.set(reload() + 1); usage_reload.set(usage_reload() + 1); }, "Muat ulang" }
                    }
                }
                match monitor.read().as_ref() {
                    None => rsx! { p { class: "content-copy", role: "status", "Memuat status antrean…" } },
                    Some(Err(error)) => rsx! { p { class: "notice notice--error", role: "alert", "{error}" } },
                    Some(Ok(data)) if !data.available => rsx! { p { class: "notice notice--warning", role: "status", "Fitur antrean AI belum dikonfigurasi pada database ini." } },
                    Some(Ok(data)) => {
                        let counts = data.counts.clone().unwrap_or(AiQueueMonitorCounts { queued: 0, running: 0, completed: 0, failed: 0 });
                        rsx! {
                            dl { class: "data-grid",
                                DashboardValue { label: "Menunggu", value: counts.queued.to_string() }
                                DashboardValue { label: "Berjalan", value: counts.running.to_string() }
                                DashboardValue { label: "Selesai", value: counts.completed.to_string() }
                                DashboardValue { label: "Gagal", value: counts.failed.to_string() }
                                DashboardValue { label: "Kapasitas paralel", value: data.max_concurrent.unwrap_or(1).to_string() }
                            }
                            div { class: "pharmacy-activity",
                                h2 { "Sedang dikerjakan" }
                                if data.active.is_empty() { p { class: "notice", "Tidak ada pekerjaan AI aktif." } }
                                else { div { class: "pharmacy-medic-list", for job in data.active.iter() {
                                    { let started_at = job.started_at.as_deref().unwrap_or("-"); rsx! {
                                        article { class: "pharmacy-medic-card",
                                            h3 { "{job.task_detail}" }
                                            p { class: "content-copy", "{job.feature_label} • {job.requester_name} • Mulai {started_at}" }
                                        }
                                    } }
                                } } }
                            }
                            div { class: "pharmacy-activity",
                                h2 { "Menunggu giliran" }
                                if data.queued.is_empty() { p { class: "notice", "Tidak ada pekerjaan yang menunggu." } }
                                else { div { class: "pharmacy-medic-list", for job in data.queued.iter() {
                                    { let queued_at = job.queued_at.as_deref().unwrap_or("-"); rsx! {
                                        article { class: "pharmacy-medic-card",
                                            h3 { "{job.task_detail}" }
                                            p { class: "content-copy", "{job.feature_label} • {job.requester_name} • Masuk {queued_at}" }
                                        }
                                    } }
                                } } }
                            }
                            section { class: "pharmacy-activity",
                                h2 { "Riwayat pemakaian AI" }
                                match usage.read().as_ref() {
                                    None => rsx! { p { class: "content-copy", role: "status", "Memuat riwayat penggunaan…" } },
                                    Some(Err(error)) => rsx! { p { class: "notice notice--error", role: "alert", "{error}" } },
                                    Some(Ok(history)) if !history.available => rsx! { p { class: "notice notice--warning", role: "status", "Log AI belum tersedia pada database ini." } },
                                    Some(Ok(history)) => {
                                        let latest = history.latest.clone();
                                        let start_row = if filtered_logs.is_empty() { 0 } else { current_page * page_length() + 1 };
                                        let end_row = (current_page * page_length() + visible_logs.len()).min(filtered_logs.len());
                                        rsx! {
                                            dl { class: "data-grid",
                                                DashboardValue { label: "Total pemanggilan model", value: format_ai_tokens(Some(history.request_count), false) }
                                                DashboardValue { label: "Total token", value: format_ai_tokens(Some(history.total_tokens), false) }
                                                DashboardValue { label: "Pemakaian terakhir", value: latest.map(|item| format!("{} • {} • {} • {}", item.user_name, item.model_name, item.purpose_label, item.created_at)).unwrap_or_else(|| "Belum ada pemakaian AI".to_owned()) }
                                            }
                                            div { class: "pharmacy-page-actions",
                                                label { class: "field", "Cari pengguna, model, atau fitur"
                                                    input { r#type: "search", value: "{search}", oninput: move |event| { search.set(event.value()); page.set(0); } }
                                                }
                                                label { class: "field", "Baris per halaman"
                                                    select { value: "{page_length}", oninput: move |event| {
                                                        page_length.set(event.value().parse::<usize>().unwrap_or(25).clamp(10, 100));
                                                        page.set(0);
                                                    },
                                                        option { value: "10", "10" }
                                                        option { value: "25", "25" }
                                                        option { value: "50", "50" }
                                                        option { value: "100", "100" }
                                                    }
                                                }
                                            }
                                            if filtered_logs.is_empty() {
                                                p { class: "notice", "Tidak ada riwayat yang cocok dengan pencarian." }
                                            } else {
                                                p { class: "content-copy", "Menampilkan {start_row}–{end_row} dari {filtered_logs.len()} log. Nilai ≈ adalah estimasi lokal." }
                                                div { class: "overflow-x-auto",
                                                    table { class: "min-w-full text-sm",
                                                        thead { tr {
                                                            th { "Tanggal & jam" }
                                                            th { "Pengguna" }
                                                            th { "Model / provider" }
                                                            th { "Dipakai untuk" }
                                                            th { "Input" }
                                                            th { "Output" }
                                                            th { "Total token" }
                                                            th { "Status" }
                                                        } }
                                                        tbody { for log in visible_logs.iter() {
                                                            tr { key: "{log.id}",
                                                                td { "{log.created_at}" }
                                                                td { "{log.user_name}" }
                                                                td { "{log.model_name} • {log.provider}" }
                                                                td { "{log.purpose_label}" }
                                                                td { "{format_ai_tokens(log.prompt_tokens, log.prompt_tokens_estimated)}" }
                                                                td { "{format_ai_tokens(log.response_tokens, log.response_tokens_estimated)}" }
                                                                td { "{format_ai_tokens(log.total_tokens, log.total_tokens_estimated)}" }
                                                                td { if log.success { "Berhasil" } else { "Gagal" } }
                                                            }
                                                        } }
                                                    }
                                                }
                                            }
                                            nav { class: "inbox-page-actions", "aria-label": "Navigasi riwayat penggunaan AI",
                                                Button { button_type: "button", variant: ButtonVariant::Outline, disabled: current_page == 0, onclick: move |_| page.set(page().saturating_sub(1)), "Sebelumnya" }
                                                span { class: "content-copy", "Halaman {current_page + 1} dari {page_count}" }
                                                Button { button_type: "button", variant: ButtonVariant::Outline, disabled: current_page + 1 >= page_count, onclick: move |_| page.set((page() + 1).min(page_count - 1)), "Berikutnya" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn format_ai_tokens(value: Option<i64>, estimated: bool) -> String {
    let Some(value) = value else {
        return "-".to_owned();
    };
    let digits = value.max(0).to_string();
    let mut formatted = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            formatted.push('.');
        }
        formatted.push(digit);
    }
    if estimated {
        format!("≈{formatted}")
    } else {
        formatted
    }
}

#[derive(Clone, Deserialize, PartialEq)]
struct AvailabilityData {
    available: bool,
    status: String,
    message: Option<String>,
    online_users: Vec<AvailabilityUser>,
    assignments: Vec<AvailabilityAssignment>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AvailabilityUser {
    id: i64,
    full_name: String,
    role: String,
    position: Option<String>,
    batch: Option<i64>,
    division: Option<String>,
    online_seconds: i64,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AvailabilityAssignment {
    group_id: i64,
    batch: i64,
    group_code: String,
    group_name: String,
    member_role: String,
}

#[derive(Deserialize)]
struct AvailabilityActionResult {
    success: bool,
    message: Option<String>,
}

async fn load_availability() -> Result<AvailabilityData, String> {
    let response = Request::get("/api/ui/user-availability")
        .send()
        .await
        .map_err(|_| "Data availability belum dapat dimuat.".to_owned())?;
    if !response.ok() {
        return Err("Data availability belum dapat dimuat.".to_owned());
    }
    response
        .json::<AvailabilityData>()
        .await
        .map_err(|_| "Data availability tidak valid.".to_owned())
}

#[component]
fn UserAvailabilityPage() -> Element {
    let mut reload = use_signal(|| 0_u64);
    let data = use_resource(move || {
        let _generation = reload();
        load_availability()
    });
    let csrf_token = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let mut busy = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    let csrf = csrf_token
        .read()
        .as_ref()
        .and_then(|token| token.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let next_status = data
        .read()
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .map(|value| if value.status == "online" { "offline" } else { "online" })
        .unwrap_or("online")
        .to_owned();
    let status_label = if next_status == "offline" {
        "Sedang tersedia"
    } else {
        "Belum tersedia"
    };

    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            section { class: "content-card inbox-page",
                header { class: "content-header",
                    div {
                        p { class: "login-eyebrow", "EMS2 • PELATIHAN" }
                        h1 { "Availability User RH" }
                        p { class: "content-copy", "Status tersedia menentukan anggota yang dapat dipertimbangkan untuk grup pelatihan aktif." }
                    }
                    nav { class: "inbox-page-actions",
                        a { class: "nav-link", href: "/dashboard", "Dashboard" }
                        Button { button_type: "button", variant: ButtonVariant::Outline, disabled: busy(), onclick: move |_| reload.set(reload() + 1), "Muat ulang" }
                    }
                }
                if let Some(message) = error.read().as_ref() {
                    p { class: "notice notice--error", role: "alert", "{message}" }
                }
                if data.read().is_none() {
                    p { "Memuat status availability…" }
                }
                if let Some(Err(_)) = data.read().as_ref() {
                    p { class: "notice notice--error", role: "alert", "Data availability belum dapat dimuat." }
                }
                if let Some(Ok(value)) = data.read().as_ref() {
                    if !value.available {
                        p { class: "notice notice--warning", role: "status", "{value.message.clone().unwrap_or_else(|| \"Modul availability belum tersedia.\".to_owned())}" }
                    } else {
                        section { class: "pharmacy-sales-entry",
                            div { class: "content-header",
                                div {
                                    h2 { "Status saya" }
                                    p { class: "content-copy", "Status saat ini: {status_label}" }
                                }
                                Button {
                                    button_type: "button",
                                    variant: if value.status == "online" { ButtonVariant::Destructive } else { ButtonVariant::Success },
                                    disabled: busy() || csrf.is_empty(),
                                    onclick: move |_| {
                                        busy.set(true);
                                        error.set(None);
                                        let csrf = csrf.clone();
                                        let status = next_status.clone();
                                        spawn(async move {
                                            match post_json_dynamic::<AvailabilityActionResult>("/api/ui/user-availability", &csrf, &serde_json::json!({"status": status})).await {
                                                Ok(result) if result.success => reload.set(reload() + 1),
                                                Ok(result) => error.set(Some(result.message.unwrap_or_else(|| "Status availability gagal diperbarui.".to_owned()))),
                                                Err(message) => error.set(Some(message)),
                                            }
                                            busy.set(false);
                                        });
                                    },
                                    if value.status == "online" { "Set offline" } else { "Set online" }
                                }
                            }
                        }
                        section { class: "pharmacy-activity",
                            div { class: "content-header", h2 { "Grup aktif saya" } }
                            if value.assignments.is_empty() {
                                p { class: "notice", "Belum ada penempatan grup aktif." }
                            } else {
                                div { class: "pharmacy-medic-list",
                                    for assignment in value.assignments.iter() {
                                        article { class: "pharmacy-medic-card",
                                            h3 { "{assignment.group_name}" }
                                            p { class: "content-copy", "{assignment.group_code} • Batch {assignment.batch} • {assignment.member_role}" }
                                        }
                                    }
                                }
                            }
                        }
                        section { class: "pharmacy-online",
                            div { class: "content-header", h2 { "User RH yang sedang online" } }
                            if value.online_users.is_empty() {
                                p { class: "notice", "Belum ada user yang online." }
                            } else {
                                div { class: "pharmacy-medic-list",
                                    for member in value.online_users.iter() {
                                        article { class: "pharmacy-medic-card",
                                            h3 { "{member.full_name}" }
                                            p { class: "content-copy", "{member.role} • {member.position.as_deref().unwrap_or(\"-\")} • {member.division.as_deref().unwrap_or(\"-\")}" }
                                            p { class: "content-copy", "Batch {member.batch.map(|batch| batch.to_string()).unwrap_or_else(|| \"-\".to_owned())} • {member.online_seconds / 3600}j {(member.online_seconds % 3600) / 60}m" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn InboxPage() -> Element {
    let mut reload = use_signal(|| 0_u64);
    let _polling = use_future(move || async move {
        loop {
            TimeoutFuture::new(30_000).await;
            let hidden = web_sys::window()
                .and_then(|window| window.document())
                .is_some_and(|document| document.hidden());
            if !hidden {
                reload.set(reload() + 1);
            }
        }
    });
    let inbox = use_resource(move || {
        let _generation = reload();
        load_inbox()
    });
    let csrf_token = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let mut selected = use_signal(|| None::<InboxItem>);
    let mut action_error = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);
    let csrf = csrf_token
        .read()
        .as_ref()
        .and_then(|token| token.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let csrf = std::sync::Arc::new(csrf);
    let csrf_mark_all = std::sync::Arc::clone(&csrf);
    let csrf_delete_all = std::sync::Arc::clone(&csrf);
    let selected_item = selected.read().clone();

    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            section { class: "content-card inbox-page",
                header { class: "content-header",
                    div {
                        p { class: "login-eyebrow", "EMS2 • NOTIFIKASI" }
                        h1 { "Kotak Masuk" }
                        p { class: "content-copy", "Notifikasi akun, surat masuk, dan notulen yang terlihat untuk divisi Anda." }
                    }
                    nav { class: "inbox-page-actions", "aria-label": "Aksi kotak masuk",
                        a { class: "nav-link", href: "/dashboard", "Dashboard" }
                        Button { button_type: "button", variant: ButtonVariant::Outline, disabled: busy(), onclick: move |_| reload.set(reload() + 1), "Muat ulang" }
                    }
                }
                if let Some(error) = action_error.read().as_ref() {
                    p { class: "notice notice--error", role: "alert", "{error}" }
                }
                if let Some(Ok(data)) = inbox.read().as_ref() {
                    div { class: "inbox-summary",
                        strong { "Belum dibaca: {data.unread}" }
                        div { class: "inbox-page-actions",
                            Button { button_type: "button", variant: ButtonVariant::Outline, disabled: busy() || data.unread == 0, onclick: move |_| {
                                busy.set(true);
                                action_error.set(None);
                                let csrf = std::sync::Arc::clone(&csrf_mark_all);
                                spawn(async move {
                                    match send_inbox_action("/actions/read_inbox.php", &csrf, None, Some("mark_all")).await {
                                        Ok(()) => reload.set(reload() + 1),
                                        Err(error) => action_error.set(Some(error)),
                                    }
                                    busy.set(false);
                                });
                            }, "Baca semua" }
                            Button { button_type: "button", variant: ButtonVariant::Destructive, disabled: busy() || data.items.is_empty(), onclick: move |_| {
                                let confirmed = web_sys::window().is_some_and(|window| window.confirm_with_message("Yakin ingin menyembunyikan atau menghapus semua inbox?").unwrap_or(false));
                                if !confirmed { return; }
                                busy.set(true);
                                action_error.set(None);
                                let csrf = std::sync::Arc::clone(&csrf_delete_all);
                                spawn(async move {
                                    match send_inbox_action("/actions/delete_inbox.php", &csrf, None, Some("delete_all")).await {
                                        Ok(()) => {
                                            selected.set(None);
                                            reload.set(reload() + 1);
                                        },
                                        Err(error) => action_error.set(Some(error)),
                                    }
                                    busy.set(false);
                                });
                            }, "Hapus semua" }
                        }
                    }
                    if data.items.is_empty() {
                        p { class: "notice", "Kotak masuk Anda kosong." }
                    } else {
                        div { class: "inbox-list",
                            for item in data.items.iter() {
                                {
                                    let item = item.clone();
                                    let item_for_open = item.clone();
                                    let csrf_open_item = std::sync::Arc::clone(&csrf);
                                    rsx! {
                                        button { class: if item.is_read == 0 { "inbox-item inbox-item--unread" } else { "inbox-item" }, r#type: "button", onclick: move |_| {
                                            selected.set(Some(item_for_open.clone()));
                                            if item_for_open.is_read == 0 {
                                                busy.set(true);
                                                action_error.set(None);
                                                let csrf = std::sync::Arc::clone(&csrf_open_item);
                                                let current = item_for_open.clone();
                                                spawn(async move {
                                                    match send_inbox_action("/actions/read_inbox.php", &csrf, Some(&current), None).await {
                                                        Ok(()) => reload.set(reload() + 1),
                                                        Err(error) => action_error.set(Some(error)),
                                                    }
                                                    busy.set(false);
                                                });
                                            }
                                        },
                                            span { class: "inbox-item-heading",
                                                strong { "{item.title}" }
                                                span { class: "inbox-badge", "{item.badge}" }
                                            }
                                            span { class: "inbox-item-meta", "{item.created_at_label}" }
                                            if item.source_type == "user_inbox" {
                                                span { class: "inbox-item-message", "{item.message}" }
                                            } else {
                                                span { class: "inbox-item-message", "Buka untuk melihat rincian dan lampiran" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if inbox.read().is_none() {
                    p { "Memuat kotak masuk…" }
                }
                if let Some(Err(_)) = inbox.read().as_ref() {
                    p { class: "notice notice--error", role: "alert", "Kotak masuk belum dapat dimuat." }
                }
                if let Some(item) = selected_item {
                    InboxDetailModal {
                        item,
                        csrf: std::sync::Arc::clone(&csrf),
                        selected,
                        action_error,
                        busy,
                        reload,
                    }
                }
            }
        }
    }
}

#[component]
fn InboxDetailModal(
    item: InboxItem,
    csrf: std::sync::Arc<String>,
    mut selected: Signal<Option<InboxItem>>,
    mut action_error: Signal<Option<String>>,
    mut busy: Signal<bool>,
    mut reload: Signal<u64>,
) -> Element {
    let item_for_delete = item.clone();
    rsx! {
        div { class: "consumer-identity-overlay", role: "presentation", onclick: move |_| selected.set(None),
            section { class: "consumer-identity-modal inbox-modal", role: "dialog", "aria-modal": "true", "aria-label": "Detail notifikasi", onclick: move |event| event.stop_propagation(),
                header { class: "content-header",
                    div {
                        h2 { "{item.title}" }
                        p { class: "content-copy", "{item.badge} • {item.created_at_label}" }
                    }
                    button { class: "nav-link", r#type: "button", onclick: move |_| selected.set(None), "Tutup" }
                }
                if item.source_type == "user_inbox" {
                    p { class: "inbox-personal-message", "{item.message}" }
                } else {
                    // Shared message markup is generated by Rust from escaped database fields.
                    div { class: "inbox-shared-message", dangerous_inner_html: "{item.message}" }
                }
                footer { class: "inbox-page-actions",
                    Button { button_type: "button", variant: ButtonVariant::Destructive, disabled: busy(), onclick: move |_| {
                        busy.set(true);
                        action_error.set(None);
                        let csrf = std::sync::Arc::clone(&csrf);
                        let current = item_for_delete.clone();
                        spawn(async move {
                            match send_inbox_action("/actions/delete_inbox.php", &csrf, Some(&current), None).await {
                                Ok(()) => {
                                    selected.set(None);
                                    reload.set(reload() + 1);
                                },
                                Err(error) => action_error.set(Some(error)),
                            }
                            busy.set(false);
                        });
                    }, "{item.delete_label}" }
                }
            }
        }
    }
}

#[component]
fn DashboardPage() -> Element {
    let data = use_resource(|| load_json::<DashboardData>("/api/ui/dashboard"));
    let csrf_token = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let error = page_message("ems2-error");
    let status = page_message("ems2-status");

    match data.read().as_ref() {
        None => rsx! { main { class: "content-page", p { "Memuat dashboard…" } } },
        Some(Err(_)) => rsx! { main { class: "content-page", p { role: "alert", "Dashboard tidak dapat dimuat." } } },
        Some(Ok(data)) => rsx! {
            document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
            main { class: "content-page",
                section { class: "content-card",
                    if let Some(message) = &error {
                        p { class: "notice notice--error", role: "alert", "{message}" }
                    }
                    if let Some(message) = &status {
                        p { class: "notice notice--success", role: "status", "{message}" }
                    }
                    header { class: "content-header",
                        div {
                            p { class: "login-eyebrow", "EMS2 • DASHBOARD" }
                            h1 { "Selamat datang, {data.user.name}" }
                        }
                        form { method: "post", action: "/logout",
                            input { name: "_token", r#type: "hidden", value: "{csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default()}" }
                            Button { button_type: "submit", variant: ButtonVariant::Outline, size: ButtonSize::Sm, "Keluar" }
                        }
                    }
                    if let Some(cuti) = &data.cuti_info {
                        p { class: "notice notice--warning", role: "status", "{cuti.message}" }
                    }
                    dl { class: "data-grid",
                        DashboardValue { label: "Peran", value: data.user.role.clone() }
                        DashboardValue { label: "Unit", value: data.user.unit.clone() }
                        DashboardValue { label: "Divisi", value: if data.user.division.is_empty() { "Belum ditentukan".to_owned() } else { data.user.division.clone() } }
                        DashboardValue { label: "Posisi", value: if data.user.position.is_empty() { "Belum ditentukan".to_owned() } else { data.user.position.clone() } }
                        DashboardValue { label: "Cakupan unit", value: if data.user.can_view_all_units { "Dapat melihat semua unit".to_owned() } else { format!("Unit {}", data.user.unit) } }
                    }
                    if data.can_view_medical_center_monitor {
                        nav { class: "dashboard-nav", "aria-label": "Dashboard",
                            h2 { "Medis" }
                            a { class: "nav-link", href: "/medical-center/monitor", "Monitoring Rekam Medis GET" }
                        }
                    }
                    if data.cuti_info.is_none() {
                        nav { class: "dashboard-nav", "aria-label": "Layanan medis",
                            h2 { "Layanan medis" }
                            a { class: "nav-link", href: "/medical-services/preview", "Input layanan EMS" }
                        }
                    }
                    if data.can_view_attendance_report {
                        nav { class: "dashboard-nav", "aria-label": "Laporan medis",
                            h2 { "Laporan medis" }
                            a { class: "nav-link", href: "/medical-center/attendance", "Laporan Absensi Roxwood" }
                        }
                    }
                    if data.can_view_ai_queue_monitor {
                        nav { class: "dashboard-nav", "aria-label": "Administrasi AI",
                            h2 { "Administrasi AI" }
                            a { class: "nav-link", href: "/ai/queue-monitor", "Monitor antrean AI" }
                        }
                    }
                    if data.can_manage_forensic_access {
                        nav { class: "dashboard-nav", "aria-label": "Administrasi Forensic",
                            h2 { "Forensic" }
                            a { class: "nav-link", href: "/forensic/access", "Kelola Akses Grup Forensic" }
                        }
                    }
                    if data.can_view_private_patients {
                        nav { class: "dashboard-nav", "aria-label": "Data Forensic",
                            h2 { "Forensic" }
                            a { class: "nav-link", href: "/forensic/private-patients", "Data Pasien Private" }
                        }
                    }
                    if data.can_view_forensic_visum {
                        nav { class: "dashboard-nav", "aria-label": "Hasil Visum Forensic",
                            h2 { "Forensic" }
                            a { class: "nav-link", href: "/forensic/visum", "Hasil Visum" }
                        }
                    }
                    if data.can_view_forensic_archive {
                        nav { class: "dashboard-nav", "aria-label": "Arsip Forensic",
                            h2 { "Forensic" }
                            a { class: "nav-link", href: "/forensic/archive", "Arsip Forensic" }
                        }
                    }
                    if data.can_view_pharmacy_recap {
                        nav { class: "dashboard-nav", "aria-label": "Farmasi",
                            h2 { "Farmasi" }
                            a { class: "nav-link", href: "/pharmacy/recap", "Rekap Farmasi" }
                            a { class: "nav-link", href: "/consumers", "Data Konsumen" }
                        }
                    }
                    if data.can_view_salary {
                        nav { class: "dashboard-nav", "aria-label": "Keuangan",
                            h2 { "Keuangan" }
                            a { class: "nav-link", href: "/salary/recap", "Rekap Gaji" }
                        }
                    }
                    nav { class: "dashboard-nav", "aria-label": "Sumber daya manusia",
                        h2 { "Sumber daya manusia" }
                        a { class: "nav-link", href: "/hr/leave-requests", "Pengajuan cuti dan resign" }
                        a { class: "nav-link", href: "/hr/user-availability", "Availability user RH" }
                    }
                    nav { class: "dashboard-nav", "aria-label": "Akun",
                        h2 { "Akun" }
                        a { class: "nav-link", href: "/account/documents", "Dokumen akun" }
                        a { class: "nav-link", href: "/inbox", "Kotak masuk" }
                    }
                }
            }
        },
    }
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct AttendanceData {
    period_label: String,
    report: AttendanceReport,
    current_ranks: std::collections::HashMap<String, usize>,
    historical_ranks: std::collections::HashMap<String, Vec<AttendanceAward>>,
}

#[derive(Deserialize)]
struct AttendanceError {
    message: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AttendanceReport {
    date_range: AttendanceDateRange,
    rows: Vec<AttendanceRow>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AttendanceDateRange {
    from: String,
    to: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AttendanceRow {
    name: Option<String>,
    role: Option<String>,
    formatted_duty_time: Option<String>,
    total_sessions: i64,
    last_duty_at: Option<String>,
    registered_staff: Option<AttendanceStaff>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AttendanceStaff {
    full_name: String,
    citizen_id: Option<String>,
    position: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AttendanceAward {
    month: String,
    rank: i32,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct SalaryData {
    unit: String,
    range: String,
    from: String,
    to: String,
    is_staff: bool,
    can_view_all_units: bool,
    can_generate_manual: bool,
    summary: Option<SalarySummary>,
    rows: Vec<SalaryRow>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct SalarySummary {
    total_medics: i64,
    total_transactions: i64,
    total_items: i64,
    total_revenue: i64,
    total_bonus: i64,
    total_paid_bonus: i64,
    remaining_bonus: i64,
    paid_percent: i64,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct SalaryRow {
    id: i64,
    medic_user_id: Option<i64>,
    medic_name: String,
    medic_position: Option<String>,
    period_start: String,
    period_end: String,
    total_transactions: i64,
    total_items: i64,
    total_revenue: i64,
    bonus: i64,
    status: String,
    paid_by: Option<String>,
    paid_at: Option<String>,
}

#[component]
fn SalaryRecapPage() -> Element {
    let mut reload = use_signal(|| 0_u64);
    let data = use_resource(move || {
        let _generation = reload();
        load_salary()
    });
    let csrf_token = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let mut active_payment = use_signal(|| None::<SalaryRow>);
    let mut payment_method = use_signal(|| "direct".to_owned());
    let mut recipient_query = use_signal(String::new);
    let mut selected_recipient = use_signal(|| None::<ForensicMedicCandidate>);
    let mut payment_busy = use_signal(|| false);
    let mut generation_busy = use_signal(|| false);
    let mut confirm_generation = use_signal(|| false);
    let mut payment_notice = use_signal(|| None::<(bool, String)>);
    let search = use_resource(move || {
        let query = recipient_query.read().trim().to_owned();
        async move {
            if query.chars().count() < 2 {
                Ok(Vec::new())
            } else {
                TimeoutFuture::new(250).await;
                search_forensic_medics(query).await
            }
        }
    });
    let selected_range = search_value("range").unwrap_or_else(|| "week3".to_owned());
    let from = search_value("from").unwrap_or_default();
    let to = search_value("to").unwrap_or_default();
    let selected_unit = search_value("unit").unwrap_or_default();

    match data.read().as_ref() {
        None => rsx! { main { class: "content-page", p { "Memuat rekap gaji…" } } },
        Some(Err(error)) => rsx! {
            document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
            main { class: "content-page", section { class: "content-card",
                h1 { "Rekap Gaji Mingguan" }
                p { class: "notice notice--error", role: "alert", "{error}" }
                a { class: "nav-link", href: "/dashboard", "Kembali ke dashboard" }
            } }
        },
        Some(Ok(data)) => {
            let payment_unit = data.unit.clone();
            let payment_unit_for_payment = payment_unit.clone();
            let payment_unit_for_generation = payment_unit.clone();
            rsx! {
            document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
            main { class: "content-page",
                section { class: "content-card salary-recap-page",
                    header { class: "content-header",
                        div {
                            p { class: "login-eyebrow", "KEUANGAN • {data.unit}" }
                            h1 { "Rekap Gaji Mingguan" }
                            p { class: "content-copy", "Periode {data.from} — {data.to}" }
                        }
                        nav { class: "salary-recap-actions",
                            if data.can_generate_manual {
                                Button { button_type: "button", variant: ButtonVariant::Warning, disabled: generation_busy(), onclick: move |_| confirm_generation.set(true), "Generate gaji manual" }
                            }
                            a { class: "nav-link", href: "/dashboard", "Kembali" }
                        }
                    }
                    if !data.is_staff {
                        form { method: "get", action: "/salary/recap", class: "salary-filter",
                            label { class: "field", "Periode"
                                select { name: "range",
                                    option { value: "week1", selected: selected_range == "week1", "3 minggu lalu" }
                                    option { value: "week2", selected: selected_range == "week2", "2 minggu lalu" }
                                    option { value: "week3", selected: selected_range == "week3", "Minggu lalu" }
                                    option { value: "week4", selected: selected_range == "week4", "Minggu ini" }
                                    option { value: "custom", selected: selected_range == "custom", "Rentang khusus" }
                                }
                            }
                            if selected_range == "custom" {
                                label { class: "field", "Tanggal awal", input { r#type: "date", name: "from", value: "{from}" } }
                                label { class: "field", "Tanggal akhir", input { r#type: "date", name: "to", value: "{to}" } }
                            }
                            if data.can_view_all_units {
                                label { class: "field", "Unit"
                                    select { name: "unit",
                                        option { value: "roxwood", selected: selected_unit != "alta", "Roxwood" }
                                        option { value: "alta", selected: selected_unit == "alta", "Alta" }
                                    }
                                }
                            }
                            Button { button_type: "submit", variant: ButtonVariant::Default, "Terapkan" }
                        }
                    }
                    if let Some(summary) = &data.summary {
                        div { class: "data-grid data-grid--three salary-summary-grid",
                            DashboardValue { label: "Total bonus 40%", value: format!("$ {}", summary.total_bonus) }
                            DashboardValue { label: "Sudah dibayarkan", value: format!("$ {}", summary.total_paid_bonus) }
                            DashboardValue { label: "Sisa bonus", value: format!("$ {}", summary.remaining_bonus) }
                            DashboardValue { label: "Medis", value: summary.total_medics.to_string() }
                            DashboardValue { label: "Transaksi", value: summary.total_transactions.to_string() }
                            DashboardValue { label: "Total item", value: summary.total_items.to_string() }
                            DashboardValue { label: "Total pemasukan", value: format!("$ {}", summary.total_revenue) }
                            DashboardValue { label: "Progres pembayaran", value: format!("{}%", summary.paid_percent) }
                        }
                    } else {
                        p { class: "content-copy", "Menampilkan riwayat gaji Anda untuk seluruh periode." }
                    }
                    if let Some((success, message)) = payment_notice.read().as_ref() {
                        p { class: if *success { "notice notice--success" } else { "notice notice--error" }, role: "status", "{message}" }
                    }
                    div { class: "table-wrapper",
                        table { class: "table-custom salary-table",
                            thead { tr {
                                th { "Nama" } th { "Jabatan" } th { "Periode" } th { "Bonus" } th { "Status" } th { "Dibayar oleh" } th { "Waktu pembayaran" }
                                if !data.is_staff { th { "Aksi" } }
                            } }
                            tbody {
                                for row in &data.rows {
                                    tr { key: "{row.id}",
                                        td { "{row.medic_name}" }
                                        td { "{row.medic_position.as_deref().unwrap_or(\"-\")}" }
                                        td { "{row.period_start} — {row.period_end}" }
                                        td { "$ {row.bonus}" }
                                        td { if row.status == "paid" { "Dibayar" } else { "Pending" } }
                                        td { "{row.paid_by.as_deref().unwrap_or(\"-\")}" }
                                        td { "{row.paid_at.as_deref().unwrap_or(\"-\")}" }
                                        if !data.is_staff {
                                            td {
                                                if row.status != "paid" {
                                                    Button { button_type: "button", variant: ButtonVariant::Success, disabled: payment_busy(), onclick: { let row = row.clone(); move |_| {
                                                        active_payment.set(Some(row.clone()));
                                                        payment_method.set("direct".to_owned());
                                                        recipient_query.set(String::new());
                                                        selected_recipient.set(None);
                                                        payment_notice.set(None);
                                                    } }, "Bayar" }
                                                } else { "—" }
                                            }
                                        }
                                    }
                                }
                                if data.rows.is_empty() { tr { td { colspan: if data.is_staff { "7" } else { "8" }, "Belum ada data gaji untuk periode ini." } } }
                            }
                        }
                    }
                    p { class: "content-copy", "Total {data.rows.len()} data gaji. Jam duty tidak tersedia di tampilan Rust ini." }
                    if let Some(row) = active_payment.read().as_ref() {
                        div { class: "salary-payment-overlay", role: "presentation",
                            section { class: "salary-payment-dialog", role: "dialog", "aria-modal": "true", "aria-labelledby": "salary-payment-title",
                                header { class: "content-header",
                                    h2 { id: "salary-payment-title", "Konfirmasi Pembayaran Gaji" }
                                    Button { button_type: "button", variant: ButtonVariant::Outline, disabled: payment_busy(), onclick: move |_| active_payment.set(None), "Tutup" }
                                }
                                p { class: "content-copy", "Target: {row.medic_name} • $ {row.bonus}" }
                                label { class: "field field--inline",
                                    input { r#type: "radio", name: "salary-pay-method", checked: payment_method() == "direct", onchange: move |_| { payment_method.set("direct".to_owned()); selected_recipient.set(None); } }
                                    span { "Langsung dibayar" }
                                }
                                label { class: "field field--inline",
                                    input { r#type: "radio", name: "salary-pay-method", checked: payment_method() == "titip", onchange: move |_| payment_method.set("titip".to_owned()) }
                                    span { "Titip ke akun lain" }
                                }
                                if payment_method() == "titip" {
                                    label { class: "field",
                                        span { "Cari akun penerima" }
                                        input { r#type: "search", autocomplete: "off", placeholder: "Ketik minimal dua karakter", value: "{recipient_query}", disabled: payment_busy(), oninput: move |event| { recipient_query.set(event.value()); selected_recipient.set(None); } }
                                    }
                                    if let Some(Ok(candidates)) = search.read().as_ref() {
                                        if !candidates.is_empty() {
                                            div { class: "salary-recipient-list",
                                                for candidate in candidates.iter() {
                                                    Button { key: "{candidate.id}", button_type: "button", variant: ButtonVariant::Outline,
                                                        onclick: { let candidate = candidate.clone(); move |_| { recipient_query.set(candidate.full_name.clone().unwrap_or_default()); selected_recipient.set(Some(candidate.clone())); } },
                                                        "{candidate.full_name.as_deref().unwrap_or_default()} • {candidate.position.as_deref().unwrap_or_default()}"
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if let Some(candidate) = selected_recipient.read().as_ref() {
                                        p { class: "content-copy", "Penerima dipilih: {candidate.full_name.as_deref().unwrap_or_default()}" }
                                    }
                                    if let Some(Err(_)) = search.read().as_ref() {
                                        p { class: "notice notice--error", role: "alert", "Pencarian akun penerima gagal." }
                                    }
                                }
                                if let Some((false, message)) = payment_notice.read().as_ref() {
                                    p { class: "notice notice--error", role: "alert", "{message}" }
                                }
                                footer { class: "salary-payment-actions",
                                    Button { button_type: "button", variant: ButtonVariant::Outline, disabled: payment_busy(), onclick: move |_| active_payment.set(None), "Batal" }
                                    Button { button_type: "button", variant: ButtonVariant::Success, disabled: payment_busy() || csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).is_none(), onclick: move |_| {
                                        let Some(target) = active_payment.read().clone() else { return; };
                                        let csrf = csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default();
                                        let method = payment_method();
                                        let unit = payment_unit_for_payment.clone();
                                        let recipient = selected_recipient.read().as_ref().map(|user| user.id);
                                        if method == "titip" && recipient.is_none() {
                                            payment_notice.set(Some((false, "Pilih penerima dari hasil pencarian.".to_owned())));
                                            return;
                                        }
                                        payment_busy.set(true);
                                        payment_notice.set(None);
                                        spawn(async move {
                                            let result = pay_salary(&csrf, target.id, &method, recipient, &unit).await;
                                            match result {
                                                Ok(message) => {
                                                    payment_notice.set(Some((true, message)));
                                                    active_payment.set(None);
                                                    reload.set(reload() + 1);
                                                }
                                                Err(message) => payment_notice.set(Some((false, message))),
                                            }
                                            payment_busy.set(false);
                                        });
                                    }, if payment_busy() { "Memproses…" } else { "Proses Pembayaran" } }
                                }
                            }
                        }
                    }
                    if confirm_generation() {
                        div { class: "salary-payment-overlay", role: "presentation",
                            section { class: "salary-payment-dialog", role: "dialog", "aria-modal": "true", "aria-labelledby": "salary-generate-title",
                                h2 { id: "salary-generate-title", "Generate gaji manual?" }
                                p { class: "content-copy", "Rust akan memeriksa semua minggu yang sudah berakhir di unit {data.unit}. Periode yang sudah memiliki data tidak dibuat ulang." }
                                div { class: "salary-payment-actions",
                                    Button { button_type: "button", variant: ButtonVariant::Outline, disabled: generation_busy(), onclick: move |_| confirm_generation.set(false), "Batal" }
                                    Button { button_type: "button", variant: ButtonVariant::Warning, disabled: generation_busy(), onclick: move |_| {
                                        let csrf = csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default();
                                        let unit = payment_unit_for_generation.clone();
                                        if csrf.is_empty() { payment_notice.set(Some((false, "Token sesi tidak tersedia. Muat ulang halaman.".to_owned()))); return; }
                                        generation_busy.set(true);
                                        confirm_generation.set(false);
                                        payment_notice.set(None);
                                        spawn(async move {
                                            match generate_salary(&csrf, &unit).await {
                                                Ok(result) => {
                                                    payment_notice.set(Some((true, format!("{} ({} baris salary, {} periode dilewati, {} tanpa sales).", result.message, result.salary_rows_created, result.periods_skipped_existing, result.periods_without_sales))));
                                                    let _created_periods = result.periods_created;
                                                    reload.set(reload() + 1);
                                                }
                                                Err(message) => payment_notice.set(Some((false, message))),
                                            }
                                            generation_busy.set(false);
                                        });
                                    }, if generation_busy() { "Memproses…" } else { "Konfirmasi generate" } }
                                }
                            }
                        }
                    }
                }
            }
            }
        }
    }
}

#[component]
fn AttendanceReportPage() -> Element {
    let data = use_resource(load_attendance);
    let selected_type = search_value("type").unwrap_or_else(|| "monthly".to_owned());
    let start = search_value("start").unwrap_or_default();
    let end = search_value("end").unwrap_or_default();
    let query = current_search();
    match data.read().as_ref() {
        None => rsx! { main { class: "content-page", p { "Memuat laporan absensi…" } } },
        Some(Err(error)) => rsx! {
            document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
            main { class: "content-page", section { class: "content-card",
                h1 { "Laporan Absensi Roxwood" }
                p { class: "notice notice--error", role: "alert", "{error}" }
                a { class: "nav-link", href: "/dashboard", "Kembali ke dashboard" }
            } }
        },
        Some(Ok(data)) => rsx! {
            document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
            main { class: "content-page",
                section { class: "content-card attendance-report",
                    header { class: "content-header",
                        div { p { class: "login-eyebrow", "MEDICAL CENTER • ROXWOOD" } h1 { "Laporan Absensi" }
                            p { "Data langsung dari Medical Center. Periode: {data.report.date_range.from} — {data.report.date_range.to}" }
                        }
                        a { class: "nav-link", href: "/dashboard", "Kembali" }
                    }
                    form { method: "get", action: "/medical-center/attendance", class: "attendance-filter",
                        label { "Jenis laporan"
                            select { name: "type",
                                option { value: "daily", selected: selected_type == "daily", "Harian" }
                                option { value: "weekly", selected: selected_type == "weekly", "Mingguan" }
                                option { value: "monthly", selected: selected_type == "monthly", "Bulanan" }
                                option { value: "custom", selected: selected_type == "custom", "Rentang tanggal" }
                            }
                        }
                        label { "Tanggal mulai / hari", input { r#type: "date", name: "start", value: "{start}" } }
                        label { "Tanggal akhir", input { r#type: "date", name: "end", value: "{end}" } }
                        Button { button_type: "submit", variant: ButtonVariant::Default, "Terapkan" }
                        a { class: "nav-link attendance-download", href: "/medical-center/attendance.xlsx{query}", "Download Excel" }
                    }
                    h2 { "Rekap Medis {data.period_label}" }
                    div { class: "table-wrapper", table { class: "table-custom attendance-table",
                        thead { tr { th { "Rank" } th { "Nama Medis" } th { "Citizen ID" } th { "Jabatan" } th { "Total Jam" } th { "Total Sesi" } th { "Duty Terakhir" } } }
                        tbody {
                            for (index, row) in data.report.rows.iter().enumerate() {
                                {attendance_row(index, row, data)}
                            }
                            if data.report.rows.is_empty() { tr { td { colspan: "7", "Tidak ada data absensi staf medis Roxwood untuk periode ini." } } }
                        }
                    } }
                }
            }
        },
    }
}

fn attendance_row(index: usize, row: &AttendanceRow, data: &AttendanceData) -> Element {
    let staff = row.registered_staff.as_ref();
    let citizen_id = staff.and_then(|staff| staff.citizen_id.as_deref()).unwrap_or("");
    let current_rank = data.current_ranks.get(&citizen_id.to_ascii_uppercase()).copied();
    let historical = data.historical_ranks.get(&citizen_id.to_ascii_uppercase());
    let row_class = current_rank
        .map(|rank| format!("attendance-rank-{rank}"))
        .unwrap_or_default();
    let display_name = staff
        .map(|staff| staff.full_name.as_str())
        .or(row.name.as_deref())
        .unwrap_or("-");
    let display_citizen_id = if citizen_id.is_empty() { "-" } else { citizen_id };
    let display_role = row
        .role
        .as_deref()
        .unwrap_or_else(|| staff.map(|staff| staff.position.as_str()).unwrap_or("-"));
    let display_hours = row.formatted_duty_time.as_deref().unwrap_or("0 Jam 0 Menit");
    let last_duty = row.last_duty_at.as_deref().unwrap_or("-");
    rsx! { tr { class: "{row_class}",
        td { "{index + 1}" }
        td { "{display_name}"
            if current_rank.is_some() || historical.is_some() { span { class: "attendance-rank-stars", "aria-label": "Peringkat duty",
                if let Some(rank) = current_rank { span { class: "attendance-rank-star attendance-rank-star-{rank}", title: "Peringkat bulan ini: {rank}", "★" } }
                if let Some(awards) = historical { for award in awards { span { class: "attendance-rank-star attendance-rank-star-{award.rank}", title: "Peringkat {award.month}: {award.rank}", "★" } } }
            } }
        }
        td { "{display_citizen_id}" }
        td { "{display_role}" }
        td { "{display_hours}" }
        td { "{row.total_sessions}" }
        td { "{last_duty}" }
    } }
}

#[derive(Clone, Deserialize, PartialEq)]
struct ForensicAccessResponse {
    grants: Vec<ForensicGrant>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct ForensicGrant {
    medic_user_id: i64,
    medic_name: String,
    medic_position: Option<String>,
    medic_division: Option<String>,
    granted_by_name_snapshot: Option<String>,
    updated_at: String,
    can_view_forensic_medics: bool,
    can_view_all: bool,
    can_view_own: bool,
    can_create: bool,
    can_edit: bool,
    can_delete: bool,
    patients_view_all: bool,
    patients_view_own: bool,
    patients_create: bool,
    patients_edit: bool,
    patients_delete: bool,
    visum_view_all: bool,
    visum_view_own: bool,
    visum_create: bool,
    visum_edit: bool,
    visum_delete: bool,
    archive_view_all: bool,
    archive_view_own: bool,
    archive_create: bool,
    archive_edit: bool,
    archive_delete: bool,
}

#[derive(Clone, Deserialize, PartialEq)]
struct ForensicMedicCandidate {
    id: i64,
    full_name: Option<String>,
    position: Option<String>,
    division: Option<String>,
}

#[derive(Clone, Default, PartialEq, Serialize)]
struct ForensicPermissionFlags {
    can_view_forensic_medics: bool,
    can_view_all: bool,
    can_view_own: bool,
    can_create: bool,
    can_edit: bool,
    can_delete: bool,
    patients_view_all: bool,
    patients_view_own: bool,
    patients_create: bool,
    patients_edit: bool,
    patients_delete: bool,
    visum_view_all: bool,
    visum_view_own: bool,
    visum_create: bool,
    visum_edit: bool,
    visum_delete: bool,
    archive_view_all: bool,
    archive_view_own: bool,
    archive_create: bool,
    archive_edit: bool,
    archive_delete: bool,
}

impl From<&ForensicGrant> for ForensicPermissionFlags {
    fn from(grant: &ForensicGrant) -> Self {
        Self {
            can_view_forensic_medics: grant.can_view_forensic_medics,
            can_view_all: grant.can_view_all,
            can_view_own: grant.can_view_own,
            can_create: grant.can_create,
            can_edit: grant.can_edit,
            can_delete: grant.can_delete,
            patients_view_all: grant.patients_view_all,
            patients_view_own: grant.patients_view_own,
            patients_create: grant.patients_create,
            patients_edit: grant.patients_edit,
            patients_delete: grant.patients_delete,
            visum_view_all: grant.visum_view_all,
            visum_view_own: grant.visum_view_own,
            visum_create: grant.visum_create,
            visum_edit: grant.visum_edit,
            visum_delete: grant.visum_delete,
            archive_view_all: grant.archive_view_all,
            archive_view_own: grant.archive_view_own,
            archive_create: grant.archive_create,
            archive_edit: grant.archive_edit,
            archive_delete: grant.archive_delete,
        }
    }
}

#[derive(Clone, Deserialize)]
struct ForensicAccessActionResponse {
    success: bool,
    message: String,
}

async fn search_forensic_medics(query: String) -> Result<Vec<ForensicMedicCandidate>, String> {
    let path = format!(
        "/ajax/search_user_rh.php?q={}&scope=all",
        encode_query_component(&query)
    );
    let response = Request::get(&path)
        .send()
        .await
        .map_err(|_| "Pencarian user medis gagal.".to_owned())?;
    if !response.ok() {
        return Err("Daftar user medis belum dapat dimuat.".to_owned());
    }
    response
        .json::<Vec<ForensicMedicCandidate>>()
        .await
        .map_err(|_| "Respons pencarian user medis tidak valid.".to_owned())
}

async fn submit_forensic_access(
    csrf: &str,
    payload: serde_json::Value,
) -> Result<ForensicAccessActionResponse, String> {
    let request = Request::post("/api/ui/forensic-private-access")
        .header("X-CSRF-TOKEN", csrf)
        .json(&payload)
        .map_err(|_| "Permintaan perubahan akses tidak valid.".to_owned())?;
    let response = request
        .send()
        .await
        .map_err(|_| "Koneksi perubahan akses gagal.".to_owned())?;
    let result = response
        .json::<ForensicAccessActionResponse>()
        .await
        .map_err(|_| "Respons perubahan akses tidak valid.".to_owned())?;
    if !response.ok() || !result.success {
        return Err(result.message);
    }
    Ok(result)
}

#[component]
fn ForensicPermissionToggle(label: &'static str, checked: bool, onchange: EventHandler<bool>) -> Element {
    rsx! {
        label { class: "field field--inline",
            input { r#type: "checkbox", checked, onchange: move |event| onchange.call(event.checked()) }
            span { "{label}" }
        }
    }
}

#[component]
fn ForensicAccessPage() -> Element {
    let mut reload = use_signal(|| 0_u64);
    let grants = use_resource(move || {
        let _generation = reload();
        load_json::<ForensicAccessResponse>("/api/ui/forensic-private-access")
    });
    let csrf = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let mut medic_query = use_signal(String::new);
    let search = use_resource(move || {
        let query = medic_query.read().trim().to_owned();
        async move {
            if query.chars().count() < 2 {
                Ok(Vec::new())
            } else {
                TimeoutFuture::new(250).await;
                search_forensic_medics(query).await
            }
        }
    });
    let mut selected = use_signal(|| None::<ForensicMedicCandidate>);
    let mut permissions = use_signal(ForensicPermissionFlags::default);
    let mut busy = use_signal(|| false);
    let mut notice = use_signal(|| None::<(bool, String)>);
    let mut revoke_target = use_signal(|| None::<ForensicGrant>);
    let csrf = csrf
        .read()
        .as_ref()
        .and_then(|value| value.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let submit_csrf = csrf.clone();
    let is_editing = selected().is_some();

    rsx! {
        document::Title { "Kelola Akses Grup Forensic" }
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            section { class: "content-card inbox-page",
                header { class: "content-header",
                    div {
                        p { class: "login-eyebrow", "EMS2 • FORENSIC" }
                        h1 { "Kelola Akses Grup Forensic" }
                        p { class: "content-copy", "Atur akses granular untuk medis di luar division Forensic." }
                    }
                    nav { class: "inbox-page-actions",
                        a { class: "nav-link", href: "/dashboard", "Dashboard" }
                        Button { button_type: "button", variant: ButtonVariant::Outline, disabled: busy(), onclick: move |_| reload.set(reload() + 1), "Muat ulang" }
                    }
                }
                if let Some((success, message)) = notice.read().as_ref() {
                    p { class: if *success { "notice notice--success" } else { "notice notice--error" }, role: "status", "{message}" }
                }
                if let Some(Err(_)) = grants.read().as_ref() {
                    p { class: "notice notice--error", role: "alert", "Daftar izin tidak dapat dimuat atau akun ini tidak memiliki kewenangan pengelolaan." }
                }
                if let Some(Ok(data)) = grants.read().as_ref() {
                    section { class: "pharmacy-sales-entry",
                        h2 { if is_editing { "Edit izin medis" } else { "Beri izin baru" } }
                        label { class: "field",
                            span { "Nama medis" }
                            input { r#type: "search", autocomplete: "off", placeholder: "Ketik minimal dua karakter", value: "{medic_query}", disabled: busy(), oninput: move |event| { medic_query.set(event.value()); selected.set(None); } }
                        }
                        if let Some(Ok(candidates)) = search.read().as_ref() {
                            if selected().is_none() && !candidates.is_empty() {
                                div { class: "data-grid",
                                    for candidate in candidates.iter() {
                                        Button { key: "{candidate.id}", button_type: "button", variant: ButtonVariant::Outline,
                                            onclick: { let candidate = candidate.clone(); move |_| { medic_query.set(candidate.full_name.clone().unwrap_or_default()); selected.set(Some(candidate.clone())); } },
                                            "{candidate.full_name.as_deref().unwrap_or_default()} • {candidate.position.as_deref().unwrap_or_default()} • {candidate.division.as_deref().unwrap_or_default()}"
                                        }
                                    }
                                }
                            }
                        }
                        if is_editing { Button { button_type: "button", variant: ButtonVariant::Outline, disabled: busy(), onclick: move |_| { selected.set(None); medic_query.set(String::new()); permissions.set(ForensicPermissionFlags::default()); }, "Batal edit" } }
                        div { class: "forensic-access-grid",
                            section { class: "pharmacy-sales-entry",
                                h3 { "List Medis" }
                                ForensicPermissionToggle { label: "Buka roster medis", checked: permissions.read().can_view_forensic_medics, onchange: move |value| permissions.with_mut(|flags| flags.can_view_forensic_medics = value) }
                            }
                            ForensicPermissionGroup { title: "Rekam Medis Private", all: permissions.read().can_view_all, own: permissions.read().can_view_own, create: permissions.read().can_create, edit: permissions.read().can_edit, delete: permissions.read().can_delete,
                                on_all: move |value| permissions.with_mut(|flags| flags.can_view_all = value), on_own: move |value| permissions.with_mut(|flags| flags.can_view_own = value), on_create: move |value| permissions.with_mut(|flags| flags.can_create = value), on_edit: move |value| permissions.with_mut(|flags| flags.can_edit = value), on_delete: move |value| permissions.with_mut(|flags| flags.can_delete = value)
                            }
                            ForensicPermissionGroup { title: "Data Pasien Private", all: permissions.read().patients_view_all, own: permissions.read().patients_view_own, create: permissions.read().patients_create, edit: permissions.read().patients_edit, delete: permissions.read().patients_delete,
                                on_all: move |value| permissions.with_mut(|flags| flags.patients_view_all = value), on_own: move |value| permissions.with_mut(|flags| flags.patients_view_own = value), on_create: move |value| permissions.with_mut(|flags| flags.patients_create = value), on_edit: move |value| permissions.with_mut(|flags| flags.patients_edit = value), on_delete: move |value| permissions.with_mut(|flags| flags.patients_delete = value)
                            }
                            ForensicPermissionGroup { title: "Hasil Visum", all: permissions.read().visum_view_all, own: permissions.read().visum_view_own, create: permissions.read().visum_create, edit: permissions.read().visum_edit, delete: permissions.read().visum_delete,
                                on_all: move |value| permissions.with_mut(|flags| flags.visum_view_all = value), on_own: move |value| permissions.with_mut(|flags| flags.visum_view_own = value), on_create: move |value| permissions.with_mut(|flags| flags.visum_create = value), on_edit: move |value| permissions.with_mut(|flags| flags.visum_edit = value), on_delete: move |value| permissions.with_mut(|flags| flags.visum_delete = value)
                            }
                            ForensicPermissionGroup { title: "Arsip Forensic", all: permissions.read().archive_view_all, own: permissions.read().archive_view_own, create: permissions.read().archive_create, edit: permissions.read().archive_edit, delete: permissions.read().archive_delete,
                                on_all: move |value| permissions.with_mut(|flags| flags.archive_view_all = value), on_own: move |value| permissions.with_mut(|flags| flags.archive_view_own = value), on_create: move |value| permissions.with_mut(|flags| flags.archive_create = value), on_edit: move |value| permissions.with_mut(|flags| flags.archive_edit = value), on_delete: move |value| permissions.with_mut(|flags| flags.archive_delete = value)
                            }
                        }
                        Button { button_type: "button", disabled: busy() || csrf.is_empty() || selected().is_none(), onclick: move |_| {
                            let Some(target) = selected() else { return; };
                            let csrf = submit_csrf.clone();
                            let mut body = serde_json::to_value(permissions()).unwrap_or_default();
                            body["action"] = serde_json::json!("save");
                            body["medic_user_id"] = serde_json::json!(target.id);
                            busy.set(true);
                            notice.set(None);
                            spawn(async move {
                                match submit_forensic_access(&csrf, body).await {
                                    Ok(result) => { notice.set(Some((true, result.message))); reload.set(reload() + 1); selected.set(None); medic_query.set(String::new()); permissions.set(ForensicPermissionFlags::default()); }
                                    Err(message) => notice.set(Some((false, message))),
                                }
                                busy.set(false);
                            });
                        }, if is_editing { "Simpan perubahan izin" } else { "Simpan izin" } }
                    }
                    section { class: "pharmacy-sales-entry",
                        h2 { "Medis yang sudah diberi izin ({data.grants.len()})" }
                        if data.grants.is_empty() { p { class: "content-copy", "Belum ada medis yang diberi izin khusus grup Forensic." } }
                        else {
                            div { class: "forensic-access-table-wrap",
                                table { class: "forensic-access-table",
                                    thead { tr { th { "Nama" } th { "Division" } th { "Izin" } th { "Pemberi / waktu" } th { "Aksi" } } }
                                    tbody {
                                        for grant in data.grants.iter() {
                                            tr { key: "{grant.medic_user_id}",
                                                td { "{grant.medic_name}" }
                                                td { "{grant.medic_division.as_deref().unwrap_or_default()}" }
                                                td { "{forensic_grant_summary(grant)}" }
                                                td { "{grant.granted_by_name_snapshot.as_deref().unwrap_or_default()} • {grant.updated_at}" }
                                                td { class: "forensic-access-actions",
                                                    Button { button_type: "button", variant: ButtonVariant::Outline, disabled: busy(), onclick: { let grant = grant.clone(); move |_| {
                                                        selected.set(Some(ForensicMedicCandidate { id: grant.medic_user_id, full_name: Some(grant.medic_name.clone()), position: grant.medic_position.clone(), division: grant.medic_division.clone() }));
                                                        medic_query.set(grant.medic_name.clone());
                                                        permissions.set(ForensicPermissionFlags::from(&grant));
                                                    } }, "Edit" }
                                                    Button { button_type: "button", variant: ButtonVariant::Destructive, disabled: busy(), onclick: { let grant = grant.clone(); move |_| revoke_target.set(Some(grant.clone())) }, "Cabut" }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if let Some(target) = revoke_target.read().as_ref() {
                        div { class: "notice notice--warning", role: "alertdialog",
                            p { "Cabut semua akses Forensic untuk {target.medic_name}?" }
                            Button { button_type: "button", variant: ButtonVariant::Destructive, disabled: busy() || csrf.is_empty(), onclick: {
                                let target_id = target.medic_user_id;
                                let revoke_csrf = csrf.clone();
                                move |_| {
                                    let csrf = revoke_csrf.clone();
                                    let payload = serde_json::json!({"action":"revoke", "medic_user_id":target_id, "can_view_forensic_medics":false, "can_view_all":false, "can_view_own":false, "can_create":false, "can_edit":false, "can_delete":false, "patients_view_all":false, "patients_view_own":false, "patients_create":false, "patients_edit":false, "patients_delete":false, "visum_view_all":false, "visum_view_own":false, "visum_create":false, "visum_edit":false, "visum_delete":false, "archive_view_all":false, "archive_view_own":false, "archive_create":false, "archive_edit":false, "archive_delete":false});
                                    busy.set(true);
                                    spawn(async move {
                                        match submit_forensic_access(&csrf, payload).await {
                                            Ok(result) => { notice.set(Some((true, result.message))); reload.set(reload() + 1); revoke_target.set(None); }
                                            Err(message) => notice.set(Some((false, message))),
                                        }
                                        busy.set(false);
                                    });
                                }
                            }, "Ya, cabut akses" }
                            Button { button_type: "button", variant: ButtonVariant::Outline, disabled: busy(), onclick: move |_| revoke_target.set(None), "Batal" }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn ForensicPermissionGroup(
    title: &'static str,
    all: bool,
    own: bool,
    create: bool,
    edit: bool,
    delete: bool,
    on_all: EventHandler<bool>,
    on_own: EventHandler<bool>,
    on_create: EventHandler<bool>,
    on_edit: EventHandler<bool>,
    on_delete: EventHandler<bool>,
) -> Element {
    rsx! {
        section { class: "pharmacy-sales-entry",
            h3 { "{title}" }
            ForensicPermissionToggle { label: "Bisa melihat semua", checked: all, onchange: on_all }
            ForensicPermissionToggle { label: "Hanya melihat data sendiri", checked: own, onchange: on_own }
            ForensicPermissionToggle { label: "Bisa menginput", checked: create, onchange: on_create }
            ForensicPermissionToggle { label: "Bisa mengedit", checked: edit, onchange: on_edit }
            ForensicPermissionToggle { label: "Bisa menghapus", checked: delete, onchange: on_delete }
        }
    }
}

fn forensic_grant_summary(grant: &ForensicGrant) -> String {
    let mut pages = Vec::new();
    if grant.can_view_forensic_medics {
        pages.push("List Medis");
    }
    if grant.can_view_all || grant.can_view_own || grant.can_create || grant.can_edit || grant.can_delete {
        pages.push("Rekam Medis Private");
    }
    if grant.patients_view_all
        || grant.patients_view_own
        || grant.patients_create
        || grant.patients_edit
        || grant.patients_delete
    {
        pages.push("Data Pasien Private");
    }
    if grant.visum_view_all || grant.visum_view_own || grant.visum_create || grant.visum_edit || grant.visum_delete {
        pages.push("Hasil Visum");
    }
    if grant.archive_view_all
        || grant.archive_view_own
        || grant.archive_create
        || grant.archive_edit
        || grant.archive_delete
    {
        pages.push("Arsip Forensic");
    }
    pages.join(", ")
}

#[derive(Clone, Deserialize, PartialEq)]
struct PrivatePatientResponse {
    summary: PrivatePatientSummary,
    cases: Vec<PrivatePatientEntry>,
    page: i64,
    per_page: i64,
    can_view_all: bool,
    can_create: bool,
    can_edit: bool,
    can_delete: bool,
}

#[derive(Clone, Deserialize, PartialEq)]
struct PrivatePatientSummary {
    total: i64,
    active: i64,
    sealed: i64,
    archived: i64,
}

#[derive(Clone, Deserialize, PartialEq)]
struct PrivatePatientEntry {
    id: i64,
    case_code: String,
    patient_name: String,
    medical_record_no: Option<String>,
    case_type: String,
    incident_date: String,
    incident_location: String,
    confidentiality_level: String,
    status: String,
    notes: Option<String>,
    created_by: i64,
    created_by_name: String,
    created_at: String,
    linked_record_code: Option<String>,
    linked_record_name: Option<String>,
    linked_record_citizen_id: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct PrivatePatientHistoryEntry {
    action: String,
    actor_name_snapshot: Option<String>,
    notes: Option<String>,
    created_at: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct PrivatePatientDetailResponse {
    case: PrivatePatientEntry,
    history: Vec<PrivatePatientHistoryEntry>,
    can_view_history: bool,
    can_edit: bool,
    can_delete: bool,
}

#[derive(Clone, Deserialize, PartialEq)]
struct PrivateMedicalRecordCandidate {
    id: i64,
    record_code: Option<String>,
    patient_name: Option<String>,
    patient_citizen_id: Option<String>,
}

#[derive(Clone, Deserialize)]
struct PrivatePatientActionResponse {
    success: bool,
    message: String,
}

async fn load_private_patients(page: i64) -> Result<PrivatePatientResponse, String> {
    let path = format!("/api/ui/forensic-private-patients?page={page}");
    let response = Request::get(&path)
        .send()
        .await
        .map_err(|_| "Daftar Data Pasien Private gagal dimuat.".to_owned())?;
    if !response.ok() {
        return Err("Akses Data Pasien Private ditolak atau data belum tersedia.".to_owned());
    }
    response
        .json::<PrivatePatientResponse>()
        .await
        .map_err(|_| "Respons Data Pasien Private tidak valid.".to_owned())
}

async fn search_private_records(query: String) -> Result<Vec<PrivateMedicalRecordCandidate>, String> {
    let path = format!(
        "/ajax/search_private_medical_records.php?q={}",
        encode_query_component(&query)
    );
    let response = Request::get(&path)
        .send()
        .await
        .map_err(|_| "Pencarian rekam medis private gagal.".to_owned())?;
    if !response.ok() {
        return Err("Akses pencarian rekam medis private ditolak.".to_owned());
    }
    response
        .json::<Vec<PrivateMedicalRecordCandidate>>()
        .await
        .map_err(|_| "Respons pencarian rekam medis private tidak valid.".to_owned())
}

async fn load_private_patient_detail(case_id: i64) -> Result<PrivatePatientDetailResponse, String> {
    let path = format!("/api/ui/forensic-private-patients/{case_id}");
    let response = Request::get(&path)
        .send()
        .await
        .map_err(|_| "Detail kasus forensic gagal dimuat.".to_owned())?;
    if !response.ok() {
        return Err("Detail kasus forensic tidak dapat dibuka.".to_owned());
    }
    response
        .json::<PrivatePatientDetailResponse>()
        .await
        .map_err(|_| "Respons detail kasus forensic tidak valid.".to_owned())
}

async fn submit_private_patient(csrf: &str, body: serde_json::Value) -> Result<PrivatePatientActionResponse, String> {
    let request = Request::post("/api/ui/forensic-private-patients")
        .header("X-CSRF-TOKEN", csrf)
        .json(&body)
        .map_err(|_| "Permintaan perubahan kasus tidak valid.".to_owned())?;
    let response = request
        .send()
        .await
        .map_err(|_| "Koneksi perubahan kasus gagal.".to_owned())?;
    let result = response
        .json::<PrivatePatientActionResponse>()
        .await
        .map_err(|_| "Respons perubahan kasus tidak valid.".to_owned())?;
    if !response.ok() || !result.success {
        return Err(result.message);
    }
    Ok(result)
}

#[component]
fn ForensicPrivatePatientsPage() -> Element {
    let mut reload = use_signal(|| 0_u64);
    let mut page = use_signal(|| 1_i64);
    let data = use_resource(move || {
        let _generation = reload();
        load_private_patients(page())
    });
    let csrf = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let csrf = csrf
        .read()
        .as_ref()
        .and_then(|value| value.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let mut record_query = use_signal(String::new);
    let record_results = use_resource(move || {
        let query = record_query.read().trim().to_owned();
        async move {
            if query.chars().count() < 2 {
                Ok(Vec::new())
            } else {
                TimeoutFuture::new(250).await;
                search_private_records(query).await
            }
        }
    });
    let mut selected_record = use_signal(|| None::<PrivateMedicalRecordCandidate>);
    let mut case_type = use_signal(String::new);
    let mut incident_date = use_signal(String::new);
    let mut incident_location = use_signal(String::new);
    let mut confidentiality = use_signal(|| "confidential".to_owned());
    let mut new_status = use_signal(|| "draft".to_owned());
    let mut notes = use_signal(String::new);
    let mut selected_case_id = use_signal(|| None::<i64>);
    let detail = use_resource(move || {
        let case_id = selected_case_id();
        async move {
            match case_id {
                Some(case_id) => Some(load_private_patient_detail(case_id).await),
                None => None,
            }
        }
    });
    let mut busy = use_signal(|| false);
    let mut notice = use_signal(|| None::<(bool, String)>);
    let mut revoke_target = use_signal(|| None::<PrivatePatientEntry>);
    let create_csrf = csrf.clone();
    let status_csrf = csrf.clone();
    let delete_csrf = csrf.clone();

    rsx! {
        document::Title { "Data Pasien Private" }
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            section { class: "content-card inbox-page",
                header { class: "content-header",
                    div {
                        p { class: "login-eyebrow", "EMS2 • FORENSIC" }
                        h1 { "Data Pasien Private" }
                        p { class: "content-copy", "Pencatatan dan monitoring kasus forensic dengan scope akses per medis." }
                    }
                    nav { class: "inbox-page-actions",
                        a { class: "nav-link", href: "/dashboard", "Dashboard" }
                        Button { button_type: "button", variant: ButtonVariant::Outline, disabled: busy(), onclick: move |_| reload.set(reload() + 1), "Muat ulang" }
                    }
                }
                if let Some((success, message)) = notice.read().as_ref() {
                    p { class: if *success { "notice notice--success" } else { "notice notice--error" }, role: "status", "{message}" }
                }
                if data.read().is_none() { p { "Memuat data kasus…" } }
                if let Some(Err(message)) = data.read().as_ref() {
                    p { class: "notice notice--error", role: "alert", "{message}" }
                }
                if let Some(Ok(value)) = data.read().as_ref() {
                    div { class: "private-patient-summary",
                        article { class: "private-patient-stat", span { "Total Kasus" } strong { "{value.summary.total}" } }
                        article { class: "private-patient-stat", span { "Kasus Aktif" } strong { "{value.summary.active}" } }
                        article { class: "private-patient-stat", span { "Level Sealed" } strong { "{value.summary.sealed}" } }
                        article { class: "private-patient-stat", span { "Arsip Kasus" } strong { "{value.summary.archived}" } }
                    }
                    if value.can_create {
                        section { class: "pharmacy-sales-entry private-patient-create",
                            h2 { "Input Kasus Private" }
                            p { class: "content-copy", "Data identitas pasien akan disalin dari rekam medis private yang dipilih." }
                            label { class: "field",
                                span { "No. Rekam Medis" }
                                input { r#type: "search", autocomplete: "off", placeholder: "Ketik nama, citizen ID, atau nomor rekam medis", value: "{record_query}", disabled: busy(), oninput: move |event| { record_query.set(event.value()); selected_record.set(None); } }
                            }
                            if let Some(record) = selected_record.read().as_ref() {
                                p { class: "notice notice--success", role: "status", "Dipilih: {record.record_code.as_deref().unwrap_or_default()} • {record.patient_name.as_deref().unwrap_or_default()}" }
                            }
                            if let Some(Ok(candidates)) = record_results.read().as_ref() {
                                if selected_record().is_none() && !candidates.is_empty() {
                                    div { class: "private-patient-search-results",
                                        for candidate in candidates.iter() {
                                            Button { key: "{candidate.id}", button_type: "button", variant: ButtonVariant::Outline,
                                                onclick: { let candidate = candidate.clone(); move |_| { record_query.set(candidate.record_code.clone().unwrap_or_default()); selected_record.set(Some(candidate.clone())); } },
                                                "{candidate.record_code.as_deref().unwrap_or_default()} • {candidate.patient_name.as_deref().unwrap_or_default()} • {candidate.patient_citizen_id.as_deref().unwrap_or_default()}"
                                            }
                                        }
                                    }
                                }
                            }
                            div { class: "forensic-patient-form-grid",
                                label { class: "field", span { "Jenis Kasus" }, input { maxlength: "120", required: true, value: "{case_type}", oninput: move |event| case_type.set(event.value()) } }
                                label { class: "field", span { "Tanggal Kejadian" }, input { r#type: "date", required: true, value: "{incident_date}", oninput: move |event| incident_date.set(event.value()) } }
                                label { class: "field", span { "Lokasi Kejadian" }, input { maxlength: "180", required: true, value: "{incident_location}", oninput: move |event| incident_location.set(event.value()) } }
                                label { class: "field", span { "Level Kerahasiaan" }, select { value: "{confidentiality}", onchange: move |event| confidentiality.set(event.value()), option { value: "confidential", "Confidential" } option { value: "restricted", "Restricted" } option { value: "sealed", "Sealed" } } }
                                label { class: "field", span { "Status Kasus" }, select { value: "{new_status}", onchange: move |event| new_status.set(event.value()), option { value: "draft", "Draft" } option { value: "active", "Active" } option { value: "closed", "Closed" } option { value: "archived", "Archived" } } }
                            }
                            label { class: "field", span { "Catatan" }, textarea { rows: "3", maxlength: "10000", value: "{notes}", oninput: move |event| notes.set(event.value()) } }
                            Button { button_type: "button", disabled: busy() || csrf.is_empty() || selected_record().is_none(), onclick: move |_| {
                                let Some(record) = selected_record() else { return; };
                                let csrf = create_csrf.clone();
                                let body = serde_json::json!({"action":"save_private_patient", "medical_record_id":record.id, "case_type":case_type(), "incident_date":incident_date(), "incident_location":incident_location(), "confidentiality_level":confidentiality(), "status":new_status(), "notes":notes()});
                                busy.set(true);
                                notice.set(None);
                                spawn(async move {
                                    match submit_private_patient(&csrf, body).await {
                                        Ok(result) => { notice.set(Some((true, result.message))); record_query.set(String::new()); selected_record.set(None); case_type.set(String::new()); incident_date.set(String::new()); incident_location.set(String::new()); notes.set(String::new()); page.set(1); reload.set(reload() + 1); }
                                        Err(message) => notice.set(Some((false, message))),
                                    }
                                    busy.set(false);
                                });
                            }, "Simpan Kasus" }
                        }
                    }
                    section { class: "pharmacy-sales-entry",
                        h2 { "Daftar Kasus Forensic" }
                        p { class: "content-copy", if value.can_view_all { "Menampilkan kasus sesuai izin lihat semua." } else { "Menampilkan kasus yang Anda input sendiri." } }
                        if value.cases.is_empty() { p { class: "content-copy", "Tidak ada kasus dalam cakupan akses Anda." } }
                        else {
                            div { class: "private-patient-table-wrap",
                                table { class: "private-patient-table",
                                    thead { tr { th { "Kode" } th { "Pasien" } th { "Kasus" } th { "Kerahasiaan" } th { "Status" } th { "Aksi" } } }
                                    tbody {
                                        for case in value.cases.iter() {
                                            tr { key: "{case.id}",
                                                td { strong { "{case.case_code}" } small { "{case.incident_date}" } }
                                                td { strong { "{case.patient_name}" } small { "{case.linked_record_code.as_deref().or(case.medical_record_no.as_deref()).unwrap_or_default()}" } }
                                                td { strong { "{case.case_type}" } small { "{case.incident_location}" } }
                                                td { "{case.confidentiality_level}" }
                                                td { "{case.status}" }
                                                td { class: "private-patient-actions",
                                                    Button { button_type: "button", variant: ButtonVariant::Outline, onclick: { let case_id = case.id; move |_| selected_case_id.set(Some(case_id)) }, "Detail" }
                                                    if value.can_edit {
                                                        select { aria_label: "Perbarui status kasus {case.case_code}", value: "{case.status}", disabled: busy(), onchange: {
                                                            let case_id = case.id;
                                                            let csrf = status_csrf.clone();
                                                            move |event| {
                                                                let status = event.value();
                                                                let body = serde_json::json!({"action":"update_case_status", "case_id":case_id, "status":status});
                                                                let csrf = csrf.clone();
                                                                busy.set(true);
                                                                spawn(async move {
                                                                    match submit_private_patient(&csrf, body).await {
                                                                        Ok(result) => { notice.set(Some((true, result.message))); reload.set(reload() + 1); }
                                                                        Err(message) => notice.set(Some((false, message))),
                                                                    }
                                                                    busy.set(false);
                                                                });
                                                            }
                                                        },
                                                            option { value: "draft", "Draft" } option { value: "active", "Active" } option { value: "closed", "Closed" } option { value: "archived", "Archived" }
                                                        }
                                                    }
                                                    if value.can_delete {
                                                        Button { button_type: "button", variant: ButtonVariant::Destructive, disabled: busy(), onclick: { let case = case.clone(); move |_| revoke_target.set(Some(case.clone())) }, "Hapus" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        div { class: "private-patient-pagination",
                            Button { button_type: "button", variant: ButtonVariant::Outline, disabled: busy() || page() <= 1, onclick: move |_| page.set((page() - 1).max(1)), "Sebelumnya" }
                            span { "Halaman {value.page}" }
                            Button { button_type: "button", variant: ButtonVariant::Outline, disabled: busy() || value.summary.total <= page() * value.per_page, onclick: move |_| page.set(page() + 1), "Berikutnya" }
                        }
                    }
                    if let Some(Some(Ok(detail))) = detail.read().as_ref() {
                        div { class: "consumer-identity-overlay", role: "dialog", "aria-modal": "true",
                            section { class: "consumer-identity-modal inbox-modal",
                                header { class: "content-header",
                                    div { p { class: "login-eyebrow", "FORENSIC • DETAIL" } h2 { "{detail.case.case_code}" } p { class: "content-copy", "Detail kasus hanya tersedia sesuai cakupan akses." } }
                                    Button { button_type: "button", variant: ButtonVariant::Outline, onclick: move |_| selected_case_id.set(None), "Tutup" }
                                }
                                div { class: "private-patient-detail-grid",
                                    DashboardValue { label: "Nama Pasien", value: detail.case.patient_name.clone() }
                                    DashboardValue { label: "Rekam Medis", value: detail.case.linked_record_code.clone().or(detail.case.medical_record_no.clone()).unwrap_or_else(|| "-".to_owned()) }
                                    DashboardValue { label: "Citizen ID", value: detail.case.linked_record_citizen_id.clone().unwrap_or_else(|| "-".to_owned()) }
                                    DashboardValue { label: "Jenis Kasus", value: detail.case.case_type.clone() }
                                    DashboardValue { label: "Tanggal Kejadian", value: detail.case.incident_date.clone() }
                                    DashboardValue { label: "Lokasi", value: detail.case.incident_location.clone() }
                                    DashboardValue { label: "Kerahasiaan", value: detail.case.confidentiality_level.clone() }
                                    DashboardValue { label: "Status", value: detail.case.status.clone() }
                                    DashboardValue { label: "Nama Rekam Medis", value: detail.case.linked_record_name.clone().unwrap_or_else(|| "-".to_owned()) }
                                    DashboardValue { label: "Dibuat oleh", value: detail.case.created_by_name.clone() }
                                    DashboardValue { label: "Waktu input", value: detail.case.created_at.clone() }
                                }
                                section { class: "pharmacy-sales-entry",
                                    h3 { "Catatan" }
                                    p { class: "private-patient-notes", "{detail.case.notes.as_deref().filter(|text| !text.trim().is_empty()).unwrap_or_default()}" }
                                }
                                if detail.can_view_history {
                                    section { class: "pharmacy-sales-entry",
                                        h3 { "History / Log Aktivitas" }
                                        if detail.history.is_empty() { p { class: "content-copy", "Belum ada aktivitas tercatat." } }
                                        else { ul { class: "private-patient-history", for log in detail.history.iter() { li { strong { "{log.action}" } " oleh {log.actor_name_snapshot.as_deref().unwrap_or_default()} • {log.created_at}" if let Some(text) = log.notes.as_deref() { p { "{text}" } } } } } }
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(Some(Err(message))) = detail.read().as_ref() {
                    div { class: "consumer-identity-overlay", role: "dialog", "aria-modal": "true",
                        section { class: "consumer-identity-modal",
                            p { class: "notice notice--error", role: "alert", "{message}" }
                            Button { button_type: "button", variant: ButtonVariant::Outline, onclick: move |_| selected_case_id.set(None), "Tutup" }
                        }
                    }
                }
                if let Some(target) = revoke_target.read().as_ref() {
                    div { class: "consumer-identity-overlay", role: "alertdialog", "aria-modal": "true",
                        section { class: "consumer-identity-modal",
                            h2 { "Hapus kasus {target.case_code}?" }
                            p { class: "content-copy", "Kasus beserta tautan visum terkait akan dihapus permanen." }
                            div { class: "inbox-page-actions",
                                Button { button_type: "button", variant: ButtonVariant::Destructive, disabled: busy() || csrf.is_empty(), onclick: {
                                    let case_id = target.id;
                                    let csrf = delete_csrf.clone();
                                    move |_| {
                                        let csrf = csrf.clone();
                                        let body = serde_json::json!({"action":"delete_private_patient", "case_id":case_id});
                                        busy.set(true);
                                        spawn(async move {
                                            match submit_private_patient(&csrf, body).await {
                                                Ok(result) => { notice.set(Some((true, result.message))); revoke_target.set(None); page.set(1); reload.set(reload() + 1); }
                                                Err(message) => notice.set(Some((false, message))),
                                            }
                                            busy.set(false);
                                        });
                                    }
                                }, "Konfirmasi hapus" }
                                Button { button_type: "button", variant: ButtonVariant::Outline, disabled: busy(), onclick: move |_| revoke_target.set(None), "Batal" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[derive(Clone, Deserialize, PartialEq)]
struct ProfileDocumentsData {
    documents: Vec<ProfileDocumentSummary>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct AccountProfileData {
    full_name: String,
    citizen_id: Option<String>,
    no_hp_ic: Option<String>,
    jenis_kelamin: Option<String>,
    batch: Option<i32>,
    tanggal_masuk: Option<String>,
    tanggal_lahir_ic: Option<String>,
    specialist_degrees: Option<String>,
    position: Option<String>,
    has_file_ktp: bool,
    has_file_skb: bool,
    has_file_kta: bool,
    has_file_kontrak_kerja: bool,
    has_staff_code: bool,
}

#[derive(Clone, Deserialize, PartialEq)]
struct ProfileDocumentSummary {
    field: String,
    label: String,
    file_name: String,
    preview_url: String,
    download_url: String,
}

#[component]
fn ProfileDocumentsPage() -> Element {
    let documents = use_resource(|| load_json::<ProfileDocumentsData>("/api/ui/profile-documents"));
    let account_profile = use_resource(|| load_json::<AccountProfileData>("/api/ui/account-profile"));
    let mut current_pin = use_signal(String::new);
    let mut new_pin = use_signal(String::new);
    let mut confirm_pin = use_signal(String::new);
    let csrf_token = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });

    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            section { class: "content-card",
                p { class: "login-eyebrow", "EMS2 • AKUN" }
                h1 { "Dokumen akun" }
                p { class: "content-copy", "Pratinjau dan unduh dokumen yang tersimpan pada akun Anda." }
                a { class: "nav-link", href: "/dashboard", "Kembali ke dashboard" }
                h2 { "Informasi akun" }
                match account_profile.read().as_ref() {
                    None => rsx! { p { "Memuat profil…" } },
                    Some(Err(_)) => rsx! { p { class: "notice notice--error", role: "alert", "Profil akun belum dapat dimuat." } },
                    Some(Ok(profile)) => rsx! {
                        form { class: "registration-form", method: "post", action: "/account/profile", enctype: "multipart/form-data",
                            input { name: "_token", r#type: "hidden", value: "{csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default()}" }
                            label { class: "field", "Nama medis"
                                input { name: "full_name", value: "{profile.full_name}", required: true, maxlength: "100" }
                            }
                            label { class: "field", "Citizen ID"
                                input { name: "citizen_id", value: "{profile.citizen_id.as_deref().unwrap_or_default()}", required: true, minlength: "6", maxlength: "30", pattern: "[A-Za-z0-9]+", autocapitalize: "characters" }
                            }
                            label { class: "field", "No HP IC"
                                input { name: "no_hp_ic", value: "{profile.no_hp_ic.as_deref().unwrap_or_default()}", required: true, maxlength: "20", inputmode: "numeric" }
                            }
                            label { class: "field", "Jenis kelamin"
                                select { name: "jenis_kelamin", required: true,
                                    option { value: "", "Pilih" }
                                    option { value: "Laki-laki", selected: profile.jenis_kelamin.as_deref() == Some("Laki-laki"), "Laki-laki" }
                                    option { value: "Perempuan", selected: profile.jenis_kelamin.as_deref() == Some("Perempuan"), "Perempuan" }
                                }
                            }
                            label { class: "field", "Batch"
                                if profile.has_staff_code || profile.batch.is_some_and(|batch| batch > 0) {
                                    input { r#type: "number", value: "{profile.batch.unwrap_or_default()}", disabled: true }
                                    p { class: "upload-note", "Batch terkunci karena kode medis sudah dibuat." }
                                } else {
                                    input { name: "batch", r#type: "number", min: "1", max: "26", required: true }
                                }
                            }
                            label { class: "field", "Tanggal masuk"
                                input { name: "tanggal_masuk", r#type: "date", value: "{profile.tanggal_masuk.as_deref().unwrap_or_default()}", required: true }
                            }
                            label { class: "field", "Tanggal lahir IC sesuai KTP"
                                input { name: "tanggal_lahir_ic", r#type: "date", value: "{profile.tanggal_lahir_ic.as_deref().unwrap_or_default()}", required: true }
                            }
                            if is_specialist_position(profile.position.as_deref()) {
                                label { class: "field", "Gelar spesialis"
                                    input { name: "specialist_degrees", value: "{profile.specialist_degrees.as_deref().unwrap_or_default()}", required: true, maxlength: "255", placeholder: "Sp. B, Sp. OG" }
                                }
                            }
                            label { class: "upload-field", "KTP (JPG/PNG)"
                                if profile.has_file_ktp { " • opsional, pilih untuk mengganti" } else { " • wajib" }
                                input { name: "file_ktp", r#type: "file", accept: "image/jpeg,image/png", required: !profile.has_file_ktp }
                            }
                            label { class: "upload-field", "SKB (JPG/PNG)"
                                if profile.has_file_skb { " • opsional, pilih untuk mengganti" } else { " • wajib" }
                                input { name: "file_skb", r#type: "file", accept: "image/jpeg,image/png", required: !profile.has_file_skb }
                            }
                            label { class: "upload-field", "KTA (JPG/PNG)"
                                if profile.has_file_kta { " • opsional, pilih untuk mengganti" } else { " • wajib" }
                                input { name: "file_kta", r#type: "file", accept: "image/jpeg,image/png", required: !profile.has_file_kta }
                            }
                            if !is_trainee_position(profile.position.as_deref()) {
                                label { class: "upload-field", "Kontrak kerja (JPG/PNG)"
                                    if profile.has_file_kontrak_kerja { " • opsional, pilih untuk mengganti" } else { " • wajib" }
                                    input { name: "file_kontrak_kerja", r#type: "file", accept: "image/jpeg,image/png", required: !profile.has_file_kontrak_kerja }
                                }
                            }
                            p { class: "upload-note", "Setiap file maksimal 1 MB. Path privat tidak dikirim ke browser." }
                            Button { button_type: "submit", variant: ButtonVariant::Default, "Simpan profil" }
                        }
                    },
                }
                h2 { "Ganti PIN" }
                p { class: "content-copy", "Masukkan PIN lama, lalu PIN baru 4 angka dan konfirmasinya." }
                form { class: "registration-form", method: "post", action: "/account/pin",
                    input { name: "_token", r#type: "hidden", value: "{csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default()}" }
                    label { class: "field", "PIN lama"
                        input { name: "current_pin", r#type: "password", inputmode: "numeric", pattern: FOUR_DIGIT_PIN_PATTERN, minlength: "4", maxlength: "4", autocomplete: "current-password", required: true,
                            value: "{current_pin.read()}", oninput: move |event| current_pin.set(four_digit_pin(&event.value())) }
                    }
                    label { class: "field", "PIN baru"
                        input { name: "new_pin", r#type: "password", inputmode: "numeric", pattern: FOUR_DIGIT_PIN_PATTERN, minlength: "4", maxlength: "4", autocomplete: "new-password", required: true,
                            value: "{new_pin.read()}", oninput: move |event| new_pin.set(four_digit_pin(&event.value())) }
                    }
                    label { class: "field", "Konfirmasi PIN baru"
                        input { name: "confirm_pin", r#type: "password", inputmode: "numeric", pattern: FOUR_DIGIT_PIN_PATTERN, minlength: "4", maxlength: "4", autocomplete: "new-password", required: true,
                            value: "{confirm_pin.read()}", oninput: move |event| confirm_pin.set(four_digit_pin(&event.value())) }
                    }
                    Button { button_type: "submit", variant: ButtonVariant::Default, "Simpan PIN" }
                }
                match documents.read().as_ref() {
                    None => rsx! { p { "Memuat dokumen…" } },
                    Some(Err(_)) => rsx! { p { class: "notice notice--error", role: "alert", "Dokumen belum dapat dimuat." } },
                    Some(Ok(data)) => rsx! {
                        for document in &data.documents {
                            article { class: "content-card leave-request-entry",
                                h2 { "{document.label}" }
                                p { class: "content-copy", "{document.file_name}" }
                                div { class: "dashboard-nav",
                                    a { class: "nav-link", href: "{document.preview_url}", target: "_blank", rel: "noopener", "Pratinjau" }
                                    a { class: "nav-link", href: "{document.download_url}", "Unduh" }
                                }
                            }
                        }
                        if data.documents.is_empty() { p { "Belum ada dokumen pada akun ini." } }
                    },
                }
            }
        }
    }
}

fn is_specialist_position(position: Option<&str>) -> bool {
    matches!(
        position.unwrap_or_default().trim().to_ascii_lowercase().as_str(),
        "specialist" | "specialist doctor" | "dokter spesialis" | "dr spesialis"
    )
}

fn is_trainee_position(position: Option<&str>) -> bool {
    matches!(
        position.unwrap_or_default().trim().to_ascii_lowercase().as_str(),
        "trainee" | "training"
    )
}

#[derive(Clone, Deserialize, PartialEq)]
struct LeaveRequestsData {
    cuti: Vec<CutiRequestSummary>,
    resign: Vec<ResignRequestSummary>,
    can_approve: bool,
    can_view_history: bool,
    pending_cuti: Vec<PendingCutiRequest>,
    pending_resign: Vec<PendingResignRequest>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct LeaveTrackingData {
    users: Vec<LeaveTrackingUser>,
    batches: Vec<i32>,
    stats: LeaveTrackingStats,
    can_view_history: bool,
}

#[derive(Clone, Deserialize, PartialEq)]
struct LeaveTrackingStats {
    total: usize,
    active: usize,
    on_cuti: usize,
    resigned: usize,
}

#[derive(Clone, Deserialize, PartialEq)]
struct LeaveTrackingUser {
    id: i64,
    full_name: String,
    role: String,
    position: Option<String>,
    batch: Option<i32>,
    is_active: bool,
    cuti_start_date: Option<String>,
    cuti_end_date: Option<String>,
    cuti_days_total: Option<i32>,
    cuti_period_status: String,
    resign_reason: Option<String>,
    latest_cuti_status: Option<String>,
    total_cuti_approved: i64,
    total_resign_approved: i64,
    can_return_early: bool,
}

#[derive(Clone, Deserialize, PartialEq)]
struct LeaveHistoryData {
    cuti: Vec<LeaveHistoryCuti>,
    resign: Vec<LeaveHistoryResign>,
    stats: LeaveHistoryStats,
    can_edit_status: bool,
}

#[derive(Clone, Deserialize, PartialEq)]
struct LeaveHistoryStats {
    total_requesters: usize,
    total_requests: usize,
    approved: usize,
    early_returns: usize,
}

#[derive(Clone, Deserialize, PartialEq)]
struct LeaveHistoryCuti {
    id: i64,
    request_code: Option<String>,
    full_name: String,
    division: Option<String>,
    position: Option<String>,
    start_date: String,
    end_date: String,
    days_total: i32,
    status: String,
    created_at: Option<String>,
    approved_by_name: Option<String>,
    rejection_reason: Option<String>,
    status_change_reason: Option<String>,
    status_changed_at: Option<String>,
    manager_approval_reply: Option<String>,
    is_early_return: bool,
    returned_effective_date: Option<String>,
    returned_by_name: Option<String>,
    days_used_after_return: Option<i32>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct LeaveHistoryResign {
    id: i64,
    request_code: Option<String>,
    full_name: String,
    division: Option<String>,
    position: Option<String>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    status: String,
    created_at: Option<String>,
    approved_by_name: Option<String>,
    rejection_reason: Option<String>,
    status_change_reason: Option<String>,
    status_changed_at: Option<String>,
}

async fn load_leave_tracking(endpoint: String) -> Result<LeaveTrackingData, String> {
    Request::get(&endpoint)
        .send()
        .await
        .map_err(|_| "Monitoring cuti belum dapat dimuat.".to_owned())?
        .json::<LeaveTrackingData>()
        .await
        .map_err(|_| "Monitoring cuti belum dapat dimuat.".to_owned())
}

#[derive(Clone, Deserialize, PartialEq)]
struct CutiRequestSummary {
    id: i64,
    request_code: Option<String>,
    start_date: String,
    end_date: String,
    days_total: i32,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    status: String,
    rejection_reason: Option<String>,
    manager_approval_reply: Option<String>,
    created_at: Option<String>,
    approved_by_name: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct ResignRequestSummary {
    id: i64,
    request_code: Option<String>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    status: String,
    rejection_reason: Option<String>,
    created_at: Option<String>,
    approved_by_name: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct LeaveRequestDetailResponse {
    success: bool,
    data: Option<LeaveRequestDetailData>,
    error: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct LeaveRequestDetailData {
    request_code: Option<String>,
    full_name: String,
    position: Option<String>,
    batch: Option<i32>,
    role: String,
    status: String,
    created_at: Option<String>,
    approved_by_name: Option<String>,
    approved_at: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    actual_end_date: Option<String>,
    actual_days_used: Option<i32>,
    days_total: Option<i32>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    manager_approval_reply: Option<String>,
    rejection_reason: Option<String>,
    status_change_reason: Option<String>,
    status_changed_at: Option<String>,
}

#[component]
fn LeaveRequestDetail(kind: String, id: i64) -> Element {
    let action = if kind == "resign" {
        "get_resign_detail"
    } else {
        "get_cuti_detail"
    };
    let endpoint = format!("/api/ui/leave-request-detail?action={action}&request_id={id}");
    let close_tab = if kind == "resign" { "resign" } else { "cuti" };
    let kind_label = close_tab;
    let detail = use_resource(move || {
        let endpoint = endpoint.clone();
        async move {
            Request::get(&endpoint)
                .send()
                .await
                .map_err(|_| "Detail pengajuan belum dapat dimuat.".to_owned())?
                .json::<LeaveRequestDetailResponse>()
                .await
                .map_err(|_| "Detail pengajuan belum dapat dimuat.".to_owned())
        }
    });

    rsx! {
        section { class: "content-card leave-request-entry",
            h2 { "Detail pengajuan {kind_label}" }
            a { class: "nav-link", href: "/hr/leave-requests?tab={close_tab}", "Tutup detail" }
            match detail.read().as_ref() {
                None => rsx! { p { "Memuat detail pengajuan…" } },
                Some(Err(_)) => rsx! { p { class: "notice notice--error", role: "alert", "Detail pengajuan tidak dapat dimuat." } },
                Some(Ok(response)) if response.success => match response.data.as_ref() {
                    Some(data) => {
                        let request_code = data.request_code.as_deref().unwrap_or("Pengajuan");
                        let position = data.position.as_deref().unwrap_or("-");
                        rsx! {
                            h3 { "{request_code}" }
                            p { "Pegawai: {data.full_name} · {position} · {data.role} · Batch {data.batch.unwrap_or_default()}" }
                            p { "Status: {data.status}" }
                            if let Some(date) = &data.created_at { p { "Diajukan: {date}" } }
                            if let Some(date) = &data.start_date { p { "Tanggal mulai: {date}" } }
                            if let Some(date) = &data.end_date { p { "Tanggal selesai: {date}" } }
                            if let Some(days) = data.days_total { p { "Durasi: {days} hari" } }
                            if let Some(date) = &data.actual_end_date { p { "Tanggal kembali aktual: {date}" } }
                            if let Some(days) = data.actual_days_used { p { "Hari cuti terpakai: {days}" } }
                            if let Some(reason) = &data.reason_ic { p { "Alasan IC: {reason}" } }
                            if let Some(reason) = &data.reason_ooc { p { "Alasan OOC: {reason}" } }
                            if let Some(approver) = &data.approved_by_name { p { "Diproses oleh: {approver}" } }
                            if let Some(date) = &data.approved_at { p { "Waktu persetujuan: {date}" } }
                            if let Some(reply) = &data.manager_approval_reply { p { "Balasan manager: {reply}" } }
                            if let Some(reason) = &data.rejection_reason { p { "Alasan penolakan: {reason}" } }
                            if let Some(reason) = &data.status_change_reason { p { "Alasan perubahan status: {reason}" } }
                            if let Some(date) = &data.status_changed_at { p { "Status diubah: {date}" } }
                        }
                    }
                    None => rsx! { p { class: "notice notice--error", role: "alert", "Detail pengajuan tidak tersedia." } },
                },
                Some(Ok(response)) => {
                    let error = response.error.as_deref().unwrap_or("Detail pengajuan tidak tersedia.");
                    rsx! { p { class: "notice notice--error", role: "alert", "{error}" } }
                },
            }
        }
    }
}

#[derive(Clone, Deserialize, PartialEq)]
struct PendingCutiRequest {
    id: i64,
    request_code: Option<String>,
    start_date: String,
    end_date: String,
    days_total: i32,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    created_at: Option<String>,
    full_name: String,
    position: Option<String>,
    role: String,
    batch: Option<i32>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct PendingResignRequest {
    id: i64,
    request_code: Option<String>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    created_at: Option<String>,
    full_name: String,
    position: Option<String>,
    role: String,
    batch: Option<i32>,
}

#[component]
fn LeaveRequestsPage() -> Element {
    let query = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .unwrap_or_default();
    let query_value = |key: &str| {
        query
            .split(['?', '&'])
            .filter_map(|part| part.split_once('='))
            .find_map(|(name, value)| (name == key).then(|| value.to_owned()))
    };
    let tab = query_value("tab")
        .filter(|tab| tab == "resign" || tab == "approval")
        .unwrap_or_else(|| "cuti".to_owned());
    let detail_kind = query_value("detail").filter(|kind| kind == "cuti" || kind == "resign");
    let detail_id = query_value("request_id")
        .and_then(|id| id.parse::<i64>().ok())
        .filter(|id| *id > 0);
    let requests = use_resource(|| load_json::<LeaveRequestsData>("/api/ui/leave-requests"));
    let csrf_token = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let error = page_message("ems2-error");
    let success = page_message("ems2-success");
    let token = csrf_token
        .read()
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let history = match requests.read().as_ref() {
        None => rsx! { p { "Memuat riwayat pengajuan…" } },
        Some(Err(_)) => rsx! { p { class: "notice notice--error", role: "alert", "Riwayat tidak dapat dimuat." } },
        Some(Ok(data)) if tab == "cuti" => rsx! { section {
            h2 { "Riwayat pengajuan cuti" }
            for request in &data.cuti {
                article { class: "content-card leave-request-entry",
                    h3 { "{request.request_code.as_deref().unwrap_or_default()}" }
                    p { "{request.start_date} – {request.end_date} • {request.days_total} hari • {request.status}" }
                    a { class: "nav-link", href: "/hr/leave-requests?tab=cuti&detail=cuti&request_id={request.id}", "Lihat detail" }
                    if let Some(date) = &request.created_at { p { class: "content-copy", "Diajukan {date}" } }
                    if let Some(reason) = &request.reason_ic { p { "Alasan IC: {reason}" } }
                    if let Some(reason) = &request.reason_ooc { p { "Alasan OOC: {reason}" } }
                    if let Some(reason) = &request.rejection_reason { p { class: "notice notice--error", "Alasan penolakan: {reason}" } }
                    if let Some(reply) = &request.manager_approval_reply { p { "Balasan manager: {reply}" } }
                    if let Some(approver) = &request.approved_by_name { p { "Diproses oleh {approver}" } }
                }
            }
            if data.cuti.is_empty() { p { "Belum ada pengajuan cuti." } }
        } },
        Some(Ok(data)) if tab == "approval" && data.can_approve => rsx! { section {
            h2 { "Persetujuan pengajuan" }
            h3 { "Pengajuan cuti menunggu" }
            for request in &data.pending_cuti {
                article { class: "content-card leave-request-entry",
                    h3 { "{request.request_code.as_deref().unwrap_or_default()} · {request.full_name}" }
                    p { "{request.start_date} – {request.end_date} • {request.days_total} hari" }
                    a { class: "nav-link", href: "/hr/leave-requests?tab=approval&detail=cuti&request_id={request.id}", "Lihat detail" }
                    p { class: "content-copy", "{request.position.as_deref().unwrap_or_default()} • {request.role} • Batch {request.batch.unwrap_or_default()}" }
                    if let Some(reason) = &request.reason_ic { p { "Alasan IC: {reason}" } }
                    if let Some(reason) = &request.reason_ooc { p { "Alasan OOC: {reason}" } }
                    form { class: "leave-request-form", method: "post", action: "/actions/leave-requests",
                        input { name: "_token", r#type: "hidden", value: "{token}" }
                        input { name: "action", r#type: "hidden", value: "approve_cuti" }
                        input { name: "request_id", r#type: "hidden", value: "{request.id}" }
                        label { class: "field", "Balasan persetujuan (minimal 20 karakter)"
                            textarea { name: "manager_approval_reply", required: true, minlength: "20", rows: "3" }
                        }
                        Button { button_type: "submit", size: ButtonSize::Lg, "Setujui cuti" }
                    }
                    form { class: "leave-request-form", method: "post", action: "/actions/leave-requests",
                        input { name: "_token", r#type: "hidden", value: "{token}" }
                        input { name: "action", r#type: "hidden", value: "reject_cuti" }
                        input { name: "request_id", r#type: "hidden", value: "{request.id}" }
                        label { class: "field", "Alasan penolakan"
                            textarea { name: "rejection_reason", required: true, rows: "2" }
                        }
                        Button { button_type: "submit", variant: ButtonVariant::Warning, "Tolak cuti" }
                    }
                }
            }
            if data.pending_cuti.is_empty() { p { "Tidak ada pengajuan cuti yang menunggu." } }
            h3 { "Pengajuan resign menunggu" }
            for request in &data.pending_resign {
                article { class: "content-card leave-request-entry",
                    h3 { "{request.request_code.as_deref().unwrap_or_default()} · {request.full_name}" }
                    a { class: "nav-link", href: "/hr/leave-requests?tab=approval&detail=resign&request_id={request.id}", "Lihat detail" }
                    p { class: "content-copy", "{request.position.as_deref().unwrap_or_default()} • {request.role} • Batch {request.batch.unwrap_or_default()}" }
                    if let Some(reason) = &request.reason_ic { p { "Alasan IC: {reason}" } }
                    if let Some(reason) = &request.reason_ooc { p { "Alasan OOC: {reason}" } }
                    form { class: "leave-request-form", method: "post", action: "/actions/leave-requests",
                        input { name: "_token", r#type: "hidden", value: "{token}" }
                        input { name: "action", r#type: "hidden", value: "approve_resign" }
                        input { name: "request_id", r#type: "hidden", value: "{request.id}" }
                        p { class: "notice notice--warning", "Persetujuan akan menonaktifkan akun dan mencabut token ingat perangkat." }
                        Button { button_type: "submit", variant: ButtonVariant::Warning, "Setujui resign" }
                    }
                    form { class: "leave-request-form", method: "post", action: "/actions/leave-requests",
                        input { name: "_token", r#type: "hidden", value: "{token}" }
                        input { name: "action", r#type: "hidden", value: "reject_resign" }
                        input { name: "request_id", r#type: "hidden", value: "{request.id}" }
                        label { class: "field", "Alasan penolakan"
                            textarea { name: "rejection_reason", required: true, rows: "2" }
                        }
                        Button { button_type: "submit", variant: ButtonVariant::Warning, "Tolak resign" }
                    }
                }
            }
            if data.pending_resign.is_empty() { p { "Tidak ada pengajuan resign yang menunggu." } }
        } },
        Some(Ok(data)) if tab == "approval" => {
            rsx! { p { class: "notice notice--error", role: "alert", "Anda tidak berwenang melihat antrean approval." } }
        }
        Some(Ok(data)) => rsx! { section {
            h2 { "Riwayat pengajuan resign" }
            for request in &data.resign {
                article { class: "content-card leave-request-entry",
                    h3 { "{request.request_code.as_deref().unwrap_or_default()}" }
                    p { "Status: {request.status}" }
                    a { class: "nav-link", href: "/hr/leave-requests?tab=resign&detail=resign&request_id={request.id}", "Lihat detail" }
                    if let Some(date) = &request.created_at { p { class: "content-copy", "Diajukan {date}" } }
                    if let Some(reason) = &request.reason_ic { p { "Alasan IC: {reason}" } }
                    if let Some(reason) = &request.reason_ooc { p { "Alasan OOC: {reason}" } }
                    if let Some(reason) = &request.rejection_reason { p { class: "notice notice--error", "Alasan penolakan: {reason}" } }
                    if let Some(approver) = &request.approved_by_name { p { "Diproses oleh {approver}" } }
                }
            }
            if data.resign.is_empty() { p { "Belum ada pengajuan resign." } }
        } },
    };

    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            section { class: "content-card",
                p { class: "login-eyebrow", "EMS2 • SUMBER DAYA MANUSIA" }
                h1 { "Pengajuan cuti dan resign" }
                    if requests.read().as_ref().and_then(|result| result.as_ref().ok()).is_some_and(|data| data.can_approve) {
                        a { class: "nav-link", href: "/hr/leave-tracking", "Monitoring cuti & resign" }
                    }
                    if requests.read().as_ref().and_then(|result| result.as_ref().ok()).is_some_and(|data| data.can_view_history) {
                        a { class: "nav-link", href: "/hr/leave-history", "History cuti & resign" }
                    }
                p { class: "content-copy", "Ajukan permohonan dan pantau status pengajuan Anda." }
                a { class: "nav-link", href: "/dashboard", "Kembali ke dashboard" }
                if let Some(message) = &error { p { class: "notice notice--error", role: "alert", "{message}" } }
                if let Some(message) = &success { p { class: "notice notice--success", role: "status", "{message}" } }
                nav { class: "dashboard-nav", "aria-label": "Jenis pengajuan",
                    a { class: "nav-link", href: "/hr/leave-requests?tab=cuti", "Pengajuan cuti" }
                    a { class: "nav-link", href: "/hr/leave-requests?tab=resign", "Pengajuan resign" }
                    if let Some(Ok(data)) = requests.read().as_ref() {
                        if data.can_approve { a { class: "nav-link", href: "/hr/leave-requests?tab=approval", "Persetujuan manager" } }
                    }
                }
                if let (Some(kind), Some(id)) = (&detail_kind, detail_id) {
                    LeaveRequestDetail { kind: kind.clone(), id }
                }
                if tab == "cuti" {
                    form { class: "login-form leave-request-form", method: "post", action: "/actions/leave-requests",
                        input { name: "_token", r#type: "hidden", value: "{token}" }
                        input { name: "csrf_token", r#type: "hidden", value: "{token}" }
                        input { name: "action", r#type: "hidden", value: "submit_cuti" }
                        label { class: "field", "Tanggal mulai cuti"
                            input { name: "start_date", r#type: "date", required: true }
                        }
                        label { class: "field", "Tanggal selesai cuti"
                            input { name: "end_date", r#type: "date", required: true }
                        }
                        label { class: "field", "Alasan IC (In Character)"
                            textarea { name: "reason_ic", required: true, rows: "3" }
                        }
                        label { class: "field", "Alasan OOC (Out of Character)"
                            textarea { name: "reason_ooc", required: true, rows: "3" }
                        }
                        Button { button_type: "submit", size: ButtonSize::Lg, "Ajukan cuti" }
                    }
                } else if tab == "resign" {
                    form { class: "login-form leave-request-form", method: "post", action: "/actions/leave-requests",
                        input { name: "_token", r#type: "hidden", value: "{token}" }
                        input { name: "csrf_token", r#type: "hidden", value: "{token}" }
                        input { name: "action", r#type: "hidden", value: "submit_resign" }
                        label { class: "field", "Alasan IC (In Character)"
                            textarea { name: "reason_ic", required: true, rows: "3" }
                        }
                        label { class: "field", "Alasan OOC (Out of Character)"
                            textarea { name: "reason_ooc", required: true, rows: "3" }
                        }
                        p { class: "notice notice--warning", "Jika disetujui, akun Anda akan dinonaktifkan." }
                        Button { button_type: "submit", variant: ButtonVariant::Warning, size: ButtonSize::Lg, "Ajukan resign" }
                    }
                }
                {history}
            }
        }
    }
}

#[component]
fn LeaveTrackingPage() -> Element {
    let query = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .unwrap_or_default();
    let status = query
        .split(['?', '&'])
        .find_map(|part| part.strip_prefix("status="))
        .unwrap_or("all");
    let status = if matches!(status, "active" | "on_cuti" | "resigned") {
        status
    } else {
        "all"
    };
    let batch = query
        .split(['?', '&'])
        .find_map(|part| part.strip_prefix("batch="))
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|value| (1..=26).contains(value));
    let endpoint = match batch {
        Some(batch) => format!("/api/ui/leave-tracking?status={status}&batch={batch}"),
        None => format!("/api/ui/leave-tracking?status={status}"),
    };
    let data = use_resource(move || load_leave_tracking(endpoint.clone()));
    let csrf_token = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let token = csrf_token
        .read()
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let error = page_message("ems2-error");
    let success = page_message("ems2-success");

    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            section { class: "content-card",
                p { class: "login-eyebrow", "EMS2 • SUMBER DAYA MANUSIA" }
                h1 { "Monitoring cuti & resign" }
                p { class: "content-copy", "Pantau status seluruh pegawai, periode cuti, dan riwayat persetujuan." }
                nav { class: "dashboard-nav", "aria-label": "Sumber daya manusia",
                    a { class: "nav-link", href: "/hr/leave-requests?tab=approval", "Persetujuan pengajuan" }
                    a { class: "nav-link", href: "/hr/leave-requests", "Pengajuan saya" }
                }
                if let Some(message) = &error { p { class: "notice notice--error", role: "alert", "{message}" } }
                if let Some(message) = &success { p { class: "notice notice--success", role: "status", "{message}" } }
                match data.read().as_ref() {
                    None => rsx! { p { "Memuat monitoring pegawai…" } },
                    Some(Err(_)) => rsx! { p { class: "notice notice--error", role: "alert", "Monitoring tidak dapat dimuat atau akun tidak memiliki akses manager." } },
                    Some(Ok(data)) => rsx! {
                        if data.can_view_history {
                            a { class: "nav-link", href: "/hr/leave-history", "History cuti & resign" }
                        }
                        div { class: "data-grid",
                            DashboardValue { label: "Pegawai ditampilkan", value: data.stats.total.to_string() }
                            DashboardValue { label: "Aktif", value: data.stats.active.to_string() }
                            DashboardValue { label: "Sedang cuti", value: data.stats.on_cuti.to_string() }
                            DashboardValue { label: "Resigned", value: data.stats.resigned.to_string() }
                        }
                        form { class: "login-form", method: "get", action: "/hr/leave-tracking",
                            label { class: "field", "Status"
                                select { name: "status",
                                    option { value: "all", selected: status == "all", "Semua status" }
                                    option { value: "active", selected: status == "active", "Aktif" }
                                    option { value: "on_cuti", selected: status == "on_cuti", "Sedang cuti" }
                                    option { value: "resigned", selected: status == "resigned", "Resigned" }
                                }
                            }
                            label { class: "field", "Batch"
                                select { name: "batch",
                                    option { value: "all", selected: batch.is_none(), "Semua batch" }
                                    for item in &data.batches {
                                        option { value: "{item}", selected: batch == Some(*item), "Batch {item}" }
                                    }
                                }
                            }
                            Button { button_type: "submit", variant: ButtonVariant::Outline, "Terapkan filter" }
                        }
                        section {
                            h2 { "Daftar pegawai" }
                            for staff in &data.users {
                                article { class: "content-card leave-request-entry",
                                    h3 { "{staff.full_name}" }
                                    p { "{staff.position.as_deref().unwrap_or(\"Tidak ada posisi\")} · {staff.role} · Batch {staff.batch.unwrap_or_default()}" }
                                    if staff.is_active {
                                        p { "Status akun: Aktif" }
                                    } else {
                                        p { "Status akun: Resigned/nonaktif" }
                                    }
                                    if staff.cuti_period_status == "active" {
                                        p { "Sedang cuti: {staff.cuti_start_date.as_deref().unwrap_or(\"-\")} – {staff.cuti_end_date.as_deref().unwrap_or(\"-\")} · {staff.cuti_days_total.unwrap_or_default()} hari" }
                                    } else if staff.cuti_period_status == "scheduled" {
                                        p { "Cuti terjadwal: {staff.cuti_start_date.as_deref().unwrap_or(\"-\")} – {staff.cuti_end_date.as_deref().unwrap_or(\"-\")}" }
                                    } else {
                                        p { "Status cuti: {staff.cuti_period_status}" }
                                    }
                                    p { class: "content-copy", "Pengajuan cuti disetujui: {staff.total_cuti_approved} · Pengajuan resign disetujui: {staff.total_resign_approved}" }
                                    if let Some(reason) = &staff.resign_reason { p { "Catatan resign: {reason}" } }
                                    if staff.can_return_early {
                                        form { class: "leave-request-form", method: "post", action: "/actions/leave-tracking",
                                            input { name: "_token", r#type: "hidden", value: "{token}" }
                                            input { name: "action", r#type: "hidden", value: "return_cuti" }
                                            input { name: "user_id", r#type: "hidden", value: "{staff.id}" }
                                            Button { button_type: "submit", variant: ButtonVariant::Warning, "Konfirmasi kembali bekerja" }
                                        }
                                    }
                                }
                            }
                            if data.users.is_empty() { p { "Tidak ada pegawai untuk filter ini." } }
                        }
                    },
                }
            }
        }
    }
}

#[component]
fn LeaveHistoryPage() -> Element {
    let history = use_resource(|| load_json::<LeaveHistoryData>("/api/ui/leave-history"));
    let csrf_token = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let token = csrf_token
        .read()
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let error = page_message("ems2-error");
    let success = page_message("ems2-success");

    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            section { class: "content-card",
                p { class: "login-eyebrow", "EMS2 • SUMBER DAYA MANUSIA" }
                h1 { "History cuti & resign" }
                p { class: "content-copy", "Riwayat permohonan cuti medis, status, tanggal kembali kerja, dan alasan koreksi." }
                nav { class: "dashboard-nav", "aria-label": "Sumber daya manusia",
                    a { class: "nav-link", href: "/hr/leave-tracking", "Monitoring cuti" }
                    a { class: "nav-link", href: "/hr/leave-requests?tab=approval", "Persetujuan pengajuan" }
                }
                if let Some(message) = &error { p { class: "notice notice--error", role: "alert", "{message}" } }
                if let Some(message) = &success { p { class: "notice notice--success", role: "status", "{message}" } }
                match history.read().as_ref() {
                    None => rsx! { p { "Memuat history cuti dan resign…" } },
                    Some(Err(_)) => rsx! { p { class: "notice notice--error", role: "alert", "History tidak dapat dimuat atau akun tidak memiliki akses division." } },
                    Some(Ok(data)) => rsx! {
                        div { class: "data-grid",
                            DashboardValue { label: "Total pengaju cuti", value: data.stats.total_requesters.to_string() }
                            DashboardValue { label: "Total pengajuan cuti", value: data.stats.total_requests.to_string() }
                            DashboardValue { label: "Cuti disetujui", value: data.stats.approved.to_string() }
                            DashboardValue { label: "Kembali lebih awal", value: data.stats.early_returns.to_string() }
                        }
                        section {
                            h2 { "History cuti" }
                            for row in &data.cuti {
                                article { class: "content-card leave-request-entry",
                                    h3 { "{row.request_code.as_deref().unwrap_or(\"Tanpa kode\")} · {row.full_name}" }
                                    p { "{row.division.as_deref().unwrap_or(\"Tanpa division\")} · {row.position.as_deref().unwrap_or(\"Tanpa posisi\")}" }
                                    p { "Periode: {row.start_date} – {row.end_date} · {row.days_total} hari · Status: {row.status}" }
                                    if let Some(created_at) = &row.created_at { p { class: "content-copy", "Diajukan {created_at}" } }
                                    if let Some(approver) = &row.approved_by_name { p { "Diproses oleh: {approver}" } }
                                    if row.is_early_return {
                                        p { class: "notice notice--warning", "Kembali lebih awal pada {row.returned_effective_date.as_deref().unwrap_or(\"-\")}; digunakan {row.days_used_after_return.unwrap_or_default()} hari; dikonfirmasi oleh {row.returned_by_name.as_deref().unwrap_or(\"-\")}." }
                                    }
                                    if let Some(reply) = &row.manager_approval_reply { p { "Balasan manager: {reply}" } }
                                    if let Some(reason) = row.status_change_reason.as_ref().or(row.rejection_reason.as_ref()) {
                                        p { "Alasan koreksi/penolakan: {reason}" }
                                    }
                                    if let Some(changed_at) = &row.status_changed_at { p { class: "content-copy", "Status terakhir diubah {changed_at}" } }
                                    if data.can_edit_status {
                                        form { class: "leave-request-form", method: "post", action: "/actions/leave-requests",
                                            input { name: "_token", r#type: "hidden", value: "{token}" }
                                            input { name: "action", r#type: "hidden", value: "edit_cuti_status" }
                                            input { name: "request_id", r#type: "hidden", value: "{row.id}" }
                                            label { class: "field", "Status baru"
                                                select { name: "status", required: true,
                                                    option { value: "pending", selected: row.status == "pending", "Menunggu" }
                                                    option { value: "approved", selected: row.status == "approved", "Disetujui" }
                                                    option { value: "rejected", selected: row.status == "rejected", "Ditolak" }
                                                }
                                            }
                                            label { class: "field", "Alasan perubahan status"
                                                textarea { name: "status_change_reason", required: true, rows: "3", placeholder: "Jelaskan alasan perubahan status…" }
                                            }
                                            Button { button_type: "submit", variant: ButtonVariant::Outline, "Simpan koreksi status cuti" }
                                        }
                                    }
                                }
                            }
                            if data.cuti.is_empty() { p { "Belum ada history pengajuan cuti." } }
                        }
                        section {
                            h2 { "History resign" }
                            for row in &data.resign {
                                article { class: "content-card leave-request-entry",
                                    h3 { "{row.request_code.as_deref().unwrap_or(\"Tanpa kode\")} · {row.full_name}" }
                                    p { "{row.division.as_deref().unwrap_or(\"Tanpa division\")} · {row.position.as_deref().unwrap_or(\"Tanpa posisi\")}" }
                                    p { "Status: {row.status}" }
                                    if let Some(created_at) = &row.created_at { p { class: "content-copy", "Diajukan {created_at}" } }
                                    if let Some(reason) = &row.reason_ic { p { "Alasan IC: {reason}" } }
                                    if let Some(reason) = &row.reason_ooc { p { "Alasan OOC: {reason}" } }
                                    if let Some(approver) = &row.approved_by_name { p { "Diproses oleh: {approver}" } }
                                    if let Some(reason) = row.status_change_reason.as_ref().or(row.rejection_reason.as_ref()) {
                                        p { "Alasan koreksi/penolakan: {reason}" }
                                    }
                                    if let Some(changed_at) = &row.status_changed_at { p { class: "content-copy", "Status terakhir diubah {changed_at}" } }
                                    if data.can_edit_status {
                                        form { class: "leave-request-form", method: "post", action: "/actions/leave-requests",
                                            input { name: "_token", r#type: "hidden", value: "{token}" }
                                            input { name: "action", r#type: "hidden", value: "edit_resign_status" }
                                            input { name: "request_id", r#type: "hidden", value: "{row.id}" }
                                            label { class: "field", "Status baru"
                                                select { name: "status", required: true,
                                                    option { value: "pending", selected: row.status == "pending", "Menunggu" }
                                                    option { value: "approved", selected: row.status == "approved", "Disetujui" }
                                                    option { value: "rejected", selected: row.status == "rejected", "Ditolak" }
                                                }
                                            }
                                            label { class: "field", "Alasan perubahan status"
                                                textarea { name: "status_change_reason", required: true, rows: "3", placeholder: "Jelaskan alasan perubahan status…" }
                                            }
                                            Button { button_type: "submit", variant: ButtonVariant::Outline, "Simpan koreksi status resign" }
                                        }
                                    }
                                }
                            }
                            if data.resign.is_empty() { p { "Belum ada history pengajuan resign." } }
                        }
                    },
                }
            }
        }
    }
}

#[derive(Clone, Deserialize, PartialEq)]
struct ActivityItem {
    id: String,
    medic_name: String,
    description: String,
    time_ago: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct OnlineMedic {
    medic_name: String,
    medic_role_label: String,
    medic_division_label: String,
    medic_position_label: String,
    medic_batch: Option<i32>,
    total_transaksi: u64,
    total_pendapatan: i64,
    bonus_40: i64,
    total_transaksi_semua: u64,
    weekly_transaksi: u64,
    current_online_text: String,
    join_duration_text: String,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct PharmacySalesData {
    range: String,
    from: String,
    to: String,
    show_all: bool,
    sales: Vec<PharmacySale>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct PharmacySalesFormData {
    packages: Vec<PharmacyPackage>,
    profile_complete: bool,
    tx_token: String,
    unit: String,
    manual_entry_allowed: bool,
    manual_tx_token: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct PharmacyPackage {
    id: i64,
    name: String,
    price: i64,
    bandage_qty: i32,
    ifaks_qty: i32,
    painkiller_qty: i32,
}

#[derive(Clone, Deserialize, PartialEq)]
struct CooperationStatusEnvelope {
    is_cooperation_member: bool,
    member: Option<CooperationMemberStatus>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct CooperationMemberStatus {
    institution_name: String,
    period_label: String,
    claim_scope_label: String,
    packages: Vec<CooperationPackageStatus>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct CooperationPackageStatus {
    id: i64,
    name: String,
    claimed_in_period: bool,
}

#[derive(Clone, Deserialize, PartialEq)]
struct PharmacySale {
    id: i64,
    created_at: String,
    consumer_name: String,
    medic_name: String,
    medic_jabatan: String,
    package_name: String,
    price: i64,
    qty_bandage: i32,
    qty_ifaks: i32,
    qty_painkiller: i32,
}

#[derive(Clone, Deserialize, PartialEq)]
struct QuizEnvelope<T> {
    success: bool,
    data: Option<T>,
    error: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct QuizState {
    has_active_session: bool,
    session: Option<QuizSession>,
    cooldown: QuizCooldown,
    slot: QuizSlot,
    ranking: Vec<QuizScore>,
    history: Vec<QuizHistory>,
    personal: QuizScore,
    week: QuizWeek,
}

#[derive(Clone, Deserialize, PartialEq)]
struct QuizSession {
    id: i64,
    generated_at: String,
    expires_at: String,
    total_questions: i32,
    answered_count: i32,
    correct_count: i32,
    wrong_count: i32,
    pass_minimum: i32,
    active_index: usize,
    questions: Vec<QuizQuestion>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct QuizQuestion {
    session_question_id: i64,
    question_id: i64,
    question_order: i32,
    prompt: String,
    category: String,
    option_a: String,
    option_b: String,
    option_c: String,
    option_d: String,
    option_e: String,
    correct_option: String,
    selected_option: Option<String>,
    is_correct: Option<bool>,
    explanation: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct QuizCooldown {
    active: bool,
    next_available_at: String,
    last_summary: Option<QuizSummary>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct QuizSummary {
    generated_at: String,
    expires_at: String,
    completed_at: Option<String>,
    score_correct: i32,
    score_wrong: i32,
    points: i32,
    pass_status: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct QuizSlot {
    code: String,
    label: String,
    start: String,
    expires_at: String,
    next_available_at: String,
    schedule_text: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct QuizScore {
    user_id: i64,
    display_name: String,
    points: i32,
    correct_answers: i32,
    wrong_answers: i32,
    completed_sessions: i32,
    passed_sessions: i32,
}

#[derive(Clone, Deserialize, PartialEq)]
struct QuizHistory {
    season_label: String,
    week_start: String,
    week_end: String,
    winner_user_id: i64,
    winner_name: String,
    points: i32,
    correct_answers: i32,
    wrong_answers: i32,
    finalized_at: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct QuizWeek {
    start: String,
    end: String,
    label: String,
}

#[derive(Serialize)]
struct QuizAnswerInput {
    session_question_id: i64,
    selected_option: String,
}

async fn load_quiz_state() -> Result<QuizState, String> {
    let response = Request::get("/actions/get_farmasi_quiz_state.php")
        .send()
        .await
        .map_err(|_| "Kuis farmasi belum dapat dimuat.".to_owned())?;
    let envelope = response
        .json::<QuizEnvelope<QuizState>>()
        .await
        .map_err(|_| "Respons kuis farmasi tidak valid.".to_owned())?;
    if !envelope.success {
        return Err(envelope
            .error
            .unwrap_or_else(|| "Kuis farmasi belum dapat dimuat.".to_owned()));
    }
    envelope
        .data
        .ok_or_else(|| "Kuis farmasi belum dapat dimuat.".to_owned())
}

async fn submit_quiz_answer(csrf: &str, input: &QuizAnswerInput) -> Result<(), String> {
    let request = Request::post("/actions/submit_farmasi_quiz_answer.php")
        .header("X-CSRF-Token", csrf)
        .json(input)
        .map_err(|_| "Jawaban kuis tidak dapat dikirim.".to_owned())?;
    let response = request
        .send()
        .await
        .map_err(|_| "Jawaban kuis tidak dapat disimpan.".to_owned())?;
    let envelope = response
        .json::<QuizEnvelope<QuizActionResult>>()
        .await
        .map_err(|_| "Respons kuis farmasi tidak valid.".to_owned())?;
    if !envelope.success || envelope.data.and_then(|data| data.state).is_none() {
        return Err(envelope
            .error
            .unwrap_or_else(|| "Jawaban kuis tidak dapat disimpan.".to_owned()));
    }
    Ok(())
}

async fn finish_quiz(csrf: &str) -> Result<(), String> {
    let response = Request::post("/actions/finish_farmasi_quiz_session.php")
        .header("X-CSRF-Token", csrf)
        .send()
        .await
        .map_err(|_| "Kuis tidak dapat diakhiri.".to_owned())?;
    let envelope = response
        .json::<QuizEnvelope<QuizActionResult>>()
        .await
        .map_err(|_| "Respons kuis farmasi tidak valid.".to_owned())?;
    if !envelope.success || envelope.data.and_then(|data| data.state).is_none() {
        return Err(envelope
            .error
            .unwrap_or_else(|| "Kuis tidak dapat diakhiri.".to_owned()));
    }
    Ok(())
}

#[derive(Clone, Deserialize, PartialEq)]
struct QuizActionResult {
    state: Option<QuizState>,
}

fn rupiah(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    if value < 0 {
        format!("-Rp {grouped}")
    } else {
        format!("Rp {grouped}")
    }
}

#[cfg(test)]
mod pharmacy_ui_tests {
    use super::rupiah;

    #[test]
    fn formats_rupiah_with_indonesian_grouping() {
        assert_eq!(rupiah(0), "Rp 0");
        assert_eq!(rupiah(1_250_000), "Rp 1.250.000");
        assert_eq!(rupiah(-42), "-Rp 42");
    }
}

#[component]
fn PharmacyRecapPage() -> Element {
    let online = use_resource(|| load_json::<Vec<OnlineMedic>>("/actions/get_online_medics.php"));
    let activities = use_resource(|| load_json::<Vec<ActivityItem>>("/api/ui/activity-feed"));
    let sales = use_resource(load_pharmacy_sales);
    let transaction_form = use_resource(|| load_json::<PharmacySalesFormData>("/api/ui/pharmacy-sales-form"));
    let csrf_token = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let error = page_message("ems2-error");
    let status = page_message("ems2-status");

    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            section { class: "content-card pharmacy-page",
                header { class: "content-header",
                    div {
                        p { class: "login-eyebrow", "OPERASIONAL • FARMASI" }
                        h1 { "Rekap Farmasi" }
                        p { class: "content-copy", "Petugas online dan ringkasan transaksi hari ini." }
                    }
                    a { class: "nav-link", href: "/dashboard", "Kembali ke dashboard" }
                }
                if let Some(message) = &error {
                    p { class: "notice notice--error", role: "alert", "{message}" }
                }
                if let Some(message) = &status {
                    p { class: "notice notice--success", role: "status", "{message}" }
                }
                section { class: "pharmacy-sales-entry",
                    div { class: "content-header",
                        h2 { "Input transaksi" }
                        p { class: "content-copy", "Citizen ID dan paket diverifikasi kembali oleh server sebelum transaksi dicatat." }
                    }
                    if transaction_form.read().is_none() {
                        p { "Memuat paket…" }
                    }
                    if let Some(Err(_)) = transaction_form.read().as_ref() {
                        p { class: "notice notice--error", role: "alert", "Paket transaksi belum dapat dimuat." }
                    }
                    if let Some(Ok(data)) = transaction_form.read().as_ref() {
                        PharmacySalesEntry {
                            data: data.clone(),
                            csrf_token: csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default(),
                        }
                        if data.manual_entry_allowed {
                            ManualPharmacySalesEntry {
                                packages: data.packages.clone(),
                                csrf_token: csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default(),
                                tx_token: data.manual_tx_token.clone().unwrap_or_default(),
                            }
                        }
                    }
                }
                PharmacyQuizPanel {
                    csrf_token: csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default(),
                }
                section { class: "pharmacy-export",
                    h2 { "Unduh laporan" }
                    p { class: "content-copy", "File Excel mengikuti rentang tanggal pilihan. Data seluruh petugas mencakup informasi transaksi sensitif." }
                    form { class: "pharmacy-export-form", method: "get", action: "/actions/export_rekap_farmasi.php",
                        input { name: "export", r#type: "hidden", value: "medic" }
                        label { class: "field", "Rentang tanggal"
                            select { name: "range",
                                option { value: "today", "Hari ini" }
                                option { value: "yesterday", "Kemarin" }
                                option { value: "last7", "7 hari terakhir" }
                                option { value: "week1", "Minggu ini" }
                                option { value: "week2", "Minggu lalu" }
                                option { value: "week3", "2 minggu lalu" }
                                option { value: "week4", "3 minggu lalu" }
                                option { value: "month1", "Bulan ini" }
                                option { value: "custom", "Rentang khusus" }
                            }
                        }
                        label { class: "field", "Dari tanggal"
                            input { name: "from", r#type: "date" }
                        }
                        label { class: "field", "Sampai tanggal"
                            input { name: "to", r#type: "date" }
                        }
                        Button { button_type: "submit", "Unduh Excel" }
                    }
                    form { method: "get", action: "/actions/export_rekap_farmasi.php",
                        input { name: "export", r#type: "hidden", value: "medic" }
                        input { name: "show_all", r#type: "hidden", value: "1" }
                        input { name: "range", r#type: "hidden", value: "today" }
                        Button { button_type: "submit", variant: ButtonVariant::Outline, "Unduh transaksi semua petugas hari ini" }
                    }
                }
                section { class: "pharmacy-sales",
                    div { class: "content-header",
                        h2 { "Riwayat transaksi" }
                        form { class: "pharmacy-sales-filter", method: "get", action: "/pharmacy/recap",
                            label { class: "field", "Rentang tanggal"
                                select { name: "range",
                                    option { value: "week4", selected: matches!(sales.read().as_ref(), Some(Ok(data)) if data.range == "week4") || sales.read().is_none(), "Minggu berjalan" }
                                    option { value: "today", selected: matches!(sales.read().as_ref(), Some(Ok(data)) if data.range == "today"), "Hari ini" }
                                    option { value: "yesterday", selected: matches!(sales.read().as_ref(), Some(Ok(data)) if data.range == "yesterday"), "Kemarin" }
                                    option { value: "last7", selected: matches!(sales.read().as_ref(), Some(Ok(data)) if data.range == "last7"), "7 hari terakhir" }
                                    option { value: "week1", selected: matches!(sales.read().as_ref(), Some(Ok(data)) if data.range == "week1"), "Minggu 1" }
                                    option { value: "week2", selected: matches!(sales.read().as_ref(), Some(Ok(data)) if data.range == "week2"), "Minggu 2" }
                                    option { value: "week3", selected: matches!(sales.read().as_ref(), Some(Ok(data)) if data.range == "week3"), "Minggu 3" }
                                    option { value: "month1", selected: matches!(sales.read().as_ref(), Some(Ok(data)) if data.range == "month1"), "Bulan ini" }
                                    option { value: "custom", selected: matches!(sales.read().as_ref(), Some(Ok(data)) if data.range == "custom"), "Rentang khusus" }
                                }
                            }
                            label { class: "field", "Dari tanggal"
                                input { name: "from", r#type: "date", value: "{sales.read().as_ref().and_then(|result| result.as_ref().ok()).map(|data| data.from.get(..10).unwrap_or_default()).unwrap_or_default()}" }
                            }
                            label { class: "field", "Sampai tanggal"
                                input { name: "to", r#type: "date", value: "{sales.read().as_ref().and_then(|result| result.as_ref().ok()).map(|data| data.to.get(..10).unwrap_or_default()).unwrap_or_default()}" }
                            }
                            if matches!(sales.read().as_ref(), Some(Ok(data)) if data.show_all) {
                                input { name: "show_all", r#type: "hidden", value: "1" }
                            }
                            Button { button_type: "submit", variant: ButtonVariant::Outline, "Terapkan filter" }
                        }
                        if matches!(sales.read().as_ref(), Some(Ok(data)) if data.show_all) {
                            a { class: "nav-link", href: "/pharmacy/recap?range=week4", "Hanya transaksi saya" }
                        } else {
                            a { class: "nav-link", href: "/pharmacy/recap?range=week4&show_all=1", "Tampilkan semua petugas" }
                        }
                    }
                    if sales.read().is_none() {
                        p { "Memuat riwayat transaksi…" }
                    }
                    if let Some(Err(_)) = sales.read().as_ref() {
                        p { class: "notice notice--error", role: "alert", "Riwayat transaksi belum dapat dimuat." }
                    }
                    if let Some(Ok(data)) = sales.read().as_ref() {
                        PharmacySalesList {
                            data: data.clone(),
                            csrf_token: csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default(),
                        }
                    }
                }
                section { class: "pharmacy-online",
                    div { class: "content-header",
                        h2 { "Petugas medis online" }
                        a { class: "nav-link", href: "/pharmacy/recap", "Muat ulang" }
                    }
                    if online.read().is_none() {
                        p { "Memuat status petugas…" }
                    }
                    if let Some(Err(_)) = online.read().as_ref() {
                        p { class: "notice notice--error", role: "alert", "Data petugas belum dapat dimuat. Muat ulang halaman." }
                    }
                    if let Some(Ok(records)) = online.read().as_ref() {
                        if records.is_empty() {
                            p { class: "notice notice--warning", role: "status", "Belum ada petugas yang sedang online." }
                        } else {
                            div { class: "pharmacy-medic-list",
                                for medic in records {
                                    PharmacyMedicCard { medic: medic.clone() }
                                }
                            }
                        }
                    }
                }
                section { class: "pharmacy-activity",
                    div { class: "content-header",
                        h2 { "Aktivitas terbaru" }
                        a { class: "nav-link", href: "/pharmacy/recap", "Muat ulang" }
                    }
                    if activities.read().is_none() { p { "Memuat aktivitas…" } }
                    if let Some(Err(_)) = activities.read().as_ref() {
                        p { class: "notice notice--error", role: "alert", "Aktivitas belum dapat dimuat. Muat ulang halaman." }
                    }
                    if let Some(Ok(records)) = activities.read().as_ref() {
                        if records.is_empty() {
                            p { class: "notice notice--warning", role: "status", "Belum ada aktivitas terbaru." }
                        } else {
                            div { class: "pharmacy-activity-list",
                                for activity in records {
                                    article { class: "pharmacy-activity-item", key: "{activity.id}",
                                        div { class: "pharmacy-activity-heading",
                                            strong { "{activity.medic_name}" }
                                            span { class: "pharmacy-activity-time", "{activity.time_ago}" }
                                        }
                                        p { "{activity.description}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn PharmacySalesList(data: PharmacySalesData, csrf_token: String) -> Element {
    let total_sales = data.sales.iter().map(|sale| sale.price).sum::<i64>();
    rsx! {
        div { class: "pharmacy-sales-summary",
            DashboardValue { label: "Rentang aktif", value: format!("{} – {}", data.from, data.to) }
            DashboardValue { label: "Jumlah transaksi", value: data.sales.len().to_string() }
            DashboardValue { label: "Total penjualan", value: rupiah(total_sales) }
        }
        if data.sales.is_empty() {
            p { class: "notice notice--warning", role: "status", "Belum ada transaksi pada rentang ini." }
        } else {
            form { method: "post", action: "/actions/delete_pharmacy_sales.php",
                onsubmit: move |event| {
                    let confirmed = web_sys::window()
                        .and_then(|window| window.confirm_with_message("Hapus transaksi yang dipilih? Penghapusan tidak dapat dibatalkan.").ok())
                        .unwrap_or(false);
                    if !confirmed {
                        event.prevent_default();
                    }
                },
                input { name: "_token", r#type: "hidden", value: "{csrf_token}" }
                p { class: "content-copy", "Pilih transaksi untuk dihapus. Sistem hanya menghapus transaksi atas nama akun aktif dalam unit yang sedang dibuka." }
                Button { button_type: "submit", variant: ButtonVariant::Destructive, disabled: csrf_token.is_empty(), "Hapus transaksi terpilih" }
                div { class: "pharmacy-sales-table-wrap",
                    table { class: "pharmacy-sales-table",
                        thead { tr {
                            th { "Pilih" }
                            th { "Waktu" }
                            th { "Citizen ID konsumen" }
                            th { "Petugas" }
                            th { "Paket" }
                            th { "BD / IF / PK" }
                            th { "Harga" }
                        } }
                        tbody {
                            for sale in &data.sales {
                                tr { key: "{sale.id}",
                                    td { input { name: "sale_ids[]", r#type: "checkbox", value: "{sale.id}", "aria-label": "Pilih transaksi {sale.id}" } }
                                    td { "{sale.created_at}" }
                                    td { "{sale.consumer_name}" }
                                    td { "{sale.medic_name} · {sale.medic_jabatan}" }
                                    td { "{sale.package_name}" }
                                    td { "{sale.qty_bandage} / {sale.qty_ifaks} / {sale.qty_painkiller}" }
                                    td { "{rupiah(sale.price)}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn PharmacySalesEntry(data: PharmacySalesFormData, csrf_token: String) -> Element {
    let mut consumer_id = use_signal(String::new);
    let mut cooperation_status = use_signal(|| None::<Result<CooperationStatusEnvelope, String>>);
    let claimed_package_names = cooperation_status
        .read()
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .and_then(|status| status.member.as_ref())
        .map(|member| {
            member
                .packages
                .iter()
                .filter(|package| package.claimed_in_period)
                .map(|package| package.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    rsx! {
        if !data.profile_complete {
            p { class: "notice notice--warning", role: "status", "Lengkapi tanggal masuk, Citizen ID, dan batch profil sebelum mencatat transaksi." }
        } else if data.packages.is_empty() {
            p { class: "notice notice--warning", role: "status", "Belum ada paket farmasi untuk unit {data.unit}." }
        } else {
            form { method: "post", action: "/actions/store_pharmacy_sale.php",
                input { name: "_token", r#type: "hidden", value: "{csrf_token}" }
                input { name: "tx_token", r#type: "hidden", value: "{data.tx_token}" }
                label { class: "field", "Citizen ID konsumen"
                    input {
                        name: "consumer_name",
                        required: true,
                        minlength: "6",
                        maxlength: "20",
                        autocomplete: "off",
                        autocapitalize: "characters",
                        pattern: "[A-Za-z0-9]+",
                        placeholder: "Huruf/angka, bukan angka saja",
                        oninput: move |event| {
                            let normalized = event.value().trim().to_ascii_uppercase().chars().filter(char::is_ascii_alphanumeric).collect::<String>();
                            consumer_id.set(normalized.clone());
                            if (6..=20).contains(&normalized.len()) && !normalized.chars().all(|character| character.is_ascii_digit()) {
                                cooperation_status.set(None);
                                let unit = data.unit.clone();
                                let token = csrf_token.clone();
                                spawn(async move {
                                    let result = post_json_dynamic::<CooperationStatusEnvelope>(
                                        "/api/pharmacy/cooperation-member-status",
                                        &token,
                                        &serde_json::json!({ "citizen_id": normalized, "unit": unit }),
                                    ).await;
                                    if consumer_id.read().as_str() == normalized {
                                        cooperation_status.set(Some(result));
                                    }
                                });
                            } else {
                                cooperation_status.set(None);
                            }
                        }
                    }
                }
                if let Some(Ok(status)) = cooperation_status.read().as_ref() {
                    if status.is_cooperation_member {
                        if let Some(member) = status.member.as_ref() {
                            p { class: "notice notice--success", role: "status",
                                "Anggota kerja sama {member.institution_name} · {member.period_label} · {member.claim_scope_label}."
                            }
                            if !claimed_package_names.is_empty() {
                                p { class: "content-copy", "Paket kerja sama yang sudah digunakan pada periode ini: {claimed_package_names}." }
                            }
                        }
                    } else {
                        p { class: "content-copy", role: "status", "ID ini tidak terdaftar sebagai anggota kerja sama pada unit aktif." }
                    }
                }
                if matches!(cooperation_status.read().as_ref(), Some(Err(_))) {
                    p { class: "content-copy", role: "status", "Status kerja sama belum dapat diperiksa; transaksi tetap divalidasi server." }
                }
                fieldset { class: "pharmacy-package-options",
                    legend { "Pilih maksimal empat paket" }
                    for package in &data.packages {
                        label { class: "pharmacy-package-option", key: "{package.id}",
                            input { name: "package_ids[]", r#type: "checkbox", value: "{package.id}" }
                            span { "{package.name} · {rupiah(package.price)} · BD/IF/PK {package.bandage_qty}/{package.ifaks_qty}/{package.painkiller_qty}" }
                        }
                    }
                }
                label { class: "field field--inline",
                    input { name: "custom_package", r#type: "checkbox", value: "1" }
                    span { "Gabungkan paket terpilih menjadi satu transaksi custom" }
                }
                label { class: "field field--inline",
                    input { name: "force_overlimit", r#type: "checkbox", value: "1" }
                    span { "Izinkan jika melebihi batas harian" }
                }
                p { class: "content-copy", "Satu Citizen ID hanya dapat memiliki satu transaksi per hari. Batas harian: 30 bandage, 10 IFAKS, dan 10 painkiller." }
                Button { button_type: "submit", disabled: csrf_token.is_empty(), variant: ButtonVariant::Success, "Simpan transaksi" }
            }
        }
    }
}

#[derive(Clone, Deserialize, PartialEq)]
struct SearchableMedic {
    id: i64,
    full_name: Option<String>,
    position: Option<String>,
}

#[derive(Deserialize)]
struct MedicSearchResponse {
    success: bool,
    medics: Vec<SearchableMedic>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManualSaleResponse {
    success: bool,
    message: String,
    manual_tx_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManualSaleTokenResponse {
    manual_tx_token: Option<String>,
}

fn encode_query_component(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[component]
fn ManualPharmacySalesEntry(packages: Vec<PharmacyPackage>, csrf_token: String, tx_token: String) -> Element {
    let mut date = use_signal(String::new);
    let mut consumer_id = use_signal(String::new);
    let mut medic_query = use_signal(String::new);
    let mut medics = use_signal(|| None::<Result<Vec<SearchableMedic>, String>>);
    let mut selected_medic = use_signal(|| None::<SearchableMedic>);
    let mut standard_package = use_signal(|| None::<i64>);
    let mut bandage_package = use_signal(|| None::<i64>);
    let mut ifaks_package = use_signal(|| None::<i64>);
    let mut painkiller_package = use_signal(|| None::<i64>);
    let mut custom_package = use_signal(|| false);
    let mut token = use_signal(|| tx_token.clone());
    let mut busy = use_signal(|| false);
    let mut notice = use_signal(|| None::<(bool, String)>);

    let combo_packages = packages
        .iter()
        .filter(|package| {
            let mut parts = package.name.split_whitespace();
            parts.next().is_some_and(|word| word.eq_ignore_ascii_case("paket"))
                && parts
                    .next()
                    .is_some_and(|word| word.chars().all(|ch| ch.is_ascii_alphabetic()))
        })
        .cloned()
        .collect::<Vec<_>>();
    let bandage_packages = packages
        .iter()
        .filter(|package| package.bandage_qty > 0 && package.ifaks_qty == 0 && package.painkiller_qty == 0)
        .cloned()
        .collect::<Vec<_>>();
    let ifaks_packages = packages
        .iter()
        .filter(|package| package.ifaks_qty > 0 && package.bandage_qty == 0 && package.painkiller_qty == 0)
        .cloned()
        .collect::<Vec<_>>();
    let painkiller_packages = packages
        .iter()
        .filter(|package| package.painkiller_qty > 0 && package.bandage_qty == 0 && package.ifaks_qty == 0)
        .cloned()
        .collect::<Vec<_>>();

    let search_rows = medics
        .read()
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let error_message = medics.read().as_ref().and_then(|result| result.as_ref().err()).cloned();
    let no_medic_results = matches!(medics.read().as_ref(), Some(Ok(rows)) if rows.is_empty());
    let selected_ids = if custom_package() {
        [bandage_package(), ifaks_package(), painkiller_package()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
    } else {
        standard_package().into_iter().collect::<Vec<_>>()
    };
    let selected_medic_name = selected_medic()
        .and_then(|medic| medic.full_name.clone())
        .unwrap_or_default();

    rsx! {
        section { class: "pharmacy-sales-entry",
            h2 { "Input rekap farmasi manual" }
            p { class: "content-copy", "Khusus Executive dan General Affair. Pilih tenaga medis dari unit aktif dan masukkan tanggal transaksi." }
            label { class: "field", "Tanggal transaksi"
                input { r#type: "date", required: true, value: "{date}", oninput: move |event| date.set(event.value()) }
            }
            label { class: "field", "Citizen ID konsumen"
                input {
                    r#type: "text", required: true, minlength: "6", maxlength: "20", autocomplete: "off", autocapitalize: "characters",
                    placeholder: "Contoh: RH39IQLC", value: "{consumer_id}",
                    oninput: move |event| consumer_id.set(event.value().trim().to_ascii_uppercase().chars().filter(char::is_ascii_alphanumeric).collect())
                }
            }
            div { class: "field",
                label { "Cari tenaga medis" }
                div { class: "pharmacy-manual-medic-search",
                    input { r#type: "search", autocomplete: "off", placeholder: "Ketik minimal dua karakter", value: "{medic_query}", oninput: move |event| { medic_query.set(event.value()); selected_medic.set(None); medics.set(None); } }
                    Button {
                        button_type: "button",
                        variant: ButtonVariant::Outline,
                        disabled: medic_query.read().trim().chars().count() < 2,
                        onclick: move |_| {
                            let query = medic_query.read().trim().to_owned();
                            spawn(async move {
                                let path = format!("/actions/search_medic.php?q={}", encode_query_component(&query));
                                let result = async {
                                    let response = Request::get(&path).send().await.map_err(|_| "Pencarian medis tidak tersedia.".to_owned())?;
                                    if !response.ok() { return Err("Pencarian medis tidak tersedia.".to_owned()); }
                                    let payload = response.json::<MedicSearchResponse>().await.map_err(|_| "Respons pencarian medis tidak valid.".to_owned())?;
                                    if payload.success { Ok(payload.medics) } else { Ok(Vec::new()) }
                                }.await;
                                if medic_query.read().trim() == query { medics.set(Some(result)); }
                            });
                        },
                        "Cari"
                    }
                }
                if let Some(error) = error_message { p { class: "notice notice--error", role: "alert", "{error}" } }
                if no_medic_results { p { class: "content-copy", role: "status", "Tidak ada tenaga medis aktif yang cocok." } }
                if !search_rows.is_empty() {
                    div { class: "pharmacy-manual-medic-results", role: "listbox", aria_label: "Hasil pencarian tenaga medis",
                        for medic in search_rows {
                            button { class: "pharmacy-manual-medic-option", r#type: "button", role: "option", key: "{medic.id}",
                                onclick: move |_| { selected_medic.set(Some(medic.clone())); medic_query.set(medic.full_name.clone().unwrap_or_default()); medics.set(None); },
                                strong { "{medic.full_name.as_deref().unwrap_or_default()}" }
                                span { "{medic.position.as_deref().unwrap_or_default()}" }
                            }
                        }
                    }
                }
                if !selected_medic_name.is_empty() {
                    p { class: "content-copy", role: "status", "Tenaga medis dipilih: {selected_medic_name}" }
                }
            }
            label { class: "field field--inline",
                input { r#type: "checkbox", checked: custom_package(), onchange: move |event| {
                    let enabled = event.checked();
                    custom_package.set(enabled);
                    standard_package.set(None);
                    if !enabled { bandage_package.set(None); ifaks_package.set(None); painkiller_package.set(None); }
                } }
                span { "Paket Custom (gabungkan maksimal tiga kategori)" }
            }
            if custom_package() {
                label { class: "field", "Paket Bandage"
                    select { onchange: move |event| bandage_package.set(event.value().parse::<i64>().ok()), option { value: "", "Tidak dipilih" },
                        for package in &bandage_packages { option { value: "{package.id}", "{package.name} · {rupiah(package.price)}" } }
                    }
                }
                label { class: "field", "Paket IFAKS"
                    select { onchange: move |event| ifaks_package.set(event.value().parse::<i64>().ok()), option { value: "", "Tidak dipilih" },
                        for package in &ifaks_packages { option { value: "{package.id}", "{package.name} · {rupiah(package.price)}" } }
                    }
                }
                label { class: "field", "Paket Painkiller"
                    select { onchange: move |event| painkiller_package.set(event.value().parse::<i64>().ok()), option { value: "", "Tidak dipilih" },
                        for package in &painkiller_packages { option { value: "{package.id}", "{package.name} · {rupiah(package.price)}" } }
                    }
                }
            } else {
                label { class: "field", "Paket"
                    select { onchange: move |event| standard_package.set(event.value().parse::<i64>().ok()), option { value: "", "Pilih paket" },
                        for package in &combo_packages { option { value: "{package.id}", "{package.name} · {rupiah(package.price)}" } }
                    }
                }
            }
            if selected_ids.is_empty() { p { class: "content-copy", "Pilih minimal satu paket." } }
            if let Some((success, message)) = notice() {
                p { class: if success { "notice notice--success" } else { "notice notice--error" }, role: "status", "{message}" }
            }
            Button {
                button_type: "button",
                variant: ButtonVariant::Success,
                disabled: busy() || csrf_token.is_empty() || token.read().is_empty() || selected_medic().is_none() || selected_ids.is_empty() || date.read().is_empty() || consumer_id.read().len() < 6,
                onclick: move |_| {
                    let Some(medic) = selected_medic() else { return; };
                    let body = serde_json::json!({
                        "tx_token": token.read().clone(),
                        "transaction_date": date.read().clone(),
                        "consumer_name": consumer_id.read().clone(),
                        "medic_user_id": medic.id,
                        "medic_name": medic.full_name.unwrap_or_default(),
                        "package_ids": selected_ids.clone(),
                        "custom_package": custom_package(),
                    });
                    let csrf = csrf_token.clone();
                    busy.set(true);
                    notice.set(None);
                    spawn(async move {
                        let result = async {
                            let request = Request::post("/api/pharmacy/manual-sales").header("X-CSRF-TOKEN", &csrf).json(&body).map_err(|_| "Input manual tidak dapat dikirim.".to_owned())?;
                            let response = request.send().await.map_err(|_| "Input manual tidak dapat dikirim.".to_owned())?;
                            let status = response.status();
                            let payload = response.json::<ManualSaleResponse>().await.map_err(|_| "Input manual gagal; periksa tanggal, Citizen ID, dokter, paket, dan transaksi duplikat.".to_owned())?;
                            if status >= 400 || !payload.success { return Err(payload.message); }
                            Ok(payload)
                        }.await;
                        match result {
                            Ok(payload) => {
                                if let Some(next_token) = payload.manual_tx_token { token.set(next_token); }
                                notice.set(Some((true, payload.message)));
                            }
                            Err(message) => {
                                notice.set(Some((false, message)));
                                if let Ok(response) = Request::get("/api/ui/pharmacy-sales-form").send().await
                                    && let Ok(payload) = response.json::<ManualSaleTokenResponse>().await
                                    && let Some(next_token) = payload.manual_tx_token
                                {
                                    token.set(next_token);
                                }
                            }
                        }
                        busy.set(false);
                    });
                },
                if busy() { "Menyimpan…" } else { "Simpan rekap manual" }
            }
        }
    }
}

#[component]
fn PharmacyQuizPanel(csrf_token: String) -> Element {
    let quiz = use_resource(load_quiz_state);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let mut review_question = use_signal(|| None::<i64>);

    match quiz.read().as_ref() {
        None => rsx! { section { class: "pharmacy-quiz-panel", p { "Memuat kuis farmasi…" } } },
        Some(Err(_)) => rsx! {
            section { class: "pharmacy-quiz-panel",
                h2 { "Quiz EMS Mingguan" }
                p { class: "notice notice--warning", role: "alert", "Kuis belum dapat dimuat. Periksa konfigurasi bank soal dan coba muat ulang halaman." }
            }
        },
        Some(Ok(data)) => {
            let active = data.session.as_ref();
            let question = active.and_then(|session| {
                review_question()
                    .and_then(|id| session.questions.iter().find(|item| item.session_question_id == id))
                    .or_else(|| session.questions.get(session.active_index))
            });
            let completed = !data.has_active_session;
            let question_id = question
                .map(|question| question.session_question_id)
                .unwrap_or_default();
            let options = question
                .map(|question| {
                    vec![
                        (
                            "a".to_owned(),
                            question.option_a.clone(),
                            question.selected_option.as_deref() == Some("a"),
                        ),
                        (
                            "b".to_owned(),
                            question.option_b.clone(),
                            question.selected_option.as_deref() == Some("b"),
                        ),
                        (
                            "c".to_owned(),
                            question.option_c.clone(),
                            question.selected_option.as_deref() == Some("c"),
                        ),
                        (
                            "d".to_owned(),
                            question.option_d.clone(),
                            question.selected_option.as_deref() == Some("d"),
                        ),
                        (
                            "e".to_owned(),
                            question.option_e.clone(),
                            question.selected_option.as_deref() == Some("e"),
                        ),
                    ]
                })
                .unwrap_or_default();
            let quiz_for_action = quiz;
            let csrf_for_answers = csrf_token.clone();
            let on_answer = move |option: String| {
                if busy() {
                    return;
                }
                busy.set(true);
                message.set(None);
                let csrf = csrf_for_answers.clone();
                let mut quiz = quiz_for_action;
                let mut busy = busy;
                let mut message = message;
                let mut review_question = review_question;
                spawn(async move {
                    match submit_quiz_answer(
                        &csrf,
                        &QuizAnswerInput {
                            session_question_id: question_id,
                            selected_option: option,
                        },
                    )
                    .await
                    {
                        Ok(()) => {
                            review_question.set(Some(question_id));
                            quiz.restart();
                        }
                        Err(error) => message.set(Some(error)),
                    }
                    busy.set(false);
                });
            };
            rsx! {
                section { class: "pharmacy-quiz-panel",
                    header { class: "content-header",
                        div {
                            p { class: "login-eyebrow", "FARMASI • PELATIHAN" }
                            h2 { "Quiz EMS Mingguan" }
                            p { class: "content-copy", "10 soal per sesi, dua sesi per hari pada pukul 06.00 dan 18.00 WIB." }
                        }
                        span { class: "quiz-season", "{data.week.label}" }
                    }
                    if let Some(error) = message.read().as_ref() {
                        p { class: "notice notice--error", role: "alert", "{error}" }
                    }
                    if let Some(session) = active {
                        if let Some(question) = question {
                            article { class: "quiz-question-card",
                                div { class: "quiz-meta-row",
                                    span { "Soal {question.question_order} dari {session.total_questions}" }
                                    span { "{session.answered_count} terjawab · {data.personal.correct_answers} benar minggu ini" }
                                }
                                h3 { "{question.prompt}" }
                                div { class: "quiz-option-list",
                                    for option in options {
                                        QuizOptionButton {
                                            letter: option.0.clone(),
                                            text: option.1,
                                            selected: option.2,
                                            disabled: question.selected_option.is_some() || busy() || csrf_token.is_empty(),
                                            on_answer: on_answer.clone(),
                                        }
                                    }
                                }
                                if let Some(selected) = &question.selected_option {
                                    div { class: if question.is_correct == Some(true) { "quiz-feedback quiz-feedback--correct" } else { "quiz-feedback quiz-feedback--wrong" },
                                        strong { if question.is_correct == Some(true) { "Jawaban benar." } else { "Jawaban Anda salah." } }
                                        p { "Jawaban benar: {question.correct_option.to_uppercase()}. {question.explanation}" }
                                        p { class: "content-copy", "Pilihan Anda: {selected.to_uppercase()}" }
                                    }
                                    Button {
                                        variant: ButtonVariant::Success,
                                        onclick: move |_| review_question.set(None),
                                        if session.answered_count >= session.total_questions { "Lihat hasil" } else { "Lanjutkan ke soal berikutnya" }
                                    }
                                } else {
                                    div { class: "quiz-action-row",
                                        span { class: "content-copy", "Pilih jawaban untuk melihat pembahasan." }
                                        Button {
                                            variant: ButtonVariant::Destructive,
                                            disabled: busy() || csrf_token.is_empty(),
                                            onclick: move |_| {
                                                if busy() { return; }
                                                busy.set(true);
                                                message.set(None);
                                                let csrf = csrf_token.clone();
                                                let mut quiz = quiz_for_action;
                                                let mut busy = busy;
                                                let mut message = message;
                                                spawn(async move {
                                                    match finish_quiz(&csrf).await {
                                                        Ok(()) => { review_question.set(None); quiz.restart(); }
                                                        Err(error) => message.set(Some(error)),
                                                    }
                                                    busy.set(false);
                                                });
                                            },
                                            "Akhiri sesi"
                                        }
                                    }
                                }
                                if session.answered_count > 0 {
                                    div { class: "quiz-review-list",
                                        span { class: "content-copy", "Tinjau jawaban:" }
                                        for item in &session.questions {
                                            if item.selected_option.is_some() {
                                                QuizReviewButton {
                                                    question_id: item.session_question_id,
                                                    selected: review_question() == Some(item.session_question_id),
                                                    size: ButtonSize::Sm,
                                                    label: format!("Soal {}", item.question_order),
                                                    on_review: move |id| review_question.set(Some(id)),
                                                }
                                            }
                                        }
                                    }
                                }
                                p { class: "content-copy", "Kategori: {question.category} · Sesi berakhir {session.expires_at}" }
                            }
                        } else {
                            p { class: "notice notice--warning", role: "status", "Belum ada soal pada sesi aktif." }
                        }
                    } else {
                        if let Some(summary) = &data.cooldown.last_summary {
                            div { class: "quiz-summary-card",
                                h3 { if summary.pass_status == "passed" { "Sesi selesai · Lulus" } else { "Sesi selesai · Belum lulus" } }
                                p { "Benar {summary.score_correct} · Salah {summary.score_wrong} · Poin minggu ini {data.personal.points}" }
                            }
                        } else {
                            p { class: "notice notice--warning", role: "status", "Quiz menunggu jadwal sesi berikutnya." }
                        }
                        p { class: "content-copy", "{data.slot.schedule_text} Sesi berikutnya: {data.cooldown.next_available_at}" }
                    }
                    div { class: "quiz-columns",
                        section { class: "quiz-side-card",
                            h3 { "Ranking minggu ini" }
                            if data.ranking.is_empty() {
                                p { class: "content-copy", "Belum ada skor minggu ini." }
                            } else {
                                for (index, score) in data.ranking.iter().enumerate() {
                                    div { class: "quiz-list-row", key: "{score.user_id}",
                                        strong { "#{index + 1} · {score.display_name}" }
                                        span { "{score.points} pts · {score.completed_sessions} sesi" }
                                    }
                                }
                            }
                            p { class: "content-copy", "Skor Anda: {data.personal.points} poin · {data.personal.correct_answers} benar · {data.personal.wrong_answers} salah." }
                        }
                        section { class: "quiz-side-card",
                            h3 { "Riwayat season" }
                            if data.history.is_empty() {
                                p { class: "content-copy", "Riwayat pemenang muncul setelah minggu berganti." }
                            } else {
                                for item in &data.history {
                                    div { class: "quiz-list-row", key: "{item.week_start}",
                                        strong { "{item.season_label}" }
                                        span { "{item.winner_name} · {item.points} pts" }
                                    }
                                }
                            }
                        }
                    }
                    if completed && data.cooldown.last_summary.is_none() {
                        p { class: "content-copy", "Season berjalan: {data.week.label}" }
                    }
                }
            }
        }
    }
}

#[component]
fn QuizOptionButton(
    letter: String,
    text: String,
    selected: bool,
    disabled: bool,
    on_answer: EventHandler<String>,
) -> Element {
    let answer = letter.clone();
    rsx! {
        Button {
            variant: if selected { ButtonVariant::Success } else { ButtonVariant::Outline },
            disabled,
            onclick: move |_| on_answer.call(answer.clone()),
            "{letter.to_uppercase()}. {text}"
        }
    }
}

#[component]
fn QuizReviewButton(
    question_id: i64,
    selected: bool,
    #[props(default)] size: ButtonSize,
    label: String,
    on_review: EventHandler<i64>,
) -> Element {
    rsx! {
        Button {
            variant: if selected { ButtonVariant::Default } else { ButtonVariant::Ghost },
            size,
            onclick: move |_| on_review.call(question_id),
            "{label}"
        }
    }
}

#[component]
fn PharmacyMedicCard(medic: OnlineMedic) -> Element {
    let batch = medic
        .medic_batch
        .map(|value| value.to_string())
        .unwrap_or_else(|| "-".to_owned());
    rsx! {
        article { class: "pharmacy-medic-card",
            div { class: "pharmacy-medic-heading",
                div {
                    h3 { "{medic.medic_name}" }
                    p { "{medic.medic_position_label} • {medic.medic_role_label}" }
                }
                span { class: "pharmacy-online-badge", "Online · {medic.current_online_text}" }
            }
            p { class: "pharmacy-medic-meta", "{medic.medic_division_label} · Batch {batch} · Bergabung {medic.join_duration_text}" }
            div { class: "data-grid data-grid--three",
                DashboardValue { label: "Transaksi hari ini", value: medic.total_transaksi.to_string() }
                DashboardValue { label: "Pendapatan hari ini", value: rupiah(medic.total_pendapatan) }
                DashboardValue { label: "Bonus 40%", value: rupiah(medic.bonus_40) }
                DashboardValue { label: "Transaksi semua", value: medic.total_transaksi_semua.to_string() }
                DashboardValue { label: "Transaksi minggu ini", value: medic.weekly_transaksi.to_string() }
            }
        }
    }
}

#[component]
fn DashboardValue(label: String, value: String) -> Element {
    rsx! { div { class: "data-cell", dt { "{label}" } dd { "{value}" } } }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MonitorData {
    monitoring_available: bool,
    latest: Option<MonitorRun>,
    state_counts: BTreeMap<String, u64>,
}

#[derive(Deserialize)]
struct MonitorRun {
    status: String,
    pages_fetched: u32,
    records_received: u32,
    records_stored: u32,
    records_skipped: u32,
    started_at: Option<String>,
    finished_at: Option<String>,
}

async fn load_medical_record_list(path: &str) -> Result<MedicalRecordListResponse, String> {
    let response = Request::get(path)
        .send()
        .await
        .map_err(|_| "Daftar rekam medis belum dapat dimuat.".to_owned())?;
    let status = response.status();
    let data = response
        .json::<MedicalRecordListResponse>()
        .await
        .map_err(|_| "Daftar rekam medis belum dapat dimuat.".to_owned())?;
    if status >= 400 || !data.success {
        return Err("Daftar rekam medis tidak dapat diakses.".to_owned());
    }
    Ok(data)
}

#[component]
fn MedicalRecordsPage() -> Element {
    let mut mode = use_signal(|| "standard".to_owned());
    let mut search = use_signal(String::new);
    let mut date_from = use_signal(String::new);
    let mut date_to = use_signal(String::new);
    let mut page = use_signal(|| 1_i64);
    let mut revision = use_signal(|| 0_u64);
    let data = use_resource(move || {
        let mode = mode.read().clone();
        let search = search.read().trim().to_owned();
        let date_from = date_from.read().clone();
        let date_to = date_to.read().clone();
        let page = page();
        revision();
        let path = format!(
            "/api/ui/medical-records?mode={mode}&search={}&date_from={date_from}&date_to={date_to}&page={page}",
            encode_query_component(&search)
        );
        async move { load_medical_record_list(&path).await }
    });
    let result = data.read().as_ref().cloned();
    let items = result.as_ref().and_then(|value| value.as_ref().ok());
    let error = result.as_ref().and_then(|value| value.as_ref().err());
    let page_count = items
        .map(|value| {
            let per_page = value.per_page.max(1);
            (value.total.max(0) + per_page - 1) / per_page
        })
        .unwrap_or(0);

    rsx! {
        document::Title { "Rekam medis | EMS2" }
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page medical-records-page",
            section { class: "content-card",
                header { class: "content-header",
                    div {
                        h1 { "Rekam medis" }
                        p { class: "content-copy", "Data pasien hanya ditampilkan setelah server memeriksa sesi, mode rekam medis, dan izin baris." }
                    }
                }
                div { class: "medical-records-filters",
                    label { class: "field", "Ruang data"
                        select {
                            value: "{mode}",
                            onchange: move |event| { mode.set(event.value()); page.set(1); },
                            option { value: "standard", "Rekam medis standar" }
                            option { value: "forensic_private", "Rekam medis private" }
                        }
                    }
                    label { class: "field", "Cari pasien, nomor rekam medis, tindakan, dokter atau asisten"
                        input {
                            value: "{search}",
                            placeholder: "Masukkan kata kunci",
                            oninput: move |event| search.set(event.value()),
                            onkeydown: move |event| if event.key() == Key::Enter { page.set(1); revision += 1; },
                        }
                    }
                    label { class: "field", "Dari tanggal"
                        input { r#type: "date", value: "{date_from}", onchange: move |event| date_from.set(event.value()), }
                    }
                    label { class: "field", "Sampai tanggal"
                        input { r#type: "date", value: "{date_to}", onchange: move |event| date_to.set(event.value()), }
                    }
                    Button {
                        variant: ButtonVariant::Default,
                        onclick: move |_| { page.set(1); revision += 1; },
                        "Terapkan filter"
                    }
                }
                if let Some(message) = error {
                    p { class: "notice notice--error", role: "alert", "{message}" }
                } else if let Some(data) = items {
                    if data.migration_missing {
                        p { class: "notice notice--warning", role: "status", "Kolom scope private belum tersedia pada database ini. Data private disembunyikan." }
                    }
                    p { class: "content-copy", "{data.total} rekam medis · Halaman {data.page} dari {page_count.max(1)}" }
                    if data.items.is_empty() {
                        p { class: "medical-records-empty", "Tidak ada rekam medis pada filter ini." }
                    } else {
                        div { class: "medical-records-list",
                            for record in &data.items {
                                MedicalRecordCard { key: "{record.id}", record: record.clone(), private_mode: mode() == "forensic_private" }
                            }
                        }
                        nav { class: "medical-records-pagination", "aria-label": "Halaman daftar rekam medis",
                            Button {
                                variant: ButtonVariant::Outline,
                                disabled: page() <= 1,
                                onclick: move |_| { page -= 1; revision += 1; },
                                "Sebelumnya"
                            }
                            span { "Halaman {page}" }
                            Button {
                                variant: ButtonVariant::Outline,
                                disabled: page() >= page_count,
                                onclick: move |_| { page += 1; revision += 1; },
                                "Berikutnya"
                            }
                        }
                    }
                } else {
                    p { class: "content-copy", role: "status", "Memuat rekam medis…" }
                }
            }
        }
    }
}

#[component]
fn MedicalRecordCard(record: MedicalRecordListItem, private_mode: bool) -> Element {
    let record_code = record.record_code.as_deref().unwrap_or("Nomor belum tersedia");
    let occupation = record
        .patient_occupation
        .as_deref()
        .unwrap_or("Pekerjaan belum dicatat");
    let doctor = record.doctor_name.as_deref().unwrap_or("Belum dicatat");
    let operation = record.jenis_operasi.as_deref().unwrap_or("-");
    let mode = if private_mode { "forensic_private" } else { "standard" };
    let detail_href = format!("/medical-records/detail?id={}&mode={mode}", record.id);
    rsx! {
        article { class: "medical-record-card",
            div { class: "medical-record-card__heading",
                div {
                    h2 { "{record.patient_name}" }
                    p { class: "content-copy", "{record_code}" }
                }
                span { class: "medical-record-date", "{record.created_at}" }
            }
            p { class: "medical-record-card__meta",
                "{occupation}"
                if let Some(dob) = &record.patient_dob { " · Lahir {dob}" }
                if let Some(gender) = &record.patient_gender { " · {gender}" }
            }
            p { class: "medical-record-card__meta",
                "Dokter: {doctor}"
                if let Some(assistant) = &record.assistant_name { " · Asisten: {assistant}" }
            }
            p { class: "medical-record-card__meta",
                "Operasi: {operation}"
                if let Some(level) = &record.operasi_type { " · {level}" }
                if let Some(provider) = &record.source_provider { " · Sumber: {provider}" }
            }
            a { class: "medical-record-detail-link", href: "{detail_href}", "Buka detail rekam medis" }
            if record.can_delete { MedicalRecordDeleteAction { record_id: record.id, mode: mode.to_owned() } }
            if !record.can_edit && !record.can_delete && private_mode {
                p { class: "medical-record-card__permission", "Akses baca saja" }
            }
        }
    }
}

fn current_query_value(name: &str) -> Option<String> {
    let query = web_sys::window()?.location().search().ok()?;
    query
        .trim_start_matches('?')
        .split('&')
        .filter_map(|part| part.split_once('='))
        .find_map(|(key, value)| (key == name).then(|| value.to_owned()))
}

async fn load_medical_record_detail(path: &str) -> Result<MedicalRecordDetailResponse, String> {
    let response = Request::get(path)
        .send()
        .await
        .map_err(|_| "Detail rekam medis belum dapat dimuat.".to_owned())?;
    let status = response.status();
    let body = response
        .json::<MedicalRecordDetailResponse>()
        .await
        .map_err(|_| "Detail rekam medis belum dapat dimuat.".to_owned())?;
    if status >= 400 || !body.success {
        return Err("Detail rekam medis tidak dapat diakses.".to_owned());
    }
    Ok(body)
}

#[component]
fn MedicalRecordDetailPage() -> Element {
    let record_id = current_query_value("id").unwrap_or_default();
    let mode = current_query_value("mode").unwrap_or_else(|| "standard".to_owned());
    let valid_id = record_id.parse::<i64>().is_ok_and(|id| id > 0);
    let request_path = format!(
        "/api/ui/medical-records/{record_id}?mode={}",
        encode_query_component(&mode)
    );
    let detail = use_resource(move || {
        let request_path = request_path.clone();
        async move {
            if !valid_id {
                Err("ID rekam medis tidak valid.".to_owned())
            } else {
                load_medical_record_detail(&request_path).await
            }
        }
    });
    let result = detail.read().as_ref().cloned();
    let data = result.as_ref().and_then(|result| result.as_ref().ok());
    let error = result.as_ref().and_then(|result| result.as_ref().err());

    rsx! {
        document::Title { "Detail rekam medis | EMS2" }
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page medical-records-page",
            section { class: "content-card medical-record-detail",
                header { class: "content-header",
                    div {
                        h1 { "Detail rekam medis" }
                        p { class: "content-copy", "Konten klinis ditampilkan sebagai teks aman. Lampiran dibuka melalui endpoint file terotorisasi." }
                    }
                    a { class: "medical-record-back-link", href: "/medical-records?mode={mode}", "Kembali ke daftar" }
                }
                if let Some(message) = error {
                    p { class: "notice notice--error", role: "alert", "{message}" }
                } else if let Some(response) = data {
                    MedicalRecordDetailContent { record: response.record.clone(), mode: mode.clone() }
                } else {
                    p { class: "content-copy", role: "status", "Memuat detail rekam medis…" }
                }
            }
        }
    }
}

#[component]
fn MedicalRecordDetailContent(record: MedicalRecordDetailData, mode: String) -> Element {
    let citizen_id = record.patient_citizen_id.as_deref().unwrap_or("-");
    let dob = record.patient_dob.as_deref().unwrap_or("-");
    let occupation = record.patient_occupation.as_deref().unwrap_or("-");
    let phone = record.patient_phone.as_deref().unwrap_or("-");
    let gender = record.patient_gender.as_deref().unwrap_or("-");
    let blood_type = record.patient_blood_type.as_deref().unwrap_or("-");
    let address = record.patient_address.as_deref().unwrap_or("-");
    let patient_status = record.patient_status.as_deref().unwrap_or("-");
    let doctor = record
        .remote
        .as_ref()
        .map(|remote| remote.dpjp.name.as_str())
        .or(record.doctor_name.as_deref())
        .unwrap_or("-");
    let assistants = record
        .remote
        .as_ref()
        .map(|remote| {
            remote
                .assistants
                .iter()
                .map(|person| match person.identifier.as_deref() {
                    Some(identifier) => format!("{} ({identifier})", person.name),
                    None => person.name.clone(),
                })
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_else(|| record.assistant_names.clone().unwrap_or_else(|| "-".to_owned()));
    let creator = record
        .created_by_name
        .as_deref()
        .or_else(|| record.remote.as_ref().and_then(|remote| remote.created_by.as_deref()))
        .unwrap_or("-");
    let operation = record.jenis_operasi.as_deref().unwrap_or("-");
    let remote_record_number = record
        .remote
        .as_ref()
        .and_then(|remote| remote.record_number.as_deref())
        .unwrap_or("-");
    let remote_location = record
        .remote
        .as_ref()
        .and_then(|remote| remote.location.as_deref())
        .unwrap_or("-");
    rsx! {
        section { class: "medical-record-detail__hero",
            p { class: "medical-record-detail__eyebrow", "{record.record_code} · {record.created_at}" }
            h2 { "{record.patient_name}" }
            p { class: "content-copy", "{gender} · {occupation} · Scope {record.visibility_scope}" }
            if record.remote.is_some() {
                p { class: "content-copy", "Medical Center · {remote_record_number} · {remote_location}" }
            }
            if record.can_edit {
                a { class: "ru-button ru-button--default", href: "/medical-records/edit?id={record.id}&mode={mode}", "Edit rekam medis" }
            }
            if record.can_delete { MedicalRecordDeleteAction { record_id: record.id, mode: mode.clone() } }
        }
        section { class: "medical-record-detail__section",
            h3 { "Identitas pasien" }
            dl { class: "medical-record-detail__grid",
                div { dt { "Citizen ID" } dd { "{citizen_id}" } }
                div { dt { "Tanggal lahir" } dd { "{dob}" } }
                div { dt { "Telepon" } dd { "{phone}" } }
                div { dt { "Golongan darah" } dd { "{blood_type}" } }
                div { dt { "Alamat" } dd { "{address}" } }
                div { dt { "Status" } dd { "{patient_status}" } }
            }
        }
        section { class: "medical-record-detail__section",
            h3 { "Tim dan tindakan" }
            dl { class: "medical-record-detail__grid",
                div { dt { "Dokter DPJP" } dd { "{doctor}" } }
                div { dt { "Asisten" } dd { "{assistants}" } }
                if let Some(identifier) = record.remote.as_ref().and_then(|remote| remote.dpjp.identifier.as_deref()) {
                    div { dt { "Citizen ID DPJP" } dd { "{identifier}" } }
                }
                div { dt { "Jenis operasi" } dd { "{operation} · {record.operasi_type}" } }
                div { dt { "Dibuat oleh" } dd { "{creator}" } }
                if let Some(updated_at) = record.remote.as_ref().and_then(|remote| remote.updated_at.as_deref()) {
                    div { dt { "Pembaruan terakhir" } dd { "{updated_at}" } }
                }
                if let Some(provider) = &record.source_provider {
                    div { dt { "Sumber" } dd { "{provider}" } }
                }
            }
        }
        if let Some(remote) = &record.remote {
            for (section_index, section) in remote.sections.iter().enumerate() {
                section { class: "medical-record-detail__section",
                    key: "medical-center-section-{section_index}",
                    h3 { "{section.title}" }
                    dl { class: "medical-record-detail__grid",
                        for (field_index, field) in section.fields.iter().enumerate() {
                            div { key: "medical-center-field-{section_index}-{field_index}",
                                dt { "{field.label}" }
                                dd { "{field.value}" }
                            }
                        }
                    }
                }
            }
        } else {
            section { class: "medical-record-detail__section",
                h3 { "Hasil rekam medis" }
                pre { class: "medical-record-clinical-text", "{record.medical_result_text}" }
            }
        }
        section { class: "medical-record-detail__section",
            h3 { "Lampiran" }
            if record.attachments.is_empty() {
                p { class: "content-copy", "Tidak ada lampiran yang terdaftar." }
            } else {
                div { class: "medical-record-attachments",
                    for (index, attachment) in record.attachments.iter().enumerate() {
                        MedicalRecordAttachmentView { key: "{record.id}-{index}", attachment: attachment.clone() }
                    }
                }
            }
            if let Some(remote) = &record.remote {
                if !remote.photos.is_empty() {
                    h4 { "Foto dari Medical Center" }
                    div { class: "medical-record-attachments",
                        for (index, photo) in remote.photos.iter().enumerate() {
                            a { key: "remote-photo-{index}", href: "{photo}", target: "_blank", rel: "noopener noreferrer",
                                img { src: "{photo}", alt: "Foto remote Medical Center", loading: "lazy" }
                            }
                        }
                    }
                }
            }
        }
        if !record.history.is_empty() {
            section { class: "medical-record-detail__section",
                h3 { "Riwayat akses private" }
                ul { class: "medical-record-history",
                    for (index, item) in record.history.iter().enumerate() {
                        MedicalRecordHistoryRow { key: "{record.id}-history-{index}", item: item.clone() }
                    }
                }
            }
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordUpdatePayload {
    patient_name: String,
    patient_citizen_id: String,
    patient_occupation: String,
    patient_dob: String,
    patient_phone: String,
    patient_gender: String,
    patient_address: String,
    patient_status: String,
    medical_result: String,
    doctor_id: i64,
    assistant_ids: Vec<i64>,
    operation_type: String,
    jenis_operasi: String,
    mode: String,
}

async fn update_medical_record(
    csrf: &str,
    record_id: i64,
    payload: MedicalRecordUpdatePayload,
) -> Result<String, String> {
    use wasm_bindgen::JsCast;
    let form = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("medical-record-edit-form"))
        .ok_or_else(|| "Form edit rekam medis tidak tersedia.".to_owned())?
        .dyn_into::<web_sys::HtmlFormElement>()
        .map_err(|_| "Form edit rekam medis tidak valid.".to_owned())?;
    let form_data = web_sys::FormData::new_with_form(&form)
        .map_err(|_| "Data lampiran tidak dapat dibaca.".to_owned())?;
    for (key, value) in [
        ("patientName", payload.patient_name),
        ("patientCitizenId", payload.patient_citizen_id),
        ("patientOccupation", payload.patient_occupation),
        ("patientDob", payload.patient_dob),
        ("patientPhone", payload.patient_phone),
        ("patientGender", payload.patient_gender),
        ("patientAddress", payload.patient_address),
        ("patientStatus", payload.patient_status),
        ("medicalResult", payload.medical_result),
        ("doctorId", payload.doctor_id.to_string()),
        ("operationType", payload.operation_type),
        ("jenisOperasi", payload.jenis_operasi),
        ("mode", payload.mode),
    ] {
        form_data.append_with_str(key, &value).map_err(|_| "Data form tidak valid.".to_owned())?;
    }
    for assistant_id in payload.assistant_ids {
        form_data.append_with_str("assistantIds[]", &assistant_id.to_string())
            .map_err(|_| "Data tim medis tidak valid.".to_owned())?;
    }
    let request = Request::post(&format!("/api/ui/medical-records/{record_id}/edit"))
        .header("X-CSRF-TOKEN", csrf)
        .header("Accept", "application/json")
        .body(form_data)
        .map_err(|_| "Form edit rekam medis tidak valid.".to_owned())?;
    let response = request
        .send()
        .await
        .map_err(|_| "Pembaruan rekam medis gagal dikirim.".to_owned())?;
    let status = response.status();
    let body = response
        .json::<serde_json::Value>()
        .await
        .map_err(|_| "Respons pembaruan tidak valid.".to_owned())?;
    if status >= 400 || body["success"] != true {
        return Err(body["message"]
            .as_str()
            .unwrap_or("Rekam medis tidak dapat diperbarui.")
            .to_owned());
    }
    Ok(body["message"]
        .as_str()
        .unwrap_or("Rekam medis berhasil diperbarui.")
        .to_owned())
}

async fn delete_medical_record(csrf: &str, record_id: i64, mode: &str) -> Result<(), String> {
    let request = Request::post(&format!("/api/ui/medical-records/{record_id}/delete"))
        .header("X-CSRF-TOKEN", csrf)
        .json(&serde_json::json!({"mode": mode}))
        .map_err(|_| "Permintaan hapus rekam medis tidak valid.".to_owned())?;
    let response = request
        .send()
        .await
        .map_err(|_| "Penghapusan rekam medis gagal dikirim.".to_owned())?;
    let status = response.status();
    let body = response
        .json::<serde_json::Value>()
        .await
        .map_err(|_| "Respons penghapusan rekam medis tidak valid.".to_owned())?;
    if status >= 400 || body["success"] != true {
        return Err(body["message"]
            .as_str()
            .unwrap_or("Rekam medis tidak dapat dihapus.")
            .to_owned());
    }
    Ok(())
}

#[component]
fn MedicalRecordDeleteAction(record_id: i64, mode: String) -> Element {
    let mut busy = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    let csrf = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let csrf_value = csrf.read().as_ref().and_then(|value| value.as_ref().ok()).cloned();
    let error_message = error.read().clone();
    rsx! {
        div { class: "medical-record-delete-action",
            button { class: "ru-button ru-button--outline", r#type: "button", disabled: *busy.read() || csrf_value.is_none(), onclick: move |_| {
                if *busy.read() { return; }
                let confirmed = web_sys::window().is_some_and(|window| window.confirm_with_message("Hapus rekam medis ini secara permanen? Lampiran yang tidak dipakai rekam medis lain juga akan dihapus.").unwrap_or(false));
                if !confirmed { return; }
                let Some(csrf) = csrf_value.clone() else { error.set(Some("Token sesi tidak tersedia.".to_owned())); return; };
                busy.set(true);
                error.set(None);
                let mode = mode.clone();
                spawn(async move {
                    match delete_medical_record(&csrf, record_id, &mode).await {
                        Ok(()) => {
                            if let Some(window) = web_sys::window() { let _ = window.location().set_href(&format!("/medical-records?mode={mode}")); }
                        }
                        Err(message) => { error.set(Some(message)); busy.set(false); }
                    }
                });
            }, if *busy.read() { "Menghapus…" } else { "Hapus rekam medis" } }
            if let Some(message) = error_message { p { class: "notice notice--error", role: "alert", "{message}" } }
        }
    }
}

#[component]
fn MedicalRecordEditPage() -> Element {
    let record_id = current_query_value("id").unwrap_or_default();
    let mode = current_query_value("mode").unwrap_or_else(|| "standard".to_owned());
    let valid_id = record_id.parse::<i64>().is_ok_and(|id| id > 0);
    let request_path = format!(
        "/api/ui/medical-records/{record_id}?mode={}",
        encode_query_component(&mode)
    );
    let detail = use_resource(move || {
        let request_path = request_path.clone();
        async move {
            if !valid_id {
                return Err("ID rekam medis tidak valid.".to_owned());
            }
            load_medical_record_detail(&request_path).await
        }
    });
    let result = detail.read().as_ref().cloned();
    rsx! {
        document::Title { "Edit rekam medis | EMS2" }
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page medical-records-page",
            section { class: "content-card medical-record-detail",
                header { class: "content-header",
                    div { h1 { "Edit rekam medis" } p { class: "content-copy", "Simpan perubahan klinis dengan hati-hati. Lampiran yang sudah ada tetap dipertahankan." } }
                    a { class: "medical-record-back-link", href: "/medical-records/detail?id={record_id}&mode={mode}", "Kembali ke detail" }
                }
                match result {
                    Some(Ok(response)) if response.record.can_edit => rsx! { MedicalRecordEditForm { record: response.record.clone(), mode: mode.clone() } },
                    Some(Ok(_)) => rsx! { p { class: "notice notice--error", role: "alert", "Anda tidak memiliki izin untuk mengedit rekam medis ini." } },
                    Some(Err(message)) => rsx! { p { class: "notice notice--error", role: "alert", "{message}" } },
                    None => rsx! { p { class: "content-copy", role: "status", "Memuat data rekam medis…" } },
                }
            }
        }
    }
}

#[component]
fn MedicalRecordEditForm(record: MedicalRecordDetailData, mode: String) -> Element {
    let mut patient_name = use_signal(|| record.patient_name.clone());
    let mut citizen_id = use_signal(|| record.patient_citizen_id.clone().unwrap_or_default());
    let mut occupation = use_signal(|| record.patient_occupation.clone().unwrap_or_default());
    let mut dob = use_signal(|| record.patient_dob.clone().unwrap_or_default());
    let mut phone = use_signal(|| record.patient_phone.clone().unwrap_or_default());
    let mut gender = use_signal(|| record.patient_gender.clone().unwrap_or_default());
    let mut address = use_signal(|| record.patient_address.clone().unwrap_or_default());
    let mut patient_status = use_signal(|| record.patient_status.clone().unwrap_or_default());
    let mut medical_result = use_signal(|| record.medical_result_text.clone());
    let mut doctor_query = use_signal(|| record.doctor_name.clone().unwrap_or_default());
    let mut selected_doctor = use_signal(|| {
        record.doctor_id.map(|id| SearchableMedic {
            id,
            full_name: record.doctor_name.clone(),
            position: None,
        })
    });
    let mut doctor_results = use_signal(|| None::<Result<Vec<SearchableMedic>, String>>);
    let mut assistant_query = use_signal(String::new);
    let mut selected_assistants = use_signal(|| record.assistant_members.clone());
    let mut assistant_results = use_signal(|| None::<Result<Vec<SearchableMedic>, String>>);
    let mut operation_type = use_signal(|| record.operasi_type.clone());
    let mut jenis_operasi = use_signal(|| record.jenis_operasi.clone().unwrap_or_default());
    let mut save_state = use_signal(|| None::<Result<String, String>>);
    let mut saving = use_signal(|| false);
    let csrf = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let csrf_value = csrf.read().as_ref().and_then(|value| value.as_ref().ok()).cloned();
    let status = save_state.read().as_ref().cloned();
    let mode_for_save = mode.clone();
    let doctor_search_rows = doctor_results
        .read()
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let doctor_search_error = doctor_results
        .read()
        .as_ref()
        .and_then(|result| result.as_ref().err())
        .cloned();
    let assistant_search_rows = assistant_results
        .read()
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let assistant_search_error = assistant_results
        .read()
        .as_ref()
        .and_then(|result| result.as_ref().err())
        .cloned();
    let selected_assistant_rows = selected_assistants.read().clone();
    rsx! {
        if let Some(Ok(message)) = status.as_ref() { p { class: "notice notice--success", role: "status", "{message}" } }
        if let Some(Err(message)) = status.as_ref() { p { class: "notice notice--error", role: "alert", "{message}" } }
        form { id: "medical-record-edit-form", class: "medical-record-edit-form",
            div { class: "medical-record-detail__section",
                h2 { "Data pasien" }
                label { class: "form-field", "Nama pasien", input { class: "form-input", value: "{patient_name}", required: true, maxlength: "100", oninput: move |event| patient_name.set(event.value()) } }
                label { class: "form-field", "Citizen ID", input { class: "form-input", value: "{citizen_id}", required: true, maxlength: "50", oninput: move |event| citizen_id.set(event.value()) } }
                label { class: "form-field", "Pekerjaan", input { class: "form-input", value: "{occupation}", oninput: move |event| occupation.set(event.value()) } }
                label { class: "form-field", "Tanggal lahir", input { class: "form-input", r#type: "date", value: "{dob}", required: true, oninput: move |event| dob.set(event.value()) } }
                label { class: "form-field", "Telepon", input { class: "form-input", value: "{phone}", oninput: move |event| phone.set(event.value()) } }
                label { class: "form-field", "Jenis kelamin", select { class: "form-input", value: "{gender}", oninput: move |event| gender.set(event.value()), option { value: "", "Pilih" }, option { value: "Laki-laki", "Laki-laki" }, option { value: "Perempuan", "Perempuan" } } }
                label { class: "form-field", "Alamat", input { class: "form-input", value: "{address}", oninput: move |event| address.set(event.value()) } }
                label { class: "form-field", "Status pasien", input { class: "form-input", value: "{patient_status}", oninput: move |event| patient_status.set(event.value()) } }
            }
            div { class: "medical-record-detail__section",
                h2 { "Tim dan tindakan" }
                div { class: "medical-record-edit-team-search",
                    label { class: "form-field", "Cari dokter DPJP", input { class: "form-input", r#type: "search", autocomplete: "off", value: "{doctor_query}", oninput: move |event| { doctor_query.set(event.value()); doctor_results.set(None); } } }
                    button { class: "ru-button ru-button--outline", r#type: "button", disabled: doctor_query.read().trim().chars().count() < 2, onclick: move |_| {
                        let query = doctor_query.read().trim().to_owned();
                        spawn(async move {
                            let result = async {
                                let path = format!("/actions/search_medic.php?q={}", encode_query_component(&query));
                                let response = Request::get(&path).send().await.map_err(|_| "Pencarian dokter tidak tersedia.".to_owned())?;
                                if !response.ok() { return Err("Pencarian dokter tidak tersedia.".to_owned()); }
                                let body = response.json::<MedicSearchResponse>().await.map_err(|_| "Respons pencarian dokter tidak valid.".to_owned())?;
                                if body.success { Ok(body.medics) } else { Ok(Vec::new()) }
                            }.await;
                            if doctor_query.read().trim() == query { doctor_results.set(Some(result)); }
                        });
                    }, "Cari" }
                    if let Some(error) = doctor_search_error { p { class: "notice notice--error", role: "alert", "{error}" } }
                    if !doctor_search_rows.is_empty() {
                        div { class: "medical-record-edit-team-results", role: "listbox", aria_label: "Hasil pencarian dokter DPJP",
                            for medic in doctor_search_rows {
                                button { class: "medical-record-edit-team-option", r#type: "button", role: "option", key: "doctor-{medic.id}", onclick: move |_| { doctor_query.set(medic.full_name.clone().unwrap_or_default()); selected_doctor.set(Some(medic.clone())); doctor_results.set(None); },
                                    strong { "{medic.full_name.as_deref().unwrap_or_default()}" }
                                    span { "{medic.position.as_deref().unwrap_or_default()}" }
                                }
                            }
                        }
                    }
                    if let Some(medic) = selected_doctor.read().as_ref() { p { class: "content-copy", "DPJP dipilih: {medic.full_name.as_deref().unwrap_or_default()}" } }
                }
                div { class: "medical-record-edit-team-search",
                    label { class: "form-field", "Cari asisten operasi", input { class: "form-input", r#type: "search", autocomplete: "off", value: "{assistant_query}", oninput: move |event| { assistant_query.set(event.value()); assistant_results.set(None); } } }
                    button { class: "ru-button ru-button--outline", r#type: "button", disabled: assistant_query.read().trim().chars().count() < 2, onclick: move |_| {
                        let query = assistant_query.read().trim().to_owned();
                        spawn(async move {
                            let result = async {
                                let path = format!("/actions/search_user_rh.php?q={}&scope=assistant", encode_query_component(&query));
                                let response = Request::get(&path).send().await.map_err(|_| "Pencarian asisten tidak tersedia.".to_owned())?;
                                if !response.ok() { return Err("Pencarian asisten tidak tersedia.".to_owned()); }
                                response.json::<Vec<SearchableMedic>>().await.map_err(|_| "Respons pencarian asisten tidak valid.".to_owned())
                            }.await;
                            if assistant_query.read().trim() == query { assistant_results.set(Some(result)); }
                        });
                    }, "Cari" }
                    if let Some(error) = assistant_search_error { p { class: "notice notice--error", role: "alert", "{error}" } }
                    if !assistant_search_rows.is_empty() {
                        div { class: "medical-record-edit-team-results", role: "listbox", aria_label: "Hasil pencarian asisten operasi",
                            for medic in assistant_search_rows {
                                button { class: "medical-record-edit-team-option", r#type: "button", role: "option", key: "assistant-{medic.id}", onclick: move |_| { if !selected_assistants.read().iter().any(|selected| selected.id == medic.id) { selected_assistants.write().push(medic.clone()); } assistant_query.set(String::new()); assistant_results.set(None); },
                                    strong { "{medic.full_name.as_deref().unwrap_or_default()}" }
                                    span { "{medic.position.as_deref().unwrap_or_default()}" }
                                }
                            }
                        }
                    }
                    if selected_assistant_rows.is_empty() { p { class: "notice notice--warning", role: "status", "Pilih minimal satu asisten operasi." } }
                    div { class: "medical-record-edit-selected-team",
                        for medic in selected_assistant_rows {
                            span { class: "medical-record-edit-selected-person", key: "selected-assistant-{medic.id}",
                                "{medic.full_name.as_deref().unwrap_or_default()}"
                                button { class: "ru-button ru-button--ghost", r#type: "button", aria_label: "Hapus asisten {medic.full_name.as_deref().unwrap_or_default()}", onclick: move |_| selected_assistants.write().retain(|selected| selected.id != medic.id), "Hapus" }
                            }
                        }
                    }
                }
                label { class: "form-field", "Jenis operasi", select { class: "form-input", value: "{operation_type}", oninput: move |event| operation_type.set(event.value()), option { value: "minor", "Minor" }, option { value: "major", "Major" } } }
                label { class: "form-field", "Nama tindakan", input { class: "form-input", value: "{jenis_operasi}", oninput: move |event| jenis_operasi.set(event.value()) } }
            }
            div { class: "medical-record-detail__section medical-record-edit-form__clinical",
                h2 { "Hasil rekam medis" }
                label { class: "form-field", "Catatan klinis", textarea { class: "form-input", rows: "12", required: true, value: "{medical_result}", oninput: move |event| medical_result.set(event.value()) } }
                p { class: "content-copy", "Catatan disimpan sebagai teks aman. Pemformatan HTML dari editor lama tidak dipertahankan." }
            }
            div { class: "medical-record-detail__section",
                h2 { "Lampiran" }
                p { class: "content-copy", "Berkas lama tetap tersimpan jika tidak memilih pengganti. Maksimal 5 MB per gambar." }
                if record.attachments.is_empty() {
                    p { class: "content-copy", "Belum ada lampiran yang terdaftar." }
                } else {
                    div { class: "medical-record-attachments",
                        for (index, attachment) in record.attachments.iter().enumerate() {
                            MedicalRecordAttachmentView { key: "edit-{record.id}-{index}", attachment: attachment.clone() }
                        }
                    }
                }
                label { class: "form-field", "Ganti KTP", input { class: "form-input", r#type: "file", name: "ktpFile", accept: "image/jpeg,image/png" } }
                label { class: "form-field", "Tambah gambar pendukung", input { class: "form-input", r#type: "file", name: "supportingImageFiles[]", accept: "image/jpeg,image/png", multiple: true } }
                if mode == "forensic_private" {
                    label { class: "form-field", "Ganti surat visum", input { class: "form-input", r#type: "file", name: "visumLetterFile", accept: "image/jpeg,image/png" } }
                }
            }
            div { class: "medical-record-edit-actions",
                button { class: "ru-button ru-button--default", r#type: "button", disabled: *saving.read() || csrf_value.is_none(), onclick: move |_| {
                    if *saving.read() { return; }
                    let Some(csrf) = csrf_value.clone() else { save_state.set(Some(Err("Token sesi tidak tersedia.".to_owned()))); return; };
                    let Some(doctor_id) = selected_doctor.read().as_ref().map(|medic| medic.id) else { save_state.set(Some(Err("Pilih dokter DPJP dari hasil pencarian.".to_owned()))); return; };
                    let assistant_ids = selected_assistants.read().iter().map(|medic| medic.id).collect::<Vec<_>>();
                    if assistant_ids.is_empty() { save_state.set(Some(Err("Pilih minimal satu asisten operasi.".to_owned()))); return; }
                    saving.set(true);
                    let record_id = record.id;
                    let payload = MedicalRecordUpdatePayload {
                        patient_name: patient_name.read().clone(),
                        patient_citizen_id: citizen_id.read().clone(),
                        patient_occupation: occupation.read().clone(),
                        patient_dob: dob.read().clone(),
                        patient_phone: phone.read().clone(),
                        patient_gender: gender.read().clone(),
                        patient_address: address.read().clone(),
                        patient_status: patient_status.read().clone(),
                        medical_result: medical_result.read().clone(),
                        doctor_id,
                        assistant_ids,
                        operation_type: operation_type.read().clone(),
                        jenis_operasi: jenis_operasi.read().clone(),
                        mode: mode_for_save.clone(),
                    };
                    spawn(async move {
                        let result = update_medical_record(&csrf, record_id, payload).await;
                        saving.set(false);
                        save_state.set(Some(result));
                    });
                }, if *saving.read() { "Menyimpan…" } else { "Simpan perubahan" } }
                a { class: "ru-button ru-button--outline", href: "/medical-records/detail?id={record.id}&mode={mode}", "Batal" }
            }
        }
    }
}

#[component]
fn MedicalRecordHistoryRow(item: MedicalRecordHistoryData) -> Element {
    let actor = item.actor_name_snapshot.as_deref().unwrap_or("Pengguna");
    rsx! {
        li {
            "{item.created_at} · {item.action} · {actor}"
            if let Some(notes) = &item.notes { " · {notes}" }
        }
    }
}

#[component]
fn MedicalRecordAttachmentView(attachment: MedicalRecordAttachmentData) -> Element {
    let url = format!(
        "/ajax/secure_file.php?path={}",
        encode_query_component(&attachment.path)
    );
    rsx! {
        article { class: "medical-record-attachment",
            a { href: "{url}", target: "_blank", rel: "noopener noreferrer", "{attachment.label} · Buka file" }
            img { src: "{url}", alt: "Pratinjau {attachment.label}", loading: "lazy" }
        }
    }
}

#[component]
fn MedicalServicePreviewPage() -> Element {
    let mut service_type = use_signal(|| "Pingsan".to_owned());
    let mut service_detail = use_signal(|| "RS".to_owned());
    let mut operation_level = use_signal(|| "Ringan".to_owned());
    let mut quantity = use_signal(|| 1_i64);
    let mut medicine_areas = use_signal(Vec::<String>::new);
    let mut gunshot = use_signal(|| false);
    let mut patient_name = use_signal(String::new);
    let mut location = use_signal(|| "4017".to_owned());
    let mut payment_type = use_signal(|| "cash".to_owned());
    let mut dpjp_name = use_signal(String::new);
    let mut team_names = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut preview = use_signal(|| None::<Result<MedicalServicePricePreview, String>>);
    let mut stored = use_signal(|| None::<Result<MedicalServiceCreateResponse, String>>);
    let mut range = use_signal(|| "week4".to_owned());
    let mut from_date = use_signal(String::new);
    let mut to_date = use_signal(String::new);
    let mut current_page = use_signal(|| 1_u32);
    let mut filter_revision = use_signal(|| 0_u32);
    let mut selected_service_ids = use_signal(Vec::<i64>::new);
    let mut deletion_busy = use_signal(|| false);
    let mut confirm_service_delete = use_signal(|| false);
    let mut service_delete_notice = use_signal(|| None::<(bool, String)>);
    let error = page_message("ems2-error");
    let status = page_message("ems2-status");
    let summary_data = use_resource(move || {
        let range = range.read().clone();
        let from = from_date.read().clone();
        let to = to_date.read().clone();
        let page = current_page();
        filter_revision();
        let path = format!("/api/ui/medical-services?range={range}&from={from}&to={to}&page={page}");
        async move { load_medical_service_summary(&path).await }
    });
    let csrf_token = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let csrf = csrf_token
        .read()
        .as_ref()
        .and_then(|token| token.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let preview_csrf = csrf.clone();
    let store_csrf = csrf.clone();
    let delete_csrf = csrf.clone();

    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            section { class: "content-card",
                header { class: "content-header",
                    div {
                        h1 { "Input layanan EMS" }
                        p { class: "content-copy", "Harga dihitung ulang oleh server dari regulasi aktif. Operasi dan operasi plastik disimpan sebagai pembagian billing/cash." }
                    }
                }
                if let Some(message) = &error {
                    p { class: "notice notice--error", role: "alert", "{message}" }
                }
                if let Some(message) = &status {
                    p { class: "notice notice--success", role: "status", "{message}" }
                }
                if let Some((success, message)) = service_delete_notice() {
                    p { class: if success { "notice notice--success" } else { "notice notice--error" }, role: if success { "status" } else { "alert" }, "{message}" }
                }
                div { class: "medical-preview-form",
                    label { class: "field", "Jenis layanan"
                        select { value: "{service_type}", onchange: move |event| {
                            let next = event.value();
                            service_detail.set(match next.as_str() {
                                "Pingsan" => "RS",
                                "Treatment" => "RS",
                                "Surat" => "Kesehatan",
                                "Operasi" => "Kecil",
                                "Rawat Inap" => "Reguler",
                                "Kematian" => "Pemakaman",
                                "Plastik" => "Operasi Plastik",
                                _ => "",
                            }.to_owned());
                            payment_type.set(if matches!(next.as_str(), "Operasi" | "Rawat Inap") { "billing" } else { "cash" }.to_owned());
                            medicine_areas.set(Vec::new());
                            service_type.set(next);
                            preview.set(None);
                            stored.set(None);
                        },
                            option { value: "Pingsan", "Pingsan" }
                            option { value: "Treatment", "Treatment" }
                            option { value: "Surat", "Surat" }
                            option { value: "Operasi", "Operasi" }
                            option { value: "Rawat Inap", "Rawat Inap" }
                            option { value: "Kematian", "Kematian" }
                            option { value: "Plastik", "Operasi Plastik" }
                        }
                    }
                    if service_type() != "Plastik" {
                    label { class: "field", "Detail layanan"
                        select { value: "{service_detail}", onchange: move |event| {
                            service_detail.set(event.value());
                            preview.set(None);
                        },
                            if service_type() == "Pingsan" {
                                option { value: "RS", "RS" }
                                option { value: "Paleto", "Paleto" }
                                option { value: "Gunung/Laut", "Gunung/Laut" }
                                option { value: "Zona Perang", "Zona Perang" }
                                option { value: "UFC", "UFC" }
                            } else if service_type() == "Treatment" {
                                option { value: "RS", "RS" }
                                option { value: "Luar", "Luar RS" }
                            } else if service_type() == "Surat" {
                                option { value: "Kesehatan", "Kesehatan" }
                                option { value: "Psikologi", "Psikologi" }
                            } else if service_type() == "Operasi" {
                                option { value: "Kecil", "Kecil" }
                                option { value: "Besar", "Besar" }
                            } else if service_type() == "Rawat Inap" {
                                option { value: "Reguler", "Reguler" }
                                option { value: "VIP", "VIP" }
                            } else {
                                option { value: "Pemakaman", "Pemakaman" }
                                option { value: "Kremasi", "Kremasi" }
                            }
                        }
                    }
                    }
                    if service_type() == "Operasi" {
                        label { class: "field", "Tingkat operasi"
                            select { value: "{operation_level}", onchange: move |event| {
                                operation_level.set(event.value());
                                preview.set(None);
                            },
                                option { value: "Ringan", "Ringan" }
                                option { value: "Sedang", "Sedang" }
                                option { value: "Berat", "Berat" }
                            }
                        }
                    }
                    if service_type() == "Rawat Inap" {
                        label { class: "field", "Jumlah hari"
                            input { r#type: "number", min: "1", max: "365", value: "{quantity}", oninput: move |event| {
                                quantity.set(event.value().parse::<i64>().unwrap_or(1).clamp(1, 365));
                                preview.set(None);
                            } }
                        }
                    }
                    if matches!(service_type().as_str(), "Pingsan" | "Treatment") {
                        label { class: "field field-checkbox",
                            input { r#type: "checkbox", checked: "{gunshot}", onchange: move |event| {
                                gunshot.set(event.checked());
                                preview.set(None);
                            } }
                            "Luka tembak"
                        }
                        fieldset { class: "medical-medicine-areas",
                            legend { "Area luka / obat digunakan" }
                            div { class: "medical-medicine-grid",
                                for area in MEDICAL_SERVICE_MEDICINE_AREAS {
                                    {
                                        let area_value = area.to_owned();
                                        let checked = medicine_areas.read().contains(&area_value);
                                        rsx! {
                                            label { key: "{area}", class: "field field-checkbox",
                                                input { r#type: "checkbox", checked,
                                                    onchange: move |event| {
                                                        let mut selected = medicine_areas.read().clone();
                                                        if event.checked() {
                                                            if !selected.contains(&area_value) { selected.push(area_value.clone()); }
                                                        } else {
                                                            selected.retain(|item| item != &area_value);
                                                        }
                                                        medicine_areas.set(selected);
                                                        preview.set(None);
                                                        stored.set(None);
                                                    }
                                                }
                                                "{area}"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    label { class: "field", "Nama pasien (opsional)"
                        input { r#type: "text", maxlength: "100", value: "{patient_name}", oninput: move |event| { patient_name.set(event.value()); stored.set(None); } }
                    }
                    if matches!(service_type().as_str(), "Pingsan" | "Treatment" | "Kematian") && !(matches!(service_type().as_str(), "Pingsan" | "Treatment") && service_detail() == "RS") {
                        label { class: "field", "Koordinat lokasi (maks. 4 digit)"
                            input { r#type: "text", inputmode: "numeric", maxlength: "4", value: "{location}", oninput: move |event| {
                                let digits = event.value().chars().filter(char::is_ascii_digit).take(4).collect::<String>();
                                location.set(digits);
                                stored.set(None);
                            } }
                        }
                    }
                    if service_type() == "Operasi" {
                        label { class: "field", "Nama DPJP"
                            input { r#type: "text", maxlength: "100", value: "{dpjp_name}", oninput: move |event| { dpjp_name.set(event.value()); stored.set(None); } }
                        }
                        label { class: "field", "Nama tim operasi (pisahkan dengan koma)"
                            input { r#type: "text", value: "{team_names}", oninput: move |event| { team_names.set(event.value()); stored.set(None); } }
                        }
                    }
                    if service_type() == "Rawat Inap" {
                        p { class: "content-copy", "Pembayaran rawat inap menggunakan billing." }
                    }
                    if service_type() == "Kematian" {
                        label { class: "field", "Jenis pembayaran"
                            select { value: "{payment_type}", onchange: move |event| payment_type.set(event.value()),
                                option { value: "cash", "Cash" }
                                option { value: "billing", "Billing" }
                            }
                        }
                    }
                }
                div { class: "medical-preview-actions",
                    Button {
                        button_type: "button",
                        variant: ButtonVariant::Default,
                        disabled: busy() || csrf.is_empty(),
                        onclick: move |_| {
                            let csrf = preview_csrf.clone();
                            let service = service_type.read().clone();
                            let detail = service_detail.read().clone();
                            let level = operation_level.read().clone();
                            let qty = quantity();
                            let meds = medicine_areas.read().clone();
                            let gunshot_value = gunshot();
                            busy.set(true);
                            preview.set(None);
                            spawn(async move {
                                let result = calculate_medical_service_price(&csrf, &service, &detail, &level, qty, gunshot_value, &meds).await;
                                preview.set(Some(result));
                                busy.set(false);
                            });
                        },
                        if busy() { "Menghitung…" } else { "Pratinjau harga" }
                    }
                    Button {
                        button_type: "button",
                        variant: ButtonVariant::Success,
                        disabled: busy() || csrf.is_empty() || (service_type() == "Operasi" && dpjp_name.read().trim().is_empty()),
                        onclick: move |_| {
                            let csrf = store_csrf.clone();
                            let service = service_type.read().clone();
                            let detail = service_detail.read().clone();
                            let level = operation_level.read().clone();
                            let qty = quantity();
                            let meds = medicine_areas.read().clone();
                            let gunshot_value = gunshot();
                            let patient = patient_name.read().clone();
                            let place = location.read().clone();
                            let payment = payment_type.read().clone();
                            let dpjp = dpjp_name.read().clone();
                            let teams = team_names.read().split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect::<Vec<_>>();
                            busy.set(true);
                            stored.set(None);
                            spawn(async move {
                                let input = MedicalServiceCreateInput {
                                    service_type: service,
                                    service_detail: detail,
                                    operasi_tingkat: level,
                                    qty,
                                    is_gunshot: if gunshot_value { "1" } else { "0" }.to_owned(),
                                    meds,
                                    patient_name: patient,
                                    location: place,
                                    payment_type: payment,
                                    dpjp_name: dpjp,
                                    team_names: teams,
                                };
                                let result = store_medical_service(&csrf, &input).await;
                                if result.is_ok() {
                                    filter_revision.set(filter_revision() + 1);
                                }
                                stored.set(Some(result));
                                busy.set(false);
                            });
                        },
                        if busy() { "Menyimpan…" } else { "Simpan layanan" }
                    }
                }
                match stored.read().as_ref() {
                    Some(Ok(result)) => rsx! { section { class: "notice notice--success", role: "status", h2 { "Layanan tersimpan" } p { "{result.message}. Total tercatat: ${result.total}." } }
                    },
                    Some(Err(message)) => rsx! { p { class: "notice notice--error", role: "alert", "{message}" } },
                    _ => rsx! {},
                }
                match preview.read().as_ref() {
                    Some(Ok(result)) if result.success => rsx! {
                        section { class: "notice notice--success", role: "status",
                            h2 { "Total: ${result.total}" }
                            p { "Harga dasar: ${result.breakdown.base_price}" }
                            if result.breakdown.medicine.count > 0 {
                                p { "Obat: {result.breakdown.medicine.count} × ${result.breakdown.medicine.per_item} = ${result.breakdown.medicine.subtotal} ({result.breakdown.medicine.medicine_type})" }
                            }
                        }
                    },
                    Some(Err(message)) => rsx! { p { class: "notice notice--error", role: "alert", "{message}" } },
                    _ => rsx! {},
                }
            }
            section { class: "content-card medical-service-history",
                header { class: "content-header",
                    div {
                        h2 { "Rekapan Medis & Transaksi" }
                        p { class: "content-copy", "Rekap pemakaian, pembayaran, dan transaksi layanan Anda." }
                    }
                }
                div { class: "medical-history-filter",
                    label { class: "field", "Rentang tanggal"
                        select { value: "{range}", onchange: move |event| { range.set(event.value()); current_page.set(1); selected_service_ids.set(Vec::new()); },
                            option { value: "today", "Hari ini" }
                            option { value: "yesterday", "Kemarin" }
                            option { value: "last7", "7 hari terakhir" }
                            option { value: "week1", "Minggu 1" }
                            option { value: "week2", "Minggu 2" }
                            option { value: "week3", "Minggu 3" }
                            option { value: "week4", "Minggu berjalan" }
                            option { value: "month1", "Bulan ini" }
                            option { value: "custom", "Custom" }
                        }
                    }
                    if range() == "custom" {
                        label { class: "field", "Dari tanggal"
                            input { r#type: "date", value: "{from_date}", oninput: move |event| { from_date.set(event.value()); current_page.set(1); selected_service_ids.set(Vec::new()); } }
                        }
                        label { class: "field", "Sampai tanggal"
                            input { r#type: "date", value: "{to_date}", oninput: move |event| { to_date.set(event.value()); current_page.set(1); selected_service_ids.set(Vec::new()); } }
                        }
                    }
                    Button { button_type: "button", variant: ButtonVariant::Outline, onclick: move |_| { current_page.set(1); selected_service_ids.set(Vec::new()); filter_revision.set(filter_revision() + 1); }, "Terapkan filter" }
                }
                match summary_data.read().as_ref() {
                    None => rsx! { p { class: "notice notice--loading", "Memuat rekap layanan…" } },
                    Some(Err(message)) => rsx! { p { class: "notice notice--error", role: "alert", "{message}" } },
                    Some(Ok(data)) => {
                        let visible_ids = data.sales.iter().map(|sale| sale.id).collect::<Vec<_>>();
                        let all_visible_selected = !visible_ids.is_empty()
                            && visible_ids.iter().all(|id| selected_service_ids.read().contains(id));
                        rsx! {
                        p { class: "content-copy", "Rentang aktif: {data.from} – {data.to}" }
                        div { class: "data-grid medical-service-recap-grid",
                            DashboardValue { label: "Bandage", value: data.recap.bandage.to_string() }
                            DashboardValue { label: "P3K", value: data.recap.p3k.to_string() }
                            DashboardValue { label: "Gauze", value: data.recap.gauze.to_string() }
                            DashboardValue { label: "Iodine", value: data.recap.iodine.to_string() }
                            DashboardValue { label: "Syringe", value: data.recap.syringe.to_string() }
                            DashboardValue { label: "Billing", value: format!("${}", data.recap.billing) }
                            DashboardValue { label: "Cash", value: format!("${}", data.recap.cash) }
                            DashboardValue { label: "Total", value: format!("${}", data.recap.total) }
                        }
                        div { class: "medical-service-table-wrap",
                            table { class: "medical-service-table",
                                thead { tr {
                                    th {
                                        input {
                                            r#type: "checkbox",
                                            checked: all_visible_selected,
                                            "aria-label": "Pilih semua transaksi di halaman ini",
                                            onchange: move |event| {
                                                let mut selected = selected_service_ids();
                                                if event.checked() {
                                                    for id in &visible_ids {
                                                        if !selected.contains(id) { selected.push(*id); }
                                                    }
                                                } else {
                                                    selected.retain(|id| !visible_ids.contains(id));
                                                }
                                                selected_service_ids.set(selected);
                                            }
                                        }
                                    }
                                    th { "Waktu" } th { "Layanan" } th { "Detail" } th { "Pasien" } th { "Pembayaran" } th { "Total" }
                                } }
                                tbody {
                                    for sale in &data.sales {
                                        {
                                            let sale_id = sale.id;
                                            let patient_name = sale.patient_name.as_deref().unwrap_or("-").to_owned();
                                            let payment_type = sale.payment_type.as_deref().unwrap_or("-").to_uppercase();
                                            rsx! {
                                                tr { key: "{sale.id}",
                                                    td {
                                                        input {
                                                            r#type: "checkbox",
                                                            checked: selected_service_ids.read().contains(&sale_id),
                                                            "aria-label": "Pilih transaksi {sale_id}",
                                                            onchange: move |event| {
                                                                let mut selected = selected_service_ids();
                                                                if event.checked() {
                                                                    if !selected.contains(&sale_id) { selected.push(sale_id); }
                                                                } else {
                                                                    selected.retain(|id| *id != sale_id);
                                                                }
                                                                selected_service_ids.set(selected);
                                                            }
                                                        }
                                                    }
                                                    td { "{sale.created_at}" }
                                                    td { "{sale.service_type}" }
                                                    td { "{sale.service_detail}" }
                                                    td { "{patient_name}" }
                                                    td { "{payment_type}" }
                                                    td { "${sale.total}" }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        div { class: "medical-history-pagination",
                            p { class: "content-copy", "{data.total_count} transaksi · halaman {data.page} dari {data.page_count}" }
                            div { class: "medical-preview-actions",
                                Button { button_type: "button", variant: ButtonVariant::Outline, disabled: data.page <= 1, onclick: move |_| { selected_service_ids.set(Vec::new()); current_page.set(current_page().saturating_sub(1).max(1)); }, "Sebelumnya" }
                                Button { button_type: "button", variant: ButtonVariant::Outline, disabled: data.page >= data.page_count, onclick: move |_| { selected_service_ids.set(Vec::new()); current_page.set(current_page() + 1); }, "Berikutnya" }
                            }
                        }
                        if !selected_service_ids.read().is_empty() {
                            div { class: "medical-preview-actions",
                                Button {
                                    button_type: "button",
                                    variant: ButtonVariant::Destructive,
                                    disabled: deletion_busy(),
                                    onclick: move |_| confirm_service_delete.set(true),
                                    "Hapus {selected_service_ids.read().len()} transaksi terpilih"
                                }
                            }
                        }
                        if confirm_service_delete() {
                            div { class: "salary-payment-overlay", role: "presentation",
                                section { class: "salary-payment-dialog", role: "dialog", "aria-modal": "true", "aria-labelledby": "medical-service-delete-title",
                                    h2 { id: "medical-service-delete-title", "Hapus transaksi terpilih?" }
                                    p { class: "content-copy", "{selected_service_ids.read().len()} transaksi layanan yang dipilih akan dihapus permanen." }
                                    div { class: "salary-payment-actions",
                                        Button { button_type: "button", variant: ButtonVariant::Outline, disabled: deletion_busy(), onclick: move |_| confirm_service_delete.set(false), "Batal" }
                                        Button {
                                            button_type: "button",
                                            variant: ButtonVariant::Destructive,
                                            disabled: deletion_busy(),
                                            onclick: move |_| {
                                                let csrf = delete_csrf.clone();
                                                let ids = selected_service_ids();
                                                if csrf.is_empty() {
                                                    service_delete_notice.set(Some((false, "Token sesi tidak tersedia. Muat ulang halaman.".to_owned())));
                                                    return;
                                                }
                                                deletion_busy.set(true);
                                                confirm_service_delete.set(false);
                                                service_delete_notice.set(None);
                                                spawn(async move {
                                                    match delete_medical_services(&csrf, &ids).await {
                                                        Ok(result) => {
                                                            service_delete_notice.set(Some((true, result.message)));
                                                            selected_service_ids.set(Vec::new());
                                                            current_page.set(1);
                                                            filter_revision.set(filter_revision() + 1);
                                                        }
                                                        Err(message) => service_delete_notice.set(Some((false, message))),
                                                    }
                                                    deletion_busy.set(false);
                                                });
                                            },
                                            if deletion_busy() { "Menghapus…" } else { "Hapus permanen" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    },
                }
            }
        }
    }
}

#[component]
fn MedicalCenterMonitorPage() -> Element {
    let data = use_resource(|| load_json::<MonitorData>("/api/ui/medical-center-monitor"));
    let csrf_token = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let error = page_message("ems2-error");
    let status = page_message("ems2-status");

    match data.read().as_ref() {
        None => rsx! { main { class: "content-page", p { "Memuat monitoring…" } } },
        Some(Err(_)) => {
            rsx! { main { class: "content-page", p { role: "alert", "Data monitoring tidak dapat dimuat." } } }
        }
        Some(Ok(data)) => rsx! {
            document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
            main { class: "content-page",
                section { class: "content-card",
                    p { class: "login-eyebrow", "OPERASIONAL" }
                    h1 { "Monitoring GET Medical Center" }
                    p { class: "content-copy", "Status cache untuk hospital=roxwood. Data pasien tidak ditampilkan." }
                    if let Some(message) = &error {
                        p { class: "notice notice--error", role: "alert", "{message}" }
                    }
                    if let Some(message) = &status {
                        p { class: "notice notice--success", role: "status", "{message}" }
                    }
                    if !data.monitoring_available {
                        p { class: "notice notice--warning", role: "status", "Tabel monitoring belum tersedia di database ini." }
                    }
                    div { class: "data-grid data-grid--three",
                        DashboardValue { label: "Synced", value: data.state_counts.get("synced").copied().unwrap_or_default().to_string() }
                        DashboardValue { label: "Needs review", value: data.state_counts.get("needs_review").copied().unwrap_or_default().to_string() }
                        DashboardValue { label: "Stale", value: data.state_counts.get("stale").copied().unwrap_or_default().to_string() }
                    }
                    section { class: "monitor-panel",
                        div { class: "content-header",
                            h2 { "GET pull terakhir" }
                            form { method: "post", action: "/dashboard/medical_center_records_monitor.php",
                                input { name: "_token", r#type: "hidden", value: "{csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default()}" }
                                input { name: "action", r#type: "hidden", value: "manual_pull" }
                                Button { button_type: "submit", disabled: !data.monitoring_available || csrf_token.read().is_none(), variant: ButtonVariant::Secondary, size: ButtonSize::Sm, "Jalankan GET pull" }
                            }
                        }
                        if let Some(run) = &data.latest {
                            dl { class: "data-grid data-grid--two",
                                DashboardValue { label: "Status", value: run.status.clone() }
                                DashboardValue { label: "Mulai", value: run.started_at.as_deref().unwrap_or("—").to_owned() }
                                DashboardValue { label: "Selesai", value: run.finished_at.as_deref().unwrap_or("—").to_owned() }
                                DashboardValue { label: "Halaman", value: run.pages_fetched.to_string() }
                                DashboardValue { label: "Response", value: run.records_received.to_string() }
                                DashboardValue { label: "Disimpan/diperbarui", value: run.records_stored.to_string() }
                                DashboardValue { label: "Dilewati", value: run.records_skipped.to_string() }
                            }
                        } else {
                            p { class: "content-copy", "Belum ada hasil pull." }
                        }
                    }
                    a { class: "nav-link", href: "/dashboard", "Kembali ke dashboard" }
                }
            }
        },
    }
}

#[derive(Clone, Deserialize, PartialEq)]
struct VisumListResponse {
    rows: Vec<VisumEntry>,
    cases: Vec<VisumCaseOption>,
    can_create: bool,
}

#[derive(Clone, Deserialize, PartialEq)]
struct VisumEntry {
    id: i64,
    visum_code: String,
    private_patient_id: i64,
    case_code: String,
    patient_name: String,
    case_type: String,
    examination_date: String,
    doctor_user_id: i64,
    doctor_name: String,
    requesting_party: String,
    finding_summary: String,
    conclusion_text: Option<String>,
    recommendation_text: Option<String>,
    status: String,
    created_by: i64,
    created_by_name: String,
    created_at: String,
    can_edit: bool,
    can_delete: bool,
}

#[derive(Clone, Deserialize, PartialEq)]
struct VisumCaseOption {
    id: i64,
    case_code: String,
    patient_name: String,
    case_type: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct VisumDoctorOption {
    id: i64,
    full_name: Option<String>,
    position: Option<String>,
    division: Option<String>,
}

#[derive(Clone, Deserialize)]
struct VisumActionResponse {
    success: bool,
    message: String,
}

async fn load_forensic_visum() -> Result<VisumListResponse, String> {
    let response = Request::get("/api/ui/forensic-visum")
        .send()
        .await
        .map_err(|_| "Daftar hasil visum gagal dimuat.".to_owned())?;
    if !response.ok() {
        return Err("Akses hasil visum ditolak atau data belum tersedia.".to_owned());
    }
    response
        .json()
        .await
        .map_err(|_| "Respons hasil visum tidak valid.".to_owned())
}

async fn search_visum_doctors(query: String) -> Result<Vec<VisumDoctorOption>, String> {
    let path = format!(
        "/ajax/search_user_rh.php?q={}&scope=doctor",
        encode_query_component(&query)
    );
    let response = Request::get(&path)
        .send()
        .await
        .map_err(|_| "Pencarian dokter gagal.".to_owned())?;
    if !response.ok() {
        return Err("Pencarian dokter ditolak.".to_owned());
    }
    response
        .json()
        .await
        .map_err(|_| "Respons pencarian dokter tidak valid.".to_owned())
}

async fn submit_visum(csrf: &str, body: serde_json::Value) -> Result<String, String> {
    let request = Request::post("/api/ui/forensic-visum")
        .header("X-CSRF-TOKEN", csrf)
        .json(&body)
        .map_err(|_| "Permintaan visum tidak valid.".to_owned())?;
    let response = request
        .send()
        .await
        .map_err(|_| "Koneksi perubahan visum gagal.".to_owned())?;
    let ok = response.ok();
    let result = response
        .json::<VisumActionResponse>()
        .await
        .map_err(|_| "Respons perubahan visum tidak valid.".to_owned())?;
    if !ok || !result.success {
        return Err(result.message);
    }
    Ok(result.message)
}

#[component]
fn ForensicVisumPage() -> Element {
    let mut reload = use_signal(|| 0_u64);
    let data = use_resource(move || {
        let _generation = reload();
        load_forensic_visum()
    });
    let csrf = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let csrf = csrf
        .read()
        .as_ref()
        .and_then(|value| value.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let mut doctor_query = use_signal(String::new);
    let doctor_results = use_resource(move || {
        let query = doctor_query.read().trim().to_owned();
        async move {
            if query.chars().count() < 2 {
                Ok(Vec::new())
            } else {
                TimeoutFuture::new(250).await;
                search_visum_doctors(query).await
            }
        }
    });
    let mut selected_doctor = use_signal(|| None::<VisumDoctorOption>);
    let mut selected_case = use_signal(|| 0_i64);
    let mut examination_date = use_signal(String::new);
    let mut requesting_party = use_signal(String::new);
    let mut finding_summary = use_signal(String::new);
    let mut conclusion_text = use_signal(String::new);
    let mut recommendation_text = use_signal(String::new);
    let mut status = use_signal(|| "draft".to_owned());
    let mut busy = use_signal(|| false);
    let mut notice = use_signal(|| None::<(bool, String)>);
    let csrf_create = csrf.clone();
    let csrf_rows = csrf.clone();
    rsx! {
        document::Title { "Hasil Visum" }
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            header { class: "content-header",
                div { h1 { "Hasil Visum Forensic" } p { class: "content-copy", "Catat dan pantau hasil pemeriksaan yang terhubung ke kasus private." } }
                a { class: "nav-link", href: "/dashboard", "Kembali ke dashboard" }
            }
            if let Some((success, message)) = notice() {
                div { class: if success { "alert alert-success" } else { "alert alert-error" }, "{message}" }
            }
            match data.read().as_ref() {
                Some(Ok(response)) => rsx! {
                    if response.can_create {
                        section { class: "content-card forensic-form",
                            h2 { "Input Hasil Visum" }
                            label { "Kasus forensic" }
                            select { value: "{selected_case}", onchange: move |event| selected_case.set(event.value().parse().unwrap_or_default()),
                                option { value: "0", "Pilih kasus" }
                                for case in &response.cases { option { value: "{case.id}", "{case.case_code} — {case.patient_name} ({case.case_type})" } }
                            }
                            label { "Dokter pemeriksa" }
                            input { value: "{doctor_query}", placeholder: "Cari nama dokter pemeriksa", autocomplete: "off", oninput: move |event| { doctor_query.set(event.value()); selected_doctor.set(None); } }
                            if let Some(Ok(options)) = doctor_results.read().as_ref() {
                                if !options.is_empty() {
                                    div { class: "forensic-suggestions",
                                        for doctor in options.iter().take(8) {
                                            button { r#type: "button", class: "nav-link", onclick: { let doctor = doctor.clone(); move |_| { let name = doctor.full_name.clone().unwrap_or_default(); doctor_query.set(name); selected_doctor.set(Some(doctor.clone())); } },
                                                "{doctor.full_name.as_deref().unwrap_or_default()} · {doctor.position.as_deref().unwrap_or_default()}"
                                            }
                                        }
                                    }
                                }
                            }
                            label { "Tanggal pemeriksaan" }
                            input { r#type: "date", value: "{examination_date}", oninput: move |event| examination_date.set(event.value()) }
                            label { "Pihak peminta" }
                            input { value: "{requesting_party}", maxlength: "180", oninput: move |event| requesting_party.set(event.value()) }
                            label { "Ringkasan temuan" }
                            textarea { rows: "4", value: "{finding_summary}", oninput: move |event| finding_summary.set(event.value()) }
                            label { "Kesimpulan" }
                            textarea { rows: "3", value: "{conclusion_text}", oninput: move |event| conclusion_text.set(event.value()) }
                            label { "Rekomendasi" }
                            textarea { rows: "3", value: "{recommendation_text}", oninput: move |event| recommendation_text.set(event.value()) }
                            label { "Status" }
                            select { value: "{status}", onchange: move |event| status.set(event.value()),
                                option { value: "draft", "Draft" } option { value: "issued", "Issued" } option { value: "revised", "Revised" } option { value: "archived", "Archived" }
                            }
                            Button { disabled: busy() || selected_case() <= 0 || selected_doctor().is_none() || csrf_create.is_empty(), variant: ButtonVariant::Default, onclick: move |_| {
                                let csrf = csrf_create.clone();
                                let body = serde_json::json!({ "action": "save_visum", "private_patient_id": selected_case(), "doctor_user_id": selected_doctor().map(|doctor| doctor.id), "examination_date": examination_date(), "requesting_party": requesting_party(), "finding_summary": finding_summary(), "conclusion_text": conclusion_text(), "recommendation_text": recommendation_text(), "status": status() });
                                busy.set(true);
                                spawn(async move {
                                    match submit_visum(&csrf, body).await {
                                        Ok(message) => { notice.set(Some((true, message))); examination_date.set(String::new()); requesting_party.set(String::new()); finding_summary.set(String::new()); conclusion_text.set(String::new()); recommendation_text.set(String::new()); selected_case.set(0); selected_doctor.set(None); doctor_query.set(String::new()); reload += 1; }
                                        Err(message) => notice.set(Some((false, message))),
                                    }
                                    busy.set(false);
                                });
                            }, "Simpan Visum" }
                        }
                    }
                    section { class: "content-card",
                        h2 { "Daftar Hasil Visum" }
                        if response.rows.is_empty() { p { class: "content-copy", "Belum ada hasil visum yang dapat ditampilkan." } }
                        for row in &response.rows {
                            article { class: "forensic-record",
                                div { class: "forensic-record__heading", strong { "{row.visum_code}" } span { class: "badge", "{row.status}" } }
                                p { "{row.case_code} · {row.patient_name} · {row.case_type}" }
                                p { "Dokter: {row.doctor_name} · {row.examination_date} · Peminta: {row.requesting_party}" }
                                details { summary { "Lihat temuan dan kesimpulan" }
                                    p { "{row.finding_summary}" }
                                    if let Some(conclusion) = &row.conclusion_text { p { "Kesimpulan: {conclusion}" } }
                                    if let Some(recommendation) = &row.recommendation_text { p { "Rekomendasi: {recommendation}" } }
                                }
                                if row.can_edit {
                                    label { "Status" }
                                    select { value: "{row.status}", onchange: { let row = row.clone(); let csrf = csrf_rows.clone(); move |event| {
                                        let value = event.value();
                                        let csrf = csrf.clone();
                                        spawn(async move {
                                            match submit_visum(&csrf, serde_json::json!({"action":"update_visum_status", "visum_id":row.id, "status":value})).await {
                                                Ok(message) => { notice.set(Some((true, message))); reload += 1; }
                                                Err(message) => notice.set(Some((false, message))),
                                            }
                                        });
                                    } },
                                        option { value: "draft", "Draft" } option { value: "issued", "Issued" } option { value: "revised", "Revised" } option { value: "archived", "Archived" }
                                    }
                                }
                                if row.can_delete {
                                    Button { variant: ButtonVariant::Destructive, onclick: { let row = row.clone(); let csrf = csrf_rows.clone(); move |_| {
                                        let confirmed = web_sys::window().is_some_and(|window| window.confirm_with_message("Hapus permanen hasil visum ini?").unwrap_or(false));
                                        if confirmed {
                                            let csrf = csrf.clone();
                                            spawn(async move {
                                                match submit_visum(&csrf, serde_json::json!({"action":"delete_visum", "visum_id":row.id})).await {
                                                    Ok(message) => { notice.set(Some((true, message))); reload += 1; }
                                                    Err(message) => notice.set(Some((false, message))),
                                                }
                                            });
                                        }
                                    } }, "Hapus" }
                                }
                            }
                        }
                    }
                },
                Some(Err(message)) => rsx! { p { class: "alert alert-error", "{message}" } },
                None => rsx! { p { class: "content-copy", "Memuat hasil visum…" } },
            }
        }
    }
}

#[derive(Clone, Deserialize, PartialEq)]
struct ArchiveListResponse {
    rows: Vec<ArchiveEntry>,
    cases: Vec<ArchiveCaseOption>,
    visums: Vec<ArchiveVisumOption>,
    can_create: bool,
    can_view_history: bool,
}

#[derive(Clone, Deserialize, PartialEq)]
struct ArchiveEntry {
    id: i64,
    archive_code: String,
    private_patient_id: Option<i64>,
    visum_result_id: Option<i64>,
    archive_title: String,
    document_type: String,
    retention_until: Option<String>,
    status: String,
    notes: Option<String>,
    case_code: Option<String>,
    visum_code: Option<String>,
    created_by: i64,
    created_at: String,
    can_edit: bool,
    can_delete: bool,
    history: Vec<ArchiveHistoryEntry>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct ArchiveHistoryEntry {
    action: String,
    actor_name_snapshot: Option<String>,
    notes: Option<String>,
    created_at: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct ArchiveCaseOption {
    id: i64,
    case_code: String,
    patient_name: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct ArchiveVisumOption {
    id: i64,
    visum_code: String,
    case_code: String,
}

async fn load_forensic_archives() -> Result<ArchiveListResponse, String> {
    let response = Request::get("/api/ui/forensic-archives")
        .send()
        .await
        .map_err(|_| "Daftar arsip forensic gagal dimuat.".to_owned())?;
    if !response.ok() {
        return Err("Akses arsip forensic ditolak atau data belum tersedia.".to_owned());
    }
    response
        .json()
        .await
        .map_err(|_| "Respons arsip forensic tidak valid.".to_owned())
}

async fn submit_archive(csrf: &str, body: serde_json::Value) -> Result<String, String> {
    let request = Request::post("/api/ui/forensic-archives")
        .header("X-CSRF-TOKEN", csrf)
        .json(&body)
        .map_err(|_| "Permintaan arsip tidak valid.".to_owned())?;
    let response = request
        .send()
        .await
        .map_err(|_| "Koneksi perubahan arsip gagal.".to_owned())?;
    let ok = response.ok();
    let result = response
        .json::<VisumActionResponse>()
        .await
        .map_err(|_| "Respons perubahan arsip tidak valid.".to_owned())?;
    if !ok || !result.success {
        return Err(result.message);
    }
    Ok(result.message)
}

#[component]
fn ForensicArchivePage() -> Element {
    let mut reload = use_signal(|| 0_u64);
    let data = use_resource(move || {
        let _generation = reload();
        load_forensic_archives()
    });
    let csrf = use_resource(|| async {
        Request::get("/auth/csrf-token")
            .send()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())?
            .text()
            .await
            .map_err(|_| "Token sesi tidak tersedia.".to_owned())
    });
    let csrf = csrf
        .read()
        .as_ref()
        .and_then(|value| value.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let mut selected_case = use_signal(|| 0_i64);
    let mut selected_visum = use_signal(|| 0_i64);
    let mut title = use_signal(String::new);
    let mut document_type = use_signal(String::new);
    let mut retention_until = use_signal(String::new);
    let mut status = use_signal(|| "stored".to_owned());
    let mut notes = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut notice = use_signal(|| None::<(bool, String)>);
    let csrf_create = csrf.clone();
    let csrf_rows = csrf.clone();
    rsx! {
        document::Title { "Arsip Forensic" }
        document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
        main { class: "content-page",
            header { class: "content-header",
                div { h1 { "Arsip Forensic" } p { class: "content-copy", "Pantau retensi dan hubungan arsip dengan kasus serta hasil visum." } }
                a { class: "nav-link", href: "/dashboard", "Kembali ke dashboard" }
            }
            if let Some((success, message)) = notice() {
                div { class: if success { "alert alert-success" } else { "alert alert-error" }, "{message}" }
            }
            match data.read().as_ref() {
                Some(Ok(response)) => rsx! {
                    if response.can_create {
                        section { class: "content-card forensic-form",
                            h2 { "Input Arsip Forensic" }
                            p { class: "content-copy", "Hubungkan arsip ke kasus, hasil visum, atau keduanya." }
                            label { "Kasus forensic" }
                            select { value: "{selected_case}", onchange: move |event| selected_case.set(event.value().parse().unwrap_or_default()),
                                option { value: "0", "Tanpa kasus" }
                                for case in &response.cases { option { value: "{case.id}", "{case.case_code} — {case.patient_name}" } }
                            }
                            label { "Hasil visum" }
                            select { value: "{selected_visum}", onchange: move |event| selected_visum.set(event.value().parse().unwrap_or_default()),
                                option { value: "0", "Tanpa visum" }
                                for visum in &response.visums { option { value: "{visum.id}", "{visum.visum_code} — {visum.case_code}" } }
                            }
                            label { "Judul arsip" }
                            input { value: "{title}", maxlength: "180", oninput: move |event| title.set(event.value()) }
                            label { "Tipe dokumen" }
                            input { value: "{document_type}", maxlength: "100", oninput: move |event| document_type.set(event.value()) }
                            label { "Retensi sampai" }
                            input { r#type: "date", value: "{retention_until}", oninput: move |event| retention_until.set(event.value()) }
                            label { "Status" }
                            select { value: "{status}", onchange: move |event| status.set(event.value()),
                                option { value: "stored", "Stored" } option { value: "sealed", "Sealed" } option { value: "released", "Released" }
                            }
                            label { "Catatan" }
                            textarea { rows: "3", value: "{notes}", oninput: move |event| notes.set(event.value()) }
                            Button { disabled: busy() || selected_case() <= 0 && selected_visum() <= 0 || csrf_create.is_empty(), variant: ButtonVariant::Default, onclick: move |_| {
                                let csrf = csrf_create.clone();
                                let body = serde_json::json!({"action":"save_archive", "private_patient_id": if selected_case() > 0 { Some(selected_case()) } else { None }, "visum_result_id": if selected_visum() > 0 { Some(selected_visum()) } else { None }, "archive_title":title(), "document_type":document_type(), "retention_until":retention_until(), "status":status(), "notes":notes()});
                                busy.set(true);
                                spawn(async move {
                                    match submit_archive(&csrf, body).await {
                                        Ok(message) => { notice.set(Some((true, message))); selected_case.set(0); selected_visum.set(0); title.set(String::new()); document_type.set(String::new()); retention_until.set(String::new()); notes.set(String::new()); status.set("stored".to_owned()); reload += 1; }
                                        Err(message) => notice.set(Some((false, message))),
                                    }
                                    busy.set(false);
                                });
                            }, "Simpan Arsip" }
                        }
                    }
                    section { class: "content-card",
                        h2 { "Daftar Arsip Forensic" }
                        if response.rows.is_empty() { p { class: "content-copy", "Belum ada arsip yang dapat ditampilkan." } }
                        for row in &response.rows {
                            article { class: "forensic-record",
                                div { class: "forensic-record__heading", strong { "{row.archive_code} · {row.archive_title}" } span { class: "badge", "{row.status}" } }
                                p { "Tipe: {row.document_type} · Retensi: {row.retention_until.as_deref().unwrap_or_default()}" }
                                p { "Kasus: {row.case_code.as_deref().unwrap_or_default()} · Visum: {row.visum_code.as_deref().unwrap_or_default()}" }
                                details { summary { "Detail arsip" }
                                    p { "Dibuat: {row.created_at}" }
                                    if let Some(note) = &row.notes { p { "Catatan: {note}" } }
                                    if response.can_view_history {
                                        h3 { "Riwayat aktivitas" }
                                        if row.history.is_empty() { p { "Belum ada catatan aktivitas." } }
                                        for item in &row.history {
                                            p { "{item.action} · {item.actor_name_snapshot.as_deref().unwrap_or_default()} · {item.created_at}" }
                                            if let Some(note) = &item.notes { p { "{note}" } }
                                        }
                                    }
                                }
                                if row.can_edit {
                                    label { "Status" }
                                    select { value: "{row.status}", onchange: { let row = row.clone(); let csrf = csrf_rows.clone(); move |event| {
                                        let csrf = csrf.clone(); let value = event.value();
                                        spawn(async move {
                                            match submit_archive(&csrf, serde_json::json!({"action":"update_archive_status", "archive_id":row.id, "status":value})).await {
                                                Ok(message) => { notice.set(Some((true, message))); reload += 1; }
                                                Err(message) => notice.set(Some((false, message))),
                                            }
                                        });
                                    } },
                                        option { value: "stored", "Stored" } option { value: "sealed", "Sealed" } option { value: "released", "Released" }
                                    }
                                }
                                if row.can_delete {
                                    Button { variant: ButtonVariant::Destructive, onclick: { let row = row.clone(); let csrf = csrf_rows.clone(); move |_| {
                                        let confirmed = web_sys::window().is_some_and(|window| window.confirm_with_message("Hapus permanen arsip forensic ini?").unwrap_or(false));
                                        if confirmed {
                                            let csrf = csrf.clone();
                                            spawn(async move {
                                                match submit_archive(&csrf, serde_json::json!({"action":"delete_archive", "archive_id":row.id})).await {
                                                    Ok(message) => { notice.set(Some((true, message))); reload += 1; }
                                                    Err(message) => notice.set(Some((false, message))),
                                                }
                                            });
                                        }
                                    } }, "Hapus" }
                                }
                            }
                        }
                    }
                },
                Some(Err(message)) => rsx! { p { class: "alert alert-error", "{message}" } },
                None => rsx! { p { class: "content-copy", "Memuat arsip forensic…" } },
            }
        }
    }
}
