# 升級或移除 Agent Mesh
[English](./upgrading.md) • [文件](../README.zh-TW.md)

從 0.5.1 起，安裝程式支援直接升級 0.4.0 和後續版本的 Agent Mesh。請沿用原本的安裝來源。首次安裝請參閱[入門指南](../getting-started.zh-TW.md)。

## 1. 備份目前的安裝環境

1. 執行 `agent-mesh doctor` 和 `agent-mesh config`，記下版本、設定檔路徑、啟動模式，以及自訂的 daemon 參數和環境設定。
2. 等進行中的任務完成，再關閉各平台 CLI。若 `daemon_running` 為 true，請在相同的 `AGENT_HOME` 下執行 `agent-mesh stop`。Windows 上仍在執行的行程可能導致無法替換執行檔。
3. 備份 CLI、已登記的 marketplace 來源目錄，以及整個 `AGENT_HOME`（預設為 `~/.agent-mesh`，Windows 為 `%USERPROFILE%\.agent-mesh`）。SQLite 以明文儲存訊息歷史，請限制備份的存取權限。

## 2. 沿用原本的安裝來源

共用本機來源的平台建議一起升級。若使用安裝包，請先[核對 SHA-256](../getting-started.zh-TW.md)，再將新版解壓縮到空目錄。

| 原本的安裝來源 | 執行位置 | 升級指令 |
| --- | --- | --- |
| macOS / Linux 原始碼 | 新版 repo 根目錄 | `sh install.sh --local` |
| macOS / Linux GitHub Release | 下載 [install.sh](https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.sh)，切換到下載目錄 | `sh install.sh` |
| macOS / Linux 安裝包 | 新版 tarball 解壓目錄 | `sh install-local.sh` |
| Windows 線上安裝 | 下載並檢查新版 [install.ps1](https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.ps1)，用 PowerShell 執行 | `.\install.ps1` |
| Windows x64 ZIP | 在 PowerShell 切換到新版 ZIP 解壓目錄 | `.\install-local.ps1` |

