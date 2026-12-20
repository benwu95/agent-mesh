use std::{env, net::Ipv4Addr, time::Duration};

use ::a2a::{
    AgentCard, CancelTaskRequest, GetTaskRequest, Message, Part, Role, SendMessageConfiguration,
    SendMessageRequest, SendMessageResponse, TRANSPORT_PROTOCOL_JSONRPC, TaskState, VERSION,
};
use a2a_client::{A2AClient, jsonrpc::JsonRpcTransport};
use anyhow::{Context, Result, anyhow, bail, ensure};
use reqwest::{
    Client, Url,
    header::{AUTHORIZATION, HeaderMap, HeaderValue},
    redirect,
};
use serde_json::{Value, json};

const MAX_CARD_SIZE: usize = 1024 * 1024;

fn checked_url(raw: &str) -> Result<Url> {
    let url = Url::parse(raw).context("invalid A2A URL")?;
    let host = url.host_str().context("A2A URL needs a host")?;
    let local = matches!(host, "localhost" | "[::1]")
        || host.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback());
    ensure!(
        url.scheme() == "https" || (url.scheme() == "http" && local),
        "A2A requires HTTPS outside loopback"
    );
    ensure!(
        url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none()
            && url.query().is_none(),
        "A2A URLs cannot include credentials, queries, or fragments"
    );
    Ok(url)
}

fn token(name: &str) -> Result<String> {
    ensure!(
        name.starts_with("AGENT_PEER_")
            && name.ends_with("_TOKEN")
            && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
        "A2A token variable name must match AGENT_PEER_*_TOKEN"
    );
    let value = env::var(name).with_context(|| format!("missing {name} in daemon environment"))?;
    ensure!(
        !value.is_empty() && value.bytes().all(|c| c.is_ascii_graphic()),
        "invalid bearer token in {name}"
    );
    Ok(value)
}

fn http_client(token_env: Option<&str>) -> Result<Client> {
    let mut headers = HeaderMap::new();
    if let Some(name) = token_env {
        let mut bearer = HeaderValue::from_str(&format!("Bearer {}", token(name)?))?;
        bearer.set_sensitive(true);
        headers.insert(AUTHORIZATION, bearer);
    }
    Ok(Client::builder()
        .default_headers(headers)
        .redirect(redirect::Policy::none())
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()?)
}

pub async fn discover(url: &str, token_env: Option<&str>) -> Result<Value> {
    let mut url = checked_url(url)?;
    if url.path() == "/" {
        url.set_path("/.well-known/agent-card.json");
    }
    let mut response = http_client(token_env)?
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
    Get(&'a str),
    Cancel(&'a str),
}

pub async fn call(
    endpoint: &str,
    token_env: Option<&str>,
    operation: Operation<'_>,
) -> Result<(Option<String>, String, String)> {
    let url = checked_url(endpoint)?;
    let client = A2AClient::new(JsonRpcTransport::new(http_client(token_env)?, url.into()));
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
                id: id.to_owned(),
                history_length: Some(0),
                tenant: None,
            })
            .await
            .map(SendMessageResponse::Task),
        Operation::Cancel(id) => client
            .cancel_task(&CancelTaskRequest {
                id: id.to_owned(),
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

fn outcome(response: SendMessageResponse) -> Result<(Option<String>, String, String)> {
    let task = match response {
        SendMessageResponse::Message(m) => {
            let answer = text(&m.parts);
            ensure!(!answer.trim().is_empty(), "no text in A2A response");
            return Ok((None, "completed".into(), answer));
        }
        SendMessageResponse::Task(task) => task,
    };
    ensure!(
        !task.id.is_empty() && task.id.len() <= 256,
        "invalid A2A task id"
    );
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
    Ok((Some(task.id), state.into(), answer))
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
        assert!(token("PATH").is_err());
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
            call(&format!("{origin}/rpc"), None, Operation::Get("t"))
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
            (None, "completed".into(), "hello\nworld".into())
        );
        let task = serde_json::from_value(json!({"task":{
            "id":"t", "contextId":"context",
            "status":{"state":"TASK_STATE_INPUT_REQUIRED","message":{
                "role":"ROLE_AGENT","messageId":"m","parts":[{"text":"why?"}]
            }}
        }}))
        .unwrap();
        let expected = (Some("t".into()), "input-required".into(), "why?".into());
        assert_eq!(outcome(task).unwrap(), expected);
        let done = serde_json::from_value(json!({"task":{
            "id":"t","contextId":"context","status":{"state":"TASK_STATE_COMPLETED"},
            "artifacts":[{"artifactId":"reply","parts":[{"text":"ok"}]}]
        }}))
        .unwrap();
        assert_eq!(outcome(done).unwrap().2, "ok");
    }
}
