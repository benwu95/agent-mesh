# 入門指南
[English](./getting-started.md) • [文件](./README.zh-TW.md)

在同一個工作目錄開兩個終端機，只用 CLI 就能委派任務、收取回覆。若要自動註冊 session 並使用共用的 `agent-communication` Skill，請為各平台安裝 Plugin。安裝程式從 `PATH` 偵測 Claude Code（`claude`）、Codex（`codex`）和 Antigravity CLI（`agy`），只用來決定要安裝哪些 Plugin。

## 1. 選擇一種安裝方式

已安裝過請參閱[升級指南](./guides/upgrading.zh-TW.md)。若使用下載的安裝包，請先比對壓縮檔的 SHA-256 與同一版 [GitHub Release](https://github.com/benwu95/agent-mesh/releases/latest) 中的 `SHA256SUMS`，確認相符再解壓縮到空目錄。包內的安裝程式會另行檢查執行檔。

### Windows 10 / 11 x64

**指令碼執行原則。** 安裝程式和 Claude Code、Codex、agy 的 Hook 都會執行 PowerShell 指令碼，`Restricted` 原則會阻擋執行。Windows 用戶端未設定原則時就會套用 `Restricted`。若組織允許，請在安裝前為自己的帳號開放本機指令碼。

```powershell
Set-ExecutionPolicy -Scope CurrentUser RemoteSigned
```

Windows PowerShell 和 PowerShell 7 會分開儲存這項設定，請務必在 Windows PowerShell 執行，因為 agy Hook 和在 Git Bash 中執行的 Claude Code Hook 都會用到。若也使用 PowerShell 7，請在其中再執行一次。群組原則的設定優先。用瀏覽器下載的指令碼或 ZIP 經檢查後，請先執行 `Unblock-File` 解除封鎖，再執行或解壓縮。

**線上安裝。** 在 Windows PowerShell 5.1 或 PowerShell 7 執行。這行指令會立即執行 GitHub 上的指令碼。

```powershell
irm https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.ps1 | iex
```

若要先檢查內容，可下載 [install.ps1](https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.ps1)，檢查後執行 `.\install.ps1`。預設使用最新 Release，也可先設定 `$env:AGENT_MESH_INSTALL_VERSION = "v0.6.0"`。安裝程式會核對同一個 tag 的 ZIP、SHA-256 和 CLI 版本。未偵測到支援的 Provider 時，安裝程式會略過 Plugin，繼續安裝 CLI。

**離線安裝。** 使用原生 [`agent-mesh-x86_64-pc-windows-msvc.zip`](https://github.com/benwu95/agent-mesh/releases/latest/download/agent-mesh-x86_64-pc-windows-msvc.zip) 安裝包。包內的 Claude Code 和 Codex Hook 使用 PowerShell，agy Hook 使用 `cmd.exe`。不需要 WSL、Git Bash 或 Rust。在 PowerShell 切換到解壓目錄後執行安裝程式。

```powershell
.\install-local.ps1
```

安裝程式會把 CLI 放在 `%LOCALAPPDATA%\Programs\agent-mesh`，更新目前 PowerShell 和使用者的 `PATH`，並為所有偵測到的平台安裝包內的 Plugin。未偵測到支援的平台時會自動略過 Plugin。若已安裝平台但想略過 Plugin，請加上 `-CliOnly`。使用 v0.6.0 或 v0.6.1 的 ZIP 且未安裝支援的平台時，仍須加上 `-CliOnly`。加上 `-SessionPathOnly` 則只更新目前 PowerShell 的 `PATH`。重新開啟終端機和各平台 CLI。若其他應用程式仍使用舊路徑，請登出 Windows 再登入。

### macOS 和使用 glibc 的 Linux（arm64 或 x86_64）

**GitHub Release。** 在終端機執行以下指令。安裝程式會先確認最新版本，再從同一個 tag 下載SHA-256 清單和安裝包。替換前會核對 SHA-256 與執行檔版本。下載失敗會保留現有 CLI。

```sh
curl -fsSL https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.sh | sh
```

若要先檢查指令碼，請下載 [install.sh](https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.sh) 並在確認後執行 `sh install.sh`。可用 `AGENT_MESH_INSTALL_VERSION=v0.6.0 sh install.sh` 指定發行版本。即使在 repo 內執行也會從 GitHub 下載。若要用 `--local` 建置或開發 Plugin，請參閱[開發指南](../CONTRIBUTING.zh-TW.md#安裝目前的-checkout)。

1. 按 Enter 為所有偵測到的平台安裝 Plugin，也可輸入 `claude codex` 指定平台，或輸入 `none` 略過。未偵測到支援的平台時會自動略過。
2. 選擇 `quick` 沿用既有設定。首次安裝預設只探索同一工作目錄、通知現有 session，並按需啟動 daemon。要調整設定請選 `advanced`。
3. 核對路徑、平台與設定，輸入 `yes` 套用。這一步直接按 Enter 會取消。

非互動式安裝可用 `sh install.sh --yes` 快速設定並安裝所有偵測到的 Plugin，或用 `sh install.sh --cli-only` 略過設定與 Plugin。透過管線安裝時，請改用 `sh -s -- --yes` 或 `sh -s -- --cli-only`。

**從本機安裝包安裝。** 若下載受限，可將已驗證、符合作業系統和 CPU 的 `agent-mesh-<target>.tar.gz` 複製到目標主機。在解壓目錄執行以下指令，安裝 CLI 並為所有偵測到的平台安裝包內的 Plugin。

```sh
sh install-local.sh
```

要指定平台，改用 `sh install-local.sh claude codex`。未偵測到支援的平台時會自動略過 Plugin。若要主動略過 Plugin，或在沒有支援平台的環境中使用 v0.6.0 或 v0.6.1 的安裝包，請用 `sh install-local.sh --cli-only`。

### 從 marketplace 安裝

Windows 10/11 x64、macOS 和 Linux 共用以下指令。請使用支援 Plugin Hook 的新版 Provider，Codex 需支援 `commandWindows`。Windows 使用內建 PowerShell 或 `cmd.exe`，Agent Mesh 無須 Node.js、WSL 或 Git Bash。在 Windows 上請先確認[指令碼執行原則](#windows-10--11-x64)。這個方式需要 GitHub repo 和 Plugin 指定版本的 GitHub Release 都已公開。只執行所用平台的指令即可。

Claude Code

```sh
claude plugin install agent-mesh --marketplace benwu95/agent-mesh
```

Codex

```sh
codex plugin marketplace add benwu95/agent-mesh
codex plugin add agent-mesh@agent-mesh
```

Antigravity CLI

```sh
agy plugin install https://github.com/benwu95/agent-mesh
```

啟用 Plugin、審查 Hook 後，開啟新 session。Codex 可用 `/hooks` 確認。第一次核准的 `SessionStart` 會先找 Windows 的 `%LOCALAPPDATA%\Programs\agent-mesh\agent-mesh.exe` 或 Unix 的 `~/.local/bin/agent-mesh`，再查 `PATH`。找不到時才會下載 Plugin 指定版本的 CLI，核對 SHA-256 和版本後啟用。這個流程不會修改使用者的 `PATH`、執行互動設定或替其他平台安裝 Plugin。若失敗，確認網路與 Release 後重開 session。已有的 CLI 需要[另行升級](./guides/upgrading.zh-TW.md)。

### 確認 shell 路徑

在 Windows 若目前的 PowerShell 找不到 CLI，可以在該視窗執行以下指令。

```powershell
$env:Path = "$env:LOCALAPPDATA\Programs\agent-mesh;$env:Path"
```

在 Unix 上，安裝程式會把新安裝的共用 CLI 放在 `~/.local/bin`。若該目錄尚未加入 `PATH`，請在各終端機執行以下指令，並將它加入 shell 設定檔。

```sh
export PATH="$HOME/.local/bin:$PATH"
```

## 2. 確認 CLI 和設定

兩個終端機要使用同一個作業系統帳號和相同的 `AGENT_HOME`。預設路徑是 `~/.agent-mesh`（Windows 為 `%USERPROFILE%\.agent-mesh`）。請使用私人本機目錄，Unix 權限設為 `0700`，Windows 使用私人 ACL。在 Windows 自訂路徑時，讓 CLI 建立新目錄，避免共用資料夾、junction 和符號連結。

```sh
agent-mesh --version
agent-mesh doctor
agent-mesh config
```

`doctor` 不會啟動 daemon。`available_cli` 列出 `PATH` 中的執行檔，`providers` 顯示設定檔中的平台。要確認已安裝的 Plugin，請查[各平台的 Plugin 清單](./guides/upgrading.zh-TW.md)。若要調整探索範圍、通知或啟動模式，執行 `agent-mesh setup`，Plugin 選項保留預設的 `none`。自動啟動模型回合可能產生費用，啟用前請參閱[設定參考](./reference/configuration.zh-TW.md)。

## 3. 委派任務並收取回覆

預設會在第一次連線時啟動 daemon。若採用手動模式，請先另開終端機執行 `agent-mesh daemon`。

**使用 Plugin。** 重新啟動各平台 CLI 並審查 Hook 權限。Codex 可用 `/hooks`。在同一工作目錄開啟兩段對話，保持 `AGENT_ID` 未設定，讓 Hook 分別指派身分。從 shell 確認兩個 session 都已註冊，並檢查是否找到共用 Skill。

```sh
agent-mesh list --all
agent-mesh list --all --skill agent-communication
```

請第一個 agent 列出 Agent Mesh 成員，委派第二個 agent 檢查 `git diff`。若對方沒有回應，請它讀取 Agent Mesh inbox 並回覆。若無法使用 Hook，可執行 `agent-mesh join codex SESSION`，將 `codex` 換成實際平台、`SESSION` 換成新的 session UUID，之後用 `--as` 指定回傳的 ID，並執行 `agent-mesh skill` 閱讀共用操作指引。詳見 [Session 指南](./guides/sessions.zh-TW.md)。

**只用 CLI。** 此範例不需要模型帳號。如果曾使用 `writer` 或 `reviewer`，請換成新的 ID。先在終端機 A 註冊，再到 B 註冊。

**A**

```sh
agent-mesh register writer --skill implementation
```

**B**

```sh
agent-mesh register reviewer --skill review
```

**A** — 委派任務。

```sh
agent-mesh --as writer delegate reviewer "Review the proposed change"
```

**B** — 讀取任務，將 `TASK_ID` 換成完整的 `id` 再回覆。

```sh
agent-mesh --as reviewer --json inbox
agent-mesh --as reviewer reply TASK_ID "Review complete"
```

**A** — 使用同一個 ID。收件匣應出現 `Review complete`，任務狀態應為 `completed`。

```sh
agent-mesh --as writer inbox
agent-mesh --as writer status TASK_ID
```

關閉終端機後，手動註冊的身分仍會保留。測試結束後，請取消這兩個身分的註冊。日後重用相同 ID 會沿用原有歷史。

```sh
agent-mesh --as writer unregister
agent-mesh --as reviewer unregister
```

若要讓平台自動回覆請求，請參閱 [Managed Agent 指南](./guides/managed-agents.zh-TW.md)。