互動式安裝請選原有平台，選擇 `quick` 保留現有設定，輸入 `yes` 確認。使用 `install-local.sh` 時，可在指令後列出要更新的平台。若 Windows 阻擋指令碼，請參閱[指令碼執行原則](../getting-started.zh-TW.md#windows-10--11-x64)。只更新共用執行檔時，Unix 加上 `--cli-only`，Windows 加上 `-CliOnly`。

### Windows 上的 GitHub marketplace

先下載並檢查新版 [install.ps1](https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.ps1)，確認[指令碼執行原則](../getting-started.zh-TW.md#windows-10--11-x64)後，用 `.\install.ps1 -CliOnly` 更新共用 CLI，保留原本的 GitHub 來源。接著只執行已安裝平台的更新指令，重新啟動後檢查 Hook 權限。

```powershell
claude plugin marketplace update agent-mesh
claude plugin update agent-mesh@agent-mesh --scope user

codex plugin marketplace upgrade agent-mesh
codex plugin add agent-mesh@agent-mesh

agy plugin install https://github.com/benwu95/agent-mesh
```

### macOS 或 Linux 上的 GitHub marketplace

Plugin 啟動程式會沿用既有 CLI。請先從最新 Release 更新 CLI，再更新所用平台的 Plugin。執行前請刪去未使用的平台名稱。

```sh
curl -fsSL https://raw.githubusercontent.com/benwu95/agent-mesh/main/install.sh | sh -s -- --cli-only
agent-mesh install claude codex agy --yes
```

`install` 和 `uninstall` 省略 `--yes` 時只會預覽指令。實際套用時，安裝程式會先查詢 Claude Code 和 Codex 的既有登記，再決定更新方式。Claude Code 會更新 marketplace 和使用者層級的 Plugin，Codex 會更新 Git snapshot 再套用 Plugin，agy 則執行原生安裝指令。

### 本機 marketplace 路徑

安裝包內的 Plugin 在 Unix 使用 `~/.local/share/agent-mesh/marketplace`，Windows 使用 `%LOCALAPPDATA%\Programs\agent-mesh\marketplace`。從 0.5.2 起，安裝程式會把所選 Claude Code 和 Codex 原先指向同層 `plugin-<版本>` 的使用者登記移到固定路徑，核對新路徑後才清理舊目錄。

清理舊版 `plugin-<版本>` 目錄時，仍有設定參照的目錄、修改過或無法辨識的套件、符號連結與平台快取都會保留。若受檢查的設定檔無法讀取或格式無效，升級仍生效，清理程序會發出警告並保留舊目錄。若 Codex 的本機來源和快取都與安裝包內容一致，且已安裝並啟用對應版本，安裝程式會略過重新安裝。Hook 有變更時請自行審查。

若使用**自訂本機 marketplace**，請先更新原本的 Plugin 目錄，再用 `agent-mesh install claude codex --source PATH --yes` 指定原路徑。Unix 可在新版 repo 根目錄執行 `sh scripts/package.sh` 產生新套件供比對，執行前 `target/agent-mesh-plugin` 必須不存在。請保留已登記的來源目錄。安裝程式會拒絕含有 `.git`、`.tasks` 或 `target` 的目錄。Windows 請使用 ZIP 內的 Plugin 目錄。

## 3. 重新啟動並驗證

按需啟動模式會在下次連線時啟動 daemon。手動模式請另開終端機，沿用原本的參數與環境執行 `agent-mesh daemon`。登入啟動模式會在下次登入時生效，在此之前可以先在前景啟動 daemon。`setup` 回報 `restart_required` 時也依照相同方式重新啟動。

使用各平台對應的指令確認已安裝的 Plugin 版本。

```sh
claude plugin list --json
codex plugin list
agy plugin list --json
```

重新開啟各平台 CLI，審查 Hook 權限（Codex 使用 `/hooks`），並在原工作目錄恢復各段對話。核對 CLI 版本、session ID 和收件匣。將 `ID` 換成指派給你的身分。

```sh
agent-mesh --version
agent-mesh list --all
agent-mesh --as ID inbox --peek
```

0.4.0 的 session 沒有記錄行程啟動時間。重新加入或觸發啟動、輸入事件的 Hook，才能重新綁定行程。已離線的歷史紀錄仍會維持離線。舊指令碼與已複製的 Skill 請改用 `agent-mesh`，CLI 沒有 `agent` 別名。

## 升級失敗時

若同名 marketplace 指向其他來源，先查詢對應平台的登記，再沿用該來源重試。

```sh
claude plugin marketplace list --json
codex plugin marketplace list --json
```

若從安裝包升級時平台更新失敗，安裝程式會在替換 CLI 前嘗試還原本機來源和登記。已成功更新的平台可能保留新版快取。排除錯誤後重跑相同指令，逐一核對版本。

若要復原，先停止 daemon 並保留目前的資料和設定，再還原備份的 CLI 和對應的 marketplace 來源。安裝程式會拒絕將本機 marketplace 降級。若需要舊資料，請先在另一個僅限本人存取的 `AGENT_HOME` 內核對備份，再切換目錄。切勿覆寫使用中的 SQLite 資料庫。

## 移除 Plugin 或 CLI

只列出要移除 Plugin 的平台，先預覽再套用。共用 CLI、設定和 SQLite 收件匣都會保留。

```sh
agent-mesh uninstall claude codex agy
agent-mesh uninstall claude codex agy --yes
```

若也要移除 CLI，先等任務完成並關閉各平台 CLI。若曾設定登入啟動，先用同一個執行檔執行 `agent-mesh setup --startup on-demand --yes` 移除登入啟動項目。用 `agent-mesh stop` 停止執行中的 daemon，再移除自己安裝的執行檔。安裝包的預設位置為 `~/.local/bin/agent-mesh` 或 `%LOCALAPPDATA%\Programs\agent-mesh\agent-mesh.exe`。保留資料目錄和仍在使用的 marketplace 來源。
