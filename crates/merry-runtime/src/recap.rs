//! Session recap line: one display-only sentence about where the session stands.
//!
//! The recap is rendered as a dim line at a turn boundary so a user who comes
//! back to an idle session can see what happened. It is never written to the
//! transcript, so it costs no prompt tokens and cannot steer the conversation.
//! Generation reuses the compaction transcript window read-only and asks for
//! one sentence under an output-token ceiling, then trims the answer to a
//! single bounded line.

use crate::{
    RuntimeError,
    compaction::CompactionPreparation,
    model_completion::{ModelCompletionError, complete_single_text},
    runtime::{RuntimeInner, auto_compaction::manual_compaction_budget},
};
use merry_llm::{
    GenerationConfig, ModelContent, ModelInputItem, ModelMessage, ModelMessageRole, ModelName,
    ModelProvider, ModelRequest, ModelStreamContext,
};
use tokio_util::sync::CancellationToken;

/// Maximum characters kept in one recap line, cut at a word boundary.
pub const RECAP_MAX_CHARS: usize = 400;

/// Output-token ceiling reserved for the recap sentence.
///
/// The recap itself stays under [`RECAP_MAX_CHARS`], but reasoning models can
/// spend their budget thinking before the sentence arrives, so the ceiling
/// keeps headroom for that instead of surfacing a `Length` finish as a recap
/// failure.
const RECAP_MAX_OUTPUT_TOKENS: u64 = 1024;

/// Upper bound on rendered conversation characters sent to the recap model.
const RECAP_MAX_CONVERSATION_CHARS: usize = 24_000;

const RECAP_INSTRUCTIONS: &str = "You write the one-line recap Merry shows when a user returns \
to an idle session. Given the conversation so far, state where the work stands and what the \
next step would be, in one or two short sentences. Write from the user's point of view, in the \
past tense for completed work and plain present tense for remaining work. Name concrete files, \
commands, or decisions when they matter. Do not greet, do not address the user, do not offer \
help, and do not use headings, lists, or code fences. Do not restate the request verbatim. Stay \
under 200 characters.";

/// Prompt for one recap line over the rendered covered conversation.
pub(crate) fn recap_directive(conversation: &str) -> Result<String, RuntimeError> {
    let covered = crate::prompt::render_prompt_block("merry_conversation", conversation);
    Ok(format!("{covered}\n\n{RECAP_INSTRUCTIONS}"))
}

/// Characters kept for the suggested one-action line.
pub const NEXT_STEP_MAX_CHARS: usize = 160;

const NEXT_STEP_INSTRUCTIONS: &str = "You write the single next action Merry offers in an empty \
composer right after a turn finished. Given the turn just completed, name ONE concrete action the \
user would most plausibly take next: a command to run, a file or symbol to check, or a specific \
edit or decision. Write it as an imperative in the user's own voice, in one short sentence with no \
greeting, no heading, no list markers, and no code fences. Do not summarize what was already done, \
do not ask a question, and do not mention that you are suggesting anything. If the turn ended \
cleanly with nothing pending, return exactly NONE. Stay under 120 characters.";

/// Prompt for one suggested next action over the just-finished turn.
///
/// Deliberately narrower than a recap window: the suggestion is about this turn,
/// so it is given the latest exchange rather than the whole session.
pub(crate) fn next_step_directive(turn: &str) -> Result<String, RuntimeError> {
    let covered = crate::prompt::render_prompt_block("merry_last_turn", turn);
    Ok(format!("{covered}\n\n{NEXT_STEP_INSTRUCTIONS}"))
}

/// Builds the recap request against an already rendered conversation.
pub(crate) fn recap_request(
    model: &ModelName,
    directive: &str,
) -> Result<ModelRequest, RuntimeError> {
    let generation =
        GenerationConfig::new(Some(RECAP_MAX_OUTPUT_TOKENS), false).map_err(recap_model_error)?;
    let input = vec![ModelInputItem::Message(
        ModelMessage::new(
            ModelMessageRole::User,
            ModelContent::text(directive).map_err(recap_model_error)?,
        )
        .map_err(recap_model_error)?,
    )];
    ModelRequest::new_with_input_and_stable_prefix(model.clone(), input, Vec::new(), generation, 0)
        .map_err(recap_model_error)
}

