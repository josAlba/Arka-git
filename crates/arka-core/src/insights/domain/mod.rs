//! Dominio de `insights`: mapa de actividad y rachas (F-03).

pub mod activity_calendar;

pub use activity_calendar::{
    ActivityCalendar, add_days, build_activity_calendar, compute_streaks, parse_day, to_day,
};
