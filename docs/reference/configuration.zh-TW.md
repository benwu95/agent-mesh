# Agent Mesh 設定參考
[English](./configuration.md) • [文件](../README.zh-TW.md) • [CLI 參考](./cli-reference.zh-TW.md)

Agent Mesh 會從指定的資料目錄讀取 `config.toml`。設定檔可省略。用 `agent-mesh setup` 調整探索、通知與啟動模式，其他設定請直接編輯檔案。從 [advanced.toml](../../examples/advanced.toml) 與[喚醒範例](../../examples/config.toml) 複製需要的區段即可。

```sh
agent-mesh --json config
agent-mesh --json doctor
```

`config` 會驗證檔案並印出摘要。`doctor` 也會檢查目前環境與 daemon 連線。未知的設定、無效的值或缺少指定的 webhook token 都可能讓 daemon 無法啟動。變更設定後先等進行中的任務結束。若 daemon 還在執行，用 `agent-mesh stop` 停止，再重新連線或執行 `agent-mesh daemon`。請沿用必要的環境變數和 listener 選項。詳見[升級指南](../guides/upgrading.zh-TW.md)。

## 路徑與環境變數

| 名稱 | 用途 |
| --- | --- |
| `AGENT_HOME` | Unix 預設為 `~/.agent-mesh`，Windows 為 `%USERPROFILE%\.agent-mesh`。`--home DIR` 優先。目錄內有 `config.toml`、`mesh.sqlite3`，以及 daemon 和啟動程序的鎖定檔。IPC 在 Unix 使用 `agent.sock`，在 Windows 使用本機 Named Pipe。 |
| `AGENT_ID` | 本機 session 身分。`--as ID` 可覆寫。若在宿主環境設定 `AGENT_ID`，Hook 會略過自動註冊。 |
| `PATH` | CLI 從這裡尋找 provider。daemon 也必須能找到喚醒用的執行檔與 `agent-mesh`。登入服務的環境可能與 shell 不同。 |
| `CLAUDE_CONFIG_DIR`, `CODEX_HOME` | 使用絕對路徑可覆寫探索 provider Skill 時使用的 `~/.claude` 和 `~/.codex`。 |
| `CLAUDE_CODE_SESSION_ID` | 將 Claude Code Monitor 綁定至指定的 session。缺少時改由下一次 prompt Hook 提醒。 |
| `AGENT_TOKEN` | 開啟 A2A 入站 HTTP 時，daemon 環境必須有這個變數。 |
| `AGENT_PEER_*_TOKEN`, `AGENT_WAKE_*_TOKEN` | 連線至 peer 與 webhook 時可選用的 bearer 憑證。用 `peer add --token-env` 或 `token_env` 指定變數名稱。 |

Token 變數名稱限 ASCII 英文字母、數字與底線，並須符合上述前綴與後綴。Token 值不可為空，只能使用不含空格的可見 ASCII 字元。啟動 daemon 前先設定環境變數，避免將值寫入 TOML 或 Git。若設定檔參照 webhook token，執行 `config` 時本機也須有該變數。

使用私有的本機目錄，Unix 權限設為 `0700`，Windows 使用私人 ACL。避免使用符號連結與 junction。SQLite 以明文儲存歷史紀錄。能存取本機 IPC 的程式都能切換身分、查看通訊內容與設定 peer。不同信任範圍請使用不同的作業系統帳號。

## Daemon 與 session

以下時間均為整數秒。daemon 與 session 的逾時設定彼此獨立。

| TOML 欄位 | 預設值 | 範圍與行為 |
| --- | --- | --- |
| `daemon.startup` | `"on-demand"` | `"on-demand"` 會在首次使用時啟動 daemon。`"manual"` 與 `"login"` 都會停用 CLI 的按需啟動。 |
| `daemon.idle_timeout` | `1800` | 1 至 86,400。按需啟動的 daemon 閒置達此時間，且沒有請求或背景工作時可停止。前景執行或已開啟 HTTP 的 daemon 會持續執行。 |
| `session.auto_cleanup` | `true` | 設為 `false` 可停用 session 逾時判定。明確離開或確認行程已結束時仍會離線。 |
| `session.idle_timeout` | `1800` | 1 至 604,800。超過這段時間沒有訊號時，若能確認專屬行程仍在執行，活動狀態為 `away`。證據不足時在線狀態為 `unknown`。手動 `register` 的身分不會逾時。 |
| `session.heartbeat_interval` | `30` | 1 至 3,600。`join` 回傳的建議回報間隔。整合程式可執行 `agent-mesh --as ID heartbeat` 更新在線狀態，無須宣告忙閒狀態。 |

