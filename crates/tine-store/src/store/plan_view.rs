//! The view a read that decides a write reads: built only by [`Store::plan_view`]
//! (after its walk) and [`PlanView::latest`].
/// The published view after one stat walk of graph text and `config.edn`,
/// taken after the initial parse; a read that decides a write reads it. It
/// holds a file an external edit put on disk before the walk, published or
/// not (the watcher's 200 ms debounce, Poll mode's 3 s, a watch that reports
/// nothing on some network mounts); a file that changes after the walk and is
/// not yet published is not seen.
#[derive(Clone)]
pub struct PlanView(pub(crate) super::WholeGraph);

impl std::ops::Deref for PlanView {
    type Target = super::WholeGraph;

    fn deref(&self) -> &super::WholeGraph {
        &self.0
    }
}

impl super::Store {
    /// Wait for the initial parse (retrying a failed one), walk the stamps of
    /// graph text and `config.edn` as [`Depth::Stamps`] does, without asset
    /// metadata and `custom.css`, publish what moved, then take the view. An
    /// edit that keeps a file's length and timestamp is missed. Cost O(P
    /// stamps) plus the bytes of files whose stamps moved.
    pub fn plan_view(&self) -> Result<PlanView, super::LoadError> {
        self.watch.scan_refresh_pages()?;
        self.retry_contained_rows();
        self.whole_graph().map(PlanView)
    }
}

impl PlanView {
    /// The planning context a commit can expect: this view's revision and config.
    pub fn planned_in(&self) -> crate::host_seam::HostView {
        crate::host_seam::HostView(Some((
            self.rev(),
            std::sync::Arc::clone(&self.config.config),
        )))
    }

    /// The newest publication of `store` (the store this view came from), no
    /// walk: its revision is at or after this view's. For a replan or a check
    /// within the operation that walked. O(1).
    pub fn latest(&self, store: &super::Store) -> Result<PlanView, super::LoadError> {
        store.whole_graph().map(PlanView)
    }
}

#[cfg(test)]
mod tests {
    impl super::PlanView {
        /// A view taken without the walk, for this crate's tests of host
        /// admission order (not of freshness).
        pub(crate) fn unwalked_for_tests(view: crate::WholeGraph) -> Self {
            Self(view)
        }
    }
}
