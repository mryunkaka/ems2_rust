mod button;

use button::{Button, ButtonSize, ButtonVariant};
use dioxus::prelude::*;
use gloo_net::http::Request;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::collections::BTreeMap;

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

fn numeric_pin(value: &str) -> String {
    value.chars().filter(char::is_ascii_digit).take(4).collect()
}

#[cfg(test)]
mod tests {
    use super::numeric_pin;

    #[test]
    fn pin_input_keeps_only_four_digits_and_preserves_leading_zeroes() {
        assert_eq!(numeric_pin("0a1-23"), "0123");
        assert_eq!(numeric_pin("123456"), "1234");
        assert_eq!(numeric_pin("00"), "00");
    }
}

#[component]
fn App() -> Element {
    let pathname = web_sys::window()
        .and_then(|window| window.location().pathname().ok())
        .unwrap_or_default();

    match pathname.as_str() {
        "/dashboard/index.php" => rsx! { DashboardPage {} },
        "/dashboard/rekap_farmasi.php" => rsx! { PharmacyRecapPage {} },
        "/dashboard/medical_center_records_monitor.php" => rsx! { MedicalCenterMonitorPage {} },
        "/auth/register.php" => rsx! { RegistrationPage {} },
        _ => rsx! { LoginPage {} },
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
                p { class: "login-copy", "Gunakan nama lengkap dan PIN pegawai 4 digit angka untuk melanjutkan." }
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
                            a { class: "nav-link", href: "/auth/login.php?unit={unit}", "Batal" }
                            form { method: "post", action: "/auth/login_process.php",
                                input { name: "_token", r#type: "hidden", value: "{csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default()}" }
                                input { name: "force_login", r#type: "hidden", value: "1" }
                                input { name: "login_unit", r#type: "hidden", value: unit }
                                Button { button_type: "submit", variant: ButtonVariant::Warning, "Lanjutkan di perangkat ini" }
                            }
                        }
                    }
                }
                form { class: "login-form", method: "post", action: "/auth/login_process.php",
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
                            placeholder: "4 digit",
                            inputmode: "numeric",
                            pattern: "[0-9]{4}",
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
                                pin.set(numeric_pin(&event.value()));
                            }
                        }
                    }
                    input { name: "login_unit", r#type: "hidden", value: selected_unit() }
                    Button { button_type: "submit", variant: ButtonVariant::Default, size: ButtonSize::Large, full_width: true, "Masuk" }
                }
                p { class: "register-prompt", "Belum punya akun? "
                    a { href: "/auth/register.php?unit={unit}", "Daftar pegawai" }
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
                form { class: "registration-form", method: "post", action: "/auth/register_process.php", enctype: "multipart/form-data",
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
                                pattern: "[0-9]{4}",
                                minlength: "4",
                                autocapitalize: "off",
                                autocorrect: "off",
                                autocomplete: "off",
                                value: "{pin.read()}",
                                oninput: move |event| {
                                    pin.set(numeric_pin(&event.value()));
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
                        a { class: "nav-link", href: "/auth/login.php?unit={unit}", "Kembali ke login" }
                        Button { button_type: "submit", disabled: !csrf_token.read().as_ref().is_some_and(|token| token.is_ok()), size: ButtonSize::Large, "Daftar" }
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
                        form { method: "post", action: "/auth/logout.php",
                            input { name: "_token", r#type: "hidden", value: "{csrf_token.read().as_ref().and_then(|token| token.as_ref().ok()).cloned().unwrap_or_default()}" }
                            Button { button_type: "submit", variant: ButtonVariant::Outline, size: ButtonSize::Small, "Keluar" }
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
                            a { class: "nav-link", href: "/dashboard/medical_center_records_monitor.php", "Monitoring Rekam Medis GET" }
                        }
                    }
                    if data.can_view_pharmacy_recap {
                        nav { class: "dashboard-nav", "aria-label": "Farmasi",
                            h2 { "Farmasi" }
                            a { class: "nav-link", href: "/dashboard/rekap_farmasi.php", "Rekap Farmasi" }
                        }
                    }
                }
            }
        },
    }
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
                    a { class: "nav-link", href: "/dashboard/index.php", "Kembali ke dashboard" }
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
                    }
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
                        form { class: "pharmacy-sales-filter", method: "get", action: "/dashboard/rekap_farmasi.php",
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
                            a { class: "nav-link", href: "/dashboard/rekap_farmasi.php?range=week4", "Hanya transaksi saya" }
                        } else {
                            a { class: "nav-link", href: "/dashboard/rekap_farmasi.php?range=week4&show_all=1", "Tampilkan semua petugas" }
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
                        a { class: "nav-link", href: "/dashboard/rekap_farmasi.php", "Muat ulang" }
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
                    input { name: "consumer_name", required: true, minlength: "6", maxlength: "20", autocomplete: "off", autocapitalize: "characters", pattern: "[A-Za-z0-9]+", placeholder: "Huruf/angka, bukan angka saja" }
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
                                Button { button_type: "submit", disabled: !data.monitoring_available || csrf_token.read().is_none(), variant: ButtonVariant::Secondary, size: ButtonSize::Small, "Jalankan GET pull" }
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
                    a { class: "nav-link", href: "/dashboard/index.php", "Kembali ke dashboard" }
                }
            }
        },
    }
}
