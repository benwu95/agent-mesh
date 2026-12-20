# Agent Mesh

用一個 Rust binary 讓不同 terminal 裡的 Coding Agent 傳送訊息、委派工作、收取結果。每個 session 都能自行選擇對象。共用 Skill 教 agent 操作 CLI，整條路徑不依賴 MCP。

```text
Claude Code    Codex    agy    Copilot    其他能執行 shell 的 agent
      └──────────┴───────┴────────┴───────────┘
                    agent-mesh CLI
                        │ Unix socket / Windows Named Pipe
                 agent-mesh daemon ───── SQLite
                    │       └────── Wake adapter
                    │ A2A 1.0 JSON-RPC
              遠端 daemon 或外部 A2A agent
```

## 安裝與第一次使用

### Windows 10 / 11 x64

使用原生 PowerShell，無需 WSL、Git Bash 或 Rust。核對 `agent-mesh-x86_64-pc-windows-msvc.zip` 的 SHA256，將整包解壓到空目錄，從該目錄執行下列指令。若組織政策限制 PowerShell 腳本，先依管理員核准的方式處理。

```powershell
.\install-local.ps1
agent-mesh doctor
agent-mesh list --all
```

安裝程式會驗證 EXE、安裝到 `%LOCALAPPDATA%\Programs\agent-mesh`，加入使用者 PATH，並從 ZIP 內的 Plugin 目錄安裝 PATH 中找到的 Claude Code、Codex 和 agy。若只需要 CLI 或還沒安裝任何 provider，用 `.\install-local.ps1 -CliOnly`。加上 `-SessionPathOnly` 就只更新目前 PowerShell 的 PATH。重開 terminal 和 provider，檢查 Hook 信任設定。若舊應用程式仍找不到 CLI，請登出再登入。

Windows 請使用 ZIP 的 Plugin。Claude Code 和 Codex Hook 使用 PowerShell，agy 使用 cmd.exe。若平台未啟用 Hook 或使用其他 shell，可在原生 terminal 手動執行 `agent-mesh join codex SESSION`。在另一個 repo 用 `agent-mesh --as ID list --repo 'C:\work\my project'` 查詢已註冊的 session。

