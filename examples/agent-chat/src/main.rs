//! Minimal client for one Claude Managed Agent: start a session, send one message and print
//! the agent's reply as it streams.
//!
//! Run: `cargo run -- "your message"` (credentials: `ant auth login`, or `ANTHROPIC_API_KEY`).

use std::collections::HashMap;
use std::io::Write;
use std::process::ExitCode;

use anthropic::types::beta::sessions::events::{
    BetaManagedAgentsAgentEvaluatedPermission as Permission,
    BetaManagedAgentsAgentMessageContentBlock as Block, BetaManagedAgentsEventParams as UserEvent,
    BetaManagedAgentsStreamSessionEvents as Event,
    BetaManagedAgentsUserToolConfirmationResult as Decision, EventSendParams, EventStreamParams,
};
use anthropic::types::beta::sessions::{
    BetaManagedAgentsDeltaType, BetaManagedAgentsEventDelta as Delta,
    BetaManagedAgentsSessionAsyncToolsParams, SessionCreateParams,
};
use anthropic::Client;

const AGENT_ID: &str = "agent_01UdZdqpJUgjrybyje6rrho3";
const ENVIRONMENT_ID: &str = "env_01WAvaRy1yFSQH3cYmzds872";
const VAULT_IDS: [&str; 1] = ["vlt_011CiEZ1y6k7iqaEV2uknKxh"];

