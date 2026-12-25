mod archive_pharmacy_activity;
mod check_pharmacy_presence;
mod cleanup_identity_temp;
mod deliver_web_push;
mod expire_leaves;
mod generate_salaries;
mod import_medical_center_cache;
mod inspire;
mod recover_roxy_queue;
mod restore_medical_center_mirrors;
mod sync_consumer_profiles;
mod sync_medical_center;
pub(crate) mod sync_spreadsheet;

use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
}

mod queue_medical_record_validation;

mod send_birthday_messages;
