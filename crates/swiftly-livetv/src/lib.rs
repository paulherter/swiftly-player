//! Live TV logic: pure, synchronous and free of any transport. Time is UTC milliseconds; the local
//! zone enters only through [`time::ZoneOffset`].

pub mod favourites;
pub mod geometry;
pub mod groups;
pub mod guide_scope;
pub mod guide_state;
pub mod live_session;
pub mod merge;
pub mod model;
pub mod now_next;
pub mod number_entry;
pub mod provider;
pub mod provider_types;
pub mod search;
pub mod time;
pub mod timeline;
pub mod window;

pub use guide_scope::GuideScope;
pub use model::*;
pub use provider::{LiveTvProvider, PAGE_SIZE, Page, SessionIds};
pub use provider_types::{Availability, ChannelPage};
