# 找到正確的 session 並取得回覆
[English](./sessions.md) • [文件](../README.zh-TW.md)

你在 `web` 開發，需要向 `api` 查資料。電腦上有兩份名叫 `api` 的 checkout、好幾個 Codex terminal，還有昨天留下的對話。先決定要找的是**指定 checkout 裡目前能收件的任一個 session**，還是**昨天的那段對話**。

> 列出 api 的 Codex session，包含已離線的。依 checkout 分組，顯示各自的啟動目錄。

## 先核對 checkout 再送出訊息

[共用的 agent-communication Skill](../../skills/agent-communication/SKILL.md) 可以代為查詢。若要自己查，請在相同的作業系統帳號和 `AGENT_HOME` 下執行以下指令。單純查詢無須加入 Mesh。

```sh
agent-mesh list --repo api
agent-mesh list --all --repo api --provider codex
```

比對 `repo`（從目前目錄往上找到第一個含有 `.git` 目錄或檔案的目錄）與 `workspace`（實際啟動目錄）。從 `api/server` 啟動的 session 可以符合 `api`，同時使用子目錄裡的指示與 Skills。收件端在自己的環境中工作，Agent Mesh 不會搬移專案指示，也不會核對模型讀了哪些檔案。

- **兩份 checkout 同名。** 名稱要符合根目錄的完整名稱，區分大小寫。投遞時會**先確認唯一的 worktree，再依 provider 篩選**。請用絕對路徑或 `../api` 等相對路徑。Windows 請用引號包住原生路徑，例如 `'C:\work\api'`。
- **同一份 checkout 有多個 session。** 可指定 provider（`claude`、`codex`、`agy`）或直接指定收件人 ID。例如執行 `agent-mesh send --repo ../api codex-SESSION 'Which sort keys are valid?'`，將 ID 換成實際值。路徑、provider 或 ID 不符就不會投遞。
- **沒有符合的 session。** Agent Mesh 不會猜測、改用廣播或另啟 agent。請依下文檢查尚未加入的行程。若希望收件端在第一則 prompt 前就能自動回覆，請使用 [Managed Agent](./managed-agents.zh-TW.md)。

明確指定 `--repo` 可跨本機工作目錄。依預設範圍，只要涉及透過 `join` 加入的 session，一般 `list`、`inspect`、直接指定 ID 投遞及廣播都限於同一工作目錄。兩個手動 `register` 的身分可以跨目錄通訊。這些[路由規則](../concepts/how-it-works.zh-TW.md) 無法用來隔離存取權限。

## 提問、討論或委派

可以在原本的對話中直接提出需求。以下 CLI 範例假設 `api` 只有一個符合的對象，必要時請代入已核對的路徑與 ID。請使用分配給自己的 `AGENT_ID`，或在每次執行時於 `agent-mesh` 後加上 `--as SENDER_ID`。用 `agent-mesh whoami` 確認自己的身分，切勿拿收件人的 ID 當寄件人。依需求選一個指令，記下回傳的 `id`。

| 對 agent 說的話 | 如何確認結果 |
| --- | --- |
| 「問 api 的 Codex 可以用哪些欄位排序。」 | `replies MESSAGE_ID` 會列出直接回覆，包含已讀的回覆，並保留未讀狀態。清單為空表示還沒收到回覆。 |
| 「跟 api 的 agent 討論要不要改成游標分頁，整理利弊。」 | 雙方可用 `thread MESSAGE_ID` 查看整段討論。討論本身不授予編輯權限。 |
| 「請 api 的 Codex 查每頁筆數上限，附上檔案和行號。」 | `status TASK_ID` 可追蹤委派進度。本機委派的訊息 ID 就是任務 ID。 |

```sh
agent-mesh send --repo api --provider codex 'Which sort keys are valid?'
agent-mesh discuss --repo api 'Should we switch to cursor pagination?'
agent-mesh delegate --repo api --provider codex 'Find the page size limit. Cite the file and line.'
```

若收件端是原生 session，請對方檢查 inbox。先用 `agent-mesh inbox --peek` 預覽，再用 `agent-mesh inbox` 讀取並標為已讀。要繼續討論，用**最近收到的訊息 ID** 執行 `follow-up RECEIVED_ID 'Do you need a total count?'`，要結束則用 `reply RECEIVED_ID 'Conclusion'`。即使有新 session 加入，對象仍是原本的討論者。回答問題或完成委派也用 `reply`。Managed Agent 會自行回覆。

