use super::*;

impl BlockRegions {
    /// Effective page fields across header parts in file order, and the property and value in force
    /// as the page's icon: the first of `PAGE_ICON_PROPERTIES` that is not blank. O(header bytes).
    pub fn page_values(
        parts: &[impl AsRef<str>],
        org: bool,
        authored: bool,
    ) -> (Vec<(String, String)>, Option<(&'static str, String)>) {
        let read = |s| (s, parse_document(s, org));
        let parsed: Vec<_> = parts.iter().map(|s| read(s.as_ref())).collect();
        let mut fields = crate::block_text::Fields::default();
        for (raw, r) in &parsed {
            for p in r.page_properties() {
                fields.push(p.key_range.slice(raw), &p.value);
            }
        }
        let icon = crate::tine_keys::PAGE_ICON_PROPERTIES
            .iter()
            .map(|&property| (property, fields.value(property).unwrap_or("").trim()))
            .find(|(_, value)| !value.is_empty())
            .map(|(property, value)| (property, value.to_owned()));
        let fields = fields
            .pairs()
            .into_iter()
            .map(|(k, v)| {
                (
                    crate::page_header::projected_page_property_key(k, org && !authored)
                        .into_owned(),
                    v.to_string(),
                )
            })
            .collect();
        (fields, icon)
    }

    /// Page metadata in source order: native Markdown properties, or the head
    /// Org drawer and Org directives. Literal and body-drawer entries excluded.
    pub fn page_properties(&self) -> impl Iterator<Item = &Property> {
        self.properties.iter().filter(|p| p.primary || p.directive)
    }
}

/// Parser-owned regions for a whole file or preamble, without a block wrapper.
/// Refused parser input is quarantined and wholly literal; O(source bytes).
pub fn parse_document(raw: &str, is_org: bool) -> BlockRegions {
    let fmt = if is_org { "org" } else { "md" };
    let Some(parsed) = crate::bound::parse_text_bounded(raw, fmt) else {
        let mut r = BlockRegions::default();
        r.literals.push(Range(0, raw.len()));
        r.quarantined = true;
        return r;
    };
    let mut scan = PlanningScan::default();
    mapped_regions(raw, is_org, &parsed.blocks, None, &mut scan)
}

/// Write `value` into every page-header row of `key` (`Property::refill`),
/// remove every row when `value` is blank/`None`, or prepend a new page
/// property (Markdown `key:: value`, Org `#+lower: value`). `parts` is the
/// preamble, then the Markdown header root when the page has one: a new
/// property goes to that root when the preamble is empty, else to the
/// preamble, keeping that part's newline convention. Key admission uses the
/// single owner
/// [`crate::property_keys::block_property_key_formats`]. O(total source bytes).
pub fn set_page_properties(
    parts: &[String],
    org: bool,
    key: &str,
    value: Option<&str>,
) -> Result<Vec<String>, String> {
    let insert = usize::from(!org && matches!(parts, [preamble, _] if preamble.is_empty()));
    let trimmed = value.map(crate::editor_text::js_trim);
    if !parts.is_empty() && !valid_property_input(key, trimmed) {
        return Err("Invalid page property edit".into());
    }
    let val = trimmed
        .map(crate::block_text::storable)
        .filter(|v| !v.is_empty());
    let (mut found, mut headed, mut out) = (false, false, Vec::with_capacity(parts.len()));
    for (idx, raw) in parts.iter().enumerate().rev() {
        let r = parse_document(raw, org);
        if r.quarantined {
            return Err("page properties could not be parsed".into());
        }
        headed |= idx == insert && !org && r.page_properties().next().is_some();
        let hit = |p: &Property| same_field(p.key_range.slice(raw), key);
        out.push(if let Some(v) = val.as_deref() {
            let rows: Vec<_> = r.page_properties().filter(|p| hit(p)).collect();
            if !found && rows.last().is_some_and(|p| p.value == v) && !crate::authored::is_id(key) {
                return Ok(parts.to_vec());
            }
            let e: Vec<_> = rows.into_iter().map(|p| p.refill(raw, v)).collect();
            found |= !e.is_empty();
            splice(raw, e)
        } else {
            r.remove_properties(raw, org, &|p| (p.primary || p.directive) && hit(p))
        });
    }
    out.reverse();
    if let (false, Some(v)) = (found || out.is_empty(), val.as_deref()) {
        if crate::property_keys::block_property_key_formats(key) & (1 << u8::from(org)) == 0 {
            return Err("Invalid page property key".into());
        }
        let line = if org {
            format!("#+{}: {v}", key.to_lowercase())
        } else {
            format!("{key}:: {v}")
        };
        let keep = |l: &&str| headed && l.ends_with('\n') && l.trim().is_empty();
        let part = &mut out[insert];
        let (blank, rest) = part.split_at(
            part.split_inclusive('\n')
                .take_while(keep)
                .map(str::len)
                .sum(),
        );
        let sep = (!rest.is_empty()).then(|| newline(part)).unwrap_or("");
        *part = format!("{blank}{line}{sep}{rest}");
    }
    Ok(out)
}
