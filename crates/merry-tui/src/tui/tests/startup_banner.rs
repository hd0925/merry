//! The startup banner is one dim line naming the build: it marks a new
//! session and retracts before it can compete with the conversation.

use crate::tui::{
    keymap::Keymap,
    render::render_to_text,
    state::{TimelineItem, TuiState},
    theme::TuiTheme,
};

fn state() -> TuiState {
    TuiState::new(
        "/repo".into(),
        "gpt-test".to_owned(),
        Keymap::default(),
        TuiTheme::default(),
    )
}

fn build_line() -> String {
    format!(
        "Merry {} · {} · built {}",
        crate::RELEASE_VERSION,
        crate::BUILD_COMMIT,
        crate::BUILD_TIME
    )
}

#[test]
fn a_new_session_opens_with_one_build_line() {
    let state = state();
    let frame = render_to_text(&state, 100, 30);

    assert!(
        frame.contains(crate::RELEASE_VERSION),
        "the release version must be visible on launch:\n{frame}"
    );
    assert!(
        frame.contains(crate::BUILD_COMMIT),
        "the built commit must be visible on launch:\n{frame}"
    );
    assert!(
        frame.contains(crate::BUILD_TIME),
        "the build time must be visible on launch:\n{frame}"
    );
}

#[test]
fn the_banner_is_a_single_row() {
    let state = state();
    let frame = render_to_text(&state, 100, 30);
    let version_rows = frame
        .lines()
        .filter(|line| line.contains(crate::RELEASE_VERSION));
    assert_eq!(
        version_rows.count(),
        1,
        "expected exactly one build line:\n{frame}"
    );
    assert!(
        frame.contains(&build_line()),
        "version and commit share one line:\n{frame}"
    );
}

#[test]
fn the_banner_retracts_as_soon_as_the_draft_is_not_empty() {
    let mut state = state();
    assert!(render_to_text(&state, 100, 30).contains(crate::RELEASE_VERSION));

    state.insert_input_str("hello");
    let frame = render_to_text(&state, 100, 30);
    assert!(
        !frame.contains(crate::RELEASE_VERSION),
        "a draft means the user is writing, not reading the build line:\n{frame}"
    );

    state.clear_input();
    assert!(
        render_to_text(&state, 100, 30).contains(crate::RELEASE_VERSION),
        "clearing the draft brings the line back"
    );
}

#[test]
fn taking_a_turn_retires_the_banner_for_the_rest_of_the_session() {
    let mut state = state();
    state.insert_input_str("hello");
    assert!(state.take_input_for_submit().is_some());

    state.push_timeline_item(TimelineItem::Assistant {
        text: "answer".to_owned(),
    });
    state.clear_input();

    assert!(!state.startup_banner_visible());
    let frame = render_to_text(&state, 100, 30);
    assert!(!frame.contains(crate::RELEASE_VERSION), "{frame}");
}

#[test]
fn a_disabled_preference_hides_the_banner() {
    let mut state = state();
    state.set_startup_banner_preference(false);
    let frame = render_to_text(&state, 100, 30);

    assert!(!frame.contains(crate::RELEASE_VERSION), "{frame}");
    assert!(!state.startup_banner_visible());
}

#[test]
fn narrow_terminals_withhold_the_banner_instead_of_clipping_it() {
    let state = state();
    let narrow = render_to_text(&state, 20, 30);
    assert!(!narrow.contains(crate::RELEASE_VERSION), "{narrow}");
}

#[test]
fn a_medium_terminal_drops_the_build_time_before_the_commit() {
    let state = state();
    let frame = render_to_text(&state, 40, 30);

    assert!(
        frame.contains(crate::RELEASE_VERSION),
        "the build identity survives truncation:\n{frame}"
    );
    assert!(frame.contains(crate::BUILD_COMMIT), "{frame}");
    assert!(
        !frame.contains(crate::BUILD_TIME),
        "the wall-clock time is the first part dropped:\n{frame}"
    );
}

#[test]
fn the_build_time_is_a_utc_timestamp() {
    let time = crate::BUILD_TIME;
    assert!(
        time.ends_with(" UTC"),
        "the stamp must name its zone so it is not read as local time: {time}"
    );
    let stamp = time.trim_end_matches(" UTC");
    assert_eq!(stamp.len(), 19, "expected `YYYY-MM-DD HH:MM:SS`: {time}");
    for (index, separator) in [(4_usize, "-"), (7, "-"), (10, " "), (13, ":"), (16, ":")] {
        assert_eq!(&stamp[index..index + 1], separator, "{time}");
    }
    let digits = stamp.chars().filter(char::is_ascii_digit).count();
    assert_eq!(digits, 14, "every field must be two digits: {time}");
}

#[test]
fn welcome_reports_why_it_cannot_bring_the_line_back_after_a_turn() {
    let mut state = state();
    assert!(state.can_show_startup_banner());

    state.insert_input_str("hello");
    assert!(state.take_input_for_submit().is_some());
    state.confirm_or_push_user_input("hello".to_owned());
    assert!(!state.can_show_startup_banner());
}

#[test]
fn an_unsupported_welcome_option_reports_the_usage() {
    let mut state = state();
    state.insert_input_str("/welcome maybe");
    let effect = crate::tui::command_controller::slash_input_effect(&mut state)
        .expect("welcome should still evaluate");

    assert!(matches!(
        effect,
        crate::tui::controller::ControllerEffect::None
    ));
    assert!(
        state.timeline().iter().any(|item| matches!(
            item,
            TimelineItem::LocalCommand { title, body }
                if title == "/welcome usage" && body.contains("maybe")
        )),
        "an unknown option must not silently change the preference"
    );
    assert_eq!(state.preferences().startup_banner, None);
}
