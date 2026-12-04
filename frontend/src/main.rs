mod button;

use button::{Button, ButtonSize, ButtonVariant};
use dioxus::prelude::*;
use gloo_net::http::Request;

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
