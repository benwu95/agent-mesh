# Agent Mesh

用一個 Rust binary 讓不同 terminal 裡的 Coding Agent 傳送訊息、委派工作、收取結果。每個 session 都能自行選擇對象。共用 Skill 教 agent 操作 CLI，整條路徑不依賴 MCP。

```text
Claude Code    Codex    agy    Copilot    其他能執行 shell 的 agent
      └──────────┴───────┴────────┴───────────┘
                    agent CLI
                        │ Unix socket
                 agent daemon ───── SQLite
                    │       └────── Wake adapter
                    │ A2A 1.0 JSON-RPC
              遠端 daemon 或外部 A2A agent
```

## 先跑本機範例

在 macOS 或 Linux 上使用 Rust stable，需有 C compiler 建置 bundled SQLite。

```sh
cargo build --release --locked
./examples/demo.sh
```

範例建立暫時的 daemon、writer、reviewer，印出收件匣、任務結果與 TUI 快照，結束後清掉暫存狀態。預期看到 `completed` 和 `Review complete`。範例由 shell 扮演兩個 session，不用模型帳號。

## 連接兩個 terminal

在每個 terminal 將 binary 放到 PATH。以下從 repo 根目錄開始，僅影響目前 shell。也可使用 `cargo install --path . --locked` 安裝到 Cargo 的 bin 目錄。

```sh
export PATH="$PWD/target/release:$PATH"
```

在 terminal A 執行 `agent daemon`。它會在前景執行，Ctrl-C 停止。預設只開啟本機 Unix socket。在 terminal B 和 C 分別進入各自的工作目錄，指定不同的 ID。

```sh
# B
export AGENT_ID=writer
agent register "$AGENT_ID" --provider claude --skill implementation
agent list
claude
```

```sh
# C
export AGENT_ID=reviewer
agent register "$AGENT_ID" --provider codex --skill review
codex
```

請 writer 執行 `agent delegate reviewer 'Review the diff in src/main.rs'`。在 reviewer 的 session 讀取 `agent --json inbox`，以收到的完整 ID 執行 `agent reply ID 'Review completed'`。writer 用 `agent inbox` 或 `agent status ID` 收結果。可在另一個 terminal 執行 `agent watch`，用 `--once` 印單次快照。

預設由 session 主動讀取 inbox。要讓收到訊息時自動啟動工作，請在註冊時選擇下方的 wake adapter。註冊會持久化，`agent list` 表示可投遞的身分，不保證對應的 CLI 正在執行。用 `agent unregister` 取消註冊。再次註冊相同 ID 會繼承原本的歷史，獨立 session 請用新 ID。

### Shared Skill

`agent skill` 印出內建的 [SKILL.md](skills/agent-communication/SKILL.md)，也可以讓 agent 直接讀這個檔案。若環境已共用 `~/.ai-assistant/skills`，可選擇建立連結。請在 repo 根目錄執行，既有同名路徑會保留。

```sh
skills="$HOME/.ai-assistant/skills"
if test -d "$skills" && ! test -e "$skills/agent-communication"; then
    ln -s "$PWD/skills/agent-communication" "$skills/agent-communication"
fi
```

### 自動喚醒

`--provider` 只是標籤。下列 `--wake` 需在 `agent register ID` 時明確加上。已註冊者可先用 `agent --as ID unregister`，再從對應工作目錄註冊。接收中的任務須先完成或由發送端取消。

| 參數 | 收到訊息時的動作 |
|---|---|
| `--wake none` | 預設，手動讀取 inbox。 |
| `--wake codex --target THREAD` | 用 `codex queue --thread` 通知既有 thread。可從該 session 註冊並使用其 `"$CODEX_THREAD_ID"`。 |
| `--wake tmux --target %2` | 在指定 pane 的前景程式為 claude、codex、agy 或 copilot 時送出固定提示。用 `tmux list-panes` 查 ID。 |
| `--wake claude`、`--wake agy`、`--wake copilot` | 在註冊的工作目錄用各家 CLI 的 `-p` 啟動新 turn。新行程不繼承舊對話。 |

既有 session 需要先設定對應的 AGENT_ID、AGENT_HOME 和 PATH。tmux 會送出 Enter，請只指定專用 pane，避免尚未送出的輸入或核准畫面。無法確認前景程式時會停止投遞。自動喚醒可能產生費用，請僅在信任的 workspace 使用。daemon 的 PATH 需要含 provider 和 agent。子行程會移除繼承的 `*_TOKEN`、`AGENT_*`，再設定自己的 AGENT_HOME 和 AGENT_ID。需有其他可用的登入方式與 CLI 操作權限，daemon 不會自動核准工具。

喚醒只送固定提示，請 agent 自行讀 inbox。每個身分一次只執行一個喚醒行程，並合併期間的待通知訊息。通知失敗不自動重試。用 `agent inspect ID` 查看 wake_error，並以 `agent inbox --all` 回查。CLI 成功退出也不代表模型已處理訊息。

## CLI 與任務語意

全域參數 `--as ID`、`--home DIR` 覆寫 AGENT_ID、AGENT_HOME。`--json` 在成功時輸出 JSON，錯誤寫入 stderr 並回傳非零狀態碼。

