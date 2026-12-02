use crate::support::{
    models::{RecordingProvider, completed_text_event, model_name},
    runtime::{session_id, wait_for_interactive_waiting},
};
use merry_core::RuntimeEvent;
use merry_runtime::{AgentLoopConfig, Runtime, StepContext};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// Collects public events until a session recap line arrives.
async fn wait_for_recap(stream: &mut merry_runtime::InteractiveRunEventStream) -> String {
    while let Some(event) = stream.next_event().await.expect("interactive stream error") {
        if let RuntimeEvent::SessionRecap { text, .. } = event {
            return text;
        }
    }
    panic!("interactive run closed before emitting a session recap");
}

#[tokio::test]
async fn manual_recap_records_one_display_line_and_returns_to_waiting() {
    let provider = RecordingProvider::new_with_steps(vec![
        vec![Ok(completed_text_event("first turn done"))],
        vec![Ok(completed_text_event(
            "Edited src/parser.rs and the tests still fail.",
        ))],
    ]);
    let runtime = Runtime::builder(session_id("interactive-recap-manual"))
        .model_provider(Arc::new(provider.clone()), model_name())
        .build()
        .expect("runtime builds");
    let run = runtime
        .start_interactive_agent_run(
            StepContext::new(CancellationToken::new()),
            AgentLoopConfig::default(),
        )
        .expect("interactive run starts");
    let (mut stream, input, control) = run.split();
    wait_for_interactive_waiting(&mut stream).await;
    input.submit("fix the parser").await.expect("input queued");
    wait_for_interactive_waiting(&mut stream).await;

    control
        .generate_session_recap()
        .await
        .expect("recap succeeds at an idle boundary");

    let recap = wait_for_recap(&mut stream).await;
    assert_eq!(recap, "Edited src/parser.rs and the tests still fail.");
    wait_for_interactive_waiting(&mut stream).await;

    // The turn's request plus the recap request; the recap itself never
    // becomes a conversation item.
    assert_eq!(provider.recorded_requests().len(), 2);
    let transcript = runtime.session_transcript().await;
    let recorded = format!("{transcript:?}");
    assert!(
        !recorded.contains("Edited src/parser.rs"),
        "a recap must stay out of the transcript"
    );
}
