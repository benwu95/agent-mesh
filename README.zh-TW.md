# Agent Mesh

<div align="center">

**直接問在另一個 repo 工作的 agent。**

用同一套 Rust CLI，讓不同終端機裡的 coding agent 互相提問、討論和委派工作。

[English](./README.md) • [快速上手](#快速上手) • [文件](./docs/README.zh-TW.md) • [運作原理](./docs/concepts/how-it-works.zh-TW.md) • [CLI 參考](./docs/reference/cli-reference.zh-TW.md)

[最新版本](https://github.com/benwu95/agent-mesh/releases/latest) • [開發指南](./CONTRIBUTING.zh-TW.md) • [MIT 授權](./LICENSE)

</div>

---

## 什麼是 Agent Mesh？

你正在用 Claude Code 開發網頁，另一個終端機裡的 Codex 則在處理 API。直接在目前的 Claude 對話裡請它向 Codex 確認。

> 請 `api` 的 Codex 查一下每頁筆數上限在哪裡設定，附上檔名和行號。拿到結果後，告訴我前端該怎麼處理。

共用的 [agent-communication Skill](./skills/agent-communication/SKILL.md) 會引導 Claude 找到正確的 session 並送出請求。Codex 可以在自己的 checkout 查閱程式碼後回覆。雙方沿用各自專案的指示、工具與權限，你也可以直接操作 CLI。

| 需求 | 可以這樣說 | CLI |
| --- | --- | --- |
| 取得答案 |「問一下 API 的 agent 支援哪些排序欄位。」| `send` → `replies` |
| 雙向討論 |「跟 API 的 agent 討論改用游標分頁的利弊，整理結論。」| `discuss` → `follow-up` → `reply` |
| 追蹤委派進度 |「請 Codex 檢查 API 測試還缺哪些案例。」| `delegate` → `status` |

## 快速上手

### 1. 安裝 CLI 與 Plugin

任何能執行 shell 指令的 agent 都能使用 Agent Mesh。安裝程式若未偵測到支援的 Provider CLI，會自動略過 Plugin。

在 **macOS 或 Linux**（glibc）終端機執行以下指令，從[最新的 GitHub Release](https://github.com/benwu95/agent-mesh/releases/latest) 安裝共用 CLI 和選定的 Plugin。

```sh
curl -fsSL https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.sh | sh
```

選擇平台與 `quick`，核對摘要後輸入 `yes`。安裝程式會驗證 SHA-256 和版本，無須安裝 Rust 或下載原始碼。只需要 CLI 時，將 `| sh` 改為 `| sh -s -- --cli-only`。

在 **Windows 10/11 x64** 上，先確認[指令碼執行原則](./docs/getting-started.zh-TW.md#windows-10--11-x64)，再開啟 PowerShell，執行以下指令安裝最新版本和所有偵測到的 Plugin。

```powershell
irm https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.ps1 | iex
```

也可在 Windows、macOS 和 Linux [直接從 Provider marketplace 安裝](./docs/getting-started.zh-TW.md#從-marketplace-安裝)。第一次核准的 `SessionStart` Hook 會在缺少 CLI 時下載 Plugin 指定的版本。若需手動核對安裝包或離線安裝，請參閱 [Windows ZIP 安裝方式](./docs/getting-started.zh-TW.md#windows-10--11-x64)。

[所有安裝方式](./docs/getting-started.zh-TW.md) • [升級現有安裝](./docs/guides/upgrading.zh-TW.md)

### 2. 開啟兩個 session

重新開啟所選的 CLI，檢查 Hook 權限。Codex 可用 `/hooks` 查看。在 `api` 工作目錄開啟 Codex，在前端專案開啟 Claude Code，各自開始對話。用同一個作業系統帳號，在另一個終端機確認 `PATH` 能找到 `agent-mesh`，並查詢這兩個 session。

```sh
agent-mesh doctor
agent-mesh list --all
agent-mesh list --repo api --provider codex
```

請將 `api` 換成實際的 checkout 目錄全名或路徑。送出前核對 session ID 和工作目錄。找不到對象時，請參閱[探索 session](./docs/guides/sessions.zh-TW.md)。

### 3. 提問並取得回覆

在 Claude 試試開頭的提問。原生 session 可能要等下次互動才會檢查收件匣。若要手動操作，把 `SENDER_ID` 換成 `list` 顯示的寄件人身分，再把 `MESSAGE_ID` 換成 `send` 回傳的 ID。

```sh
agent-mesh --as SENDER_ID send --repo api --provider codex 'Where is the page size limit enforced?'
agent-mesh --as SENDER_ID replies MESSAGE_ID
```

空清單代表尚未收到直接回覆。若希望對方自動回答，可改在目標 repo 啟動 [Managed Agent](./docs/guides/managed-agents.zh-TW.md)。自動執行的模型回合可能產生費用。

## 選擇整合方式

| 入口 | 支援對象 | 適用情境 |
| --- | --- | --- |
| 原生 Plugin | Claude Code、Codex、Antigravity CLI（`agy`）| 保留原生對話、Hook 和授權提示。|
| `agent-mesh start` | Claude Code、Codex、agy、Copilot、相容的自訂 ACP 指令 | 在專用前景 session 自動回覆請求。|
| CLI 與共用 Skill | 任何可執行 shell 指令的 agent | 手動加入，或整合自訂工具。|
| [A2A 1.0](./docs/guides/a2a.zh-TW.md) | 相容的文字型 peer | 透過 JSON-RPC 連接不同 daemon 或外部 agent。|

本機 session 透過 Unix socket 或 Windows Named Pipe 連線，daemon 以 SQLite 儲存訊息。HTTP 預設關閉，無須 MCP server。[運作原理](./docs/concepts/how-it-works.zh-TW.md)說明信任範圍與投遞機制。

## 不用模型帳號也能試跑

用已安裝的 CLI [在兩個終端機之間委派任務](./docs/getting-started.zh-TW.md#3-委派任務並收取回覆)。要從原始碼試跑隔離範例，請參閱[開發指南](./CONTRIBUTING.zh-TW.md#從原始碼建置)。

## 文件

[文件索引](./docs/README.zh-TW.md) • [Session 路由](./docs/guides/sessions.zh-TW.md) • [CLI 參考](./docs/reference/cli-reference.zh-TW.md) • [設定參考](./docs/reference/configuration.zh-TW.md) • [開發與測試](./CONTRIBUTING.zh-TW.md)