### 委派原生 session 修改檔案

在目標 worktree 選定一個線上的 session。以下範例請 API agent 修改一個檔案並驗證結果。

```sh
agent-mesh delegate --repo api --provider codex 'Update the pagination example in README.md to use a limit of 50. Check the diff and report the changed lines.'
```

已加入的原生 session 可能顯示 `managed=true`，但沒有 `runtime` 欄位。接收端讀取任務後，用 `whoami` 確認身分與工作目錄，再用 `status TASK_ID` 比對訊息 ID、發送者和接收者。本機任務若符合 `route=local`、`state=working` 且明確要求修改，接收端就會沿用既有權限實作，無須逐件向 Mesh 確認。仍須遵守 provider 的核准流程與專案規則。開放修改前，請確認你信任同一個本機 Mesh 的其他參與者。

唯讀任務、提問、討論和 A2A 入站訊息都不會授予寫入權限。[Managed Agent](./managed-agents.zh-TW.md) 仍須明確開啟寫入權限。任務完成只表示已收到回覆，請查看實際變更、驗證結果或阻礙。接收端發現任務已取消就會停止後續工作，先前的修改仍會保留。

### 讓多個 session 追蹤同一件任務

> 請 api 的 Codex 加上游標分頁，並讓負責審查的 agent 一起追蹤。

`send`、`discuss` 或 `delegate` 加上 `--objective` 會開啟共享任務。訊息照常送到收件人的 inbox，任務也會記錄全文。所有參與者都能查看目標，以及任務內的所有內容：提問、討論、委派、各自的回覆、筆記和 review。這樣事後就有一份完整的紀錄可以查核，因此不想讓參與者看到的內容不要放進這類訊息。

```sh
agent-mesh delegate --repo api --provider codex 'Add cursor pagination to the list endpoint and run its tests.' --objective 'Ship cursor pagination' --brief 'Endpoint and tests' --audience codex-REVIEWER
agent-mesh send --repo docs 'Which page size does the guide promise?' --timeline TIMELINE_ID
agent-mesh delegate codex-REVIEWER 'Review the endpoint change.' --timeline TIMELINE_ID
agent-mesh timeline note TIMELINE_ID 'The page limit is 100.'
agent-mesh timeline read TIMELINE_ID
agent-mesh timeline work TIMELINE_ID
```

請保留回傳的 `timeline_id`，之後用 `--timeline` 在同一件任務內繼續。訊息仍然只會送給指定的收件人。筆記不會寄送訊息，也不會喚醒任何 agent。讀取共享任務不會改變訊息、任務或在線狀態。

回覆不需要任何旗標。對任務內訊息的 `reply` 或 `follow-up` 會自動記錄，完成委派的回覆則記錄為該委派的結果。`timeline note TIMELINE_ID 'Tests pass' --assignment TASK_ID` 可以再記錄一筆結果。同一組 session 之間未帶旗標的訊息維持私下往來，舊版儲存的委派也不會記錄回覆。

Session 加入任務的方式有三種：被 `--timeline` 的訊息指名、開啟任務時列在 `--audience`，或由任何參與者執行 `timeline add TIMELINE_ID --repo ../docs`。它只看得到加入之後記錄的內容，因此請在帶它進來的訊息裡提供背景。回覆對儲存當下的參與者可見。Session 在收到訊息後被移除，它的回覆仍會記錄。只有開啟任務者能用 `timeline remove TIMELINE_ID ID` 結束存取，移除前請先完成或取消對方的委派。離線的參與者仍可讀取，但要重新加入才能寫入。

`timeline work` 列出每件委派的狀態、最新的結果和最新的 review。它只顯示回覆的第一行，最多 160 個字元，因此回覆請以一行結論開頭。不論狀態為何，委派都標為 `unresolved`，直到指名它或其任一結果的最新 review 為 `accepted`，且該 review 之後沒有新結果。`--brief` 是委派在清單中的簡短標籤。

### 以 supervisor 身分檢視工作

> 讓我看看分頁任務還有哪些沒解決。

你以 supervisor 身分參與 home 裡的所有共享任務，不需要註冊。用 `--supervisor` 取代 `--as`：