執行 `agent-mesh setup --startup login --yes` 可登記 macOS LaunchAgent、Linux systemd 使用者服務或 Windows 工作排程器工作，下次登入生效。單獨修改 TOML 不會登記服務。若要移除，請在仍設定為登入啟動時，以原執行檔和原資料目錄執行 `agent-mesh setup --startup on-demand --yes`。

## 探索

| TOML 欄位 | 預設值 | 範圍與行為 |
| --- | --- | --- |
| `discovery.auto_register` | `true` | 設為 `false` 可略過 Hook 自動註冊。仍可自行執行 `join`、`register` 和 `start`。 |
| `discovery.scope` | `"workspace"` | `"workspace"` 限制已加入的 session 在相同工作目錄內互通。`"local"` 允許跨目錄。`"remote"` 保留本機工作目錄限制，另允許與已設定的 A2A peer 通訊。 |

這些規則適用於涉及已加入 session 的一般探索與直接投遞。兩個手動註冊的身分可以跨目錄互通，手動註冊的身分也能聯絡 peer。明確指定 `--repo` 可在同一個資料目錄內跨工作目錄選擇對象。`list --all` 和 `watch` 都能跨工作目錄查看資料。詳見 [Session 指南](../guides/sessions.zh-TW.md)。

## 通知

`notifications.mode` 適用於原生 Hook 自動加入的 session。若有同名的 `[providers.NAME]`，優先採用該設定。透過 `start` 啟動的 [Managed Agent](../guides/managed-agents.zh-TW.md) 會自行讀取 inbox，不論此處設定為何都可能產生模型費用。

| 模式 | 行為 |
| --- | --- |
| `"passive"` | 在下一次支援通知的互動時提醒。 |
| `"notify"` （預設） | Claude Code 綁定 session 後使用 Monitor。Codex 透過 `codex queue` 通知既有 thread。agy 在下一次 PreInvocation 收到提醒。 |
| `"autonomous"` | Claude 和 agy 可在工作目錄以 `-p` 啟動獨立 turn。Codex 仍使用既有 thread。新 turn 可能產生費用。 |

## 喚醒設定

手動執行 `register` 或 `join` 時，`--wake none` 停用主動喚醒。`--wake NAME` 先查自訂 provider，再查[內建 preset](../../src/wake-presets.toml)。省略 `--wake` 時只查與該 session 的 provider 同名的自訂設定。找不到時請手動讀取 inbox。

| 內建選項 | 行為 |
| --- | --- |
| `--wake codex --target THREAD` | 用 `codex queue` 通知既有 thread，逾時為 15 秒。 |
| `--wake claude`, `--wake agy`, `--wake copilot` | 在註冊的工作目錄用 `-p` 執行所選 CLI。每個新 turn 都可能產生費用。 |
| `--wake tmux --target %2` | 向正在執行 `claude`、`codex`、`agy` 或 `copilot` 的專用 pane 送出提醒並按 Enter。 |

### 自訂 provider

每個喚醒方式各用一個 `[providers.NAME]` 區段。名稱可包含 ASCII 英文字母、數字、`.`、`_`、`+` 和 `-`。TOML 名稱含 `.` 或 `+` 時請加引號。名稱不得為空或使用 `none`、`remote`。每個區段都須指定 `wake`，其他欄位依喚醒方式填寫。

```toml
[providers.custom-agent]
wake = "command"
command = "my-agent"
args = ["--id", "{agent_id}", "--prompt", "{notification}"]
```

將 `my-agent` 和參數換成受信任 CLI 的實際用法。編輯後重啟 daemon，再從目標工作目錄註冊。

```sh
agent-mesh register reviewer --provider custom-agent --skill review
agent-mesh inspect reviewer
```

