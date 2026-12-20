use crate::http::{checked_url, http_client};
use crate::store::{PeerTaskId, RemoteOutcome};
use ::a2a::{
    AgentCard, CancelTaskRequest, GetTaskRequest, Message, Part, Role, SendMessageConfiguration,
    SendMessageRequest, SendMessageResponse, TRANSPORT_PROTOCOL_JSONRPC, TaskState, VERSION,
};
use a2a_client::{A2AClient, jsonrpc::JsonRpcTransport};
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde_json::{Value, json};

const MAX_CARD_SIZE: usize = 1024 * 1024;

pub async fn discover(url: &str, token_env: Option<&str>) -> Result<Value> {
    let mut url = checked_url(url)?;
    if url.path() == "/" {
        url.set_path("/.well-known/agent-card.json");
    }
    let mut response = http_client(token_env, "AGENT_PEER_")?
        .get(url.clone())
        .header(::a2a::SVC_PARAM_VERSION, VERSION)
        .send()
        .await
        .map_err(reqwest::Error::without_url)?;
    ensure!(
        response.status().is_success(),
        "A2A HTTP {}",
        response.status()
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= MAX_CARD_SIZE,
            "A2A card exceeds 1 MiB"
        );
        bytes.extend_from_slice(&chunk);
    }
    let card: AgentCard = serde_json::from_slice(&bytes).context("invalid A2A Agent Card")?;
    let endpoint = card
        .supported_interfaces
        .iter()
        .filter(|i| {
            i.protocol_binding == TRANSPORT_PROTOCOL_JSONRPC
                && i.protocol_version == VERSION
                && i.tenant.as_deref().is_none_or(str::is_empty)
        })
        .filter_map(|i| checked_url(&i.url).ok())
        .find(|u| u.origin() == url.origin())
        .context("no same-origin A2A JSONRPC 1.0 interface")?;
    Ok(json!({"endpoint": endpoint.as_str(), "card": card}))
}

pub enum Operation<'a> {
    Send { id: &'a str, text: &'a str },
    Get(PeerTaskId),
    Cancel(PeerTaskId),
}

pub async fn call(
    endpoint: &str,
    token_env: Option<&str>,
    operation: Operation<'_>,
) -> Result<RemoteOutcome> {
    let url = checked_url(endpoint)?;
    let client = A2AClient::new(JsonRpcTransport::new(
        http_client(token_env, "AGENT_PEER_")?,
        url.into(),
    ));
    let response = match operation {
        Operation::Send { id, text } => {
            let mut message = Message::new(Role::User, vec![Part::text(text)]);
            message.message_id = id.to_owned();
            client
                .send_message(&SendMessageRequest {
                    message,
                    configuration: Some(SendMessageConfiguration {
                        accepted_output_modes: Some(vec!["text/plain".into()]),
                        task_push_notification_config: None,
                        history_length: Some(0),
                        return_immediately: Some(true),
                    }),
                    metadata: None,
                    tenant: None,
                })
                .await
        }
        Operation::Get(id) => client
            .get_task(&GetTaskRequest {
                id: id.into_string(),
                history_length: Some(0),
                tenant: None,
            })
            .await
            .map(SendMessageResponse::Task),
        Operation::Cancel(id) => client
            .cancel_task(&CancelTaskRequest {
                id: id.into_string(),
                metadata: None,
                tenant: None,
            })
            .await
            .map(SendMessageResponse::Task),
    };
    // The SDK may include raw HTTP response bodies in error messages.
    outcome(response.map_err(|e| anyhow!("A2A request failed (code {})", e.code))?)
}

fn text(parts: &[Part]) -> String {
    parts
        .iter()
        .filter_map(Part::as_text)
        .collect::<Vec<_>>()
        .join("\n")
}

