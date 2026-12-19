use std::{env, net::Ipv4Addr, time::Duration};

use anyhow::{Context, Result, bail, ensure};
use reqwest::{Client, Url, redirect};
use serde_json::{Value, json};
use uuid::Uuid;

const MAX_RESPONSE: usize = 1024 * 1024;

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

async fn request(url: Url, token_env: Option<&str>, body: Option<Value>) -> Result<Value> {
    let client = Client::builder()
        .redirect(redirect::Policy::none())
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()?;
    let mut req = match body {
        Some(body) => client.post(url).json(&body),
        None => client.get(url),
    }
    .header("A2A-Version", "1.0");
    if let Some(name) = token_env {
        req = req.bearer_auth(token(name)?);
    }
    let mut response = req.send().await.map_err(reqwest::Error::without_url)?;
    ensure!(
        response.status().is_success(),
        "A2A HTTP {}",
        response.status()
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= MAX_RESPONSE,
            "A2A response exceeds 1 MiB"
        );
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).context("invalid JSON from A2A peer")
}

pub async fn discover(url: &str, token_env: Option<&str>) -> Result<Value> {
    let mut url = checked_url(url)?;
    if url.path() == "/" {
        url.set_path("/.well-known/agent-card.json");
    }
    let card = request(url.clone(), token_env, None).await?;
    let endpoint = card["supportedInterfaces"]
        .as_array()
        .context("missing A2A supportedInterfaces")?
        .iter()
        .filter(|i| {
            i["protocolBinding"] == "JSONRPC"
                && i["protocolVersion"] == "1.0"
                && i["tenant"].as_str().is_none_or(str::is_empty)
        })
        .filter_map(|i| checked_url(i["url"].as_str()?).ok())
        .find(|u| u.origin() == url.origin())
        .context("no same-origin A2A JSONRPC 1.0 interface")?;
    Ok(json!({"endpoint": endpoint.as_str(), "card": card}))
}

pub async fn call(
    endpoint: &str,
    token_env: Option<&str>,
    method: &str,
    params: Value,
) -> Result<Value> {
    let id = Uuid::new_v4().to_string();
    let body = json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params});
    let mut reply = request(checked_url(endpoint)?, token_env, Some(body)).await?;
    ensure!(
        reply["jsonrpc"] == "2.0" && reply["id"] == id,
        "invalid A2A JSON-RPC envelope"
    );
    if let Some(error) = reply.get("error") {
        let code = error["code"]
            .as_i64()
            .context("invalid A2A JSON-RPC error")?;
        bail!("A2A {method} failed with JSON-RPC code {code}");
    }
    ensure!(reply["result"].is_object(), "missing A2A JSON-RPC result");
    Ok(reply["result"].take())
}

fn text(value: &Value) -> String {
    value["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn outcome(method: &str, result: &Value) -> Result<(Option<String>, String, String)> {
    let task = match method {
        "SendMessage" => {
            if let Some(message) = result.get("message") {
                ensure!(result.get("task").is_none(), "ambiguous A2A response");
                let answer = text(message);
                ensure!(!answer.is_empty(), "no text in A2A response");
                return Ok((None, "completed".into(), answer));
            }
            &result["task"]
        }
        "GetTask" | "CancelTask" => result,
        _ => bail!("unsupported A2A result type"),
    };
    let id = task["id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("missing A2A task id")?;
    let state = match task["status"]["state"].as_str() {
        Some("TASK_STATE_SUBMITTED") => "submitted",
        Some("TASK_STATE_WORKING") => "working",
        Some("TASK_STATE_COMPLETED") => "completed",
        Some("TASK_STATE_CANCELED") => "canceled",
        Some("TASK_STATE_FAILED") => "failed",
        Some("TASK_STATE_REJECTED") => "rejected",
        Some("TASK_STATE_INPUT_REQUIRED") => "input-required",
        Some("TASK_STATE_AUTH_REQUIRED") => "auth-required",
        _ => bail!("invalid A2A task state"),
    };
    let mut answer = task["artifacts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(text)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if answer.is_empty() {
        answer = text(&task["status"]["message"]);
    }
    Ok((Some(id.to_owned()), state.into(), answer))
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
            Json(json!({"supportedInterfaces":[
                {"url":endpoint, "protocolBinding":"JSONRPC", "protocolVersion":"1.0"}
            ]}))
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
            .route("/large", get(|| async { " ".repeat(MAX_RESPONSE + 1) }))
            .route(
                "/rpc",
                post(|| async { Json(json!({"jsonrpc":"2.0","id":"wrong","result":{}})) }),
            );
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let peer = discover(&origin, None).await.unwrap();
        assert_eq!(peer["endpoint"], format!("{origin}/rpc"));
        for path in ["foreign", "redirect", "large"] {
            assert!(discover(&format!("{origin}/{path}"), None).await.is_err());
        }
        let error = call(&format!("{origin}/rpc"), None, "GetTask", json!({"id":"t"}))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("envelope"));
        server.abort();
    }

    #[test]
    fn accepts_direct_messages_and_tasks() {
        let message = json!({"message": {"parts":[{"text":"hello"},{"text":"world"}]}});
        assert_eq!(
            outcome("SendMessage", &message).unwrap(),
            (None, "completed".into(), "hello\nworld".into())
        );
        let task = json!({"id":"t", "status":{"state":"TASK_STATE_INPUT_REQUIRED","message":{"parts":[{"text":"why?"}]}}});
        let expected = (Some("t".into()), "input-required".into(), "why?".into());
        assert_eq!(
            outcome("SendMessage", &json!({"task":task})).unwrap(),
            expected
        );
        assert_eq!(outcome("GetTask", &task).unwrap(), expected);
        let done = json!({"id":"t","status":{"state":"TASK_STATE_COMPLETED"},"artifacts":[{"parts":[{"text":"ok"}]}]});
        assert_eq!(outcome("GetTask", &done).unwrap().2, "ok");
        assert!(outcome("SendMessage", &done).is_err());
        assert!(outcome("GetTask", &json!({"id":"t","status":{"state":"made-up"}})).is_err());
    }
}