/// Asks the model for one recap sentence.
pub(crate) async fn generate_recap(
    provider: &dyn ModelProvider,
    request: ModelRequest,
    token: &CancellationToken,
) -> Result<String, RuntimeError> {
    let text = complete_single_text(
        provider,
        request,
        ModelStreamContext::new(token.clone()),
        token,
    )
    .await
    .map_err(recap_model_error)?;
    let recap = clean_recap(&text);
    if recap.is_empty() {
        return Err(RuntimeError::RecapModelEmpty);
    }
    Ok(recap)
}

/// Renders the conversation a recap describes, newest text last.
///
/// Compaction already owns the "which turns are worth a model request" window,
/// so the recap reuses it read-only and falls back to the raw transcript when
/// that window would archive everything. The result is capped so a very long
/// session cannot turn a recap into an expensive request.
pub(crate) async fn render_conversation_window(
    inner: &RuntimeInner,
) -> Result<String, RuntimeError> {
    let budget =
        manual_compaction_budget(inner, crate::CitationCompactionPolicy::default()).await?;
    let rendered = {
        let session = inner.session.lock().await;
        match budget
            .prepared_from_session(&session)
            .map_err(recap_model_error)?
        {
            Some(CompactionPreparation::ReplaceCheckpoint(input)) => input.render_covered_segment(),
            _ => render_transcript_text(&session),
        }
    };
    Ok(tail_chars(rendered.trim(), RECAP_MAX_CONVERSATION_CHARS))
}

fn render_transcript_text(session: &crate::session::SessionState) -> String {
    let mut text = String::new();
    for item in session.transcript().items() {
        let line = match item {
            crate::session::TranscriptItem::UserMessage { text, .. } => format!("user: {text}"),
            crate::session::TranscriptItem::AssistantText { text, .. } => {
                format!("assistant: {text}")
            }
            _ => continue,
        };
        text.push_str(&line);
        text.push_str("\n\n");
    }
    text
}

/// Renders only the exchange that just finished.
///
/// The suggestion is about this turn, so it deliberately does not read the
/// whole session: the newest user message and whatever the assistant said
/// after it are enough context to name one next action.
pub(crate) async fn render_last_turn_window(inner: &RuntimeInner) -> String {
    let session = inner.session.lock().await;
    let items = session.transcript().items();
    let start = items
        .iter()
        .rposition(|item| matches!(item, crate::session::TranscriptItem::UserMessage { .. }))
        .unwrap_or(0);
    let mut text = String::new();
    for item in &items[start..] {
        let line = match item {
            crate::session::TranscriptItem::UserMessage { text, .. } => format!("user: {text}"),
            crate::session::TranscriptItem::AssistantText { text, .. } => {
                format!("assistant: {text}")
            }
            _ => continue,
        };
        text.push_str(&line);
        text.push_str("\n\n");
    }
    tail_chars(text.trim(), RECAP_MAX_CONVERSATION_CHARS)
}

/// Collapses model prose into the single action line the composer offers.
///
/// Returns `None` when the model reported nothing pending, so a clean turn
/// leaves the composer without a phantom suggestion.
pub(crate) fn clean_next_step(raw: &str) -> Option<String> {
    let cleaned = clean_recap(raw);
    if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("none") {
        return None;
    }
    Some(truncate_on_word(&cleaned, NEXT_STEP_MAX_CHARS))
}

fn tail_chars(text: &str, limit: usize) -> String {
    let total = text.chars().count();
    if total <= limit {
        return text.to_owned();
    }
    text.chars().skip(total - limit).collect()
}

/// Collapses model prose into the single plain line the timeline renders.
///
/// Line endings are normalized, control characters are stripped, Markdown-ish
/// leading markers are dropped from the opening, and the result is capped at
/// [`RECAP_MAX_CHARS`] on a word boundary.
pub(crate) fn clean_recap(raw: &str) -> String {
    let normalized = crate::normalize_line_endings(raw);
    let collapsed = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_start_matches(['#', '*', '-', '>', '`', ' ']);
    truncate_on_word(trimmed, RECAP_MAX_CHARS)
}

fn truncate_on_word(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let head: String = text.chars().take(limit).collect();
    let cut = match head.rfind(' ') {
        Some(index) if index > 0 => &head[..index],
        _ => head.as_str(),
    };
    format!("{}…", cut.trim_end())
}

