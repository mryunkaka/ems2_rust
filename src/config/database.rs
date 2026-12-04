use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};

#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);
    let timezone = env.get::<String>("DB_TIMEZONE").unwrap_or_else(|| "+07:00".to_owned());
    let timezone_seconds = crate::config::timezone::parse_timezone_offset(&timezone).unwrap_or(25_200);
    let sign = if timezone_seconds < 0 { '-' } else { '+' };
    let absolute_seconds = timezone_seconds.abs();
    let normalized_timezone = format!(
        "{sign}{:02}:{:02}",
        absolute_seconds / 3600,
        (absolute_seconds % 3600) / 60
    );

    database
        .add_connection(
            "mysql",
            ConnectionConfig::new("mysql://ems2:change-me@127.0.0.1/ems2").initialize(
                laravel::db::sqlx::AssertSqlSafe(format!("SET time_zone = '{normalized_timezone}'")),
            ),
        )
        .apply_env(env);

    database
}
