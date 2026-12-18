//! Lucide 24x24 vector icons used throughout Brouyon (ISC license, https://lucide.dev).
use rune::Icon;

macro_rules! lucide_icons {
    ($(($name:ident, $id:literal, $body:literal)),+ $(,)?) => {
        $(
            pub static $name: Icon = Icon {
                name: $id,
                view: 24.0,
                body: concat!(
                    r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
                    $body,
                    r#"</g>"#
                ),
            };
        )+

        #[cfg(test)]
        const ALL: &[&Icon] = &[$(&$name),+];
    };
}

lucide_icons!(
    (CHECK, "brouyon-check", r#"<path d="M20 6 9 17l-5-5"/>"#),
    (
        CHEVRON_UP,
        "brouyon-chevron-up",
        r#"<path d="m18 15-6-6-6 6"/>"#
    ),
    (
        CHEVRON_DOWN,
        "brouyon-chevron-down",
        r#"<path d="m6 9 6 6 6-6"/>"#
    ),
    (
        CLOSE,
        "brouyon-close",
        r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"#
    ),
    (
        COPY,
        "brouyon-copy",
        r#"<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"#
    ),
    (
        EXTERNAL_LINK,
        "brouyon-external-link",
        r#"<path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>"#
    ),
    (
        FILE_TEXT,
        "brouyon-file-text",
        r#"<path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z"/><path d="M14 2v5a1 1 0 0 0 1 1h5"/><path d="M10 9H8"/><path d="M16 13H8"/><path d="M16 17H8"/>"#
    ),
    (
        FOLDER,
        "brouyon-folder",
        r#"<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>"#
    ),
    (
        INFO,
        "brouyon-info",
        r#"<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>"#
    ),
    (
        PALETTE,
        "brouyon-palette",
        r#"<path d="M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z"/><circle cx="13.5" cy="6.5" r=".5" fill="currentColor"/><circle cx="17.5" cy="10.5" r=".5" fill="currentColor"/><circle cx="6.5" cy="12.5" r=".5" fill="currentColor"/><circle cx="8.5" cy="7.5" r=".5" fill="currentColor"/>"#
    ),
    (
        PLUS,
        "brouyon-plus",
        r#"<path d="M5 12h14"/><path d="M12 5v14"/>"#
    ),
    (
        SEARCH,
        "brouyon-search",
        r#"<path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/>"#
    ),
    (
        SETTINGS,
        "brouyon-settings",
        r#"<path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915"/><circle cx="12" cy="12" r="3"/>"#
    ),
    (
        TRASH,
        "brouyon-trash",
        r#"<path d="M10 11v6"/><path d="M14 11v6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M3 6h18"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>"#
    ),
);

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_icon_has_a_unique_name_and_drawable_svg_shapes() {
        let mut names = HashSet::new();
        for icon in ALL {
            assert!(
                icon.body.starts_with("<g ") && icon.body.ends_with("</g>"),
                "{}",
                icon.name
            );
            let has_shape = [
                "<path ",
                "<circle ",
                "<rect ",
                "<line ",
                "<polyline ",
                "<polygon ",
            ]
            .iter()
            .any(|tag| icon.body.contains(tag));
            assert!(has_shape, "{} has no SVG shape element", icon.name);
            assert!(names.insert(icon.name), "duplicate icon {}", icon.name);
        }
    }
}