fn recap_model_error(error: impl Into<RecapModelFailure>) -> RuntimeError {
    RuntimeError::RecapModel {
        message: error.into().0,
    }
}

/// String-only wrapper so both provider and model errors reach one message shape.
pub(crate) struct RecapModelFailure(String);

impl From<ModelCompletionError> for RecapModelFailure {
    fn from(error: ModelCompletionError) -> Self {
        Self(match error {
            ModelCompletionError::Cancelled => "recap model call was cancelled".to_owned(),
            ModelCompletionError::Setup { message, .. }
            | ModelCompletionError::Stream { message, .. } => message,
            ModelCompletionError::ToolCallRequested => "recap model requested a tool".to_owned(),
            ModelCompletionError::NonStopFinish { finish_reason, .. } => {
                format!("recap model finished with {finish_reason:?}")
            }
            ModelCompletionError::NotSingleText => {
                "recap model did not return one text answer".to_owned()
            }
            ModelCompletionError::EndedBeforeCompletion => {
                "recap model stream ended early".to_owned()
            }
        })
    }
}

impl From<merry_llm::ModelError> for RecapModelFailure {
    fn from(error: merry_llm::ModelError) -> Self {
        Self(error.to_string())
    }
}

impl From<RuntimeError> for RecapModelFailure {
    fn from(error: RuntimeError) -> Self {
        Self(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use merry_llm::FinishReason;

    #[test]
    fn recap_line_collapses_multiline_prose() {
        assert_eq!(
            clean_recap("\n\n### Done.\n\n- edited src/a.rs\n"),
            "Done. - edited src/a.rs"
        );
    }

    #[test]
    fn recap_line_is_capped_at_a_word_boundary() {
        let long = "word ".repeat(200);
        let recap = clean_recap(&long);
        assert!(recap.chars().count() <= RECAP_MAX_CHARS + 1);
        assert!(recap.ends_with('…'));
        assert!(!recap.contains("  "));
    }

    #[test]
    fn blank_recap_stays_empty_for_the_caller_to_reject() {
        assert!(clean_recap("   \n ").is_empty());
    }

    #[test]
    fn directive_wraps_the_conversation_as_data_before_the_instructions() {
        let directive = recap_directive("user: fix the parser").expect("directive builds");
        assert!(directive.contains("<merry_conversation>"));
        assert!(directive.contains("user: fix the parser"));
        assert!(directive.contains("one-line recap"));
    }

    #[test]
    fn next_step_directive_asks_for_one_action_over_the_last_turn() {
        let directive = next_step_directive("user: fix the parser").expect("directive builds");
        assert!(directive.contains("<merry_last_turn>"));
        assert!(directive.contains("user: fix the parser"));
        assert!(
            directive.contains("name ONE concrete action"),
            "the suggestion must ask for an action, not a recap: {directive}"
        );
    }

    #[test]
    fn a_clean_turn_yields_no_suggestion() {
        assert_eq!(clean_next_step("NONE"), None);
        assert_eq!(clean_next_step("  none  "), None);
        assert_eq!(clean_next_step("   "), None);
    }

    #[test]
    fn suggested_action_keeps_its_text_but_is_capped() {
        assert_eq!(
            clean_next_step("- run cargo test -p merry-tui"),
            Some("run cargo test -p merry-tui".to_owned())
        );
        let long = "step ".repeat(120);
        let suggestion = clean_next_step(&long).expect("long prose still yields a line");
        assert!(suggestion.chars().count() <= NEXT_STEP_MAX_CHARS);
    }

    #[test]
    fn recap_request_reserves_reasoning_headroom_over_the_recap_line() {
        let model = ModelName::new("test/model").expect("valid model name");
        let directive = recap_directive("user: fix the parser").expect("directive builds");
        let request = recap_request(&model, &directive).expect("request builds");
        // A recap line stays under RECAP_MAX_CHARS, but reasoning models can
        // spend the output budget thinking first; the ceiling must leave
        // headroom for that instead of failing the recap on a Length finish.
        assert_eq!(request.generation().max_output_tokens(), Some(1024));
    }

    #[test]
    fn non_stop_finish_maps_to_a_human_message_not_debug_output() {
        let failure = RecapModelFailure::from(ModelCompletionError::NonStopFinish {
            finish_reason: FinishReason::Length,
            finish_detail: None,
        });
        assert_eq!(failure.0, "recap model finished with Length");
    }
}
