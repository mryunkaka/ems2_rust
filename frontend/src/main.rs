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

#[component]
fn App() -> Element {
    let pathname = web_sys::window()
        .and_then(|window| window.location().pathname().ok())
        .unwrap_or_default();

    match pathname.as_str() {
        "/dashboard/index.php" => rsx! { DashboardPage {} },
        "/dashboard/medical_center_records_monitor.php" => rsx! { MedicalCenterMonitorPage {} },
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

#[component]
fn LoginPage() -> Element {
    let confirm_login = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .is_some_and(|query| query.split(['?', '&']).any(|part| part == "confirm=1"));
    let unit = selected_unit();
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
                p { class: "login-copy", "Gunakan nama lengkap dan PIN pegawai untuk melanjutkan." }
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
                        input { name: "pin", r#type: "password", inputmode: "numeric", autocomplete: "current-password", required: true, maxlength: "4", pattern: "[0-9]{4}" }
                    }
                    input { name: "login_unit", r#type: "hidden", value: selected_unit() }
                    Button { button_type: "submit", variant: ButtonVariant::Default, size: ButtonSize::Large, full_width: true, "Masuk" }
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

    match data.read().as_ref() {
        None => rsx! { main { class: "content-page", p { "Memuat dashboard…" } } },
        Some(Err(_)) => rsx! { main { class: "content-page", p { role: "alert", "Dashboard tidak dapat dimuat." } } },
        Some(Ok(data)) => rsx! {
            document::Link { rel: "stylesheet", href: asset!("/assets/main.css") }
            main { class: "content-page",
                section { class: "content-card",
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
                }
            }
        },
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
