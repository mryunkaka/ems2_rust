mod ai_queue_birthdays;
mod ai_queue_medical_audits;
mod ai_queue_worker;
mod check_farmasi_online;
mod cleanup_applicant_files;
mod cleanup_farmasi;
mod cleanup_identity_temp;
mod expire_leave;
mod finalize_farmasi_quiz;
mod generate_weekly_salary;
mod inspire;
mod medical_center_pull;

use laravel::schedule::{self, Schedule, Weekday};
use laravel::time::ToSpan;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
    schedule
        .command("identity:cleanup-temp")
        .daily_at("17:00")
        .without_overlapping_for(2.hours());
    schedule
        .command("farmasi:check-online")
        .every_five_minutes()
        .without_overlapping_for(10.minutes());
    schedule
        .command("farmasi:cleanup")
        .daily_at("17:10")
        .without_overlapping_for(2.hours());
    schedule
        .command("farmasi:quiz-finalize-weekly")
        .weekly_on(Weekday::Sunday, "23:30")
        .without_overlapping_for(2.hours());
    schedule
        .command("hr:expire-leave")
        .daily_at("17:00")
        .without_overlapping_for(2.hours());
    schedule
        .command("salary:generate-weekly")
        .weekly_on(Weekday::Sunday, "17:00")
        .without_overlapping_for(24.hours());
    schedule
        .command("medical-center:pull")
        .every_five_minutes()
        .without_overlapping_for(2.hours());
    schedule
        .command("ai-queue:work")
        .every_minute()
        .without_overlapping_for(3.minutes());
    schedule
        .command("ai-queue:enqueue-birthday-notices")
        .daily_at("12:00")
        .without_overlapping_for(10.minutes());
}
