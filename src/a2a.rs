use crate::store::{Store, field};
use anyhow::{Context, Result, ensure};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    middleware::{self, Next},
    routing::{get, post},
};
use serde_json::{Value, json};
use tokio::{
    net::TcpListener,
    time::{Duration, sleep},
};

#[derive(Clone)]
struct Network {
    db: Store,
    base: String,
}

pub async fn serve(listener: TcpListener, db: Store, public: Option<String>) -> Result<()> {
    let addr = listener.local_addr()?;
    ensure!(
        addr.ip().is_loopback(),
        "bind to loopback and use an HTTPS reverse proxy for remote access"
    );
    let base = public.unwrap_or_else(|| format!("http://{addr}"));
    let url = reqwest::Url::parse(&base)?;
    ensure!(
        (url.scheme() == "https" || base == format!("http://{addr}"))
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none()
            && url.username().is_empty()
            && url.password().is_none(),
        "public URL must be an HTTPS origin"
    );
    let token = std::env::var("AGENT_TOKEN").context("set AGENT_TOKEN before enabling A2A")?;
    ensure!(
        !token.is_empty() && token.bytes().all(|b| b.is_ascii_graphic()),
        "invalid AGENT_TOKEN"
    );
    let auth = format!("Bearer {token}");
    let network = Network {
        db,
        base: base.trim_end_matches('/').to_string(),
    };
    let app = Router::new()
        .route("/agents/{id}/.well-known/agent-card.json", get(card))
        .route("/agents/{id}/a2a", post(rpc))
        .layer(DefaultBodyLimit::max(131072))
        .layer(middleware::from_fn(
            move |req: axum::extract::Request, next: Next| {
                let allowed = req
                    .headers()
                    .get("authorization")
                    .is_some_and(|v| v.as_bytes() == auth.as_bytes());
                async move {
                    if !allowed {
                        return Err(StatusCode::UNAUTHORIZED);
                    }
                    Ok(next.run(req).await)
                }
            },
        ))
        .with_state(network);
    eprintln!("A2A listening at {addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

fn local(net: &Network, id: &str) -> Result<Value, StatusCode> {
    match net.db.query(&json!({"op":"inspect","id":id})) {
        Ok(a) if a["provider"] != "remote" => Ok(a),
        _ => Err(StatusCode::NOT_FOUND),
    }
}

async fn card(
    State(net): State<Network>,
    Path(id): Path<String>,
) -> Result<Json<Value>, StatusCode> {
    let a = local(&net, &id)?;
    let mut skills =
        vec![json!({"id":"chat","name":"Text","description":"Send a request","tags":["text"]})];
    for s in a["skills"].as_array().into_iter().flatten() {
        skills.push(json!({"id":s,"name":s,"description":s,"tags":["text"]}));
    }
    Ok(Json(json!({
        "name":id,"version":env!("CARGO_PKG_VERSION"),"description":format!("Agent Mesh session {id}"),
        "supportedInterfaces":[{"url":format!("{}/agents/{id}/a2a",net.base),"protocolBinding":"JSONRPC","protocolVersion":"1.0"}],
        "capabilities":{"streaming":false,"pushNotifications":false},
        "securitySchemes":{"bearer":{"httpAuthSecurityScheme":{"scheme":"Bearer"}}},
        "securityRequirements":[{"schemes":{"bearer":{"list":[]}}}],
        "defaultInputModes":["text/plain"],"defaultOutputModes":["text/plain"],"skills":skills
    })))
}

fn wire(t: &Value) -> Value {
    let state = t["state"].as_str().unwrap_or("failed").to_uppercase();
    let mut task = json!({"id":t["id"],"contextId":t["context"],"status":{"state":format!("TASK_STATE_{state}")}});
    if state == "COMPLETED" {
        task["artifacts"] = json!([{"artifactId":t["id"],"parts":[{"text":t["result"]}]}]);
    }
    task
}

type Fault = (i32, &'static str);
const INVALID: Fault = (-32602, "Invalid params");
const MISSING: Fault = (-32001, "Task not found");

async fn execute(db: &Store, to: &str, body: &Value) -> Result<Value, Fault> {
    let p = &body["params"];
    let method = body["method"].as_str().ok_or(INVALID)?;
    match method {
        "SendMessage" => {
            let msg = &p["message"];
            if msg["role"] != "ROLE_USER" || msg.get("taskId").is_some() {
                return Err((-32004, "Only new user requests are supported"));
            }
            let parts = msg["parts"].as_array().ok_or(INVALID)?;
            let text = parts
                .iter()
                .map(|part| part["text"].as_str().ok_or((-32005, "Text parts required")))
                .collect::<Result<Vec<_>, _>>()?
                .join("\n");
            let mut task = db.receive(to, msg, &text).map_err(|_| INVALID)?;
            if p["configuration"]["returnImmediately"] != true {
                while matches!(task["state"].as_str(), Some("submitted" | "working")) {
                    sleep(Duration::from_millis(250)).await;
                    task = db
                        .incoming(to, task["id"].as_str().ok_or(INVALID)?, false)
                        .map_err(|_| MISSING)?;
                }
            }
            Ok(json!({"task":wire(&task)}))
        }
        "GetTask" | "CancelTask" => {
            let id = field(p, "id").map_err(|_| INVALID)?;
            let mut task = db.incoming(to, id, false).map_err(|_| MISSING)?;
            if method == "CancelTask" {
                task = db
                    .incoming(to, id, true)
                    .map_err(|_| (-32002, "Task not cancelable"))?;
            }
            Ok(wire(&task))
        }
        _ => Err((-32601, "Method not found")),
    }
}

async fn rpc(
    State(net): State<Network>,
    Path(to): Path<String>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Result<Json<Value>, StatusCode> {
    let parsed = serde_json::from_slice::<Value>(&body);
    let body = parsed.as_ref().unwrap_or(&Value::Null);
    let res = if parsed.is_err() {
        Err((-32700, "Parse error"))
    } else if body["jsonrpc"] != "2.0" || !(body["id"].is_string() || body["id"].is_number()) {
        Err((-32600, "Invalid request"))
    } else if headers.get("a2a-version").is_none_or(|v| v != "1.0") {
        Err((-32009, "A2A-Version: 1.0 required"))
    } else {
        if body["method"] == "SendMessage" {
            local(&net, &to)?;
        }
        execute(&net.db, &to, body).await
    };
    let mut reply = json!({"jsonrpc":"2.0","id":body["id"]});
    match res {
        Ok(result) => reply["result"] = result,
        Err((code, message)) => reply["error"] = json!({"code":code,"message":message}),
    }
    Ok(Json(reply))
}