#[tokio::main]
async fn main() -> ExitCode {
    let prompt = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let prompt = if prompt.is_empty() {
        "Hello!".to_owned()
    } else {
        prompt
    };

    let client = match Client::from_env() {
        Ok(client) => client,
        Err(error) => {
            eprintln!("Error: {error}");
            return ExitCode::FAILURE;
        }
    };
    match chat(&client, &prompt, &mut std::io::stdout()).await {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Runs one turn. `Ok(true)` means the agent finished its turn normally.
async fn chat(client: &Client, prompt: &str, out: &mut impl Write) -> anthropic::Result<bool> {
    let params = SessionCreateParams::builder()
        .agent(AGENT_ID)
        .environment_id(ENVIRONMENT_ID)
        .build()
        .vault_ids(VAULT_IDS.map(String::from).to_vec())
        // The agent keeps working while a tool call waits. Remove this line to turn it off.
        .async_tools(BetaManagedAgentsSessionAsyncToolsParams::enabled());
    let session = client.beta().sessions().create(params).await?;
    eprintln!("Session: {}", session.id);
    run_turn(client, &session.id, prompt, out).await
}

/// Sends `prompt` to the session and prints the reply until the agent's turn is over.
async fn run_turn(
    client: &Client,
    session_id: &str,
    prompt: &str,
    out: &mut impl Write,
) -> anthropic::Result<bool> {
    let events = client.beta().sessions().events();
    let send = |event: UserEvent| {
        events.send(
            EventSendParams::builder()
                .session_id(session_id)
                .events([event])
                .build(),
        )
    };

    // Open the stream before sending: it delivers only later events.
    let stream_params = EventStreamParams::new(session_id)
        .add_event_delta(BetaManagedAgentsDeltaType::AgentMessage);
    let mut stream = events.stream(stream_params).await?;
    send(UserEvent::user_message(prompt)).await?;

    // Bytes of each message already printed from its previews, by event ID.
    let mut printed: HashMap<String, usize> = HashMap::new();
    let mut failed = false;

    while let Some(event) = stream.try_next().await? {
        match event {
            // A fragment of a message that is still being written.
            Event::EventDelta(preview) => {
                if let Delta::Content(delta) = &preview.delta {
                    write!(out, "{}", delta.content.text).ok();
                    out.flush().ok();
                    *printed.entry(preview.event_id).or_default() += delta.content.text.len();
                }
            }
            // The finished message. Previews can stop early, so print whatever they missed.
            Event::AgentMessage(message) => {
                let mut text = String::new();
                for block in &message.content {
                    if let Block::Text(block) = block {
                        text.push_str(&block.text);
                    }
                }
                let done = printed.remove(&message.id).unwrap_or(0);
                writeln!(out, "{}", text.get(done..).unwrap_or(&text)).ok();
            }
            // Nobody is watching this run, so a call that needs approval is denied.
            Event::AgentToolUse(call) if call.evaluated_permission == Some(Permission::Ask) => {
                eprintln!("Denied tool call that asked for approval: {}", call.name);
                send(UserEvent::user_tool_confirmation(&call.id, Decision::Deny)).await?;
            }
            Event::AgentMcpToolUse(call) if call.evaluated_permission == Some(Permission::Ask) => {
                eprintln!("Denied tool call that asked for approval: {}", call.name);
                send(UserEvent::user_tool_confirmation(&call.id, Decision::Deny)).await?;
            }
            Event::AgentCustomToolUse(call) => match call.evaluated_permission {
                Some(Permission::Ask) => {
                    eprintln!("Denied tool call that asked for approval: {}", call.name);
                    send(UserEvent::user_tool_confirmation(&call.id, Decision::Deny)).await?;
                }
                // This client runs no tools of its own; the agent would wait for a result forever.
                Some(Permission::Allow) => {
                    eprintln!(
                        "The agent called custom tool `{}`, which this client can't run.",
                        call.name
                    );
                    send(UserEvent::user_interrupt()).await?;
                    failed = true;
                }
                _ => {} // denied by the server, which answers the call itself
            },
            // Keep reading: if the session gives up, an idle or terminated event follows.
            Event::SessionError(event) => eprintln!("Session error: {:?}", event.error),
            Event::SessionStatusIdle(idle) => {
                if let Some(details) = &idle.stop_details {
                    eprintln!("Stopped early: {}", details.kind()); // such as a refusal
                    failed = true;
                }
                match idle.stop_reason.kind() {
                    "requires_action" => {} // waiting on an answer sent above
                    "end_turn" => return Ok(!failed),
                    other => {
                        eprintln!("Stopped: {other}");
                        return Ok(false);
                    }
                }
            }
            Event::SessionStatusTerminated(_) => {
                eprintln!("The session was terminated.");
                return Ok(false);
            }
            _ => {}
        }
    }

    eprintln!("The stream ended before the agent finished. Session {session_id} is still there.");
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anthropic::transport::mock::MockHttpClient;
    use serde_json::json;

    fn message(id: &str, text: &str) -> (&'static str, serde_json::Value) {
        let content = json!([{ "type": "text", "text": text }]);
        (
            "agent.message",
            json!({ "type": "agent.message", "id": id, "content": content, "processed_at": null }),
        )
    }

    fn delta(id: &str, text: &str) -> (&'static str, serde_json::Value) {
        let delta = json!({ "type": "content_delta", "index": 0, "content": { "type": "text", "text": text } });
        (
            "event_delta",
            json!({ "type": "event_delta", "event_id": id, "delta": delta }),
        )
    }

    fn idle(reason: &str) -> (&'static str, serde_json::Value) {
        let stop_reason = json!({ "type": reason });
        (
            "session.status_idle",
            json!({ "type": "session.status_idle", "id": "sevt_idle", "stop_reason": stop_reason, "processed_at": null }),
        )
    }

    async fn run(
        events: Vec<(&'static str, serde_json::Value)>,
    ) -> (anthropic::Result<bool>, String) {
        let api = MockHttpClient::new();
        api.push_events(events); // events.stream
        api.push_json(200, json!({ "data": [] })); // events.send
        let mut out = Vec::new();
        let result = run_turn(&api.client(), "sesn_test", "hi", &mut out).await;
        (result, String::from_utf8(out).unwrap())
    }

    #[tokio::test]
    async fn prints_previews_once_and_finishes_on_idle() {
        let events = vec![
            delta("sevt_1", "Hel"),
            delta("sevt_1", "lo"),
            message("sevt_1", "Hello there"), // the previews stopped early
            message("sevt_2", "Bye"),         // no previews at all
            idle("end_turn"),
        ];
        let (result, out) = run(events).await;
        assert!(result.unwrap());
        assert_eq!(out, "Hello there\nBye\n");
    }

    #[tokio::test]
    async fn fails_when_the_session_gives_up_or_the_stream_ends() {
        let (result, _) = run(vec![idle("retries_exhausted")]).await;
        assert!(!result.unwrap());
        let (result, out) = run(vec![message("sevt_1", "partial")]).await;
        assert!(!result.unwrap());
        assert_eq!(out, "partial\n");
    }
}
