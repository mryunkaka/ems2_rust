---
name: ems2-migration
description: Preserve EMS2 behavior and protect hospital data while migrating features into Laravel for Rust.
---

# EMS2 migration rules

- Keep the target backend entirely in Rust with Laravel for Rust. Node.js is only for frontend dependencies and asset builds; do not add a Node server, PHP runtime, Composer, or PHP proxy.
- Treat medical records, HR, recruitment, pharmacy, authentication, uploads, AI, reports, scheduled work, and integrations as sensitive. Use synthetic fixtures only. Never print, log, commit, upload, or send patient or employee data to external services.
- Do not change production data or schema during migration. Restore the supplied SQL dump only into an isolated staging database. Make schema changes forward-only and additive unless a reviewed compatibility plan proves otherwise.
- Preserve existing URLs, request and response behavior, validation, sessions, role checks, business rules, and side effects. Verify reads and writes, not only that pages render.
- Programmer Roxwood has full dashboard access independent of division. Normalize an optional `dr.` prefix in its identity check, enforce the invariant on the server, and keep authorized sidebar links visible.
- Keep passwords and existing hashes unchanged. Verify the current hash format and implement a reversible per-login transition only if compatibility requires it.
- Redact sensitive fields from logs. Authorize every protected request and secure uploads, previews, and downloads. Use CSRF protection, safe output encoding, parameterized queries, secure cookies, and least-privilege storage.
- Do not claim parity or production readiness until the matching feature, authorization, database, job, upload, export, and deployment checks pass. Record unverified behavior as pending.
