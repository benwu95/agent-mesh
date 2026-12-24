# Agent Mesh CLI 參考
[English](./cli-reference.md) • [文件](../README.zh-TW.md) • [設定參考](./configuration.zh-TW.md)

```text
agent-mesh [GLOBAL OPTIONS] COMMAND [ARGS]
```

用 `agent-mesh --help` 列出指令，`agent-mesh COMMAND --help` 查看參數，`agent-mesh --version` 確認 CLI 版本。方括號表示選填參數。請使用 JSON 輸出中的完整 ID。

## 全域選項

| 選項 | 說明 |
| --- | --- |
| `--home DIR` | 覆寫 `AGENT_HOME`。每個私有目錄各有自己的 daemon、設定與資料庫。預設為 `~/.agent-mesh`。 |
| `--as ID` | 覆寫 `AGENT_ID`，以指定的本機 session 身分操作。請使用分配給該 session 的 ID。這個選項在同一個作業系統帳號內選擇寄件人。 |
| `--supervisor` | 以 supervisor 身分操作共享任務並回答提問，也就是指揮這些 session 的人。只能搭配 `timeline` 指令，以及 `question answer`、`question show` 和 `question list`。優先於 `AGENT_ID`，和 `--as` 同時指定會失敗。詳見[共享任務](#共享任務)與[提問](#提問)。 |
| `--no-start` | 若請求需要 daemon 但服務尚未啟動，指令會失敗。可搭配 `list` 查詢執行中的服務。 |
| `--json` | 以 JSON 輸出結果。`watch` 和 `start` 每個快照或事件各輸出一行 JSON。`skill` 和 `shell init` 回傳 JSON 字串。 |

指令失敗時將診斷資訊寫入 stderr，結束狀態碼為非零。一般 CLI 請求最多等候 daemon 60 秒。若無法確認是否已送達，重試前先查 `history` 或 `tasks`。

## 設定與 Plugin

| 指令 | 說明 |
| --- | --- |
| `setup [--scope S] [--notifications M] [--startup S] [--yes]` | 在 terminal 選擇 Plugin 和設定後確認。非互動環境省略 `--yes` 可預覽。加上 `--yes` 會直接套用設定，略過提示與 Plugin 選擇。 |
| `install PROVIDER... [--source DIR] [--yes]` | 預覽原生 Plugin 安裝指令。加上 `--yes` 會先檢查既有 marketplace 登記，再安裝或更新所選 Plugin。 |
| `uninstall PROVIDER... [--yes]` | 預覽移除指令。加上 `--yes` 會移除 Plugin，保留共用 CLI、設定與 inbox。 |
| `config` | 驗證 `config.toml`，顯示路徑、有效設定與已設定的 provider 名稱。 |
| `doctor` | 額外檢查 CLI 版本、可用的 provider 執行檔、目錄權限、daemon 連線與設定的 listener 是否缺少 token。檢查不會啟動 daemon。 |
| `skill` | 直接印出內建的 [agent-communication Skill](../../skills/agent-communication/SKILL.md)，無須連線至 daemon。 |

執行 `install` 或 `uninstall` 時，指定 `PATH` 中的一或多個 `claude`、`codex`、`agy`，或改用 `--all` 選取全部偵測到的 CLI。無法從 `available_cli` 或 `providers` 判定是否已安裝 Plugin。macOS 和 Linux 預設使用 GitHub，Windows 預設使用隨附的 `marketplace` 目錄。使用 `--source` 時請指定乾淨的打包目錄。詳見[升級指南](../guides/upgrading.zh-TW.md)。

```sh
agent-mesh install --all
agent-mesh setup --scope workspace --notifications notify --startup on-demand --yes
agent-mesh --json doctor
```

## Daemon 與 peer

| 指令 | 說明 |
| --- | --- |
| `daemon [--listen IP:PORT] [--public-url ORIGIN]` | 在前景執行。`--listen` 啟用 loopback HTTP 並覆寫 TOML 設定。請先設定 `AGENT_TOKEN`。`--public-url` 必須搭配 `--listen`，用來公告 reverse proxy 的 HTTPS origin。 |
| `stop` | 停止這個目錄的 daemon。請先等進行中的工作結束。 |
| `peer add ID URL [--token-env NAME]` | 透過 Agent Card URL 為 [A2A peer](../guides/a2a.zh-TW.md) 註冊本機別名。需要驗證時請指定 daemon 環境變數名稱，例如 `AGENT_PEER_RIGHT_TOKEN`。 |
| `peer remove ID` | 等送往該 peer 的任務全部結束後移除別名。 |

## Session 管理

| 指令 | 說明 |
| --- | --- |
| `register ID [--provider NAME]` | 在目前目錄註冊持久身分。provider 預設為 `manual`。無法從 `registered` 判斷行程是否仍在執行。 |
| `join PROVIDER SESSION` | 建立或恢復 `PROVIDER-SESSION`。再次加入時 provider、session 和工作目錄必須相同。 |
| `whoami` | 查看目前身分的註冊資訊。 |
| `heartbeat` | 更新在線狀態。`unknown` 可恢復上線。`offline` 的原生 session 須重新加入。 |
| `activity STATE [SUMMARY]` | 回報 `working`、`idle` 或 `unknown`。只有 `working` 可附上 1 至 160 個可列印字元的公開摘要。 |
| `leave` | 將已加入的 session 標為離線，保留 inbox。 |
| `unregister` | 停止接收寄給目前身分的訊息。請先完成收到的任務，或請寄件人取消。重新使用相同的手動註冊 ID 會沿用歷史紀錄。 |
| `wait --as ID` | 在身分相符的原生 host 等待一次，直到收到待通知且未讀的 `send`、`delegate`、`discuss` 或 `question`。印出 inbox 指示（`--json` 輸出含 `notice` 字串的物件），訊息維持未讀。daemon 中斷時靜默重試。host 結束或身分不符時停止等待。 |
| `monitor` | 在 `CLAUDE_CODE_SESSION_ID` 指定的 Claude Code session 監看 inbox 通知。 |
| `start PROVIDER [--acp] [--headless]` | 在前景啟動新的 [Managed Agent](../guides/managed-agents.zh-TW.md)。可選 `agy`、`claude`、`codex` 或 `copilot`。若信任支援 `NAME acp` 的自訂執行檔，可用 `start NAME --acp`。`--headless` 會忽略 stdin。 |
| `shell init SHELL [--provider NAME]` | 印出 `bash`、`zsh` 或 `powershell` 函式，不修改啟動檔。可指定一個或套用到全部四個內建 CLI。只有不帶參數時才會呼叫 `start`。 |

若要讓 agy 提示啟動，請將 CLI 加入 PATH 並設定 [wait adapter](./configuration.zh-TW.md#喚醒設定)。如果需要核准且尚未放行，每次啟動都會提示。請在 agy 互動介面使用 `/permissions` 管理。喚醒與 Stop 額外要求的一輪續掛都可能計費。用 `list` 或 `inspect` 查看 `waiting`。

Session ID 和 peer 別名的第一個字元必須是 ASCII 英文字母或數字。總長度上限為 64 個字元，限 ASCII 英文字母、數字、點、底線及連字號，包含 `join` 的 provider 前綴。`remote` 是保留的 provider 名稱。

`register` 和 `join` 都可重複使用 `--skill NAME` 宣告 Skill，也接受 `--wake NAME` 與 `--target VALUE`。除了內建的 chat，Agent Card 只列出明確宣告的 Skill。各種 target 的限制見[喚醒設定](./configuration.zh-TW.md#喚醒設定)。

## 探索

| 指令 | 說明 |
| --- | --- |
| `list` | 列出目前身分可見的有效 session 與 peer。未指定身分時列出全部有效登記。在線狀態與活動判讀見 [Session 指南](../guides/sessions.zh-TW.md)。 |
| `inspect ID [--repo REPO [--provider NAME]]` | 查看單一有效身分或 peer 的 Agent Card。指定 repo 時只查本機 session。 |
| `discover [--repo REPO] [--provider NAME]` | 列出本機尚未配對的 provider 行程。這些行程只是候選對象。Windows 無法取得其工作目錄，使用 `--repo` 會排除這些行程。 |
| `watch [--once]` | 每秒顯示這個目錄內所有成員的活動，按 Ctrl-C 結束。`--once` 只顯示一次快照。JSON 最多包含最近 25 則訊息與 10 件任務，儀表板各顯示最多 6 筆。 |

`list` 接受 `--repo REPO`、`--provider NAME` 和 `--skill NAME`。Skill 以完整名稱比對宣告或探索到的項目。跨工作目錄查詢本機紀錄時，`--all`、`--offline`、`--unknown` 三者擇一，結果不含 peer。`--all` 包含已停用的身分。

`list --activity STATE` 接受 `working`、`idle`、`away` 或 `unknown`。即使搭配 `--all` 也只篩選有效的本機 session。不能搭配篩選在線狀態的 `--offline` 或 `--unknown`。

## 訊息與討論

收發訊息與操作任務前先指定 `--as ID` 或 `AGENT_ID`。本文須含非空白字元，最多 65,536 個 UTF-8 位元組。整筆本機請求序列化後含結尾換行最多 128 KiB。

| 指令 | 說明 |
| --- | --- |
| `send TO TEXT` | 直接傳送訊息。保留回傳的 `id` 以便查詢回覆。寄給遠端 peer 時會建立任務。 |
| `discuss TO TEXT` | 與一個本機 session 開始私下討論。 |
| `follow-up RECEIVED_ID TEXT` | 用尚未回覆的討論訊息 ID 與原寄件人繼續討論。 |
| `reply RECEIVED_ID TEXT` | 用 inbox 收到的訊息 ID 回覆訊息或提問、結束討論或完成委派。 |
| `replies MESSAGE_ID` | 依時間從舊到新列出自己所寄訊息的直接回覆，保留已讀狀態。沒有回覆時 JSON 回傳 `[]`。ID 不存在或寄件人不符時回報 `unknown sent message`。 |
| `thread MESSAGE_ID` | 任一參與者可用討論中的任一訊息 ID 依序查看完整討論。 |
| `broadcast TEXT` | 通知其他可見且有效的本機 session。廣播與回覆都不會觸發主動喚醒。 |
| `inbox [--peek] [--all]` | 從最舊的未讀訊息開始讀取並標為已讀。`--peek` 保留未讀與任務狀態。`--all` 包含已讀訊息。 |
| `history` | 顯示最近 100 則收發訊息，最新的在前。 |

### 依 worktree 選擇收件人

`send`、`discuss` 和 `delegate` 也接受 `--repo REPO [--provider NAME] [TO] TEXT`。指定區分大小寫的 worktree 根目錄完整名稱，或該目錄內的路徑。投遞時先確認唯一的 checkout，才依 provider 篩選。遇到同名 checkout 請改用路徑。省略 `TO` 時，排除自己後必須只有一個符合條件的有效本機身分。找不到時不會另啟 agent。

```sh
agent-mesh list --repo api --provider codex
agent-mesh --as writer --json send --repo api --provider codex 'What is the page size limit?'
agent-mesh --as writer --json replies MESSAGE_ID
```

若可恢復的本機 session 為 `offline` 或 `unknown`，須明確指定 ID，也可同時指定 `--repo`。`delivery = queued` 與 `recipient_status` 只表示已儲存。已取消註冊的 ID 與已終止的 `start` 行程無法接收離線留言。

## 任務

| 指令 | 說明 |
| --- | --- |
| `delegate TO TEXT` | 委派工作並回傳任務。本機 `id` 就是原訊息 ID。 |
| `tasks` | 列出最近 100 件收到與送出的任務，最新的在前。 |
| `status TASK_ID` | 寄件人與收件人都可查看狀態與結果。本機任務為 `working` 時，`questions` 會列出未結的[提問](#提問)。 |
| `cancel TASK_ID` | 只有寄件人可取消尚未結束的任務。遠端任務須等 peer 分配 ID 後才能向對方要求取消。 |

本機委派的初始狀態為 `submitted`。讀取 inbox 時若未指定 `--peek`，待處理的委派會轉為 `working`。回覆後狀態為 `completed`。Managed Agent 結束時，尚未完成的收件任務會標為 `failed`。遲到的回覆無法覆寫 `canceled`，取消也無法撤銷已執行的外部操作。

### 提問

`working` 狀態的本機委派，受派者在完成前需要某個事實或決定時，可以提問。提問屬於該任務，任務維持 `working`。提問在回答者回答、發問者撤回或任務結束之前都是未結。一個任務可以同時有多個未結的提問。Managed Agent 不能提問，也不能回答；遠端 peer 的任務不接受提問。CLI 和 daemon 都必須支援提問。舊版 daemon 會回報 `unknown operation`。

| 指令 | 作用 |
| --- | --- |
| `question ask TASK_ID TEXT [--respondent ID]` | 針對指派給你的任務提問。預設由委派者回答；`--respondent` 可指定該委派所屬共享任務目前的參與者，或 `'@supervisor'`。回傳這則提問，其 `id` 也是回答者收到的訊息 ID。 |
| `question answer QUESTION_ID TEXT` | 回答指定由你回答的提問。`reply QUESTION_ID TEXT` 效果相同。 |
| `question withdraw QUESTION_ID` | 關閉你提出且尚未結束的提問。 |
| `question show QUESTION_ID` | 顯示一則提問，限發問者、回答者或該任務的委派者。不會變更訊息、任務或在線狀態。 |
| `question list [--assignment TASK_ID] [--open] [--limit N] [--page TOKEN]` | 列出你提出或指定由你回答的提問，從最新的開始，回傳 `questions` 與 `next`。`--assignment` 讓任務的委派者與受派者列出該任務的所有提問。`--open` 只保留 `working` 任務中未結的提問。不會變更訊息、任務或在線狀態。 |

提問包含 `id`、`task_id`、`timeline_id`、`asker`、`respondent`、`requester`、`text`、`state`、`reply_id` 與 `created`。`state` 為 `open`、`answered`、`withdrawn` 或 `closed`。委派屬於共享任務時會有 `timeline_id`，`reply_id` 則是帶回答案的訊息 ID。

**提問。** 回答者會收到一則 `question` 類型的訊息。它的 inbox 項目帶有 `task_id` 與 `question_state`，在共享任務中還有 `timeline_id`。提問和 `send` 一樣會觸發主動喚醒，依回答者自己的喚醒設定進行；回答者離線時，提問會先保存，並回報 `delivery = queued`。回答者可以和發問者在不同的 checkout 工作。回答者讀過提問後，不會再有喚醒或提醒。請用 `question list --open` 找回它。任務的委派者與受派者也可以查看 `status TASK_ID` 的 `questions`，其中最多列出 100 則未結的提問，從最新的開始。`question ask` 接受 `--event-id UUID`，未指定時會自動產生，這個 ID 就是提問的 ID。用相同 ID 和相同參數重試，會取得同一則提問並附上 `duplicate`；相同 ID 搭配不同參數則會失敗。

**回答。** 以回答者的第一個回答為準。提問變為 `answered`，發問者會收到一則 `reply`，其 `reply_to` 是提問的 ID。可用 `replies QUESTION_ID` 或在 inbox 讀取。回答不會觸發主動喚醒；和其他回覆一樣，只有被動提醒會通知它。重複相同的回答，會取得同一則提問並附上 `duplicate`。不同的回答會失敗；由其他 session 回答，或回答 `withdrawn` 或 `closed` 的提問也會失敗。任務完成、失敗或取消時，其中未結的提問都會關閉。

**在共享任務中。** 已記錄委派的提問會成為 `question` 事件，內含 `text` 與 `to`，並在 `reply_to` 指向該委派的事件。`timeline read` 會回報它目前的 `question_state`。回答會成為 `question-answered` 事件，內含回答的完整 `text` 與 `reply_id`；撤回會成為 `question-withdrawn` 事件。所有參與者都讀得到，因此提問和回答都不要包含參與者不該看到的內容。對已記錄回答的回覆會記錄為 `reply`。隨任務結束而關閉的提問不會產生事件，提問事件也不會計入 `timeline work`。共享任務以外的提問與回答不會記錄在任何 timeline。

**Supervisor。** `--respondent '@supervisor'` 會向共享任務的 supervisor 提問。這不會為 supervisor 儲存訊息，也不會觸發喚醒。當事人用 `--supervisor question list --open` 找到提問，再用 `--supervisor question answer QUESTION_ID TEXT` 回答。發問者會在 inbox 收到寄件人為 `@supervisor` 的回覆，且不能再回覆它。這類提問沒有存成訊息，因此 `replies` 不接受它的 ID；`question show` 的 `reply_id` 會指出回答。`'@supervisor'` 請加上引號，因為 PowerShell 會把未加引號的 `@name` 當成 splat。

**分頁。** `question list` 的 `--limit` 可設為 1 到 100，預設 100。只要有 `next`，就用相同的 limit 和篩選條件把它傳給 `--page`。Token 只適用於產生它的讀取者、limit 和篩選條件。第一頁之後才提出的提問不會出現在後續頁面。

### 共享任務

加上 `--objective` 或 `--timeline` 的 `send`、`discuss` 或 `delegate` 屬於共享任務。訊息照常送到收件人的 inbox，任務也會記錄全文，所有參與者都看得到。參與者是本機 session，再加上 supervisor。CLI 和 daemon 都必須支援共享任務。舊版 daemon 會回報 `unknown operation`，不會投遞任何內容。

| 指令 | 說明 |
| --- | --- |
| `send\|discuss\|delegate TO TEXT --objective GOAL [--evidence TEXT] [--audience ID]...` | 開啟共享任務並送出第一則訊息。參與者包含你、收件人、每個 `--audience` ID 和 supervisor。除了訊息或任務，也會回傳 `timeline_id` 與 `event_id`。 |
| `send\|discuss\|delegate TO TEXT --timeline TIMELINE_ID` | 在自己參與的任務內傳送。收件人若還不是參與者，被指名時就會加入。 |
| `timeline open GOAL [--evidence TEXT] [--audience ID]...` | 不送訊息，直接開啟共享任務。僅限 supervisor。 |
| `timeline list [--limit N] [--page TOKEN]` | 列出自己目前參與的共享任務，最新的在前，回傳 `timelines` 與 `next`。 |
| `timeline read TIMELINE_ID [--limit N] [--page TOKEN]` | 從舊到新顯示參與者與事件。`--limit` 預設 50。不會改變訊息、任務或在線狀態。 |
| `timeline work TIMELINE_ID [--limit N] [--page TOKEN]` | 列出任務內的委派及其結果與最新的 review，未解決的在前。不會改變訊息、任務或在線狀態。 |
| `timeline note TIMELINE_ID TEXT [--reply-to EVENT_ID] [--assignment TASK_ID]` | 分享文字，不寄送訊息也不喚醒 agent。`--assignment` 用來為自己所接的委派再記錄一筆結果。 |
| `timeline review TIMELINE_ID TEXT --decision accepted\|changes-requested --reviewed EVENT_ID...` | 對任務內 1 到 64 個事件記錄決定，不寄送訊息也不喚醒 agent。僅限 supervisor。 |
| `timeline add TIMELINE_ID ID` | 新增參與者。也接受 `--repo REPO [--provider NAME] [ID]`，規則同上述 worktree 選擇方式。 |
| `timeline remove TIMELINE_ID ID` | 結束參與者的存取。先前的事件仍保留作者。請先完成或取消對方尚未結束的委派。 |

**任務記錄的內容。** 帶有上述任一旗標的訊息會成為 `send`、`discuss` 或 `assignment` 事件，內含 `text` 與 `to`。對已記錄訊息的 `reply` 或 `follow-up` 會自動記錄為 `reply` 或 `discuss`。完成委派的回覆，以及 Managed Agent 失敗或停止時的結果，會記錄為 `outcome`。回覆者即使在收到訊息後被移除，回覆仍會記錄。被移除的提問者仍會在 inbox 收到回覆。同一組 session 之間未帶旗標的訊息不屬於任務，舊版儲存的委派也不會記錄回覆。已記錄訊息的 inbox 項目會帶有 `timeline_id`。已記錄委派的[提問](#提問)及其回答也會一併記錄。

每個事件都有 `author`，以及值為 `session` 或 `supervisor` 的 `author_type`。參與者看得到自己參與期間記錄的事件，因此較晚加入的 session 需要在指名它的訊息裡取得背景。離線的參與者仍可讀取，但要重新加入才能寫入。取消註冊會結束存取，重新註冊同一個手動 ID 則會恢復。

**參與者。** 任何參與者都能新增 session，方式是 `timeline add` 或直接指名它。只有開啟任務者可以移除參與者，且開啟者必須留下。`delegate` 接受 `--brief TEXT`，作為委派在工作清單中的簡短標籤。目標、佐證和標籤各自最多 4,096 個位元組，`--audience` 最多 64 個 ID。

**Supervisor。** 每個 home 有一位 supervisor，也就是指揮這些 session 的人。它透過 `--supervisor` 操作，不需要註冊，並參與這個 home 的所有共享任務，包含這個版本之前儲存的任務。它可以讀取、註記、新增參與者、移除自己所開任務的參與者、開啟任務、review，並回答向它提出的[提問](#提問)。它沒有 inbox，因此不會是收件人或受派者，唯一會寄出的訊息是對提問的回答。`timeline`、`question answer`、`question show` 和 `question list` 以外的指令都會拒絕這個旗標。`--supervisor` 和 `--as` 一樣，只是同一個作業系統帳號內的身分標示。Review 不能證明有人核准過任何事。

**工作清單。** `timeline work` 回傳 `timeline`、含 `assignments` 與 `unresolved` 的 `counts`，以及每件委派一筆資料：`task_id`、`event_id`、`requester`、`assignee`、`brief`、`state`、`outcome_count`、最新的五筆 `outcomes`、指名該委派或其結果的最新 `review`，以及 `unresolved`。不論狀態為何，委派在該 review 為 `accepted` 且之後沒有新結果之前，都算未解決。清單不會表示任務已完成。每筆結果和 review 都帶有 `summary`，取文字的第一個非空白行並截至 160 個字元，因此回覆請以一行結論開頭。未指定 `--brief` 時，標籤是指示內容的摘要。

**分頁。** `--limit` 可設為 1 到 100，`timeline list` 與 `timeline work` 預設 100。只要有 `next`，就用相同的 limit 把它傳給 `--page`。Token 只適用於產生它的指令、讀取者和 limit；對 `read` 和 `work` 還必須是同一個任務，且讀取者持續是參與者。`timeline read` 與 `timeline work` 以第一頁看到的內容為準：`work` 後續各頁沿用當時的標記、結果、review 和計數，狀態則顯示目前的值。在 `timeline list` 第一頁之後開啟的任務不會出現在後續頁面。

所有寫入指令都接受 `--event-id UUID`。未指定時，CLI 會自動產生，並在送出前顯示於 stderr。用相同 ID 和相同參數重試，會取得原本的結果並附上 `duplicate`。相同 ID 搭配不同參數則會失敗，改用另一種方式選擇同一位收件人也算不同參數。以 `--repo` 路徑重試時，該 checkout 必須還在。若已刪除，請用 `tasks` 或 `timeline list` 找回任務。
