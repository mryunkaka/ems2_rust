# EMS2 authorization baseline

This is a source-level inventory, not a migrated or complete role/permission matrix. The source has no standalone role-permission table; PHP helpers and each page/action enforce combinations of active-account state, division, role, position, unit scope, and page-specific rules. A scan found 61 PHP files calling shared division, role, position, or unit guards. Every caller still needs its own row-level review and Rust server-side test.

## Account and role source

`user_rh` is the account table. Relevant authorization fields include `role`, `division`, `position`, `unit_code`, `can_view_all_units`, `is_verified`, and `is_active`. The account `role` ENUM permits legacy values:

- `Staff`
- `Interviewer & Trainer`
- `Probation Manager`
- `Staff Manager`
- `Manager`
- `Assisten Manager`
- `Lead Manager`
- `Head Manager`
- `Vice Director`
- `Director`

The PHP normalizer maps `Staff Manager` and `Assisten Manager` to canonical `Assisten Manager`; `Manager` and `Head Manager` map to canonical `Head Manager`. Valid role choices omit the legacy aliases `Staff Manager` and `Manager`. Preserve existing values in the database; normalize for checks and UI only.

Manager-plus checks include Probation Manager, Assisten Manager, Lead Manager, Head Manager, Vice Director, and Director. Director-level checks include Vice Director and Director. Interviewer & Trainer has its own HR page allowlist. These helpers do not replace the page-specific access checks.

## Division and position scope

Known division values are Medis, Executive, Secretary, Human Capital, Disciplinary Committee, Human Resource, General Affair, Medical Affair, and Forensic. Shared menu access allows Executive/Secretary across divisions, a user's own division, Human Capital into Human Resource and Disciplinary Committee, and Forensic into Medical Affair. Page-level access has additional explicit exceptions and per-page checks.

The source also defines aggregate scopes `All Divisi` and `All Divisi Manajemen`. Position values are trainee, paramedic, co-assistant, general practitioner, and specialist. Trainee guards and specialist-profile prerequisites must be checked at each action as well as page visibility.

Unit scope uses `roxwood` and `alta`; `can_view_all_units` allows switching between those units. Keep unit isolation in database queries and writes. A visible menu link is not authorization.

## Required Programmer Roxwood invariant

`ems_current_user_is_programmer_roxwood()` normalizes an optional `dr.` prefix and grants the account a bypass in the shared division/page guards. The sidebar also contains Programmer Roxwood-specific visibility. Rust now applies a shared policy to the Medical Center records monitor: Programmer Roxwood bypasses division, Executive users are also allowed, and other divisions are denied. The same policy controls the dashboard navigation item and the server route, with tests for an unrelated/empty Programmer division, Executive, and a denied division. The broader page/action matrix is still pending; this one route does not establish dashboard-wide parity.

## Parity work still required

For every dashboard/action/AJAX/API route, record its exact allowed roles, divisions, positions, unit scope, active/verified checks, ownership/data filters, and menu visibility. Build synthetic-account tests for all canonical roles, legacy role aliases, every division, position restrictions, both units, cross-unit access, inactive/unverified accounts, and Programmer Roxwood with empty, unrelated, and matching divisions. Exercise writes directly over HTTP to prove route guards cannot be bypassed by hiding or calling a URL manually.
