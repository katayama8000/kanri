use crate::Error;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Low,
    Medium,
    High,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct DueDate(String);

impl DueDate {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl Priority {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

impl TryFrom<String> for DueDate {
    type Error = Error;

    fn try_from(value: String) -> Result<Self, Error> {
        let invalid = Error::Invalid("due_date must be a valid YYYY-MM-DD calendar date");
        if value.len() != 10
            || !value.bytes().enumerate().all(|(i, b)| match i {
                4 | 7 => b == b'-',
                _ => b.is_ascii_digit(),
            })
        {
            return Err(invalid);
        }
        // The exact ASCII digit widths above bound each number.
        let year = value[..4].parse::<u32>().unwrap();
        let month = value[5..7].parse::<u32>().unwrap();
        let day = value[8..].parse::<u32>().unwrap();
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let days = match month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return Err(invalid),
        };
        if year == 0 || !(1..=days).contains(&day) {
            return Err(invalid);
        }
        Ok(Self(value))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Planning {
    pub priority: Option<Priority>,
    pub due_date: Option<DueDate>,
}

#[derive(Default)]
pub struct PlanningPatch {
    // None leaves the field unchanged. Some(None) clears it.
    pub priority: Option<Option<Priority>>,
    pub due_date: Option<Option<DueDate>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_calendar_dates_including_century_leap_years() {
        for date in ["2000-02-29", "2028-02-29", "2026-04-30"] {
            assert!(DueDate::try_from(date.to_string()).is_ok());
        }
        for date in [
            "1900-02-29",
            "2027-02-29",
            "2026-04-31",
            "0000-01-01",
            "2026-00-01",
            "2026-12-00",
            "2026-13-01",
            "2026-1-01",
            "2026-01-01Z",
            "2026-🦀-",
        ] {
            assert!(DueDate::try_from(date.to_string()).is_err());
        }
    }
}
