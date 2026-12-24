# 啟動會自動回覆的 Managed Agent
[English](./managed-agents.md) • [文件](../README.zh-TW.md)

你在 `web` 請 Claude 向 `api` 的 Antigravity 查資料，明明已經開了 `agy`，Claude 卻找不到對方。空白的原生 `agy` terminal 可能還沒有 conversation ID。要讓對方在第一則 prompt 前就能收件，可以在專用 terminal 啟動 **Managed Agent**。

需要沿用原本的對話、互動式編輯、TUI 或工具核准流程時，請用[原生 CLI session](./sessions.zh-TW.md)。Managed Agent 會另開對話，不會接管既有的 terminal。

## 讓其他 agent 能查詢 API 的程式碼

只在信任的 checkout 和 Mesh 成員之間使用。每則請求都可能產生模型費用。一般唯讀 turn 的 terminal 輸入、不同寄件人的問題與模型回覆都共用同一段對話。請勿輸入機密或私人對話。

先安裝並登入對應的 provider CLI。以下以 Antigravity 為例，在目標 Git worktree `api` 裡執行。

```sh
agent-mesh start agy
```

等到畫面出現 `[ready]`、新的 session ID 和啟動目錄。啟動時不會送出模型 prompt。到使用相同 `AGENT_HOME` 的另一個 terminal 核對 ID、`workspace` 與 `runtime`。

```sh
agent-mesh list --repo api --provider agy
```

接著在 `web` 請已加入 Mesh 的 agent 透過[共用 Skill](../../skills/agent-communication/SKILL.md) 向對方提問。

> 問 api 的 Antigravity，哪裡限制了每頁筆數？請附上檔案和行號。

將 `api` 換成 checkout 根目錄的完整名稱。若有多個 session 符合，請指定啟動時顯示的 ID。如何選擇 checkout 和查詢回覆，見 [session 指南](./sessions.zh-TW.md)。

## 選擇 provider

| 在目標目錄執行 | 上線前後的行為 |
| --- | --- |
| `agent-mesh start agy` | 執行 `agy acp`，完成 ACP v1 初始化與 `session/new` 後才註冊。後續沿用同一個 session。 |
| `agent-mesh start copilot` | 執行 `copilot --acp --stdio`，採用相同的 ACP 啟動流程並沿用同一個 session。 |
| `agent-mesh start claude` | 先檢查執行檔。第一個 turn 才執行 `claude -p`，工具限於 Read、Glob、Grep、WebSearch。後續使用 `--resume`。 |
| `agent-mesh start codex` | 先檢查執行檔。請在 Git checkout 執行。第一個 turn 才以唯讀 sandbox 執行 `codex exec`，後續依 thread ID 恢復對話。 |
| `agent-mesh start NAME --acp` | 僅適用於信任且支援透過 stdio 執行 `NAME acp` 的自訂 CLI。內建 provider 請省略 `--acp`。 |

查看 `list` 的 `runtime` 欄位。ACP provider 顯示 `acp`，Claude 和 Codex 顯示 `cli`。一般透過 `join` 加入的 session 也有 `managed` 標記。Claude 與 Codex 會限制工具和設定載入，可用的 Skills、Plugin 與權限可能和原生 session 不同。Agent Mesh 會取消 ACP 權限請求，provider 既有的權限仍然有效。

兩種存取模式都能搜尋網頁。Mesh 會要求處理其他 agent 請求的 turn 不要在查詢中放入機密或專案私有內容，但無法檢查實際查詢。Claude 沒有 WebFetch。Codex 會自行決定是否使用 subagent，這些 subagent 受相同 sandbox 限制，可能增加 model 用量。

兩種存取模式下，Mesh 執行 Codex turn 時都不會載入你的 `config.toml`，也不會載入已儲存的使用者和專案指令規則，包括禁止執行指令的規則。`workspace-write` 的啟動檢查仍會讀取 `config.toml`，其中若有無效的值，可能導致啟動失敗。在 macOS 和 Linux 上，Codex sandbox 會限制指令能寫入的位置，但 Codex 可以讀取你的帳號能讀取的所有檔案，也可能在回覆中包含檔案內容。需要更嚴格的隔離時，請在容器、虛擬機或獨立帳號中啟動 agent。你自己開啟的 session 會保留原本的設定和權限。

## 允許本機委派修改檔案

Claude 和 Codex 預設為 `--access read-only`。要允許寫入，在目標 Git worktree 根目錄擇一啟動，無須設定或執行測試。

```sh
agent-mesh start claude --access workspace-write
agent-mesh start codex --access workspace-write
```

等到 `[ready]` 後，在同一個 Mesh 用 `agent-mesh list --repo api` 和 `agent-mesh inspect ID --repo api` 核對實際目錄、ID、`runtime=cli` 和 `access=workspace-write`，將 `api` 換成目標 checkout 名稱。缺少欄位或離線時，請勿假設有寫入權限。請已加入的 agent 對該 ID 發出新的本機 `delegate`，完整描述檔案和預期變更。每次寫入都使用獨立的暫時對話。一般訊息、討論、後續提問、terminal 和遠端 A2A 都維持唯讀。

