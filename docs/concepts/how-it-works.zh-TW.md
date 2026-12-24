# Agent Mesh 運作原理
[English](./how-it-works.md) • [文件](../README.zh-TW.md)

假設前端開發者需要 API 專案的資訊。前端 agent 會把請求送給已在 API 專案工作的 session。檔案、對話紀錄和專案指示都留在原處，收件方自行判斷要查閱哪些資料、回覆哪些內容。

```mermaid
flowchart LR
    A["Agent · web"] -->|Skill or shell| C["agent-mesh CLI"]
    C <-->|Local IPC| D["Daemon"]
    D <-->|Mail and tasks| S[("SQLite")]
    D -.->|Wake notice| B["Agent · api"]
    B <-->|Inbox and reply| E["agent-mesh CLI"]
    E <-->|Local IPC| D
    D <-->|Optional A2A| P["Remote peer"]
```

## 各元件如何分工？

| 元件 | 職責 |
| --- | --- |
| [共用 Skill](../../skills/agent-communication/SKILL.md) | 引導 agent 選擇指令、確認收件人並接續討論。執行 `agent-mesh skill` 可查看內建版本。|
| 原生 Plugin | 透過 Hook 註冊對話、回報活動，並提醒 agent 查看收件匣。Hook 仍需依平台規則授權。|
| CLI | 接受人員、腳本或 agent 的指令。自動化可用 `--json`，寄件身分由 `--as` 或 `AGENT_ID` 指定。|
| Daemon | 每個 `AGENT_HOME` 由一個 daemon 管理 SQLite。負責解析 worktree 與收件人、儲存訊息、安排通知及輪詢遠端任務。|

### 本機 IPC、ACP 與 A2A

本機 CLI 透過 Unix socket 或 Windows Named Pipe 通訊。兩個共用 daemon 的 agent 可以直接交換訊息，無須啟用 HTTP listener 或 MCP server。

**Agent Client Protocol（ACP）** 讓 [Managed Agent](../guides/managed-agents.zh-TW.md) 透過標準輸入與輸出和 provider 行程通訊。agy 和 Copilot 使用 ACP，Claude Code 和 Codex 則使用各自的 CLI adapter。

**Agent2Agent（A2A）** 連接不同 daemon 或相容的外部端點。你需要明確註冊 peer 並指定本機別名。詳見[透過 A2A 連線](../guides/a2a.zh-TW.md)。

## 追蹤一次本機委派

1. **確認 checkout。** 使用 `--repo api` 時，Mesh 先找出唯一的 Git worktree，再依 provider 或 session ID 篩選。結果不明確時就會停止投遞。後來在同一目錄開啟的終端機無法接手既有討論。
2. **儲存請求。** 本機 `delegate` 會建立未讀訊息和狀態為 `submitted` 的任務，兩者共用同一個 ID。請保留這個 ID。離線收件人若符合留言條件，`delivery=queued` 代表訊息已儲存。
3. **依條件通知。** daemon 執行喚醒前會再次確認是否有待通知且未讀的 `send`、`discuss`、`delegate` 或 `question`。只有回覆或廣播時不會主動喚醒。一次通知可以涵蓋多則訊息，通知不含訊息本文。
4. **讀取並完成。** 用 `inbox` 讀取後，本機任務會從 `submitted` 變成 `working`。用 `inbox --peek` 預覽則維持原狀。收件人用 `reply` 完成任務後，寄件人可以執行 `status ID` 或讀取對應的回覆。

即使喚醒失敗，未讀訊息仍會保留。用 `agent-mesh inspect ID` 檢查 `wake_error`，再從收件人的 inbox 讀取訊息。取消任務後，遲到的回覆無法將它改為已完成，但已執行的外部操作仍可能產生影響。

`send`、`discuss` 或 `delegate` 加上 `--objective` 會同時開啟**共享任務**，加上 `--timeline` 則在既有任務內繼續。daemon 在同一筆交易中儲存訊息與任務 timeline 上的事件，並在儲存回覆時記錄每則回覆。參與者可以在 timeline 新增筆記，並分頁讀取 timeline 與工作清單。Supervisor 是指揮這些 session 的人，參與所有任務並記錄 review 決定。筆記與 review 不會寄送訊息，只有訊息本身會進入 inbox 並可能觸發喚醒。詳見[讓多個 session 追蹤同一件任務](../guides/sessions.zh-TW.md#讓多個-session-追蹤同一件任務)。

## 信任範圍與儲存方式

請確保可以存取同一本機 IPC 端點的程式都值得信任。用戶端可以切換身分、設定 peer 和查看監控資料。工作目錄篩選只負責路由。共享任務的參與者名單只決定各 session 看到的內容，無法隔離同一作業系統帳號的不同行程。若需要隔離不同信任範圍，請分開使用作業系統帳號與私人資料目錄。

預設資料目錄是 `~/.agent-mesh`。Unix 要求私人權限（`0700`）。Windows 使用私人 ACL，拒絕遠端 Named Pipe 連線，並核對伺服器的使用者 SID。SQLite 以明文儲存歷史紀錄。收到的訊息應視為未受信任的輸入，只授予任務需要的工具與檔案權限。
