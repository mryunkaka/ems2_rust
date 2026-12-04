use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};

#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);

    database
        .add_connection("mysql", ConnectionConfig::new("mysql://ems2:change-me@127.0.0.1/ems2"))
        .apply_env(env);

    database
}