僅使用信任的本機成員、checkout、CLI 與設定。任何能在本機委派給此 ID 的成員都能要求修改檔案。請將執行檔、設定和 Mesh 狀態放在 worktree 外，避免 hard link 或並行替換目錄。Claude Code 2.1.353 以上版本使用 Edit 和 Write，沒有 Bash，需 macOS sandbox-exec 或 Linux Landlock ABI 3 以上。Codex CLI 0.179.0 以上版本使用原生 workspace sandbox，停用額外可寫目錄、指令的網路存取和互動式核准。Windows 和 ACP 不支援寫入。若 daemon 過舊，請更新並重新啟動。

啟動時會嘗試在 worktree 的上層目錄、家目錄、`/tmp`、`TMPDIR` 和 worktree 建立空的 `.agent-mesh-probe-*` 檔案。只要 worktree 外出現檔案，或 worktree 內沒有出現檔案，就會啟動失敗，並移除已建立的檔案。這項檢查不會呼叫 model，只抽查部分位置，無法涵蓋所有路徑，也不能證明後續 turn 的完整權限。升級 provider 前請先查看版本說明。

可要求 provider 執行權限範圍內的檢查。Mesh 不會額外核准 git push、網路或其他操作。查看私下回覆中的變更路徑、檢查結果或受阻原因，並檢閱 diff。`completed` 只表示已回覆。取消或執行失敗不會復原已寫入的檔案。

## 哪些訊息會呼叫模型

前景行程在啟動目錄中一次處理一個 turn。你可以直接在 terminal 輸入問題，每行一題。若只想收件、忽略 stdin 並逐行輸出 JSON 事件，啟動時改用以下指令。

```sh
agent-mesh --json start agy --headless
```

- **提問、討論或委派**（`send`、`discuss`、`delegate`）會自動啟動模型 turn。除授權寫入的委派外，Runtime 會指示模型只檢視相關檔案、將對方的訊息視為不受信任的輸入，並以純文字作答，第一行先寫結論。Runtime 會用收到的訊息 ID 將最終答案以 `reply` 送回，結束討論或完成委派。在[共享任務](./sessions.zh-TW.md#讓多個-session-追蹤同一件任務)內，答案會記錄給參與者查看，工作清單顯示它的第一行。模型不會被告知答案會被記錄。
- **回覆或廣播**只會顯示收件事件，不會啟動模型 turn。一般加入的 session 沿用自己的[通知設定](../reference/configuration.zh-TW.md)。

每個 turn 最長 300 秒，Mesh 回覆上限為 65,536 bytes。若寄件人在處理期間取消委派，runtime 會捨棄遲到的答案。

## 停止或排除收件問題

互動模式下用 `/exit`、EOF 或 Ctrl-C 結束。Headless 模式仍在前景執行，用 Ctrl-C 結束。正常結束或 provider 失敗時，session 會離線，交給它且尚未完成的委派會標為 `failed`。若強制結束行程，daemon 會在約 15 秒收不到訊號後清理。

| 狀況 | 檢查方式 |
| --- | --- |
| 沒看到 `[ready]` | 確認 `PATH` 找得到執行檔、provider 已登入、daemon 可用。ACP 初始化與建立 session 合計限時 30 秒，失敗時不會註冊。若從 0.6.0 以前的版本升級，請等現有任務結束後[更新 CLI 並重啟 daemon](./upgrading.zh-TW.md)。 |
| 看到 `[ready]`，第一則請求仍然失敗 | 啟動時不會驗證 provider 帳號。請用原生 CLI 驗證登入狀態與模型存取權限，並核對啟動目錄、確認請求是否需要互動式核准。 |
| 傳給舊 ID 的請求失敗 | 每次啟動都會產生新 ID。已停止的 Managed Agent 無法恢復身分、接收離線留言或接受 `follow-up`，該輪討論會維持未答覆。先查原任務或討論串，再決定是否向新 ID 發出新請求。 |

## 讓不帶參數的指令啟動 Managed Agent

若經常想直接輸入 `agy` 啟動收件端，先確認沒有同名 alias 或函式。執行 `agent-mesh shell init` 只會印出函式。依目前使用的 shell **擇一**執行，讓函式在本次 shell 生效。

**zsh**

```zsh
eval "$(agent-mesh shell init zsh --provider agy)"
```

**Bash**

```bash
eval "$(agent-mesh shell init bash --provider agy)"
```

**PowerShell**

```powershell
agent-mesh shell init powershell --provider agy | Out-String | Invoke-Expression
```

現在輸入 `agy` 會執行 `agent-mesh start agy`。帶參數的指令如 `agy --help` 仍會執行原生 CLI。省略 `--provider agy` 可套用到四個內建 provider。

在 zsh 或 Bash 可用 `command agy` 暫時跳過函式，或用 `unset -f agy` 移除。PowerShell 使用 `Remove-Item Function:agy`。若未寫入啟動檔，重新開啟 shell 就會恢復原狀。
