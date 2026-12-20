# 透過 A2A 連接兩個 daemon
[English](./a2a.md) • [文件](../README.zh-TW.md)

收件人屬於另一個 daemon，或提供 A2A 端點時，請依照這份指南操作。同一個 daemon 管理的兩個 repo 可以直接[依 worktree 選擇收件人](./sessions.zh-TW.md)。遠端 peer 需要明確加入，系統不會自動探索所有遠端 session。

> **信任範圍。** HTTP 預設關閉。每個 daemon 的 bearer token 都能存取該 daemon 對外提供的所有本機 agent。只將 token 提供給信任的 peer。練習時請使用獨立的資料目錄，避免把 token 寫入 shell 歷史或記錄檔。

## 1. 啟動兩個獨立的 daemon

在 macOS 或 Linux 開啟新的 shell，確認 PATH 中有 `agent-mesh` 和 `openssl`，並確認兩個連接埠都可使用。所有步驟請在同一個 shell 執行。每個 daemon 都會收到自己的入站 token，並透過另一個環境變數取得對方的 token。

```sh
unset AGENT_ID
left=$(mktemp -d /tmp/mesh-left.XXXXXXXX)
right=$(mktemp -d /tmp/mesh-right.XXXXXXXX)
a=$(openssl rand -hex 32)
b=$(openssl rand -hex 32)
AGENT_TOKEN="$a" AGENT_PEER_RIGHT_TOKEN="$b" agent-mesh --home "$left" daemon --listen 127.0.0.1:8101 &
left_pid=$!
AGENT_TOKEN="$b" AGENT_PEER_LEFT_TOKEN="$a" agent-mesh --home "$right" daemon --listen 127.0.0.1:8102 &
right_pid=$!
unset a b
```

等到兩邊都顯示 `A2A listening at`。若其中一邊啟動失敗，先停止另一邊再重試。以下指令加上 `--no-start`，避免在缺少 listener 時另行啟動按需服務。

## 2. 註冊 session 並讀取 Agent Card

```sh
agent-mesh --no-start --home "$left" register alice
agent-mesh --no-start --home "$right" register bob
agent-mesh --no-start --home "$left" peer add bob http://127.0.0.1:8102/agents/bob/.well-known/agent-card.json --token-env AGENT_PEER_RIGHT_TOKEN
agent-mesh --no-start --home "$right" peer add alice http://127.0.0.1:8101/agents/alice/.well-known/agent-card.json --token-env AGENT_PEER_LEFT_TOKEN
```

`peer add` 後的別名由本機決定，URL 裡的 agent ID 則屬於對方。第二次註冊讓 Bob 也能主動向 Alice 發起請求。若只是回覆 Alice 的委派，沿用既有任務即可，不需要反向別名。token 變數必須存在於 **daemon** 的執行環境中。

## 3. 委派並回覆

```sh
agent-mesh --no-start --home "$left" --as alice delegate bob 'Check the API page size limit'
agent-mesh --no-start --home "$right" --as bob inbox
```

保留 Alice 收到的任務 ID，代入下方的 `OUTBOUND_ID`。Bob 會看到來自 `@a2a` 的訊息，請把 **Bob 收件匣**中的 ID 代入 `INBOUND_ID`。兩個 ID 分屬不同的資料庫。這個範例使用手動註冊的 session，請自行輸入回覆。

```sh
agent-mesh --no-start --home "$right" --as bob reply INBOUND_ID 'The limit is 100 items.'
agent-mesh --no-start --home "$left" --as alice status OUTBOUND_ID
agent-mesh --no-start --home "$left" --as alice inbox
```

如果狀態仍為 `submitted` 或 `working`，等下一次輪詢後再查。完成時應看到 `completed` 和回覆文字。要解除連線，請等進行中的工作結束再執行 `peer remove ALIAS`。測試完畢後停止兩個行程。暫存目錄會保留 SQLite 檔案，直到你手動移除。

```sh
kill "$left_pid" "$right_pid"
wait "$left_pid" "$right_pid" || true
```

## 連接外部 peer

Agent Mesh 使用 [A2A 官方 Rust SDK](https://github.com/a2aproject/a2a-rs) 以 A2A 1.0 JSON-RPC 通訊。文字介面支援 `SendMessage`、`GetTask` 和 `CancelTask`。

| 項目 | 行為 |
| --- | --- |
| 入站 | 僅繫結 loopback。跨機器存取需要 HTTPS 反向代理，轉送 `Authorization` 和 `A2A-Version`，並以 `--public-url` 公告 HTTPS origin。|
| 探索 | 每個 Mesh session 都要提供完整的 Agent Card URL。JSON-RPC 端點必須與卡片同源。只有 loopback 可用 HTTP。拒絕重新導向、內嵌帳密、查詢字串與片段。|
| RPC | 使用 bearer 授權和 `A2A-Version: 1.0`，以 POST 呼叫 `/agents/ID/a2a`。設定 `configuration.returnImmediately=true` 取得非同步任務。對同一收件人重試時沿用相同的 `messageId`。|
| 資料限制 | 只支援文字。無串流、推播或檔案傳輸，要求輸入或授權的任務也不會自動接續。Agent Card 上限 1 MiB，HTTP 逾時 10 秒，收件匣文字上限 65,536 位元組。SDK 的 RPC 回應不適用卡片大小上限。|

## 處理中斷的任務

遠端 `send` 和 `delegate` 都會建立本機任務。對方直接回傳文字時可以立即完成。遠端任務 ID 不可空白，長度上限為 256 位元組。daemon 會保留完整 ID 用於輪詢和取消。重啟後會繼續追蹤已確認的任務，缺少 ID 或 ID 不合法的未完成任務則會標記為失敗，不會自動重送。

連續 10 次輪詢失敗後，本機會停止追蹤，遠端結果仍未知。重送前請先向對方確認。若 Managed Agent 結束時仍有入站工作未完成，已授權的 `GetTask` 會回傳 `TASK_STATE_FAILED`，保留原本的任務和 context ID，不會附上成功結果。
