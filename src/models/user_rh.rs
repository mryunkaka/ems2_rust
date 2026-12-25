use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::model;

#[model(table = "user_rh")]
#[derive(Authenticatable)]
pub struct UserRh {
    pub id: u64,
    #[auth(username)]
    pub full_name: String,
    #[column("pin")]
    #[default]
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[default]
    pub is_active: i16,
    #[default]
    pub is_verified: i16,
    #[default]
    pub role: String,
    #[default]
    pub batch: Option<i32>,
    #[default]
    pub unit_code: Option<String>,
    #[default]
    pub can_view_all_units: Option<i16>,
    #[default]
    pub citizen_id: Option<String>,
    #[default]
    #[serde(skip)]
    pub profile_photo: Option<String>,
    #[default]
    pub no_hp_ic: Option<String>,
    #[default]
    pub jenis_kelamin: Option<String>,
    #[default]
    pub file_ktp: Option<String>,
    #[default]
    pub file_skb: Option<String>,
    #[default]
    pub file_sim: Option<String>,
    #[default]
    pub file_kta: Option<String>,
    #[default]
    pub sertifikat_heli: Option<String>,
    #[default]
    pub sertifikat_operasi: Option<String>,
    #[default]
    pub dokumen_lainnya: Option<String>,
}

impl UserRh {
    pub fn is_programmer_roxwood(&self) -> bool {
        Self::is_programmer_name(&self.full_name)
            && (!crate::http::unit_scope::isolated() || (self.id == 5 && self.role == "Director"))
    }

    pub fn is_programmer_name(full_name: &str) -> bool {
        let name = full_name.trim().to_lowercase();
        let name = name
            .strip_prefix("dr. ")
            .or_else(|| name.strip_prefix("dr "))
            .unwrap_or(&name);
        name.split_whitespace().collect::<Vec<_>>().join(" ") == "programmer roxwood"
    }
}
