# ems2-rust

Laravel Rust full-stack application scaffolded with the official Laravel CLI (`laravel new ems2-rust --rust`). Runtime directory: `/mnt/project/ems2-rust`.

The app is Rust-native (Laravel Rust + Axum/Tokio); it does not use Laravel PHP. PostgreSQL 18 runs in Docker with persistent data under `storage/postgres`. The app uses the non-superuser `ems2_app` role; credentials stay in the ignored, mode-600 `.env`. The official health route is `/up`.

The systemd user service runs the release binary on port 8082 and starts at boot. A health watchdog restarts the service if `/up` stops responding. On incidents it records recent systemd logs and requests an advisory diagnosis from the configured OpenAI-compatible endpoint. The AI response is not executed as code or shell commands.

## Navicat access

Use Navicat's SSH tunnel; PostgreSQL is intentionally bound to `127.0.0.1:5432` on the VPS. In Navicat, set the database host/port to `127.0.0.1:5432`, database to `postgres`, and database user to `root`. Set the SSH host to `20.197.62.101:22` and SSH user to `saidadam28`, using the VPS SSH key. The root database password is stored on the VPS in `~/.config/ems2-rust/navicat-root.env` with mode `600`; it is not stored in this repository.