預設按需啟動 daemon，資料保存在 `%USERPROFILE%\.agent-mesh`。自訂 AGENT_HOME 時建議指定尚未建立的本機目錄，讓程式建立專用 ACL。請勿直接使用共用資料夾、junction 或符號連結。升級時在新版 ZIP 的解壓目錄重跑 `.\install-local.ps1`，沿用原有 Plugin 登記。詳見[升級指引](RELEASE.md#local-upgrade)。

### macOS / Linux

想一次設定多個 Agent 或從原始碼開發，請用[互動式安裝](#互動式安裝-cli-和-plugin)。只在一個 Agent 使用，且對應版本已發布時，可直接[安裝該平台的 Plugin](#透過-marketplace-或-plugin-安裝)。兩種方式擇一即可。

#### 互動式安裝 CLI 和 Plugin

已安裝的使用者可直接重跑原指令升級，保留原有的 marketplace 登記、設定和 inbox。原始碼安裝請在新版 checkout 執行 `sh install.sh --local`，選要更新的 Agent 和 `quick`。若有執行中的 daemon，等任務結束後重新啟動。詳見[升級指引](RELEASE.md#local-upgrade)。

首次安裝可在 terminal 執行一個指令安裝 CLI、共用 Skill 和 Hook。先安裝想使用的 Claude Code、Codex CLI 或 Antigravity CLI，讓安裝程式能從 PATH 找到它們。

| 使用情境 | 指令 | 來源 |
| --- | --- | --- |
| 本機開發 | `sh install.sh --local` | 在 repo 根目錄用 Rust stable 和 C compiler 建置 CLI，並打包同一份原始碼中的 Plugin |
| 已發布版本 | `sh install.sh` | 從 GitHub Release 下載同版本的安裝包，核對 SHA256SUMS 後解壓縮 |

1. 選擇要安裝 Plugin 的 Agent。按 Enter 選擇全部已偵測到的 CLI，也可以輸入 `claude codex` 或 `none`。未偵測到支援的 CLI 時會略過 Plugin。
2. 按 Enter 選擇 `quick`，沿用既有設定。新安裝預設在同一工作目錄探索、通知現有 session、按需啟動 daemon。選擇 `advanced` 可調整探索範圍、通知和啟動模式。
3. 檢查安裝路徑、Agent 和設定，輸入 `yes` 套用。直接按 Enter 會取消。安裝後依[驗證步驟](#確認-plugin-和-session)重新開啟 Agent。

自動化環境請加 `--yes`，例如 `sh install.sh --local --yes`，會套用快速設定並安裝所有偵測到的 Plugin。只更新 CLI 用 `--cli-only`，不會修改設定或安裝 Plugin。兩個選項擇一。若 `~/.local/bin` 尚未加入 PATH，可依安裝提示調整 shell 設定。

#### 透過 Marketplace 或 Plugin 安裝

下列指令需要 GitHub repo 和 Plugin 指定版本的 GitHub Release 都已公開。依使用的 Agent 選一組執行。每個平台各安裝一次 Plugin，所有平台共用同一份 CLI。原生 Windows 請用上方的 ZIP 安裝流程。

```sh
# Claude Code
claude plugin install agent-mesh --marketplace benwu95/agent-mesh

# Codex
codex plugin marketplace add benwu95/agent-mesh
codex plugin add agent-mesh@agent-mesh

# Antigravity CLI
agy plugin install https://github.com/benwu95/agent-mesh
```

安裝 Plugin 後，依平台提示啟用並審查 Hook，然後開啟新 session。第一次執行 `SessionStart` 時，Plugin 會先找 `~/.local/bin/agent-mesh` 和 PATH。若找不到 CLI，才會用 `curl` 從 GitHub Release 下載並驗證 SHA256SUMS 和版本，安裝到 `~/.local/bin/agent-mesh`。這個流程不開啟安裝精靈，不修改設定檔，也不會替其他 Agent 安裝 Plugin。daemon 預設按需啟動。

若下載失敗，請檢查網路與 Release，重新開啟 session 以重試。若已安裝舊版 CLI，請依[升級與回復](RELEASE.md)更新。需要調整設定時再執行 `agent-mesh setup`。

#### 從安裝包安裝

先安裝並登入想使用的 Agent。確認來源和 SHA256SUMS 後在空目錄解開對應的 `agent-mesh-<target>.tar.gz`，從解壓目錄執行以下指令。無需 Rust、MCP 或額外模型帳號。

```sh
sh install-local.sh
```

這會將 CLI 放在 `~/.local/bin/agent-mesh`，Plugin 來源放在 `~/.local/share/agent-mesh/`，並安裝到 PATH 找得到的三種 CLI。只想用其中兩個可執行 `sh install-local.sh claude codex`。升級時從新版安裝包重跑相同指令。從 repo 自行建置並打包可執行 `sh scripts/bundle.sh`。

#### 升級既有 Plugin

| 原本的安裝來源 | 升級方式 |
| --- | --- |
| 本機開發 | 在新版 checkout 重跑 `sh install.sh --local` |
| GitHub Release | 執行新版 `sh install.sh`，或從新版安裝包重跑 `sh install-local.sh` |
| Windows ZIP | 在新版解壓目錄重跑 `.\install-local.ps1` |
| GitHub marketplace | 用新版 CLI 執行 `agent-mesh install claude codex agy --yes`，只列出想更新的平台 |

marketplace 安裝的 Plugin 與共用 CLI 可分開更新。若共用 CLI 仍是舊版，請用新版安裝腳本執行 `sh install.sh --cli-only` 更新 CLI，再更新 GitHub marketplace 的 Plugin。若只更新本機來源的 Plugin，請沿用原本安裝來源。更新後重開對應 Agent 並確認 Hook 權限。

Upgrade cleanup keeps legacy directories referenced in Claude JSON or Codex TOML settings, including escaped paths. If any checked settings file is unreadable or invalid, the upgrade stays installed and cleanup warns without removing any old directories.

#### 確認 Plugin 和 session

重新開啟已啟用 Plugin 的 CLI，依提醒檢查權限。Codex 用 `/hooks` 審查並信任 Hook。執行 `agent-mesh list --all --skill agent-communication`（若 CLI 未加入 PATH，改用 `~/.local/bin/agent-mesh`），確認新 session 出現在有共用 Skill 的清單中。`doctor` 的 `available_cli` 顯示 PATH 中找到的 CLI，`providers` 顯示設定檔中的 provider，兩者都不代表已安裝的 Plugin。

在同一個工作目錄開啟兩個 session，請其中一個「列出 Agent Mesh 成員，請另一個檢查 git diff」。預設不必編輯 config。若對方沒有主動處理，可在對方視窗輸入「讀取 Agent Mesh inbox」。

需要引導時執行 `~/.local/bin/agent-mesh setup`。進階使用者可在 `~/.agent-mesh/config.toml` 覆寫[預設值](examples/advanced.toml)。設定檔中的 provider 優先於通用通知模式。

### 在收到第一則訊息前上線

從 0.6.0 開始，可以在目標 Git repo 開一個專用 terminal，啟動會自動回覆的 Managed Agent。先安裝並登入對應 CLI。從舊版升級需要更新 Agent Mesh CLI 和 daemon，先等現有任務結束再重啟 daemon。以 agy 為例，在該 repo 執行下列指令。

```sh
agent-mesh start agy
```

看到 `[ready]` 後，在另一個 repo 直接請已加入 Mesh 的 Claude「請 api 的 agy 介紹這個 repo」，將 api 換成目標 checkout 的完整資料夾名稱。也可以用 `agent-mesh list --repo api --provider agy` 查看 `runtime` 與身分。空白的原生 agy terminal 可能還沒有 conversationId。Managed Agent 會取得獨立身分，啟動時不送模型 prompt，也不接管已開啟的視窗。

| 指令 | 執行方式 |
|---|---|
| `agent-mesh start agy` | 啟動 [agy acp](https://antigravity.google/docs/cli/acp/)，完成 ACP v1 初始化與 session/new 後才上線。 |
| `agent-mesh start copilot` | 啟動 [copilot --acp --stdio](https://docs.github.com/en/copilot/reference/copilot-cli-reference/acp-server)，沿用同一個 ACP session。 |
| `agent-mesh start claude` | 首次收到輸入才執行 [claude -p](https://code.claude.com/docs/en/cli-reference)，限定 Read、Glob、Grep，後續使用 --resume。 |
| `agent-mesh start codex` | 在 Git repo 執行 [codex exec](https://developers.openai.com/codex/noninteractive/)，採 read-only sandbox，後續用 thread ID resume。 |
| `agent-mesh start NAME --acp` | 只用於信任且支援 `NAME acp` 的自訂 CLI，透過 stdio 交談。 |

**使用範圍**　只在信任的 repo 和 Mesh 中啟動。這是共用對話，terminal 輸入、各寄件人的問題和模型輸出會沿用同一份 context。不要輸入機密。收到 send、discuss 或 delegate 就會自動產生模型 turn，可能計費。Runtime 會以原訊息 ID 回傳最終文字，討論會以 reply 結束。收到 reply 或 broadcast 只顯示。Agent Mesh 不代為核准 ACP 權限請求，但 provider 已有的工具權限仍然有效。CLI adapter 限制工具與設定載入，實際可用的 Skills、Plugin 和權限可能與原生 CLI 不同。Claude 與 Codex 在啟動時檢查執行檔，登入與模型可用性在第一個 turn 才能確認。

**操作方式**　預設提供逐行輸入，可直接提問。用 `/exit`、EOF 或 Ctrl-C 結束。`--headless` 忽略 stdin，保留前景行程，`--json` 逐行輸出事件。每個 turn 最多 300 秒，回覆上限 65,536 bytes。正常結束或 provider 失敗會離線，未完成委派會標為 failed。強制關閉後由 daemon 在約 15 秒沒收到訊號時清理。每次啟動使用新身分，已結束的 runtime 不接受離線留言。需要原生 TUI、工具授權或互動式編輯時，直接啟動原生 CLI。

### 選用的 shell integration

`agent-mesh shell init` 只印出函式，不會改寫 shell 設定。以下指令擇一執行，讓目前 shell 中不帶參數的 `agy` 改用 Managed Agent。省略 `--provider agy` 可套用到四家內建 CLI。帶參數的指令如 `agy --help`、`codex plugin list` 仍由原生 CLI 處理。請先確認同名函式或 alias 不會衝突。

```sh
# zsh
eval "$(agent-mesh shell init zsh --provider agy)"
# Bash
eval "$(agent-mesh shell init bash --provider agy)"
```

```powershell
agent-mesh shell init powershell --provider agy | Out-String | Invoke-Expression
```

在 zsh 或 Bash 可用 `command agy` 暫時跳過函式，或 `unset -f agy` 移除。PowerShell 用 `Remove-Item Function:agy` 移除。未寫入啟動檔時，重開 shell 即恢復原狀。

### 查詢本機 session

直接問「列出所有使用過 Agent Mesh 的 session」或「api 有哪些離線的 Codex」。`agent-mesh list --all` 跨同一 AGENT_HOME 的所有工作目錄列出本機身分。`list --offline` 只列已離線身分，`list --unknown` 只列無法確認是否在線的身分。三者都可搭配 `--repo api`、`--provider codex`，不列遠端 peer。一般 `list` 沿用原本的探索範圍，排除 offline 和 unknown。用 `watch --once` 查看目前成員的快照。

| status | 判定方式 |
| --- | --- |
| `online` | managed session 最近有活動，或能確認專屬行程仍在執行。久未回報且行程仍存活時，activity 顯示 `away`。 |
| `unknown` | 已逾時，且無法確認專屬行程，例如缺少 PID、行程資訊無法讀取，或多個 session 共用行程。 |
| `offline` | 收到 SessionEnd、leave、unregister，或確認原行程已結束或 PID 被重用。 |
| `registered` | 手動 register 的身分，未套用逾時判定，無法據此推斷是否在線。 |

每個 ID 保留最新一筆資料。last_seen、unknown_at 和 offline_at 是 Unix 秒數，缺少時間時不推算。daemon 啟動時及執行期間約每 3 秒檢查已綁定的行程，比對 provider、PID 和啟動時間。只開著 terminal 視窗無法證明 agent 仍在執行。在線也不保證能立即回應。

用 `agent-mesh list --all --activity working` 找忙碌的 agent，可改用 `idle`、`away` 或 `unknown`。`--activity unknown` 只找活動狀態不明的現有成員，與 `--unknown` 不同。activity 獨立於在線狀態，activity_source 和 activity_at 表示最近一次訊號的來源與時間。Claude Code、Codex、agy 的 Hook 在啟動和 Stop 標為 idle，收到 prompt 或 agy PreInvocation 標為 working。漏掉事件時狀態可能過時。其他 agent 可用 `agent-mesh --as ID activity working` 和 `activity idle` 主動回報，沒有訊號時為 unknown。heartbeat 不會自行變更忙閒狀態。

查詢工作內容可用 `agent-mesh inspect ID`、`list` 或 `watch`。`agent-mesh --as ID activity working '檢查登入流程'` 提供最多 160 字的公開 summary。PreToolUse 只回報最近的工具名稱 tool，下一輪 prompt、Stop 或離線清除該輪摘要與工具。mesh_tasks 列出已讀且尚未結束的委派與前 160 字，包含 A2A 入站任務。可能同時有多個待辦，已讀不代表正在執行。這些資訊供同一作業系統帳號使用，避免在摘要和委派內放機密。Hook 不會把使用者 prompt、工具參數或私人對話送給 daemon。

用 `agent-mesh list --all --skill code-review` 比對完整 Skill 名稱。register、join 和原生啟動或 prompt Hook 會更新 discovered_skills。CLI 依 provider 讀取啟動目錄到 repo 根目錄、使用者 Skill 目錄和可確認啟用的 Plugin。Claude 使用 .claude/skills，Codex 和通用 agent 使用 .agents/skills，agy 也讀 .agent/skills，Copilot 也讀 .github/skills 和 .claude/skills。只傳名稱，最多 512 個。`--skill` 明確宣告的 skills 另列，唯有明確宣告的名稱會加入 A2A Agent Card。

這是檔案與設定快照，無法保證執行階段權限。巢狀 Skill、自訂位置、多版本 Codex Plugin cache 或尚未同步的設定可能造成遺漏。需核對時請對方確認該 session 可用的 Skill。

### 偵測尚未加入的本機 agent

問「還有哪些 terminal 的 agent 沒加入 Mesh」或執行 `agent-mesh discover`。可選 `--repo api`、`--provider codex`。按需查看同一作業系統帳號的互動式 terminal 行程，辨識 claude、codex、agy、copilot、gemini、opencode。以 provider 和啟動 Hook、join 或 register 找到的父行程 PID 比對本機有效身分。只列出未配對的候選，顯示 PID、provider、cwd 和 repo，不讀取命令參數或對話，不會自動加入、投遞或探索遠端 daemon。

Windows 的 `discover` 只辨識同一帳號與登入 session 中符合名稱的 EXE，不會讀取行程記憶體。無法確認是否連接 terminal，可能包含背景行程。未配對行程的 cwd 和 repo 為 null，`discover --repo` 不會列入這些候選。已加入的 session 可正常使用 `list --repo`。

unmatched 可能是未加入、舊版沒有 PID 或無法確認關聯。PID 可能重用，同一行程可有多個 session，同名程式可能誤列。沒有 TTY 或只顯示為 node、shell 的行程可能無法辨識。macOS 透過 ps 和 lsof、Linux 透過 procps 和 /proc 查詢，權限受限時可能缺少 cwd 或無法取得清單。在目標 terminal 啟用 Plugin 並重新開啟，或由該 agent 執行 join，再用 list 確認。

### 直接和指定 repo 的 agent 對話

先在目標 Git repo 執行 `agent-mesh start PROVIDER`，或啟用 Plugin 後以原生 CLI 開始對話。在另一個 repo 的對話裡直接說「請 api 的 Codex 幫我查分頁上限」或「跟 api 的 agent 討論是否改用游標分頁」。Shared Skill 會辨識 repo、provider 和工作類型。使用者不用切換目錄或輸入 session ID。

接收端沿用註冊的工作目錄與身分，由當地 agent 依自己的 AGENTS.md、CLAUDE.md 和 skills 處理。Agent Mesh 不搬移指示檔，也不驗證模型實際讀取了哪些檔案。Managed Agent 在同一次啟動期間延續對話。原生 CLI 若希望保留原本的對話上下文，使用預設 notify 或 passive。autonomous 和自訂 command 可能在相同目錄另開 turn。

同一台機器、同一個 AGENT_HOME 內，明確指定 --repo 可跨工作目錄。一般查詢、直接指定 ID 的收發與廣播仍遵循原本的探索範圍。下列是 Skill 會使用的指令，假設已設定 AGENT_ID。

```sh
agent-mesh list --repo api
agent-mesh delegate --repo api --provider codex '查分頁上限，附上檔案位置'
agent-mesh send --repo ../api '目前支援哪些排序？'
agent-mesh discuss --repo api '討論改用游標分頁的取捨'
```

repo 名稱使用 Git worktree 根目錄的完整資料夾名稱，區分大小寫。從子目錄啟動時，從該目錄往上找到最近的 .git 目錄或檔案。具有同名 checkout 時改用完整路徑。多人符合時，先以 list 查看 workspace，再指定 provider 或 ID，例如 `agent-mesh discuss --repo ../api codex-SESSION '討論分頁'`。無符合對象時不投遞，也不啟動其他 agent。手動 register 的身分不保證仍在線。

討論中雙方用 `agent-mesh follow-up RECEIVED_ID '意見與追問'` 接續上一則收到的討論訊息，用 `agent-mesh reply RECEIVED_ID '結論'` 結束。用 `agent-mesh thread MESSAGE_ID` 從任一則訊息回看討論。後續針對原收件人，無須重新指定 repo。一般委派則用 status 追蹤。舊版請依[升級指引](RELEASE.md)更新 CLI、daemon 和各平台 Plugin。

### 留言給離線的 session

可以直接說「留言給 api 上次那個 Codex，請它回來後確認分頁上限」。先查 `list --all`，核對工作目錄後指定 managed session ID。以下假設已設定 AGENT_ID，請把 `codex-SESSION` 換成實際 ID。

```sh
agent-mesh list --all --repo api --provider codex
agent-mesh send --repo api --provider codex codex-SESSION '請確認分頁上限'
```

`send`、`discuss` 和 `delegate` 都接受明確指定的本機 offline 或 unknown 收件人。`follow-up` 沿用原對象。`--repo` 自動選人和 `broadcast` 仍排除這些身分。已取消註冊的身分、未加入的行程及遠端 peer 不適用本機離線留言。

回傳 `delivery = queued` 和 `recipient_status` 代表 SQLite 已儲存，尚未確認對方讀取。重新啟動 daemon 仍會保留訊息。離線期間不會啟動 agent。原 session 在相同工作目錄透過 Hook 重新加入時會收到一次 inbox 提醒，通知不含本文。手動加入者可用 `inbox --peek` 預覽、`inbox` 讀取。開啟新 ID 不會繼承舊信件。若對方一直沒有回來，委派會停在 `submitted`，寄件人可用 `cancel TASK_ID` 取消。

A stopped Managed Agent cannot resume its identity. A `follow-up` to that agent fails and leaves the turn unanswered. A resumable offline session can still receive a queued follow-up.

### GitHub 發行後的 macOS / Linux 安裝

在對應 GitHub repo 和 release 可用後，依需要選擇下列入口。第一次執行 Hook 或 launcher 時會尋找現有 CLI，找不到時才下載並驗證 release binary。若平台限制下載或不允許 Hook，請改用安裝包與手動 join。

```sh
claude plugin install agent-mesh --marketplace benwu95/agent-mesh
codex plugin marketplace add benwu95/agent-mesh
codex plugin add agent-mesh@agent-mesh
agy plugin install https://github.com/benwu95/agent-mesh
```

## 先跑本機範例

在 macOS 或 Linux 上使用 Rust stable，需有 C compiler 建置 bundled SQLite。

```sh
cargo build --release --locked
./examples/demo.sh
```

範例建立暫時的 daemon、writer、reviewer，印出收件匣、任務結果與 TUI 快照，結束後清掉暫存狀態。預期看到 `completed` 和 `Review complete`。範例由 shell 扮演兩個 session，不用模型帳號。

從舊版升級時，停止舊 daemon，重新建置並用 `agent-mesh daemon` 搭配原本的參數和環境變數啟動。唯一的 CLI 名稱為 `agent-mesh`，沒有 `agent` alias。同步更新自己的 scripts 和已複製的 Skill。沿用 `AGENT_HOME`、`AGENT_ID`、`agent.sock` 和 SQLite，既有註冊及 inbox 會保留。

## 連接兩個 terminal

在每個 terminal 將 binary 放到 PATH。以下從 repo 根目錄開始，僅影響目前 shell。也可使用 `cargo install --path . --locked` 安裝到 Cargo 的 bin 目錄。

```sh
export PATH="$PWD/target/release:$PATH"
```

在 terminal A 執行 `agent-mesh daemon`。它會在前景執行，Ctrl-C 停止。預設只開啟本機 Unix socket 或 Windows Named Pipe。在 terminal B 和 C 分別進入各自的工作目錄，指定不同的 ID。

```sh
# B
export AGENT_ID=writer
agent-mesh register "$AGENT_ID" --provider claude --skill implementation
agent-mesh list
claude
```

```sh
# C
export AGENT_ID=reviewer
agent-mesh register "$AGENT_ID" --provider codex --skill review
codex
```

請 writer 執行 `agent-mesh delegate reviewer 'Review the diff in src/main.rs'`。在 reviewer 的 session 讀取 `agent-mesh --json inbox`，以收到的完整 ID 執行 `agent-mesh reply ID 'Review completed'`。writer 用 `agent-mesh inbox` 或 `agent-mesh status ID` 收結果。可在另一個 terminal 執行 `agent-mesh watch`，用 `--once` 印單次快照。

未設定喚醒時，由 session 主動讀取 inbox。註冊會持久化，`agent-mesh list` 表示可投遞的身分，不保證對應的 CLI 正在執行。用 `agent-mesh unregister` 取消註冊。再次註冊相同 ID 會繼承原本的歷史，獨立 session 請用新 ID。

### Shared Skill

`agent-mesh skill` 印出內建的 [SKILL.md](skills/agent-communication/SKILL.md)，也可以讓 agent 直接讀這個檔案。若多個 agent 共用 Skill 目錄，可在 repo 根目錄建立連結。以下以 `~/.agents/skills` 為例，既有同名路徑會保留。

```sh
skills="$HOME/.agents/skills"
if test -d "$skills" && ! test -e "$skills/agent-communication"; then
    ln -s "$PWD/skills/agent-communication" "$skills/agent-communication"
fi
```

### 自動喚醒

任何能執行 `agent-mesh` 的 agent 都可以用 CLI 收發訊息。Skill 提供操作指引。需要主動通知時，在 `$AGENT_HOME/config.toml`（預設 `~/.agent-mesh/config.toml`）加入信任的 provider，重新啟動 daemon 後註冊。只加入自己要啟用的區塊，完整範例見 [examples/config.toml](examples/config.toml)。

```toml
[providers.custom-agent]
wake = "command"
command = "my-agent"
args = ["--id", "{agent_id}", "--prompt", "{notification}"]
```

將 `my-agent` 和參數換成實際 CLI 的用法。在對應的工作目錄執行以下指令。

```sh
agent-mesh register reviewer --provider custom-agent --skill review
agent-mesh inspect reviewer
```

註冊時，`--wake none` 停用喚醒，`--wake NAME` 依序查找自訂設定與[內建 preset](src/wake-presets.toml)。省略 `--wake` 時，只查找與 `--provider` 同名的自訂設定，找不到就手動收件。設定檔有誤或缺少指定的 token 時，daemon 會拒絕啟動。

已註冊的身分會保留選定的來源及名稱。修改 `config:NAME` 對應的內容後，重啟 daemon 即生效。若刪除該設定，下次喚醒會記錄錯誤。切換來源或更新 target 時，先完成或取消進行中的任務，執行 `agent-mesh --as ID unregister`，再從原工作目錄重新註冊。

| 自訂方式 | 設定及行為 |
|---|---|
| `wake = "command"` | 指定 `command` 的執行檔名稱或絕對路徑，`args` 逐項傳入，不經 shell 展開。支援 `{agent_id}`、固定提示 `{notification}`。只有用到 `{session_id}` 時才需加上 `--target SESSION`。預設逾時 300 秒，`timeout_secs` 可設為 1 到 3600。 |
| `wake = "tmux"` | 用 `tmux list-panes -F '#{pane_id} #{pane_current_command}'` 查詢 pane，註冊時加上 `--target %2`。前景程式須符合 `foreground` 陣列內的名稱，省略時用 provider 名稱。pane 已結束或處於 copy mode 時不送出。 |
| `wake = "webhook"` | 向 `url` POST JSON，包含 `agent_id`、`session_id`（省略 `--target` 時為 null）和固定的 `notification`。只接受 HTTPS 或 loopback HTTP，不跟隨重新導向，10 秒內需回傳 2xx。選填 `token_env` 指定 daemon 的 `AGENT_WAKE_*_TOKEN` 環境變數名稱。接收端需自行安排 agent 讀取 inbox。 |

不使用設定檔時，可明確選擇 `--wake codex --target THREAD` 通知既有 Codex thread，或用 `--wake claude`、`--wake agy`、`--wake copilot` 在工作目錄執行對應 CLI 的 `-p`，啟動獨立 turn。內建 `--wake tmux --target %2` 只接受這四個前景程式名稱。其他程式可參考範例中的 `[providers.opencode]`，使用 `--provider opencode --target %2`。

既有 session 需要先設定對應的 AGENT_ID、AGENT_HOME 和 PATH。tmux 會送出 Enter，請只指定專用 pane，避免尚未送出的輸入或核准畫面。自動喚醒可能產生費用，請僅在信任的 workspace 使用。daemon 的 PATH 需要含 provider 和 `agent-mesh`。子行程會移除繼承的 `*_TOKEN`、`AGENT_*`，再設定自己的 AGENT_HOME 和 AGENT_ID。需有其他可用的登入方式與 CLI 操作權限，daemon 不會自動核准工具。

Only pending, unread `send`, `discuss` and `delegate` messages can trigger an active wake. A reply or broadcast remains available through the inbox and passive notifications.

喚醒不傳送原始訊息。每個身分一次只執行一個喚醒動作，並合併期間的待通知訊息。通知失敗不自動重試。用 `agent-mesh inspect ID` 查看 `wake_error`，以 `agent-mesh inbox --all` 回查。喚醒成功只表示已送出通知。

## CLI 與任務語意

全域參數 `--as ID`、`--home DIR` 覆寫 AGENT_ID、AGENT_HOME。`--json` 在成功時輸出 JSON，錯誤寫入 stderr 並回傳非零狀態碼。

| 指令 | 行為 |
|---|---|
| `start PROVIDER [--headless]` | 在目前目錄啟動[專用 Managed Agent](#在收到第一則訊息前上線)。 |
| `shell init SHELL [--provider NAME]` | 印出[選用的 shell integration](#選用的-shell-integration)，不修改設定。 |
| `list`、`whoami`、`inspect ID` | 列出註冊資訊、工作目錄及 skills，或遠端 Agent Card。 |
| `send TO TEXT`、`broadcast TEXT` | 直接傳送或廣播給其他本機 session。跨網路請明確指定 peer。 |
| `replies MESSAGE_ID` | 用原寄件人的身分依時間順序查詢該則訊息的直接回覆，包含已讀與未讀，保留未讀狀態。 |
| `inbox [--peek] [--all]`、`history` | 預設取出未讀並標為已讀，--peek 保留未讀，--all 包含已讀。history 顯示最近 100 則收發。 |
| `delegate TO TEXT`、`reply ID TEXT` | 本機委派的 message ID 就是 task ID。接收端用自己的 inbox ID 回覆。 |
| `tasks`、`status ID`、`cancel ID` | 查最近 100 件任務、單筆狀態，或由發送端取消。取消阻止遲到的結果覆寫狀態，無法撤銷已執行的外部操作。 |
| `watch [--once]` | 檢視本機所有 session 的活動，預設每秒更新一次。 |

查詢單一問題的回覆時，保留 `send` 回傳的 `id`，在同一個 session 執行 `agent-mesh --json replies MESSAGE_ID`。還沒有回覆時回傳 `[]`。ID 不存在或訊息由其他身分寄出時，均回報 `unknown sent message`。討論只會列出直接接續的追問或結論，完整討論請用 `thread`。CLI 和 daemon 都需要 0.5.3 以上，升級後請在進行中的任務結束後重啟舊 daemon。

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
AGENT_TOKEN="$a" AGENT_PEER_RIGHT_TOKEN="$b" agent-mesh --home "$left" daemon --listen 127.0.0.1:8101 &
left_pid=$!
AGENT_TOKEN="$b" AGENT_PEER_LEFT_TOKEN="$a" agent-mesh --home "$right" daemon --listen 127.0.0.1:8102 &
right_pid=$!
```

待兩邊印出 listening 後，在同一 shell 執行以下指令。每個 peer 都由本機指定 alias，雙向主動發起需要在兩側各註冊一次。

```sh
agent-mesh --home "$left" register alice
agent-mesh --home "$right" register bob
agent-mesh --home "$left" peer add bob http://127.0.0.1:8102/agents/bob/.well-known/agent-card.json --token-env AGENT_PEER_RIGHT_TOKEN
agent-mesh --home "$right" peer add alice http://127.0.0.1:8101/agents/alice/.well-known/agent-card.json --token-env AGENT_PEER_LEFT_TOKEN
agent-mesh --home "$left" --as alice delegate bob 'Review the API'
agent-mesh --home "$right" --as bob inbox
```

用 bob 收到的 ID 執行 `agent-mesh --home "$right" --as bob reply ID 'Done'`，稍後用 `agent-mesh --home "$left" --as alice inbox` 取回結果。`peer remove ID` 移除沒有待處理任務的 peer。示範結束後執行 `kill "$left_pid" "$right_pid"` 與 `unset a b`。兩個暫存目錄保留各自的 SQLite 記錄。

- 對外服務只綁定 loopback。跨機器請在前方配置 HTTPS reverse proxy，轉送 Authorization 和 A2A-Version，並以 `--public-url https://your-host.example` 設定公開 origin。
- 使用 [A2A 1.0](https://a2a-protocol.org/v1.0.0/specification/) 的文字子集。Agent Card 路徑如上，POST `/agents/ID/a2a` 支援 SendMessage、GetTask、CancelTask。送出時指定 `A2A-Version: 1.0` 及 `configuration.returnImmediately=true` 進行非同步處理。相同目標與 messageId 會回傳原 task。遠端請求在收件匣顯示為 @a2a。
- 外部 peer 須提供同源 JSONRPC 1.0 endpoint，支援匿名或 bearer。僅允許 HTTPS 或 loopback HTTP。遠端 send 與 delegate 都會追蹤 task。結果支援直接 message 或文字 artifact。暫無 streaming、檔案、push notification、續接 input-required 或 auth-required 的支援。
- 已取得遠端 ID 的任務在 daemon 重啟後繼續輪詢。連續 10 次失敗後停止追蹤。若傳送期間中斷且無法確認結果，本機會記錄 failed，請先查對方是否收到再重送。

A peer task ID must contain a non-whitespace character and fit in 256 bytes. On restart the daemon fails open outbound tasks with missing or invalid IDs without resending them. If a managed recipient exits before finishing inbound work, `GetTask` returns `TASK_STATE_FAILED` with the original IDs and no result artifact.

## 信任範圍與測試

預設資料在 `~/.agent-mesh`，Unix 目錄權限須為 0700。Windows 使用私人 ACL，Named Pipe 拒絕遠端連線，CLI 核對伺服器的使用者 SID。相同作業系統帳號下的 CLI 共用信任範圍。AGENT_ID 只負責路由，能存取本機 IPC 的程式也能切換身分、設定 peer 與讀取監控內容。請分開部署不同信任範圍。SQLite 以明文儲存歷史。把遠端訊息視為外部輸入，只授予必要的工作目錄與工具權限。

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

測試需要開啟本機 IPC 與 loopback listener。12 個方向的通訊矩陣使用四個 session 或四個真正的 daemon，provider 行程測試使用替身，不使用模型額度。

### CLI 安裝與背景服務

在 macOS 或 glibc Linux（arm64、x86_64），`sh install.sh` 預設從 GitHub Release 下載對應版本，即使在 repo 內也一樣。安裝程式會核對 SHA256SUMS 與版本，下載失敗時保留現有 CLI。開發者在原始碼目錄執行 `sh install.sh --local`，用 Cargo 依 Cargo.lock 建置，目前版本無須先發布。首次建置可能需要下載 Rust 相依套件。兩種方式都會將 CLI 安裝到 `~/.local/bin/agent-mesh`，並將選用的 Plugin 來源保留在 `~/.local/share/agent-mesh/marketplace`。0.5.2 起，安裝器會將所選平台的舊版本化來源遷移至此固定目錄。未選平台仍在使用或內容無法核對的舊目錄會保留。平台自行管理的版本化快取不受影響。

第一次連線會按需啟動本機 daemon，閒置 1800 秒後停止。`agent-mesh --no-start list` 僅查詢執行中的服務，`agent-mesh stop` 停止服務。若要完全手動管理，在 config.toml 的 `[daemon]` 設定 `startup = "manual"`。前景 `agent-mesh daemon` 不會因閒置自動停止。只有手動加上 `--listen` 或設定 `[a2a]` 的 `enabled = true` 才會開啟 HTTP。

### Session 管理

`agent-mesh join claude SESSION` 會在目前目錄建立或恢復 `claude-SESSION`。可用 `--as claude-SESSION` 或 AGENT_ID 指定身分。使用英數、點、底線及連字號，合計最多 64 字元。相同身分不能改綁其他目錄。帶身分的 list、inspect、send、delegate 和 broadcast 預設限制自動註冊的 session 在相同工作目錄互通。管理者不帶身分的 list 和 watch 可檢視全部註冊。這是探索與路由規則，同一作業系統帳號依舊共用信任範圍。

Hook、帶身分的一般操作或 `agent-mesh --as ID heartbeat` 會更新 last_seen，也能讓 unknown 恢復 online。offline 要以相同 provider、session ID 和工作目錄重新 join。一般使用不必另開 heartbeat 行程。缺少可靠行程資訊時，整合端可依 `[session]` 的 `heartbeat_interval`（預設 30 秒）定期回報，不需要呼叫模型。

`[session]` 的 `idle_timeout` 預設 1800 秒，與 daemon 本身的閒置關機設定分開。`auto_cleanup = false` 停用 session 逾時，仍會處理明確離開和行程結束。`[discovery]` 的 `scope = "local"` 允許跨目錄。

### 原生 CLI Plugin

手動測試個別 Plugin 時，先用 `sh install.sh --local --cli-only` 安裝 CLI，再用 `sh scripts/package.sh` 建立乾淨的 `target/agent-mesh-plugin`，目錄必須尚未存在。以下指令依需求選用。讓本機 marketplace 的來源目錄保持可用，避免直接安裝包含編譯輸出的工作目錄。

```sh
src="$PWD/target/agent-mesh-plugin"
claude plugin install agent-mesh --marketplace "$src"
codex plugin marketplace add "$src"
codex plugin add agent-mesh@agent-mesh
agy plugin install "$src"
```

三個 Plugin 讀取同一份 Skill。安裝後重新啟動對應 CLI。可用 `sh tests/plugins.sh` 在暫存 HOME 驗證三個安裝器，需先完成 release build。

### 通知與權限

在各 CLI 啟用 Plugin，依平台提示信任 Hook。Codex 可用 `/hooks` 檢查。預設在 SessionStart 自動 join，預設工作目錄為事件提供的 cwd。沒有 Hook 時，依 Skill 指引手動 join。環境變數 AGENT_ID 已指定身分時沿用該身分。

- Claude Code 使用 experimental Monitor。若 Monitor 沒有 CLAUDE_CODE_SESSION_ID，改由 UserPromptSubmit 在下一次互動提醒，不猜測其他 terminal 的身分。
- Codex 以 `codex queue` 通知既有 thread。未信任 Hook 前不會自動註冊。
- agy 在下一次 PreInvocation 提醒，不需要另起新對話。Claude Code 和 Codex 的 SessionEnd 會離線，agy 依行程存活與最近的事件判定狀態。

`[notifications]` 的 `mode` 可選 `passive`（下次互動提醒）、`notify`（預設，優先通知既有 session）或 `autonomous`（允許 Claude、agy 以 -p 啟動新 turn，可能產生費用）。自訂 provider 優先於通用模式，也支援 `wake = "passive"` 和 Claude 專用的 `wake = "monitor"`。要關閉自動加入可設定 `[discovery]` 的 `auto_register = false`。受管理 session 的通知只帶身分和固定提示，不會直接注入訊息本文。失敗時手動讀取 inbox。

### 設定與移除

`agent-mesh setup` 會詢問要安裝的 CLI、探索範圍、通知與啟動模式。互動式設定會要求最後確認。批次設定可用下方指令。不加 `--yes` 時 install 和 uninstall 只預覽初次安裝或移除指令，不執行平台 CLI。套用時會先查詢已登記的 marketplace，依現有來源改用更新指令。

```sh
agent-mesh install --all --yes
agent-mesh setup --scope workspace --notifications notify --startup on-demand --yes
agent-mesh config
agent-mesh doctor
agent-mesh uninstall claude codex agy --yes
```

`install --all` 偵測 PATH 內的三種 CLI。Windows 預設讀取 CLI 旁的 marketplace 目錄。macOS 和 Linux 預設下載 GitHub 來源，本機可指定 `--source "$PWD/target/agent-mesh-plugin"`。uninstall 保留共用 CLI、設定與 SQLite。若要移除登入啟動，先用同一個執行檔執行 `agent-mesh setup --startup on-demand --yes`。用 `agent-mesh stop` 停止舊 daemon，之後可移除自己安裝的 CLI。

`--startup login` 建立 Windows Task Scheduler 目前使用者的登入工作、macOS LaunchAgent 或 Linux systemd user unit，從下次登入生效。登入服務的 PATH 和 token 可能與 shell 不同，依需求使用絕對路徑或手動啟動。修改設定後，若 `restart_required` 為 true，等目前工作完成再停止 daemon，手動與登入模式可用 `agent-mesh daemon` 立即啟動。

`--scope remote` 允許自動加入的 session 與明確設定的 A2A peer 通訊，本機仍限同一工作目錄。這個選項不會開啟 HTTP。接收入站 A2A 需另外設定 AGENT_TOKEN 並開啟 listener。可參考 [進階設定](examples/advanced.toml)。config 和 doctor 只顯示設定摘要，doctor 不啟動服務。
