use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::shelf::PRACTICE;
use crate::atomic::replace_file;

pub const MOST_IN_A_ROUND: usize = 3;
const FLASH_ROUNDS: &str = "flash_rounds";
const LAST_OFFER: &str = "flash-round.json";
const BETWEEN_TWO: SignedDuration = SignedDuration::from_hours(1);

pub fn flash_rounds_are_on(settings: &Value) -> bool {
    match settings.get(FLASH_ROUNDS) {
        None | Some(Value::Null) => true,
        Some(Value::Bool(is_on)) => *is_on,
        Some(Value::String(value)) if value == "on" => true,
        Some(Value::String(value)) if value == "off" => false,
        Some(value) => {
            tracing::warn!(%value, "tako can't read {FLASH_ROUNDS}, so it's off");
            false
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Offered {
    at: Timestamp,
}

pub struct LastOffer {
    path: PathBuf,
}

impl LastOffer {
    pub fn of(home: &Path) -> LastOffer {
        LastOffer {
            path: home.join(PRACTICE).join(LAST_OFFER),
        }
    }

    pub fn is_long_ago(&self, now: Timestamp) -> io::Result<bool> {
        let Some(last) = self.read()? else {
            return Ok(true);
        };
        let the_clock_went_back = last.at > now;
        if the_clock_went_back {
            self.is_now(now)?;
        }
        Ok(now.duration_since(last.at) >= BETWEEN_TWO)
    }

    pub fn is_now(&self, now: Timestamp) -> io::Result<()> {
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        replace_file(&self.path, &serde_json::to_vec(&Offered { at: now })?)
    }

    fn read(&self) -> io::Result<Option<Offered>> {
        let text = match fs::read(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let offered = serde_json::from_slice(&text);
        Ok(offered
            .inspect_err(|error| tracing::warn!(%error, "can't read when the last offer was"))
            .ok())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn at(time: &str) -> Timestamp {
        format!("2027-01-07T{time}:00Z").parse().unwrap()
    }

    #[test]
    fn flash_rounds_are_on_until_you_turn_them_off() {
        for on in [json!("on"), json!(true), json!(null)] {
            assert!(flash_rounds_are_on(&json!({ FLASH_ROUNDS: on })), "{on}");
        }
        assert!(flash_rounds_are_on(&json!({})));
        for off in [json!("off"), json!(false), json!("of"), json!(1)] {
            assert!(!flash_rounds_are_on(&json!({ FLASH_ROUNDS: off })), "{off}");
        }
    }

    #[test]
    fn an_hour_goes_by_between_two_offers() {
        let home = tempfile::tempdir().unwrap();
        assert!(LastOffer::of(home.path()).is_long_ago(at("10:00")).unwrap());
        LastOffer::of(home.path()).is_now(at("10:00")).unwrap();
        let after_a_restart = LastOffer::of(home.path());
        assert!(!after_a_restart.is_long_ago(at("10:59")).unwrap());
        assert!(after_a_restart.is_long_ago(at("11:00")).unwrap());
    }

    #[test]
    fn a_clock_that_goes_back_costs_one_hour_at_most() {
        let home = tempfile::tempdir().unwrap();
        let last = LastOffer::of(home.path());
        last.is_now(at("20:00")).unwrap();
        assert!(!last.is_long_ago(at("10:00")).unwrap());
        assert!(!last.is_long_ago(at("10:59")).unwrap());
        assert!(last.is_long_ago(at("11:00")).unwrap());
    }

    #[test]
    fn a_broken_file_counts_as_no_offer_yet() {
        let home = tempfile::tempdir().unwrap();
        let last = LastOffer::of(home.path());
        last.is_now(at("10:00")).unwrap();
        fs::write(&last.path, "{").unwrap();
        assert!(last.is_long_ago(at("10:01")).unwrap());
    }
}
