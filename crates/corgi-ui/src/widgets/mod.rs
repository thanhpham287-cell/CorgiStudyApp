//! Reusable lightweight widgets for `corgi-ui`.

pub mod badge;
pub mod calendar;
pub mod card;
pub mod markdown;
pub mod modal;
pub mod progress_ring;
pub mod toast;

pub use badge::{Badge, BadgeTone, QuadrantBadge, Tag, TagResponse};
pub use calendar::{days_in_month, DateBadge, MiniCalendar, WeekStrip};
pub use card::{Card, StatCard};
pub use markdown::{render_markdown, MarkdownViewer};
pub use modal::Modal;
pub use progress_ring::ProgressRing;
pub use toast::{ToastItem, ToastKind, ToastManager};
