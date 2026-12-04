//! Authentication identity mapped to EMS2's existing `user_rh` table.

use laravel::auth::{Authenticatable, UserProvider};
use laravel::db;
use laravel::hash::PasswordHash;

#[derive(Clone, db::FromRow)]
pub struct User {
    pub id: i64,
    pub full_name: String,
    pub pin: PasswordHash,
    pub role: String,
    pub division: Option<String>,
    pub unit_code: Option<String>,
    pub can_view_all_units: Option<bool>,
    pub position: Option<String>,
    pub is_verified: bool,
    pub is_active: bool,
    pub remember_token: Option<String>,
}

impl Authenticatable for User {
    type Id = i64;
    const LOGIN_FIELD: &'static str = "full_name";

    fn auth_id(&self) -> Self::Id {
        self.id
    }
    fn auth_password(&self) -> Option<&PasswordHash> {
        Some(&self.pin)
    }
    fn remember_token(&self) -> Option<&str> {
        self.remember_token.as_deref()
    }
}

/// Reads EMS identities without creating or querying Laravel's scaffold `users` table.
pub struct EmsUsers;

impl UserProvider for EmsUsers {
    type User = User;

    async fn find(&self, id: &i64) -> laravel::Result<Option<User>> {
        let id = *id;
        db::query!("SELECT id, full_name, pin, role, division, unit_code, can_view_all_units, position, is_verified, is_active, NULL AS remember_token FROM user_rh WHERE id = {id} AND is_verified = 1 AND is_active = 1 AND resigned_at IS NULL")
            .select_one_as().await
    }

    async fn find_for_login(&self, login: &str) -> laravel::Result<Option<User>> {
        db::query!("SELECT id, full_name, pin, role, division, unit_code, can_view_all_units, position, is_verified, is_active, NULL AS remember_token FROM user_rh WHERE full_name = {login} AND is_verified = 1 AND is_active = 1 AND resigned_at IS NULL")
            .select_one_as().await
    }

    async fn update_password(&self, user: &User, password: &PasswordHash) -> laravel::Result<()> {
        let id = user.id;
        db::query!("UPDATE user_rh SET pin = {password} WHERE id = {id}")
            .update()
            .await?;
        Ok(())
    }

    async fn update_remember_token(&self, _user: &User, _token: &str) -> laravel::Result<()> {
        // EMS2 stores device tokens in `remember_tokens`, with hashed values and expiry. The
        // framework's single-token interface cannot safely represent that table's semantics.
        Err(laravel::Error::msg(
            "EMS2 device-token authentication is not implemented yet",
        ))
    }
}