| 指令 | 行為 |
|---|---|
| `list`、`whoami`、`inspect ID` | 列出註冊資訊、工作目錄及 skills，或遠端 Agent Card。 |
| `send TO TEXT`、`broadcast TEXT` | 直接傳送或廣播給其他本機 session。跨網路請明確指定 peer。 |
| `inbox [--peek] [--all]`、`history` | 預設取出未讀並標為已讀，--peek 保留未讀，--all 包含已讀。history 顯示最近 100 則收發。 |
| `delegate TO TEXT`、`reply ID TEXT` | 本機委派的 message ID 就是 task ID。接收端用自己的 inbox ID 回覆。 |
| `tasks`、`status ID`、`cancel ID` | 查最近 100 件任務、單筆狀態，或由發送端取消。取消阻止遲到的結果覆寫狀態，無法撤銷已執行的外部操作。 |
| `watch [--once]` | 檢視本機所有 session 的活動，預設每秒更新一次。 |

委派後狀態從 submitted 變成 working（讀取 inbox），回覆後為 completed。發送端與接收端可以在任務完成前另用 send 提問。單則文字上限 65,536 bytes，序列化後的 request 上限 128 KiB。

## A2A 1.0

使用 [A2A 官方 Rust SDK](https://github.com/a2aproject/a2a-rs)。`a2a-lf` 定義 Agent Card、訊息和任務型別。`a2a-client-lf` 負責送出 JSON-RPC 請求，`a2a-server-lf` 的 router 解析請求並呼叫每個 session 的 `RequestHandler`。任務與去重記錄沿用 daemon 的 SQLite。升級時停止舊 daemon，換用新 binary，以原有的 AGENT_HOME 和環境變數重新啟動即可。既有 peer 設定和資料庫格式不變。

Agent Card 下載上限為 1 MiB，HTTP 請求逾時為 10 秒。SDK 會在解析前完整讀取遠端 JSON-RPC 回應，舊版在讀取時套用的 1 MiB 上限僅保留於 Agent Card。寫入 inbox 的文字上限仍是 64 KiB。只加入可信任的 peer。

每個 daemon 預設停用 HTTP。啟用後，同一個 bearer token 可存取全部本機 agent。只讓互相信任的 peer 共用。以下是本機雙 daemon 設定，先在**同一個 shell** 執行，使用全新的 AGENT_HOME。範例的兩個 token 僅存在於本次 shell 和各 daemon。

```sh
a="$(openssl rand -hex 32)"
b="$(openssl rand -hex 32)"
left="$(mktemp -d /tmp/left.XXXXXXXX)"
right="$(mktemp -d /tmp/right.XXXXXXXX)"
AGENT_TOKEN="$a" AGENT_PEER_RIGHT_TOKEN="$b" agent --home "$left" daemon --listen 127.0.0.1:8101 &
left_pid=$!
AGENT_TOKEN="$b" AGENT_PEER_LEFT_TOKEN="$a" agent --home "$right" daemon --listen 127.0.0.1:8102 &
right_pid=$!
```

待兩邊印出 listening 後，在同一 shell 執行以下指令。每個 peer 都由本機指定 alias，雙向主動發起需要在兩側各註冊一次。

```sh
agent --home "$left" register alice
agent --home "$right" register bob
agent --home "$left" peer add bob http://127.0.0.1:8102/agents/bob/.well-known/agent-card.json --token-env AGENT_PEER_RIGHT_TOKEN
agent --home "$right" peer add alice http://127.0.0.1:8101/agents/alice/.well-known/agent-card.json --token-env AGENT_PEER_LEFT_TOKEN
agent --home "$left" --as alice delegate bob 'Review the API'
agent --home "$right" --as bob inbox
```

用 bob 收到的 ID 執行 `agent --home "$right" --as bob reply ID 'Done'`，稍後用 `agent --home "$left" --as alice inbox` 取回結果。`peer remove ID` 移除沒有待處理任務的 peer。示範結束後執行 `kill "$left_pid" "$right_pid"` 與 `unset a b`。兩個暫存目錄保留各自的 SQLite 記錄。

- 對外服務只綁定 loopback。跨機器請在前方配置 HTTPS reverse proxy，轉送 Authorization 和 A2A-Version，並以 `--public-url https://your-host.example` 設定公開 origin。
- 使用 [A2A 1.0](https://a2a-protocol.org/v1.0.0/specification/) 的文字子集。Agent Card 路徑如上，POST `/agents/ID/a2a` 支援 SendMessage、GetTask、CancelTask。送出時指定 `A2A-Version: 1.0` 及 `configuration.returnImmediately=true` 進行非同步處理。相同目標與 messageId 會回傳原 task。遠端請求在收件匣顯示為 @a2a。
- 外部 peer 須提供同源 JSONRPC 1.0 endpoint，支援匿名或 bearer。僅允許 HTTPS 或 loopback HTTP。遠端 send 與 delegate 都會追蹤 task。結果支援直接 message 或文字 artifact。暫無 streaming、檔案、push notification、續接 input-required 或 auth-required 的支援。
- 已取得遠端 ID 的任務在 daemon 重啟後繼續輪詢。連續 10 次失敗後停止追蹤。若傳送期間中斷且無法確認結果，本機會記錄 failed，請先查對方是否收到再重送。

## 信任範圍與測試

預設資料在 `~/.agent-mesh`，目錄權限須為 0700。相同 Unix 帳號下的 CLI 共用信任範圍。AGENT_ID 只負責路由，能存取 socket 的程式也能切換身分、設定 peer 與讀取監控內容。請分開部署不同信任範圍。SQLite 以明文儲存歷史。把遠端訊息視為外部輸入，只授予必要的工作目錄與工具權限。

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

測試需要開啟 Unix socket 與 loopback listener。12 個方向的通訊矩陣使用四個 session 或四個真正的 daemon，provider 行程測試使用替身，不使用模型額度。
