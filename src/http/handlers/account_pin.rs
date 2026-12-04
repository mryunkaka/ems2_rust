use laravel::auth::Auth;
use laravel::hash::{self, Password};
use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct ChangePinInput {
    current_pin: Option<Password>,
    new_pin: Option<Password>,
    confirm_pin: Option<Password>,
}

pub async fn change(auth: Auth<User>, input: ValidRequest<ChangePinInput>) -> laravel::Result<Redirect> {
    let (form, _) = input.into_parts();
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login"));
    };
    let Some(current_pin) = form.current_pin.as_ref().map(|pin| pin.as_str().trim()) else {
        return Ok(pin_error("Semua field PIN harus diisi."));
    };
    let Some(new_pin) = form.new_pin.as_ref().map(|pin| pin.as_str().trim()) else {
        return Ok(pin_error("Semua field PIN harus diisi."));
    };
    let Some(confirm_pin) = form.confirm_pin.as_ref().map(|pin| pin.as_str().trim()) else {
        return Ok(pin_error("Semua field PIN harus diisi."));
    };

    if !valid_pin(current_pin) {
        return Ok(pin_error("PIN lama harus 4 digit angka."));
    }
    if !valid_pin(new_pin) {
        return Ok(pin_error("PIN baru harus 4 digit angka."));
    }
    if new_pin != confirm_pin {
        return Ok(pin_error("Konfirmasi PIN baru tidak sama."));
    }
    if current_pin == new_pin {
        return Ok(pin_error("PIN baru tidak boleh sama dengan PIN lama."));
    }
    if !hash::check(current_pin, &user.pin).await {
        return Ok(pin_error("PIN lama salah."));
    }

    let user_id = user.id;
    let password_hash = hash::make(new_pin).await?;
    laravel::db::query!("UPDATE user_rh SET pin = {password_hash} WHERE id = {user_id}")
        .update()
        .await?;

    Ok(Redirect::to("/account/documents").with("success", "PIN akun berhasil diperbarui."))
}

fn pin_error(message: &'static str) -> Redirect {
    Redirect::to("/account/documents").with("error", message)
}

fn valid_pin(pin: &str) -> bool {
    pin.len() == 4 && pin.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::valid_pin;

    #[test]
    fn pin_change_requires_four_ascii_digits_and_keeps_zero_prefixes() {
        assert!(valid_pin("0420"));
        assert!(valid_pin("0000"));
        assert!(!valid_pin("420"));
        assert!(!valid_pin("12345"));
        assert!(!valid_pin("12a4"));
        assert!(!valid_pin("１２３４"));
    }
}
