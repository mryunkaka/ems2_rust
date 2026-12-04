use laravel::config::Section;
use laravel::time::ExactDuration;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct MedicalCenterApi {
    #[env(
        "MEDICAL_CENTER_API_URL",
        default = "https://medicalcenterime.my.id/api/rekam-medis?hospital=roxwood"
    )]
    pub url: String,
    #[env("MEDICAL_CENTER_API_KEY")]
    pub key: Option<String>,
    #[env("MEDICAL_CENTER_API_TIMEOUT", seconds, default = 45)]
    pub timeout: ExactDuration,
    #[env("MEDICAL_CENTER_API_MAX_PAGES", default = 100)]
    pub max_pages: u32,
}
