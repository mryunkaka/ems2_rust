mod inspire;
mod medical_center_pull;

use laravel::schedule::{self, Schedule};
use laravel::time::ToSpan;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
    schedule
        .command("medical-center:pull")
        .every_five_minutes()
        .without_overlapping_for(2.hours());
}
