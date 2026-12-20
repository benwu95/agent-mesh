use crate::store::Store;
use ::a2a::*;
use a2a_server::{RequestHandler, ServiceParams, jsonrpc::jsonrpc_router};
use anyhow::{Context, Result, ensure};
use async_trait::async_trait;
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, Request, StatusCode},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
};
use futures::stream::BoxStream;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::{
    net::TcpListener,
    time::{Duration, sleep},
};
use tower::ServiceExt;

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
    let network = Network {
        db,
        base: base.trim_end_matches('/').to_string(),
    };
    let app = router(network, &token);
    eprintln!("A2A listening at {addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

fn router(network: Network, token: &str) -> Router {
    let auth = format!("Bearer {token}");
    Router::new()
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
        .with_state(network)
}

impl Network {
    fn local(&self, id: &str) -> Option<Value> {
        self.db
            .query(&json!({"op":"inspect","id":id}))
            .ok()
            .filter(|a| a["provider"] != "remote")
    }
}

fn skill(id: &str, description: &str) -> AgentSkill {
    AgentSkill {
        id: id.into(),
        name: id.into(),
        description: description.into(),
        tags: vec!["text".into()],
        examples: None,
        input_modes: None,
        output_modes: None,
        security_requirements: None,
    }
}

async fn card(
    State(net): State<Network>,
    Path(id): Path<String>,
) -> Result<Json<AgentCard>, StatusCode> {
    let agent = net.local(&id).ok_or(StatusCode::NOT_FOUND)?;
    let mut skills = vec![AgentSkill {
        name: "Text".into(),
        ..skill("chat", "Send a request")
    }];
    for s in agent["skills"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        skills.push(skill(s, s));
    }
    let bearer = SecurityScheme::HttpAuth(HttpAuthSecurityScheme {
        scheme: "Bearer".into(),
        description: None,
        bearer_format: None,
    });
    Ok(Json(AgentCard {
        version: env!("CARGO_PKG_VERSION").into(),
        description: format!("Agent Mesh session {id}"),
        supported_interfaces: vec![AgentInterface {
            url: format!("{}/agents/{id}/a2a", net.base),
            protocol_binding: TRANSPORT_PROTOCOL_JSONRPC.into(),
            protocol_version: VERSION.into(),
            tenant: None,
        }],
        name: id,
        capabilities: AgentCapabilities {
            streaming: Some(false),
            push_notifications: Some(false),
            ..Default::default()
        },
        security_schemes: Some([("bearer".into(), bearer)].into()),
        security_requirements: Some(vec![[("bearer".into(), Vec::new())].into()]),
        default_input_modes: vec!["text/plain".into()],
        default_output_modes: vec!["text/plain".into()],
        skills,
        provider: None,
        documentation_url: None,
        icon_url: None,
        signatures: None,
    }))
}

struct Session {
    network: Network,
    to: String,
}

// The SDK binds POST / to one handler. Select the session from the authenticated route,
// keeping the outer body limit and never trusting a caller-supplied tenant for routing.
async fn rpc(
    State(network): State<Network>,
    Path(to): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let mut request = Request::new(axum::body::Body::from(body));
    *request.method_mut() = axum::http::Method::POST;
    *request.headers_mut() = headers;
    jsonrpc_router(Arc::new(Session { network, to }))
        .oneshot(request)
        .await
        .unwrap()
}

type Rpc<T> = Result<T, A2AError>;
type Events = BoxStream<'static, Rpc<StreamResponse>>;

fn inbound_state(state: &str) -> Rpc<TaskState> {
    match state {
        "submitted" => Ok(TaskState::Submitted),
        "working" => Ok(TaskState::Working),
        "completed" => Ok(TaskState::Completed),
        "failed" => Ok(TaskState::Failed),
        "canceled" => Ok(TaskState::Canceled),
        _ => Err(A2AError::internal("Unknown incoming task state")),
    }
}

fn task(row: Value) -> Rpc<Task> {
    let field = |key: &str| {
        row[key]
            .as_str()
            .ok_or_else(|| A2AError::internal("Invalid stored task"))
    };
    let state = inbound_state(field("state")?)?;
    let id = field("id")?.to_owned();
    let artifacts = if state == TaskState::Completed {
        Some(vec![Artifact {
            artifact_id: id.clone(),
            parts: vec![Part::text(field("result")?)],
            name: None,
            description: None,
            metadata: None,
            extensions: None,
        }])
    } else {
        None
    };
    Ok(Task {
        id,
        context_id: field("context")?.into(),
        status: TaskStatus {
            state,
            message: None,
            timestamp: None,
        },
        artifacts,
        history: None,
        metadata: None,
    })
}

impl Session {
    fn lookup(&self, id: &str) -> Rpc<Task> {
        task(
            self.network
                .db
                .incoming(&self.to, id, false)
                .map_err(|_| A2AError::task_not_found(id))?,
        )
    }
}

#[async_trait]
impl RequestHandler for Session {
    async fn send_message(
        &self,
        _: &ServiceParams,
        req: SendMessageRequest,
    ) -> Rpc<SendMessageResponse> {
        self.network
            .local(&self.to)
            .ok_or_else(|| A2AError::invalid_params("Unknown agent"))?;
        let msg = req.message;
        if msg.role != Role::User || msg.task_id.is_some() {
            return Err(A2AError::unsupported_operation(
                "Only new user requests are supported",
            ));
        }
        if req
            .configuration
            .as_ref()
            .is_some_and(|c| c.task_push_notification_config.is_some())
        {
            return Err(A2AError::push_notification_not_supported());
        }
        let text = msg
            .parts
            .iter()
            .map(Part::as_text)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(A2AError::content_type_not_supported)?
            .join("\n");
        let row = self
            .network
            .db
            .receive(&self.to, &msg.message_id, msg.context_id, &text)
            .map_err(|_| A2AError::invalid_params("Invalid message or context"))?;
        let mut result = task(row)?;
        if req.configuration.and_then(|c| c.return_immediately) != Some(true) {
            while matches!(
                result.status.state,
                TaskState::Submitted | TaskState::Working
            ) {
                sleep(Duration::from_millis(250)).await;
                result = self.lookup(&result.id)?;
            }
        }
        Ok(SendMessageResponse::Task(result))
    }

    async fn get_task(&self, _: &ServiceParams, req: GetTaskRequest) -> Rpc<Task> {
        self.lookup(&req.id)
    }

    async fn cancel_task(&self, _: &ServiceParams, req: CancelTaskRequest) -> Rpc<Task> {
        self.lookup(&req.id)?;
        task(
            self.network
                .db
                .incoming(&self.to, &req.id, true)
                .map_err(|_| A2AError::task_not_cancelable(&req.id))?,
        )
    }

    async fn list_tasks(&self, _: &ServiceParams, _: ListTasksRequest) -> Rpc<ListTasksResponse> {
        Err(A2AError::unsupported_operation(
            "Task listing is local only",
        ))
    }

    async fn send_streaming_message(
        &self,
        _: &ServiceParams,
        _: SendMessageRequest,
    ) -> Rpc<Events> {
        Err(A2AError::unsupported_operation("Streaming unavailable"))
    }

    async fn subscribe_to_task(&self, _: &ServiceParams, _: SubscribeToTaskRequest) -> Rpc<Events> {
        Err(A2AError::unsupported_operation("Streaming unavailable"))
    }

    async fn create_push_config(
        &self,
        _: &ServiceParams,
        _: TaskPushNotificationConfig,
    ) -> Rpc<TaskPushNotificationConfig> {
        Err(A2AError::push_notification_not_supported())
    }

    async fn get_push_config(
        &self,
        _: &ServiceParams,
        _: GetTaskPushNotificationConfigRequest,
    ) -> Rpc<TaskPushNotificationConfig> {
        Err(A2AError::push_notification_not_supported())
    }

    async fn list_push_configs(
        &self,
        _: &ServiceParams,
        _: ListTaskPushNotificationConfigsRequest,
    ) -> Rpc<ListTaskPushNotificationConfigsResponse> {
        Err(A2AError::push_notification_not_supported())
    }

    async fn delete_push_config(
        &self,
        _: &ServiceParams,
        _: DeleteTaskPushNotificationConfigRequest,
    ) -> Rpc<()> {
        Err(A2AError::push_notification_not_supported())
    }

    async fn get_extended_agent_card(
        &self,
        _: &ServiceParams,
        _: GetExtendedAgentCardRequest,
    ) -> Rpc<AgentCard> {
        Err(A2AError::extended_card_not_configured())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};

    async fn request(app: &Router, to: &str, method: &str, params: Value) -> Value {
        let body = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
        let req = Request::post(format!("/agents/{to}/a2a"))
            .header("authorization", "Bearer test-token")
            .header("content-type", "application/json")
            .header("A2A-Version", "1.0")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = app.clone().oneshot(req).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 131072).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn managed_exit_reports_failure_only_for_unfinished_inbound_tasks() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path()).unwrap();
        db.query(
            &json!({"op":"join","id":"worker","session":"a","provider":"agy",
            "workspace":dir.path(),"wake":"none","runtime":"acp"}),
        )
        .unwrap();
        let app = router(
            Network {
                db: db.clone(),
                base: String::new(),
            },
            "test-token",
        );
        let done = db.receive("worker", "first", None, "one").unwrap();
        db.query(&json!({"op":"reply","agent":"worker","id":done["id"],"text":"finished"}))
            .unwrap();
        let send = request(
            &app,
            "worker",
            "SendMessage",
            json!({
                "message":{"messageId":"second","contextId":"original","role":"ROLE_USER",
                    "parts":[{"text":"two"}]}
            }),
        );
        let exit = async {
            loop {
                let next = db
                    .query(&json!({"op":"runtime-next","agent":"worker"}))
                    .unwrap();
                if !next.is_null() {
                    db.query(&json!({"op":"leave","agent":"worker"})).unwrap();
                    break next;
                }
                tokio::task::yield_now().await;
            }
        };
        let (blocking, open) =
            tokio::time::timeout(Duration::from_secs(5), async { tokio::join!(send, exit) })
                .await
                .unwrap();

        let lookup = |to, id: &Value| request(&app, to, "GetTask", json!({"id":id}));
        let completed = lookup("worker", &done["id"]).await;
        let task = &completed["result"];
        assert_eq!(task["id"], done["id"]);
        assert_eq!(task["contextId"], done["context"]);
        assert_eq!(task["status"]["state"], "TASK_STATE_COMPLETED");
        assert_eq!(task["artifacts"][0]["artifactId"], done["id"]);
        assert_eq!(task["artifacts"][0]["parts"][0]["text"], "finished");

        let denied = lookup("other", &open["id"]).await;
        assert_eq!(denied["error"]["code"], -32001);
        let failed = lookup("worker", &open["id"]).await;
        assert_eq!(
            failed,
            json!({"jsonrpc":"2.0","id":1,"result":{
                "id":open["id"],"contextId":"original","status":{"state":"TASK_STATE_FAILED"}
            }})
        );
        assert_eq!(blocking["result"]["task"], failed["result"]);
        let canceled = request(&app, "worker", "CancelTask", json!({"id":open["id"]})).await;
        assert_eq!(canceled["error"]["code"], -32002);
    }
}
