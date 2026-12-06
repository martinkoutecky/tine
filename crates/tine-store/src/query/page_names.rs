//! Store capture of the parsed real-page ownership root.
use super::*;
pub(crate) use tine_names::{RealPageNames, RealPageOwners};

pub(crate) fn capture_real_page_names(
    old: Option<(&RealPageNames, &crate::model::persistent::Pages)>,
    pages: &crate::model::persistent::Pages,
    paths: &[String],
) -> RealPageNames {
    if let Some((old, before)) = old {
        let mut next = old.clone();
        for path in paths {
            let was = before
                .positions
                .get(path)
                .and_then(|&slot| before.get(slot))
                .map(|p| &p.0);
            let now = pages
                .positions
                .get(path)
                .and_then(|&slot| pages.get(slot))
                .map(|p| &p.0);
            if was.map(|e| (&e.path, &e.name)) == now.map(|e| (&e.path, &e.name)) {
                continue;
            }
            if let Some(e) = was {
                next.update(e, false);
            }
            if let Some(e) = now {
                next.update(e, true);
            }
        }
        next
    } else {
        let mut next = RealPageNames::new();
        for (entry, _) in pages {
            next.update(entry, true);
        }
        next
    }
}

pub(crate) fn real_page_names(graph: &ReadSnapshot) -> RealPageOwners {
    graph.real_page_owners()
}