fn outcome(response: SendMessageResponse) -> Result<RemoteOutcome> {
    let task = match response {
        SendMessageResponse::Message(m) => {
            let answer = text(&m.parts);
            ensure!(!answer.trim().is_empty(), "no text in A2A response");
            return Ok(RemoteOutcome::Answer(answer));
        }
        SendMessageResponse::Task(task) => task,
    };
    let id = PeerTaskId::try_from(task.id)?;
    let state = match task.status.state {
        TaskState::Submitted => "submitted",
        TaskState::Working => "working",
        TaskState::Completed => "completed",
        TaskState::Canceled => "canceled",
        TaskState::Failed => "failed",
        TaskState::Rejected => "rejected",
        TaskState::InputRequired => "input-required",
        TaskState::AuthRequired => "auth-required",
        TaskState::Unspecified => bail!("unspecified A2A task state"),
    };
    let mut answer = task
        .artifacts
        .iter()
        .flatten()
        .map(|artifact| text(&artifact.parts))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if answer.is_empty()
        && let Some(message) = task.status.message
    {
        answer = text(&message.parts);
    }
    Ok(RemoteOutcome::Task {
        id,
        state,
        text: answer,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restricts_credentials_and_cleartext() {
        for url in [
            "http://[::1]/rpc",
            "http://localhost:1234",
            "http://127.0.0.1",
            "https://example.org",
        ] {
            assert!(checked_url(url).is_ok());
        }
        for url in [
            "http://127.example.org",
            "http://localhost.example.org",
            "https://token@example.org",
            "file:///tmp/card",
            "https://example.org/?token=x",
        ] {
            assert!(checked_url(url).is_err());
        }
        assert!(crate::http::token("PATH", "AGENT_PEER_").is_err());
    }

    #[tokio::test]
    async fn validates_discovery_and_rpc_responses() {
        use axum::{
            Json, Router,
            response::Redirect,
            routing::{get, post},
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let card = |endpoint: &str| {
            Json(
                json!({"name":"test","version":"1.0","capabilities":{}, "supportedInterfaces":[
                    {"url":endpoint, "protocolBinding":"JSONRPC", "protocolVersion":"1.0"}
                ]}),
            )
        };
        let local = card(&format!("{origin}/rpc"));
        let foreign = card("https://example.org/rpc");
        let app = Router::new()
            .route("/.well-known/agent-card.json", get(|| async { local }))
            .route(
                "/redirect",
                get(|| async { Redirect::temporary("/.well-known/agent-card.json") }),
            )
            .route("/foreign", get(|| async { foreign }))
            .route("/large", get(|| async { " ".repeat(MAX_CARD_SIZE + 1) }))
            .route(
                "/rpc",
                post(|| async {
                    Json(json!({"jsonrpc":"2.0","id":"wrong","result":{
                        "id":"t","contextId":"c","status":{"state":"TASK_STATE_WORKING"}
                    }}))
                }),
            );
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let peer = discover(&origin, None).await.unwrap();
        assert_eq!(peer["endpoint"], format!("{origin}/rpc"));
        for path in ["foreign", "redirect", "large"] {
            assert!(discover(&format!("{origin}/{path}"), None).await.is_err());
        }
        assert!(
            call(
                &format!("{origin}/rpc"),
                None,
                Operation::Get(PeerTaskId::try_from("t".to_owned()).unwrap())
            )
            .await
            .is_err()
        );
        server.abort();
    }

    #[test]
    fn accepts_direct_messages_and_tasks() {
        let message = Message::new(Role::Agent, vec![Part::text("hello"), Part::text("world")]);
        assert_eq!(
            outcome(SendMessageResponse::Message(message)).unwrap(),
            RemoteOutcome::Answer("hello\nworld".into())
        );
        let task = serde_json::from_value(json!({"task":{
            "id":"t", "contextId":"context",
            "status":{"state":"TASK_STATE_INPUT_REQUIRED","message":{
                "role":"ROLE_AGENT","messageId":"m","parts":[{"text":"why?"}]
            }}
        }}))
        .unwrap();
        let expected = RemoteOutcome::Task {
            id: PeerTaskId::try_from("t".to_owned()).unwrap(),
            state: "input-required",
            text: "why?".into(),
        };
        assert_eq!(outcome(task).unwrap(), expected);
        let done = serde_json::from_value(json!({"task":{
            "id":"t","contextId":"context","status":{"state":"TASK_STATE_COMPLETED"},
            "artifacts":[{"artifactId":"reply","parts":[{"text":"ok"}]}]
        }}))
        .unwrap();
        assert!(
            matches!(outcome(done).unwrap(), RemoteOutcome::Task {state:"completed",text,..} if text=="ok")
        );
    }

    #[test]
    fn peer_ids_are_nonblank_bounded_and_opaque() {
        let parse = |id: &str| {
            outcome(
                serde_json::from_value(json!({"task":{
                    "id":id, "contextId":"context", "status":{"state":"TASK_STATE_WORKING"}
                }}))
                .unwrap(),
            )
        };
        for invalid in ["", "  ", "\t\u{3000}", &"é".repeat(129)] {
            assert!(parse(invalid).is_err(), "{invalid:?}");
        }
        let valid = format!(" {} ", "é".repeat(127));
        let RemoteOutcome::Task { id, .. } = parse(&valid).unwrap() else {
            panic!("expected a task")
        };
        assert_eq!(id.into_string(), valid);
    }
}
