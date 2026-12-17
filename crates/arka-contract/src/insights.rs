//! Insights (F-03).

use crate::AuthorDto;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityCellDto {
    pub date: String,
    pub count: u32,
    pub level: u8,
    pub in_range: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusiestDayDto {
    pub date: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreaksDto {
    pub current: u32,
    pub longest: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityDto {
    pub weeks: Vec<Vec<ActivityCellDto>>,
    pub total: u32,
    pub max: u32,
    pub busiest_day: Option<BusiestDayDto>,
    pub streaks: StreaksDto,
    pub top_authors: Vec<AuthorDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InsightsActivity {
    pub repo: String,
    #[serde(default)]
    pub author: Option<String>,
    /// AAAA-MM-DD (por defecto, hoy)
    #[serde(default)]
    pub end: Option<String>,
}
message!(InsightsActivity, "insights.activity", Query, ActivityDto);
