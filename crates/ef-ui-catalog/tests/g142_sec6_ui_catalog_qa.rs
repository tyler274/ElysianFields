//! G142.7 Section 6 regression QA for `ef-ui-catalog`:
//! WCAG 2.1 AA theme verification, integer-vs-sRGB luminance drift check,
//! virtualization edge bounds, exact prefs file size boundary, and IME/cluster safety.

#![forbid(unsafe_code)]

use std::time::{SystemTime, UNIX_EPOCH};

use ef_ui_catalog::catalog_entry_and_contrast_bounds::{
    CatalogUiBoundsError, WCAG_AA_LARGE_CONTRAST_X100, WCAG_AA_NORMAL_CONTRAST_X100,
    integer_luminance_x10000_pure, validate_wcag_aa_contrast_pure,
};
use ef_ui_catalog::i18n::ChromeProduct;
use ef_ui_catalog::theme::{
    ContrastRequirement, SrgbColor, ThemeContrastPair, ThemeMode, ThemePairId, relative_luminance,
    verify_contrast_pairs, verify_theme_wcag_aa,
};
use ef_ui_catalog::{
    ColumnAlignment, ComposerAction, ComposerOutcome, ComposerSurface, DesktopOsFamily,
    DesktopPreferences, DesktopPrefsError, DesktopPrefsStore, DesktopZoom, ImeCompositionState,
    Locale, MAX_DESKTOP_PREFS_BYTES, TableColumn, TextDirection, UiKey, VirtualizedListView,
    VirtualizedTableView, compute_visible_range, next_cluster_boundary, product_prefs_filename,
};

#[test]
fn theme_wcag_aa_light_and_dark_and_integer_vs_srgb_luminance_drift() {
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        let entries = verify_theme_wcag_aa(mode).expect("all 13 pairs pass WCAG 2.1 AA");
        assert_eq!(entries.len(), 13);
        for entry in entries {
            assert!(entry.ratio >= entry.required);
        }
    }

    // Synthetic low-contrast pair fails closed under verify_contrast_pairs.
    let low_pair = [ThemeContrastPair {
        id: ThemePairId::PrimaryTextOnSurface,
        foreground: SrgbColor::rgb(120, 120, 120),
        background: SrgbColor::rgb(140, 140, 140),
        requirement: ContrastRequirement::NormalText,
    }];
    let violations = verify_contrast_pairs(&low_pair).expect_err("low contrast must fail");
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].id, ThemePairId::PrimaryTextOnSurface);

    // Pure-integer contrast helper enforces black/white (2100) and rejects low-contrast pairs.
    assert_eq!(
        validate_wcag_aa_contrast_pure(
            SrgbColor::rgb(0, 0, 0),
            SrgbColor::rgb(255, 255, 255),
            false
        ),
        Ok(2_100)
    );
    assert!(matches!(
        validate_wcag_aa_contrast_pure(
            SrgbColor::rgb(120, 120, 120),
            SrgbColor::rgb(140, 140, 140),
            false
        ),
        Err(CatalogUiBoundsError::ContrastBelowWcagAa {
            min_required_x100: WCAG_AA_NORMAL_CONTRAST_X100,
            ..
        })
    ));
    assert!(matches!(
        validate_wcag_aa_contrast_pure(
            SrgbColor::rgb(120, 120, 120),
            SrgbColor::rgb(140, 140, 140),
            true
        ),
        Err(CatalogUiBoundsError::ContrastBelowWcagAa {
            min_required_x100: WCAG_AA_LARGE_CONTRAST_X100,
            ..
        })
    ));

    // Document real divergence: integer_luminance_x10000_pure applies BT.709 weights directly
    // to raw sRGB bytes without gamma linearization, so mid-gray (128, 128, 128) differs from
    // WCAG 2.1 linearized relative_luminance by > 2800 scaled units (0.28).
    let mid_gray = SrgbColor::rgb(128, 128, 128);
    let int_lum = integer_luminance_x10000_pure(mid_gray);
    let srgb_lum = (relative_luminance(mid_gray) * 10_000.0).round() as u32;
    assert_eq!(int_lum, 5_019);
    assert!(srgb_lum < 2_200);
    assert!(int_lum > srgb_lum + 2_800);
}

