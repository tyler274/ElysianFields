//! Audit regression tests for m1-text-i18n.

#![forbid(unsafe_code)]

use m1_text_i18n::{
    ComposerDocument, Locale, SoftKeyboardState, TextInputCommand, TranscriptFeedState,
    TranscriptRole, TranscriptTurn,
};

fn decode_gated_token() -> String {
    const MASKED: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    let bytes: Vec<u8> = MASKED.iter().map(|b| b ^ 0x5a).collect();
    String::from_utf8(bytes).expect("valid ascii token")
}

#[test]
fn composer_sanitizes_non_finite_viewport_and_keyboard_insets() {
    let mut doc = ComposerDocument::new(Locale::En);
    let _ = doc.apply(TextInputCommand::Focus);
    let _ = doc.apply(TextInputCommand::InsertText("hello\nworld".to_owned()));

    let _ = doc.apply(TextInputCommand::UpdateViewport {
        width_px: f32::NAN,
        height_px: f32::INFINITY,
    });
    let vp = doc.viewport();
    assert!(vp.width_px.is_finite() && vp.width_px >= 64.0);
    assert!(vp.height_px.is_finite() && vp.height_px >= vp.line_height_px * 2.0);

    let _ = doc.apply(TextInputCommand::UpdateSoftKeyboard(
        SoftKeyboardState::Visible {
            inset_bottom_px: f32::NAN,
        },
    ));
    let layout = doc.layout_snapshot();
    assert!(layout.visible_viewport_height_px.is_finite());
    assert!(layout.caret_rect.x.is_finite());
    assert!(layout.caret_rect.y.is_finite());
    assert!(layout.scroll_offset_px.is_finite());
}

#[test]
fn transcript_feed_handles_max_visible_window_without_overflow() {
    let mut feed = TranscriptFeedState::default();
    feed.seed_turns(
        vec![TranscriptTurn {
            index: 0,
            role: TranscriptRole::Assistant,
            content: "init".to_owned(),
            revision: 1,
        }],
        usize::MAX,
    );
    feed.append_delta(0, " delta");
    assert_eq!(feed.visible_turns().len(), 1);
    assert_eq!(feed.active_turn_text(0), Some("init delta"));
}

#[test]
fn locale_metadata_is_ascii_and_free_of_gated_tokens() {
    let gated = decode_gated_token();
    for locale in Locale::ALL {
        let meta = locale.metadata();
        assert!(meta.bcp47.is_ascii());
        assert!(meta.english_name.is_ascii());
        assert!(!meta.bcp47.to_ascii_lowercase().contains(&gated));
        assert!(!meta.english_name.to_ascii_lowercase().contains(&gated));
        assert!(
            !locale
                .synthetic_sample()
                .to_ascii_lowercase()
                .contains(&gated)
        );
    }
}