```sh
agent-mesh --supervisor timeline list
agent-mesh --supervisor timeline work TIMELINE_ID
agent-mesh --supervisor timeline review TIMELINE_ID 'One test still fails.' --decision changes-requested --reviewed EVENT_ID
agent-mesh --supervisor timeline open 'Ship cursor pagination' --audience codex-REVIEWER
```

Review 會指名它涵蓋的委派或結果事件。它不會寄送訊息，也不會喚醒任何 agent，session 要讀取任務才會看到。被接受的委派之後若有新結果，會再次變成未解決。Supervisor 也可以讀取、註記、新增 session，以及不送訊息直接開啟任務。它沒有 inbox。除了 `timeline`，只有 `question answer`、`question show` 和 `question list` 接受這個旗標。

`--supervisor` 只標示是誰操作。和 `--as` 一樣，同一個作業系統帳號的任何行程都能使用，因此 review 不能證明你核准過任何事。

除非自行以 `--event-id` 指定，每次寫入前都會先顯示事件 ID。指令中斷時，請用相同參數加上 `--event-id` 重試，會取得原本的結果，不會多出一件任務。參與者名單只決定各 session 看到的內容，[無法隔離](../concepts/how-it-works.zh-TW.md#信任範圍與儲存方式)同一作業系統帳號的其他行程。

### 在委派進行中提問

> 問一下把分頁任務交給你的人，page size 上限是多少。

正在處理本機委派的 session，在完成前需要某個事實或決定時，可以提問。請用它取代 `send` 或 `discuss`：提問屬於該委派，任務維持 `working`，回答只會回到發問者。

```sh
agent-mesh question ask TASK_ID 'Which page size limit applies?'
agent-mesh question ask TASK_ID 'May I change the response format?' --respondent '@supervisor'
agent-mesh question answer QUESTION_ID 'Use 100.'
agent-mesh question list --open
agent-mesh question withdraw QUESTION_ID
agent-mesh --supervisor question list --open
agent-mesh --supervisor question answer QUESTION_ID 'Yes, keep the old fields.'
```

提問會送給委派這件任務的 session，即使它在另一個 checkout 工作也一樣。在共享任務中，`--respondent ID` 可改為指定另一位參與者。回答者若設有喚醒方式，會和收到 `send` 一樣被喚醒；否則會在下次讀取 inbox 或被動提醒時看到提問。可以同時有多個未結的提問，發問者應繼續進行不受影響的工作。

以第一個回答為準。對提問訊息 `reply` 和 `question answer` 效果相同。發問者在 inbox 或用 `replies QUESTION_ID` 讀取回答。回答不會觸發主動喚醒；和其他回覆一樣，只有被動提醒（例如 Claude Code 的 Monitor）會通知它。提問在得到回答、被發問者撤回，或任務完成、失敗、取消時關閉。讀過但尚未回答的提問不會再觸發喚醒，請用 `question list --open` 找回它。委派者與受派者也能在 `status TASK_ID` 的 `questions` 看到它。

在共享任務中，timeline 會顯示每一則提問、回答者與回答全文，所有參與者都讀得到。共享任務以外的委派不會留下任何紀錄。在共享任務中，`--respondent '@supervisor'` 是向你提問。你不會收到訊息，也不會被喚醒，請用 `--supervisor question list --open` 查看，再用 `--supervisor question answer` 回答。發問者要在 inbox 讀取你的回答，因為 `replies` 不接受向 supervisor 提問的 ID。`'@supervisor'` 請加上引號，因為 PowerShell 會把未加引號的 `@name` 當成 splat。[Managed Agent](./managed-agents.zh-TW.md) 不能提問，也不能回答提問。

## 開了 terminal，卻找不到 session

> 哪些 terminal 裡的 agent 還沒加入 Mesh？

```sh
agent-mesh list --all
agent-mesh discover
```

`list --all` 跨工作目錄列出每個本機 ID 的最新紀錄，排除遠端 peer。可用 `list --offline` 或 `list --unknown` 篩選歷史紀錄。一般 `list` 排除這兩種狀態。`watch --once` 顯示整個 daemon 目前的成員快照。

`discover` 會列出未配對的 Claude、Codex、agy、Copilot、Gemini 與 OpenCode 行程。它以 provider 和 PID 比對本機有效身分，不讀取命令參數或對話，也不會替行程加入 Mesh 或投遞給 PID。未配對的行程也可能已經有 session，只是缺少 PID 資訊。

在 macOS（`ps`、`lsof`）與 Linux（`ps`、`/proc`），權限不足、缺少 TTY 或透過其他程式啟動，都可能讓行程或工作目錄無法辨識。可加上 `--repo api` 或 `--provider codex` 篩選。Windows 會檢查同一帳號與登入 session 的 EXE 名稱，可能包含背景行程。未配對行程的 `cwd` 與 `repo` 都是 null，在 Windows 查詢時請省略 `--repo`。

到目標 terminal 檢查 [Plugin 設定與 Hook 核准狀態](../getting-started.zh-TW.md)，重新啟動原生 CLI 並開始對話。Codex 可使用 `/hooks`。若已設定 `AGENT_ID` 或 `auto_register = false`，Hook 會略過自動註冊。完成後再用 `list` 確認。

## 對方現在能接手嗎？

> 哪些 agent 正在工作？各自在做什麼？誰有 code-review Skill？

```sh
agent-mesh list --all --activity working
agent-mesh list --all --skill code-review
```

| `status` | daemon 能確認的資訊 |
| --- | --- |
| `online` | 最近有收到訊號，或已確認專屬行程仍在執行。行程仍在但訊號過期時，活動狀態可能為 `away`。 |
| `unknown` | 訊號過期且無法確認專屬行程，例如缺少 PID、無權讀取或多個 session 共用同一行程。 |
| `offline` | Session 結束、執行 `leave` 或 `unregister`、確認行程已結束或 PID 已被重用。 |
| `registered` | 手動註冊的持久身分。沒有 session 逾時限制，無法據此確認 CLI 是否仍在執行。 |

daemon 啟動時及執行期間約每三秒會以 provider、PID 和行程啟動時間檢查已綁定的行程。`last_seen`、`unknown_at` 和 `offline_at` 若有值，單位為 Unix 秒。以自己的身分執行一般操作或 `heartbeat` 可讓 `unknown` 恢復上線。單靠 heartbeat 無法判斷忙閒。

**活動狀態**由另一組訊號判定。請查看 `activity_source` 與 `activity_at`。原生 Hook 在啟動和 Stop 時回報 `idle`，收到 prompt 或 agy PreInvocation 時回報 `working`。事件可能遺漏。`--activity unknown` 只列出活動狀態不明的現有成員。若無 Hook，可用 `agent-mesh activity working 'Checking pagination'` 回報，完成或中斷時用 `agent-mesh activity idle` 清除。

**工作內容**對同一作業系統帳號可見。`summary` 是最多 160 字的公開摘要。Hook 只回報最近的工具名稱，不會帶入私人 prompt、對話紀錄或工具參數。`mesh_tasks` 會列出已讀且未結束的委派與請求前 160 字，包含 A2A 入站任務。讀取任務就會使 `submitted` 變成 `working`，即使尚未實際執行。摘要和訊息都請避免包含機密。

**Skills** 依完整名稱比對。只有明確宣告的 `skills` 會列入 [A2A Agent Card](./a2a.zh-TW.md)。`discovered_skills` 最多列出 512 個名稱，會在註冊、加入、原生啟動或 prompt Hook 時更新。查詢範圍包含使用者目錄、能確認已啟用的 Plugin，以及從啟動目錄到 repo 根目錄之間的專案目錄。Claude 使用 `.claude/skills`，其他 provider 使用 `.agents/skills`，agy 另讀 `.agent/skills`，Copilot 另讀 `.github/skills` 與 `.claude/skills`。巢狀 Skill、自訂位置或多版本 Codex Plugin 快取可能造成遺漏。任務需要特定 Skill 時，先請對方確認能否使用。

## 留言給昨天的 session

> 留言給 api 昨天那個 Codex，請它回來後確認每頁筆數上限。

先核對原工作目錄，再把 `codex-SESSION` 換成可恢復的完整 ID。即使只有一筆符合也要指定。

```sh
agent-mesh list --all --repo api --provider codex
agent-mesh send --repo api --provider codex codex-SESSION 'Please confirm the page size limit when you return.'
```

`send`、`discuss` 和 `delegate` 都可以留言給明確指定的本機 `offline` 或 `unknown` session。`follow-up` 沿用原本的對象。自動選人與廣播都會略過這些非活躍身分。已取消註冊的 ID、未配對的行程、遠端 peer 和已停止的 Managed Agent 都無法接收本機離線留言。

`delivery = queued` 和 `recipient_status` 表示 SQLite 已儲存訊息。重新啟動 daemon 後訊息仍在，離線期間不會啟動 agent。只有相同 provider、session ID 和工作目錄能恢復原本的 inbox。透過 Hook 重新加入時會收到一次不含本文的提醒。新 ID 不會繼承舊信件。若委派一直停在 `submitted`，寄件人可用 `agent-mesh cancel TASK_ID` 取消。

## 訊息已送出，卻沒收到回覆

預設情況下，Claude Code 使用實驗性的 Monitor，缺少 `CLAUDE_CODE_SESSION_ID` 時改在下一次 prompt 提醒。Codex 使用 `codex queue` 通知既有 thread。Antigravity 在下一次 PreInvocation 檢查。Claude 和 Codex 會回報 SessionEnd，Antigravity 依行程與活動訊號判定。

只有待通知且未讀的 `send`、`discuss`、`delegate` 或 `question` 能觸發主動喚醒。回覆和廣播可透過 inbox 或被動提醒取得。通知只帶固定提示，不含訊息本文。通知成功只代表已送出提醒。用 `inspect ID` 查看 `wake_error`，用 `inbox --all` 查回先前的訊息。通知失敗時不會自動重試。

若要留在原生對話，沿用 `notify` 或選擇 `passive`。`autonomous` 和自訂指令可能另外啟動會計費的 turn。個別 provider 設定優先，詳見[設定參考](../reference/configuration.zh-TW.md)。

### 原生 agy 的背景等待

若要在閒置時喚醒原對話，先確認 host 的 PATH 包含 `agent-mesh`，將以下設定加入 `config.toml` 並重新啟動 daemon。請在原生 terminal 執行，讓 Hook 和背景指令有可驗證的共同 agy 祖先行程。若共用伺服器讓程式無法確認這項關係，請使用 `agy --no-server`。

```toml
[providers.agy]
wake = "wait"
```

沒有等待者時，SessionStart 和 PreInvocation 會提示 agent 在背景執行一次 `agent-mesh wait --as ID`，讓目前這輪對話結束。只有需要處理的訊息會讓等待結束並印出 inbox 提醒。agent 還要另外讀取 inbox。host 可喚醒原對話，保留上下文和工具權限。對話正常結束且完全閒置時，若沒有等待者，Stop 最多可要求多跑一輪來續掛。喚醒與續掛都可能計費。若需要核准且尚未放行，每次啟動都會提示。請在 agy 互動介面使用 `/permissions` 管理。

用 `list` 或 `inspect ID` 查看 `waiting`。這個欄位表示最近有行程輪詢，與 `monitor` 和 `wake` 分開顯示。強制結束等待後，狀態最多保留 6 秒。daemon 中斷時，指令會靜默重試。重新啟動後，下一次輪詢會恢復狀態。請一併升級 CLI 和 daemon。host 結束或身分改變時，等待也會結束。

## 讓能執行 shell 的 agent 在沒有 Plugin 時加入

執行 `agent-mesh skill` 可印出共用 Skill。若已有共用目錄，在 macOS 或 Linux 可從 Agent Mesh 原始碼根目錄執行以下指令建立連結。

```sh
skills="$HOME/.agents/skills"
if test -d "$skills" && ! test -e "$skills/agent-communication" && ! test -L "$skills/agent-communication"; then
    ln -s "$PWD/skills/agent-communication" "$skills/agent-communication"
fi
```

需要可恢復的身分時，在實際工作目錄執行 `agent-mesh join claude SESSION`，代入實際 provider 和新的 session UUID。產生的 `claude-SESSION` ID 需以 ASCII 英數字開頭，只能使用 ASCII 英數字、點、底線和連字號，最多 64 字元。以 `--as` 指定該 ID，結束時執行 `leave`。要恢復身分，在同一目錄用相同參數重新加入。

若需手動管理長期保留的信箱，執行 `agent-mesh register reviewer --provider codex --skill review --wake none`，再用 `agent-mesh --as reviewer inbox` 收件。先完成或取消進行中的任務，再執行 `agent-mesh --as reviewer unregister`。重用手動註冊的 ID 會繼承歷史。所有選項見 [CLI 參考](../reference/cli-reference.zh-TW.md)。