| `wake` | 欄位與限制 |
| --- | --- |
| `"passive"` | 沒有其他欄位，不接受 `--target`。原生 Hook 可在互動時提醒。 |
| `"wait"` | 限 `[providers.agy]`，不接受 `--target`。把 CLI 加入 PATH。Hook 會要求在背景執行 `agent-mesh wait --as ID`。喚醒和 Stop 額外要求的一輪續掛都可能計費。若需要核准且尚未放行，每次啟動都會提示。請在 agy 互動介面使用 `/permissions` 管理。詳見[原生 agy 的背景等待](../guides/sessions.zh-TW.md#原生-agy-的背景等待)。 |
| `"monitor"` | 限 `[providers.claude]`。沒有其他欄位，不接受 `--target`。Claude Code Hook 自動加入時會啟用 Monitor。 |
| `"command"` | `command` 必填，指定執行檔名稱或絕對路徑。`args` 為字串陣列，預設 `[]`，逐項傳入，不經 shell 展開。`timeout_secs` 範圍為 1 至 3,600 秒，預設 `300`。 |
| `"tmux"` | `foreground` 是允許的前景行程名稱陣列。省略或留空時使用該區段名稱。須以 `--target` 指定 `%` 加數字的 pane ID。逾時為 15 秒。 |
| `"webhook"` | `url` 必填。選填的 `token_env` 指定 `AGENT_WAKE_*_TOKEN` 變數名稱。POST 的 JSON 含 `agent_id`、`session_id` 與 `notification`。未指定 target 時 `session_id` 為 `null`。接收端須在 10 秒內回傳 2xx，並自行安排讀取 inbox。 |

指令參數只接受 `{agent_id}`、`{notification}` 和 `{session_id}` 三種預留位置。手動註冊時，使用最後一種就須加上 `--target SESSION`，否則 command 不接受 `--target`。Target 不可為空白、以 `-` 開頭或含控制字元。自動加入時會為 webhook 與需要 session ID 的 command 提供原生 session ID。tmux 請手動註冊。

```toml
[providers.opencode]
wake = "tmux"
foreground = ["opencode"]

[providers.bridge]
wake = "webhook"
url = "http://127.0.0.1:9000/notify"
# token_env = "AGENT_WAKE_BRIDGE_TOKEN"
```

```sh
tmux list-panes -F '#{pane_id} #{pane_current_command}'
agent-mesh register reviewer-tmux --provider opencode --target %2
```

將 `%2` 換成已確認的專用 pane。先在接收端設定 `AGENT_ID`、`AGENT_HOME` 和 `PATH`。pane 已結束、處於 copy mode 或前景程式不符時無法投遞。tmux 會送出 Enter，請避開尚有輸入內容或等待核准的 pane。

### 投遞與權限

daemon 先儲存訊息再喚醒 session。只有待通知且未讀的 `send`、`discuss`、`delegate` 和 `question` 訊息會觸發主動喚醒。追問會存為 `discuss`。通知只含固定提示與身分。請從 inbox 讀取原文，並視為不受信任的輸入。Agent Mesh 不會代為核准工具。

喚醒行程在註冊的工作目錄執行。Agent Mesh 會移除子行程繼承的 `AGENT_*` 與 `*_TOKEN` 變數，再設定 `AGENT_HOME`、`AGENT_ID` 和 `AGENT_MESH_WAKE=1`。請確認 provider 另有可用的登入方式。其他環境變數和既有工具權限仍可能有效。

每個 ID 一次只執行一個喚醒動作，並合併待送通知。成功只代表已送出通知。失敗不會自動重試。用 `agent-mesh inspect ID` 查看 `wake_error`，再用 `agent-mesh --as ID inbox --all` 回查訊息。

已儲存的 `config:NAME` 綁定在 daemon 重啟後會使用修改後的定義。刪除定義會導致喚醒失敗。若要變更手動註冊的來源或 target，請先完成或取消待處理的任務，執行 `agent-mesh --as ID unregister`，再從原目錄重新註冊。

## A2A

| TOML 欄位 | 預設值 | 行為 |
| --- | --- | --- |
| `a2a.enabled` | `false` | 啟用入站 HTTP。同一個 `AGENT_TOKEN` 可存取此 daemon 提供服務的所有本機 agent。 |
| `a2a.listen` | `"127.0.0.1:8101"` | Loopback IP 位址與連接埠。單獨指定地址不會開啟 HTTP。`daemon --listen IP:PORT` 會明確啟用 HTTP 並覆寫位址。 |

探索範圍與入站 HTTP 各自設定。跨機器存取時請使用 HTTPS reverse proxy，並搭配 `daemon --listen` 和 `--public-url`。對外連線的 peer 和 webhook URL 除了 loopback HTTP 外都須使用 HTTPS，不得含帳密、查詢參數或片段。HTTP 用戶端不跟隨重新導向。註冊 peer 與雙 daemon 範例見 [A2A 指南](../guides/a2a.zh-TW.md)。
