use crate::support::{answer, upsert, upsert_raw};
use serde_json::json;
use tine_base::format::Format;
use tine_outline::outline::{self, KeySource, OutlinePage, Verb};
use tine_text::{block_regions, editor_text::HidePolicy};

const ID: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const OTHER: &str = "aaaaaaaa-0000-4000-8000-000000000002";

fn raw(format: Format, title: &str, rows: &[(&str, &str)]) -> String {
    if rows.is_empty() {
        return title.into();
    }
    if format.is_org() {
        format!(
            "{title}\n:PROPERTIES:\n{}\n:END:",
            rows.iter()
                .map(|(k, v)| format!(":{k}: {v}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    } else {
        format!(
            "{title}\n{}",
            rows.iter()
                .map(|(k, v)| format!("{k}:: {v}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    }
}

fn merge(
    format: Format,
    keep: &str,
    gone: &str,
    referenced: bool,
) -> Result<outline::Change, outline::Reason> {
    let page: OutlinePage = serde_json::from_value(serde_json::json!({
        "name": "P", "format": format, "roots": ["a", "b"],
        "blocks": { "a": { "raw": keep }, "b": { "raw": gone, "children": ["c"] }, "c": { "raw": "child" } }
    })).unwrap();
    outline::apply_with_policy(
        &[page],
        &Verb::Merge {
            survivor: "a".into(),
            absorbed: "b".into(),
            absorbed_referenced: referenced,
        },
        &KeySource::default(),
        &HidePolicy::Configured {
            keys: vec!["secret".into()],
            sheet_cell: false,
            logbook: false,
        },
    )
}

fn survivor(change: &outline::Change) -> String {
    upsert_raw(change, "a")
}

#[test]
fn f2_merge_drops_absorbed_heading_card_and_configured_hidden_rows() {
    for format in [Format::Md, Format::Org] {
        for keep_rows in [vec![], vec![("heading", "2")]] {
            let keep = raw(format, "one", &keep_rows);
            let gone = raw(
                format,
                "two",
                &[
                    ("heading", "true"),
                    ("card-repeats", "5"),
                    ("card-next-schedule", "2026-10-30"),
                    ("secret", "opaque"),
                ],
            );
            let change = merge(format, &keep, &gone, false).unwrap();
            assert_eq!(survivor(&change), raw(format, "onetwo", &keep_rows));
            assert_eq!(upsert(&change, "a")["children"], json!(["c"]));
            assert_eq!(answer(&change)["pages"][0]["deleted"], json!(["b"]));
        }
    }
}

#[test]
fn f2_merge_transfers_referenced_identity_and_drops_unreferenced_identity() {
    for format in [Format::Md, Format::Org] {
        for referenced in [false, true] {
            let gone = raw(format, "two", &[("id", ID)]);
            let change = merge(format, "one", &gone, referenced).unwrap();
            let id = block_regions::parse(&survivor(&change), format.is_org())
                .id
                .map(|p| p.value);
            assert_eq!(id.as_deref(), referenced.then_some(ID));
            if referenced {
                // Graph referrers need no rewrite: both ordinary refs and
                // embeds retain a target in the survivor's authored identity.
                for source in [format!("(({ID}))"), format!("{{{{embed (({ID}))}}}}")] {
                    let refs = tine_text::BlockText::projected(
                        &source,
                        tine_text::block_text::text_format(format.is_org()),
                    )
                    .1
                    .block;
                    assert_eq!(refs, [ID]);
                    for target in refs {
                        assert_eq!(id.as_deref(), Some(target.as_str()));
                    }
                }
            }
            assert_eq!(
                answer(&change)["notices"],
                if referenced {
                    json!([{ "kind": "id_transferred", "from": "b", "to": "a" }])
                } else {
                    json!([])
                }
            );
        }
    }
}

#[test]
fn f2_merge_keeps_both_identities_resolvable_when_ids_collide() {
    // Intentional difference from OG's update-block-refs: a page-local edit
    // cannot rewrite graph-wide referrers, so refuse without any patch.
    for format in [Format::Md, Format::Org] {
        let keep = raw(format, "one", &[("id", OTHER)]);
        let gone = raw(format, "two", &[("id", ID)]);
        let result = merge(format, &keep, &gone, true);
        assert!(
            result.is_err(),
            "both referenced identities must remain available"
        );
        assert_eq!(
            serde_json::to_value(result.unwrap_err()).unwrap(),
            "referenced_identity"
        );
        let change = merge(format, &keep, &gone, false).unwrap();
        assert_eq!(
            block_regions::parse(&survivor(&change), format.is_org())
                .id
                .unwrap()
                .value,
            OTHER
        );
    }
}

#[test]
fn f2_merge_keeps_both_clock_histories_with_the_survivor_last() {
    // Intentional difference from OG, whose Backspace drops the absorbed
    // drawer. The survivor's rows stay last: a stop closes the last clock.
    for format in [Format::Md, Format::Org] {
        for own in ["", "CLOCK: [2026-10-20 Tue 08:00:00]\n"] {
            let keep = match own {
                "" => "one".into(),
                own => format!("one\n:LOGBOOK:\n{own}:END:"),
            };
            let gone = "two\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 09:00:00]\n:END:";
            let change = merge(format, &keep, gone, false).unwrap();
            assert_eq!(
                survivor(&change),
                format!("onetwo\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 09:00:00]\n{own}:END:")
            );
        }
    }
}
