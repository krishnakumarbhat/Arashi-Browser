use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};

use crate::profile::{app_data_dir, ensure_app_data_dir};

const MAX_RUN_HISTORY: usize = 15;
const DEFAULT_DAILY_HOUR: u8 = 9;
const DEFAULT_DAILY_MINUTE: u8 = 0;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaskSchedule {
    Daily { hour: u8, minute: u8 },
    EveryHours { interval_hours: u8 },
    EveryMinutes { interval_minutes: u8 },
}

impl TaskSchedule {
    pub fn label(&self) -> String {
        match self {
            Self::Daily { hour, minute } => format!("Daily at {:02}:{:02}", hour, minute),
            Self::EveryHours { interval_hours } => {
                format!(
                    "Every {} hour{}",
                    interval_hours,
                    pluralize(*interval_hours)
                )
            }
            Self::EveryMinutes { interval_minutes } => format!(
                "Every {} minute{}",
                interval_minutes,
                pluralize(*interval_minutes)
            ),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskRun {
    pub ran_at: String,
    pub status: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScheduledTask {
    pub id: String,
    pub name: String,
    pub prompt: String,
    pub schedule: TaskSchedule,
    pub enabled: bool,
    pub last_run_at: Option<String>,
    pub next_run_at: String,
    #[serde(default)]
    pub runs: Vec<TaskRun>,
}

impl ScheduledTask {
    pub fn next_run_label(&self) -> String {
        parse_timestamp(&self.next_run_at)
            .map(|value| value.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "Unknown".into())
    }
}

pub fn tasks_path() -> PathBuf {
    app_data_dir().join("scheduled_tasks.json")
}

pub fn load_scheduled_tasks() -> Vec<ScheduledTask> {
    fs::read_to_string(tasks_path())
        .ok()
        .and_then(|content| serde_json::from_str::<Vec<ScheduledTask>>(&content).ok())
        .unwrap_or_default()
}

pub fn save_scheduled_tasks(tasks: &[ScheduledTask]) -> Result<PathBuf> {
    let dir = ensure_app_data_dir()?;
    let path = dir.join("scheduled_tasks.json");
    let content = serde_json::to_string_pretty(tasks)?;
    fs::write(&path, content).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(path)
}

pub fn create_task(name: &str, prompt: &str, schedule: TaskSchedule) -> ScheduledTask {
    let now = Local::now();
    let next_run_at = next_run_after(&schedule, now).to_rfc3339();

    ScheduledTask {
        id: build_task_id(name, now),
        name: normalize_prompt(name),
        prompt: normalize_prompt(prompt),
        schedule,
        enabled: true,
        last_run_at: None,
        next_run_at,
        runs: Vec::new(),
    }
}

pub fn derive_task_name(prompt: &str) -> String {
    let filtered = prompt
        .split_whitespace()
        .filter(|word| {
            !matches!(
                word.to_ascii_lowercase().as_str(),
                "schedule"
                    | "this"
                    | "to"
                    | "run"
                    | "every"
                    | "daily"
                    | "hourly"
                    | "minute"
                    | "minutes"
                    | "hour"
                    | "hours"
                    | "at"
            )
        })
        .take(6)
        .collect::<Vec<_>>()
        .join(" ");

    let name = normalize_prompt(&filtered);
    if name.is_empty() {
        "Agent task".into()
    } else {
        capitalize_first(&name)
    }
}

pub fn parse_schedule_text(input: &str) -> Option<TaskSchedule> {
    let lowered = input.to_ascii_lowercase();

    if lowered.contains("every morning") || lowered.contains("each morning") {
        return Some(explicit_or_default_daily(&lowered, 8, 0));
    }
    if lowered.contains("every afternoon") || lowered.contains("each afternoon") {
        return Some(explicit_or_default_daily(&lowered, 13, 0));
    }
    if lowered.contains("every evening") || lowered.contains("each evening") {
        return Some(explicit_or_default_daily(&lowered, 18, 0));
    }
    if lowered.contains("every night") || lowered.contains("each night") {
        return Some(explicit_or_default_daily(&lowered, 21, 0));
    }
    if lowered.contains("daily") || lowered.contains("every day") || lowered.contains("each day") {
        return Some(explicit_or_default_daily(
            &lowered,
            DEFAULT_DAILY_HOUR,
            DEFAULT_DAILY_MINUTE,
        ));
    }

    if let Some(interval_hours) = extract_interval(&lowered, &["hour", "hours", "hourly"]) {
        return Some(TaskSchedule::EveryHours { interval_hours });
    }

    if let Some(interval_minutes) = extract_interval(&lowered, &["minute", "minutes"]) {
        return Some(TaskSchedule::EveryMinutes { interval_minutes });
    }

    None
}

pub fn is_due(task: &ScheduledTask) -> bool {
    task.enabled
        && parse_timestamp(&task.next_run_at)
            .map(|scheduled_for| scheduled_for <= Local::now())
            .unwrap_or(false)
}

pub fn record_run(task: &mut ScheduledTask, status: &str, summary: &str) {
    let now = Local::now();
    task.last_run_at = Some(now.to_rfc3339());
    task.next_run_at = next_run_after(&task.schedule, now).to_rfc3339();
    task.runs.insert(
        0,
        TaskRun {
            ran_at: now.format("%Y-%m-%d %H:%M").to_string(),
            status: normalize_prompt(status),
            summary: normalize_prompt(summary),
        },
    );
    task.runs.truncate(MAX_RUN_HISTORY);
}

pub fn refresh_next_run(task: &mut ScheduledTask) {
    task.next_run_at = next_run_after(&task.schedule, Local::now()).to_rfc3339();
}

fn explicit_or_default_daily(input: &str, default_hour: u8, default_minute: u8) -> TaskSchedule {
    parse_time(input)
        .map(|(hour, minute)| TaskSchedule::Daily { hour, minute })
        .unwrap_or(TaskSchedule::Daily {
            hour: default_hour,
            minute: default_minute,
        })
}

fn next_run_after(schedule: &TaskSchedule, now: DateTime<Local>) -> DateTime<Local> {
    match schedule {
        TaskSchedule::Daily { hour, minute } => {
            let today = local_datetime(now.date_naive(), *hour, *minute);
            if today > now {
                today
            } else {
                local_datetime(
                    now.date_naive()
                        .succ_opt()
                        .expect("daily schedules should always have a next date"),
                    *hour,
                    *minute,
                )
            }
        }
        TaskSchedule::EveryHours { interval_hours } => {
            now + Duration::hours(i64::from(*interval_hours))
        }
        TaskSchedule::EveryMinutes { interval_minutes } => {
            now + Duration::minutes(i64::from(*interval_minutes))
        }
    }
}

fn local_datetime(date: NaiveDate, hour: u8, minute: u8) -> DateTime<Local> {
    let time = NaiveTime::from_hms_opt(u32::from(hour), u32::from(minute), 0)
        .expect("schedule times should stay within a valid day");
    let naive = date.and_time(time);

    Local
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| Local.from_local_datetime(&naive).latest())
        .expect("local schedule should resolve to a datetime")
}

fn parse_timestamp(value: &str) -> Option<DateTime<Local>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|timestamp| timestamp.with_timezone(&Local))
}

fn parse_time(input: &str) -> Option<(u8, u8)> {
    input.split_whitespace().find_map(parse_time_token)
}

fn parse_time_token(token: &str) -> Option<(u8, u8)> {
    let cleaned = token
        .trim_matches(|character: char| !character.is_ascii_alphanumeric() && character != ':')
        .to_ascii_lowercase();
    if cleaned.is_empty() {
        return None;
    }

    let (time_part, suffix) = if let Some(value) = cleaned.strip_suffix("am") {
        (value, Some("am"))
    } else if let Some(value) = cleaned.strip_suffix("pm") {
        (value, Some("pm"))
    } else {
        (cleaned.as_str(), None)
    };

    let (mut hour, minute) = if let Some((hours, minutes)) = time_part.split_once(':') {
        (hours.parse::<u8>().ok()?, minutes.parse::<u8>().ok()?)
    } else {
        (time_part.parse::<u8>().ok()?, 0)
    };

    if minute > 59 {
        return None;
    }

    if let Some(period) = suffix {
        if hour == 0 || hour > 12 {
            return None;
        }
        if period == "am" {
            if hour == 12 {
                hour = 0;
            }
        } else if hour != 12 {
            hour = hour.saturating_add(12);
        }
    }

    if hour > 23 {
        return None;
    }

    Some((hour, minute))
}

fn extract_interval(input: &str, keywords: &[&str]) -> Option<u8> {
    let tokens = input
        .split_whitespace()
        .map(trim_token)
        .filter(|token| !token.is_empty())
        .collect::<Vec<_>>();

    for (index, token) in tokens.iter().enumerate() {
        if keywords.iter().any(|keyword| token == keyword) {
            if let Some(previous) = index
                .checked_sub(1)
                .and_then(|candidate| tokens.get(candidate))
            {
                if let Ok(value) = previous.parse::<u8>() {
                    return Some(value.max(1));
                }
            }
            return Some(1);
        }
    }

    None
}

fn trim_token(token: &str) -> String {
    token
        .trim_matches(|character: char| !character.is_ascii_alphanumeric() && character != ':')
        .to_ascii_lowercase()
}

fn build_task_id(name: &str, now: DateTime<Local>) -> String {
    let slug = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");

    format!(
        "{}-{}",
        now.format("%Y%m%d%H%M%S"),
        if slug.is_empty() { "task" } else { &slug }
    )
}

fn normalize_prompt(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn capitalize_first(value: &str) -> String {
    let mut characters = value.chars();
    match characters.next() {
        Some(first) => format!("{}{}", first.to_ascii_uppercase(), characters.as_str()),
        None => String::new(),
    }
}

fn pluralize(value: u8) -> &'static str {
    if value == 1 {
        ""
    } else {
        "s"
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_schedule_text, parse_time_token, TaskSchedule};

    #[test]
    fn parses_daily_schedule_with_explicit_time() {
        assert_eq!(
            parse_schedule_text("schedule this daily at 8am"),
            Some(TaskSchedule::Daily { hour: 8, minute: 0 })
        );
    }

    #[test]
    fn parses_hourly_schedule() {
        assert_eq!(
            parse_schedule_text("run this every 2 hours"),
            Some(TaskSchedule::EveryHours { interval_hours: 2 })
        );
    }

    #[test]
    fn parses_minute_schedule() {
        assert_eq!(
            parse_schedule_text("monitor this every 15 minutes"),
            Some(TaskSchedule::EveryMinutes {
                interval_minutes: 15,
            })
        );
    }

    #[test]
    fn parses_pm_tokens() {
        assert_eq!(parse_time_token("6:30pm"), Some((18, 30)));
    }
}
