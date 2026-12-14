//! The account's libraries for one home load, asked at most once and never ahead of the rest.
//!
//! The loader reads the library list (to pick the library of a split "new" row) while the page
//! also keeps it for its snapshot. Without this wrapper a cold load asked for it twice, one wave
//! before everything else; a warm load asked again although the snapshot already had it.

use std::future::Future;

use futures_util::future::{BoxFuture, FutureExt, Shared};
use swiftly_library::home::{HomePageSource, NextUpOptions};
use swiftly_model::Item;
use swiftly_net::ErrorKind;

/// A page source whose `libraries()` answers from the known list, or from one shared request
/// that every caller awaits together. Everything else goes to the wrapped source unchanged.
pub(crate) struct ViewsOnce<'a, S: HomePageSource> {
    source: &'a S,
    libraries: Shared<BoxFuture<'a, Option<Vec<Item>>>>,
}

impl<'a, S: HomePageSource> ViewsOnce<'a, S> {
    /// `known` is the list the page already has (the stored snapshot); empty means "ask the server".
    pub(crate) fn new(source: &'a S, known: Vec<Item>) -> Self {
        let libraries = async move {
            if known.is_empty() {
                source.libraries().await
            } else {
                Some(known)
            }
        }
        .boxed()
        .shared();
        Self { source, libraries }
    }
}

impl<S: HomePageSource> HomePageSource for ViewsOnce<'_, S> {
    fn resume_items(
        &self,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send {
        self.source.resume_items(limit)
    }
    fn next_up_with(
        &self,
        limit: i64,
        options: &NextUpOptions,
    ) -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send {
        self.source.next_up_with(limit, options)
    }
    fn last_added(
        &self,
        library: Option<&str>,
        fetch: i64,
        show_item: i64,
    ) -> impl Future<Output = Option<Vec<Item>>> + Send {
        self.source.last_added(library, fetch, show_item)
    }
    fn title(&self, genre: &str, limit: i64) -> impl Future<Output = Option<Vec<Item>>> + Send {
        self.source.title(genre, limit)
    }
    fn resume_items_in(
        &self,
        library: &str,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send {
        self.source.resume_items_in(library, limit)
    }
    fn next_up_in(
        &self,
        library: &str,
        limit: i64,
        options: &NextUpOptions,
    ) -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send {
        self.source.next_up_in(library, limit, options)
    }
    fn title_in(
        &self,
        genre: &str,
        library: &str,
        limit: i64,
    ) -> impl Future<Output = Option<Vec<Item>>> + Send {
        self.source.title_in(genre, library, limit)
    }
    fn new_arrivals_in(
        &self,
        genre: &str,
        library: &str,
        fetch: i64,
        show_item: i64,
    ) -> impl Future<Output = Option<Vec<Item>>> + Send {
        self.source
            .new_arrivals_in(genre, library, fetch, show_item)
    }
    fn libraries(&self) -> impl Future<Output = Option<Vec<Item>>> + Send {
        self.libraries.clone()
    }
    fn items_by_ids(&self, ids: &[String]) -> impl Future<Output = Option<Vec<Item>>> + Send {
        self.source.items_by_ids(ids)
    }
    fn new_arrivals(
        &self,
        genre: &str,
        fetch: i64,
        show_item: i64,
    ) -> impl Future<Output = Option<Vec<Item>>> + Send {
        self.source.new_arrivals(genre, fetch, show_item)
    }
    fn new_series(
        &self,
        library: Option<&str>,
        show_item: i64,
    ) -> impl Future<Output = Option<Vec<Item>>> + Send {
        self.source.new_series(library, show_item)
    }
    fn latest_title(
        &self,
        library: &str,
        collection: bool,
        show_item: i64,
    ) -> impl Future<Output = Option<Vec<Item>>> + Send {
        self.source.latest_title(library, collection, show_item)
    }
    fn merges_libraries(&self) -> bool {
        self.source.merges_libraries()
    }
    fn log(&self, line: &str) {
        self.source.log(line);
    }
}

/// The wrappers around a page source must hand the next-up options on to it (#70: they were
/// dropped, so the server never saw `EnableRewatching` / `NextUpDateCutoff`).
#[cfg(test)]
mod options_tests {
    use super::ViewsOnce;
    use crate::home_fail_fast::FailFast;
    use futures_executor::block_on;
    use std::sync::Mutex;
    use swiftly_library::home::{HomePageSource, NextUpOptions};
    use swiftly_model::Item;
    use swiftly_net::ErrorKind;

    #[derive(Default)]
    struct Recording {
        seen: Mutex<Vec<NextUpOptions>>,
    }

    impl HomePageSource for Recording {
        async fn resume_items(&self, _l: i64) -> Result<Vec<Item>, ErrorKind> {
            Ok(Vec::new())
        }
        async fn next_up_with(&self, _l: i64, o: &NextUpOptions) -> Result<Vec<Item>, ErrorKind> {
            self.seen.lock().unwrap().push(o.clone());
            Ok(Vec::new())
        }
        async fn last_added(&self, _l: Option<&str>, _f: i64, _s: i64) -> Option<Vec<Item>> {
            None
        }
        async fn title(&self, _g: &str, _l: i64) -> Option<Vec<Item>> {
            None
        }
        async fn libraries(&self) -> Option<Vec<Item>> {
            None
        }
        async fn new_arrivals(&self, _g: &str, _f: i64, _s: i64) -> Option<Vec<Item>> {
            None
        }
        async fn new_series(&self, _l: Option<&str>, _s: i64) -> Option<Vec<Item>> {
            None
        }
        async fn latest_title(&self, _l: &str, _c: bool, _s: i64) -> Option<Vec<Item>> {
            None
        }
    }

    fn wish() -> NextUpOptions {
        NextUpOptions {
            rewatching: true,
            cutoff: Some("2025-11-26T00:00:00Z".into()),
        }
    }

    #[test]
    fn views_once_forwards_the_next_up_options() {
        let inner = Recording::default();
        let wrapped = ViewsOnce::new(&inner, Vec::new());
        block_on(wrapped.next_up_with(20, &wish())).unwrap();
        assert_eq!(*inner.seen.lock().unwrap(), vec![wish()]);
    }

    #[test]
    fn fail_fast_forwards_the_next_up_options() {
        let inner = Recording::default();
        let wrapped = FailFast::new(&inner);
        block_on(wrapped.next_up_with(20, &wish())).unwrap();
        assert_eq!(*inner.seen.lock().unwrap(), vec![wish()]);
    }

    #[test]
    fn both_wrappers_stacked_still_forward_them() {
        let inner = Recording::default();
        let fail_fast = FailFast::new(&inner);
        let wrapped = ViewsOnce::new(&fail_fast, Vec::new());
        block_on(wrapped.next_up_with(20, &wish())).unwrap();
        assert_eq!(*inner.seen.lock().unwrap(), vec![wish()]);
    }
}
