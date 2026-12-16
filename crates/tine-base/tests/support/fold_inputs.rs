pub fn fold_inputs() -> impl Iterator<Item = String> {
    let parts = [
        "", "A", "/", " ", "\u{a0}", "\u{85}", "\u{feff}", "e\u{301}", "İ", "ΟΣ", "ß", "ı",
    ];
    parts
        .into_iter()
        .flat_map(move |a| {
            parts
                .into_iter()
                .flat_map(move |b| parts.into_iter().map(move |c| format!("{a}{b}{c}")))
        })
        .chain([128, 4096].map(|n| format!("{}É", "A".repeat(n))))
}
