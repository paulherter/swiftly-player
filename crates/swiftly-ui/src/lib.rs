//! The retained UI of the shared Swiftly Rust UI.
//!
//! * [`Node`]: the declarative tree `view(parts, env, cx)` returns (layout from `swiftly-layout`, paint, gestures).
//! * [`Ui`]: re-runs `view` only when the parts or the [`Env`] change, reconciles by path and key so springs, scroll
//!   bodies and press state survive, hit-tests, arbitrates gestures and runs the frame loop `frame(now) -> DrawList`.
//! * [`components`]: `tile`, `rail`, `press_button`, built from `swiftly-design` tokens.
//! * [`harness`]: synthetic touch traces for headless tests and goldens.
//!
//! Every feel number is in [`tuning`] with its source.

#![deny(missing_docs)]

pub mod a11y;
mod anim;
pub mod components;
pub mod corner;
pub mod cx;
pub mod drive;
pub mod env;
pub mod feel;
pub mod field;
pub mod focus;
mod glide;
pub mod harness;
mod icon_data_kinds;
mod icon_data_lucide;
pub mod icons;
pub mod interact;
pub mod kept;
pub mod lines;
pub mod nav;
pub mod popover;
pub mod probe;
pub mod profile_menu;
mod recolour;
pub mod reorder;
pub mod scrollbar;
pub mod shortcuts;
pub mod support;
pub mod support_ticket;
mod support_ticket_hands;
mod support_ticket_outlines;
mod tree;
pub mod tuning;
mod ui;
pub mod view;
pub mod window_rows;

pub use anim::{Animated, Ease, Motion};
pub use cx::{
    Cx, GpuVideo, ImageId, ImageSlot, ImageStore, PREVIEW_MAX, SharedFrame, TextSystem, VIDEO_MAX,
    VideoFrame, VideoHandoff,
};
pub use drive::{DrawDrive, Driven, Fade};
pub use env::{Env, Idiom, InputMode, Insets, SizeClass, classes};
pub use focus::{
    BackOutcome, Dir, Focus, FocusId, FocusMap, NavKey, Outcome, ScopeKind, ScopeSpec,
};
pub use interact::{Cursor, Interact, PressStyle, Ring, Surface, Tones};
pub use recolour::{recolour, recolour_share, recolours};
pub use ui::{NodeValues, Phase, Ui, UiEvent, bump_theme, set_precise_wheel, theme_epoch};
pub use view::{
    Action, Edge, FadeRole, FocusLook, Gestures, Key, Node, Paint, ScrollFade, ScrollSpec,
};