#[test]
fn virtualized_views_zero_rows_overscan_and_focus_bounds() {
    let empty = compute_visible_range(0, 100.0, 400.0, 24.0, 5);
    assert_eq!(empty.start_row, 0);
    assert_eq!(empty.end_row, 0);
    assert_eq!(empty.top_spacer_px, 0.0);
    assert_eq!(empty.bottom_spacer_px, 0.0);
    assert_eq!(empty.total_content_height_px, 0.0);

    let max_overscan = compute_visible_range(10, 50.0, 100.0, 20.0, usize::MAX);
    assert_eq!(max_overscan.start_row, 0);
    assert_eq!(max_overscan.end_row, 10);
    assert_eq!(max_overscan.materialized_count(), 10);

    let mut list = VirtualizedListView::new(3, 40.0, 20.0, 1);
    assert_eq!(list.focused_index(), Some(0));
    assert_eq!(list.move_focus_prev(), Some(0));
    assert_eq!(list.move_focus_next(), Some(1));
    assert_eq!(list.move_focus_next(), Some(2));
    assert_eq!(list.move_focus_next(), Some(2));
    assert_eq!(list.select_focused(), Some(2));
    list.set_total_rows(0);
    assert_eq!(list.focused_index(), None);
    assert_eq!(list.selected_index(), None);
    assert_eq!(list.scroll_offset_px(), 0.0);

    let mut table = VirtualizedTableView::new(
        vec![TableColumn {
            id: "col".to_owned(),
            header_key: UiKey::ActionSave,
            width_px: 200.0,
            alignment: ColumnAlignment::Leading,
        }],
        5,
        100.0,
        20.0,
        0,
    );
    table.scroll_horizontal_by(500.0, 100.0);
    assert_eq!(table.horizontal_scroll_px(), 100.0);
    table.scroll_horizontal_by(50.0, 500.0);
    assert_eq!(table.horizontal_scroll_px(), 0.0);
    table.scroll_horizontal_by(10.0, f32::NAN);
    assert!(table.horizontal_scroll_px().is_finite());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn prefs_exact_size_boundary_and_composer_ime_crlf_conjunct_safety() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "ef-ui-catalog-g142-prefs-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join(product_prefs_filename(ChromeProduct::Mobile));
    let _ = DesktopOsFamily::current();

    let prefs = DesktopPreferences {
        theme: ThemeMode::Dark,
        locale: Locale::En,
        zoom: DesktopZoom::Pct150,
    };
    let mut json = serde_json::to_string(&prefs).expect("serialize prefs");
    let max_bytes = usize::try_from(MAX_DESKTOP_PREFS_BYTES).expect("fits usize");
    assert!(json.len() <= max_bytes);
    json.push_str(&" ".repeat(max_bytes - json.len()));
    assert_eq!(json.len(), max_bytes);
    std::fs::write(&path, &json).expect("write exact-limit prefs");

    let store = DesktopPrefsStore::at_path(path.clone());
    assert_eq!(store.load().expect("exact limit accepted"), Some(prefs));

    json.push(' ');
    std::fs::write(&path, &json).expect("write over-limit prefs");
    assert!(matches!(store.load(), Err(DesktopPrefsError::Io { .. })));
    let _ = std::fs::remove_dir_all(&dir);

    // CRLF steps as a single orthographic cluster; Devanagari virama conjunct stays unbroken.
    assert_eq!(next_cluster_boundary("a\r\nb", 1), 3);
    let conjunct = "\u{0915}\u{094D}\u{0937}";
    assert_eq!(next_cluster_boundary(conjunct, 0), conjunct.len());

    let mut composer = ComposerSurface::new(TextDirection::Ltr);
    let _ = composer.apply(ComposerAction::InsertText(conjunct.to_owned()));
    let _ = composer.apply(ComposerAction::ImePreedit {
        preedit: "kanji".to_owned(),
        cursor_offset: 2,
    });
    assert!(matches!(
        composer.ime_state(),
        ImeCompositionState::Composing { .. }
    ));
    assert_eq!(
        composer.apply(ComposerAction::EnterSubmit),
        ComposerOutcome::NoOp
    );
    assert_eq!(
        composer.apply(ComposerAction::ImeCancel),
        ComposerOutcome::Edited
    );
    assert_eq!(
        composer.apply(ComposerAction::EnterSubmit),
        ComposerOutcome::Submitted(conjunct.to_owned())
    );
    assert!(composer.text().is_empty());
}
