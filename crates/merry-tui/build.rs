//! Stamps the built commit into the crate so the startup banner can show it.

use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const UNKNOWN: &str = "unknown";

fn main() {
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo sets CARGO_MANIFEST_DIR"));
    // Re-read the commit when HEAD moves; a missing git checkout keeps the
    // previously resolved value instead of rebuilding on every invocation.
    if let Some(git_dir) = git_dir(&manifest_dir) {
        println!("cargo:rerun-if-changed={}", git_dir.join("HEAD").display());
    }

    println!(
        "cargo:rustc-env=MERRY_BUILD_COMMIT={}",
        short_commit(&manifest_dir)
    );
    println!("cargo:rustc-env=MERRY_BUILD_TIME={}", build_timestamp());
}

/// Wall-clock build time as `YYYY-MM-DD HH:MM:SS UTC`.
///
/// Resolved here rather than at run time so the banner reports when this
/// binary was produced, not when it started, and so two builds of the same
/// commit stay distinguishable.
fn build_timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let (days, second_of_day) = (seconds / 86_400, seconds % 86_400);
    let (year, month, day) = civil_from_days(i64::try_from(days).unwrap_or(i64::MAX));
    let hour = second_of_day / 3_600;
    let minute = (second_of_day % 3_600) / 60;
    let second = second_of_day % 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

/// Converts a count of days since 1970-01-01 into a Gregorian calendar date.
///
/// Howard Hinnant's `civil_from_days`, so the timestamp needs no time crate.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days.saturating_add(719_468);
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = u32::try_from(shifted - era * 146_097).unwrap_or(0);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = i64::from(year_of_era) + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn git_dir(manifest_dir: &std::path::Path) -> Option<PathBuf> {
    let output = Command::new("git")
        .args(["rev-parse", "--absolute-git-dir"])
        .current_dir(manifest_dir)
        .output()
        .ok()?;
    let path = String::from_utf8(output.stdout).ok()?;
    let trimmed = path.trim();
    (output.status.success() && !trimmed.is_empty()).then(|| PathBuf::from(trimmed))
}

/// Short commit of the built revision, with `-dirty` when the tree has edits.
fn short_commit(manifest_dir: &std::path::Path) -> String {
    let Some(commit) = git(manifest_dir, &["rev-parse", "--short", "HEAD"]) else {
        return UNKNOWN.to_owned();
    };
    if git(
        manifest_dir,
        &["status", "--porcelain", "--untracked-files=no"],
    )
    .is_some_and(|status| !status.is_empty())
    {
        format!("{commit}-dirty")
    } else {
        commit
    }
}

fn git(manifest_dir: &std::path::Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(manifest_dir)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (!value.is_empty()).then_some(value)
}
