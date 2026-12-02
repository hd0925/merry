//! Startup banner: a single dim line naming the build the session runs on:
//! version, commit, and when that binary was produced.
//!
//! The banner is chrome, not transcript content. A new session reserves one
//! timeline row for it, and it retires once a turn was taken or the session was
//! resumed, so it never competes with the conversation.

use crate::tui::{state::TuiState, text_wrap::semantic_style, theme::SemanticColor};
use ratatui::{
    Frame,
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::Paragraph,
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Timeline rows the banner occupies.
pub(crate) const BANNER_ROWS: u16 = 1;
/// Narrowest timeline that still fits the version and commit.
///
/// The build time is truncated first on narrower terminals, because the
/// version and commit are what identify a build when only part of the line fits.
const MIN_TIMELINE_WIDTH: u16 = 24;

/// Blank rows reserved above the conversation for the banner.
///
/// The bottom-anchored scroll limit keeps the line in view, so new content
/// grows below it instead of over it.
pub(crate) fn timeline_top_inset_rows(state: &TuiState, timeline: Rect) -> usize {
    if banner_area(state, timeline).is_some() {
        usize::from(BANNER_ROWS)
    } else {
        0
    }
}

/// Draws the build line when this session still shows it and the terminal fits it.
pub(crate) fn render_startup_banner(frame: &mut Frame<'_>, state: &TuiState, timeline: Rect) {
    let Some(area) = banner_area(state, timeline) else {
        return;
    };
    let text = format!(
        "Merry {} · {} · built {}",
        crate::RELEASE_VERSION,
        crate::BUILD_COMMIT,
        crate::BUILD_TIME
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            truncate_columns(&text, usize::from(area.width)),
            semantic_style(state, SemanticColor::Muted).add_modifier(Modifier::DIM),
        ))),
        area,
    );
}

fn banner_area(state: &TuiState, timeline: Rect) -> Option<Rect> {
    if !state.startup_banner_visible() || state.plain_input_text() != Some("") {
        return None;
    }
    let padding = super::timeline_layout::timeline_padding(timeline);
    let inner = Rect {
        x: timeline.x.saturating_add(padding.left),
        y: timeline.y.saturating_add(padding.top),
        width: timeline.width.saturating_sub(padding.left + padding.right),
        height: timeline.height.saturating_sub(padding.top + padding.bottom),
    };
    (inner.height >= BANNER_ROWS && inner.width >= MIN_TIMELINE_WIDTH).then_some(Rect {
        height: BANNER_ROWS,
        ..inner
    })
}

/// Truncates to `width` cells, preserving wide characters and adding an ellipsis.
fn truncate_columns(text: &str, width: usize) -> String {
    if UnicodeWidthStr::width(text) <= width {
        return text.to_owned();
    }
    let mut out = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let cell = ch.width().unwrap_or(0);
        if used + cell > width.saturating_sub(1) {
            break;
        }
        used += cell;
        out.push(ch);
    }
    out.push('…');
    out
}
