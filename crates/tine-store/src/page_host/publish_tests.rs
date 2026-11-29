//! An edit save's final base comparison is part of its publication. Another
//! program's write that lands after the save's last host step before the
//! rename is a conflict and stays on disk; one that lands inside the
//! publication, after its comparison and before its rename, is still
//! overwritten (the residual window the contract names).
use super::*;
use io::Phase;
use model_fs::ModelFs;

const PAGE: &str = "pages/a.md";
const BASE: &[u8] = b"- base\n";
const INPUT: &[u8] = b"- typed in Tine\n";
const OTHER: &[u8] = b"- another program\n";

fn text(b: &[u8]) -> Text {
    Some(Arc::from(b))
}

fn send(h: &mut Host<ModelFs>, kind: RequestKind) {
    let request = Request {
        id: h.last_admitted + 1,
        generation: h.generation,
        page: PAGE.into(),
        kind,
    };
    assert_eq!(h.admit(request), Disposition::Applied);
    assert_eq!(h.dequeue(), Disposition::Pending);
    assert_eq!(h.apply_request(), Disposition::Applied);
}

/// A page on disk at `BASE`, opened, typed into and with its save started.
fn saving() -> Host<ModelFs> {
    saving_from(Some(BASE))
}

/// As `saving`, from the page's bytes on disk (`None`: a new page).
fn saving_from(base: Option<&[u8]>) -> Host<ModelFs> {
    let mut fs = ModelFs::default();
    if let Some(base) = base {
        fs.external(PAGE, text(base), true);
    }
    let lock = Arc::new(Mutex::new(()));
    let mut h = Host::new(fs, [(PAGE.to_string(), lock)].into_iter().collect());
    send(&mut h, RequestKind::Open);
    let version = h.pages[PAGE].version;
    let bytes = text(INPUT);
    send(
        &mut h,
        RequestKind::Submit {
            bytes,
            version,
            resolve: None,
        },
    );
    assert_eq!(h.start_save(PAGE), Disposition::Pending);
    h
}

fn finish(h: &mut Host<ModelFs>) {
    for _ in 0..10 {
        if h.job.is_none() {
            return;
        }
        h.advance_save();
    }
    panic!("save did not finish");
}

/// The write lands at the last step boundary before the step that renames:
/// develop's boundary after its Check, here the one before the publication.
/// Develop saved over it (the other program's text in no file); the
/// publication's comparison now finds it, and the page conflicts.
#[test]
fn a_write_before_the_renaming_step_is_a_conflict_and_kept() {
    let mut h = saving();
    while h.job.as_ref().unwrap().phase != SavePhase::Publish {
        h.advance_save();
    }
    assert!(!h.fs.calls.contains(&Phase::PageRename));
    h.fs.external(PAGE, text(OTHER), true);
    finish(&mut h);
    assert_eq!(h.fs.alpha(PAGE, false), text(OTHER));
    assert!(h.pages[PAGE].conflict);
    assert_eq!(h.pages[PAGE].buf, text(INPUT));
    assert!(!h.fs.files.contains_key(&format!("temp/page/{PAGE}")));
}

/// The write lands inside the publication, after its comparison and before
/// its rename (the fake filesystem's hook): the save still wins and the
/// other program's text is in no file. The window is narrowed, not closed.
#[test]
fn a_write_inside_the_publication_after_its_comparison_is_still_lost() {
    let mut h = saving();
    h.fs.in_publish.push((PAGE.into(), text(OTHER), true));
    finish(&mut h);
    assert!(h.fs.in_publish.is_empty(), "the hook ran");
    assert_eq!(h.fs.alpha(PAGE, false), text(INPUT));
    assert!(!h.pages[PAGE].conflict);
}

/// A new page: an occupant that appears inside the publication, after the
/// creation guard, is never replaced; the save reads it and conflicts.
#[test]
fn an_occupant_inside_a_creates_publication_is_kept_and_a_conflict() {
    let mut h = saving_from(None);
    h.fs.in_publish.push((PAGE.into(), text(OTHER), true));
    finish(&mut h);
    assert!(h.fs.in_publish.is_empty(), "the hook ran");
    assert_eq!(h.fs.alpha(PAGE, false), text(OTHER));
    assert!(h.pages[PAGE].conflict);
    assert_eq!(h.pages[PAGE].buf, text(INPUT));
}
