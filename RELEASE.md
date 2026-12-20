# 發行與回復

從乾淨的 main 建置。同步更新 Cargo.toml、Cargo.lock、三個 plugin.json、install.sh 及測試中的版本。確認 GitHub repo 是 benwu95/agent-mesh，負責人已用 benwu95 登入。不要從開發中的工作目錄直接安裝 marketplace。

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
sh tests/installer.sh
sh tests/processes.sh
sh tests/plugins.sh
sh examples/demo.sh
```

最後一組 Plugin 測試需要本機有 Claude Code、Codex 和 agy。它會隔離 HOME，從 tarball 安裝，搬走原目錄後執行三個 launcher、測試收發並移除 Plugin。測試使用合成事件，不呼叫模型。

## Windows x64 建置與升級

在 Windows 安裝 Rust MSVC toolchain 和 Visual Studio C++ Build Tools，從 repo 根目錄使用 PowerShell 7 執行。Windows 使用靜態 CRT，避免額外安裝 Visual C++ Redistributable。

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
.\scripts\package-windows.ps1
.\tests\installer-windows.ps1
```

從其他平台交叉打包時，先建置相同版本的本機 release 和 `x86_64-pc-windows-msvc` release，再執行 `pwsh -File scripts/package-windows.ps1 -CrossBuild`。此模式只檢查版本與內嵌 Skill，Windows CI 另行執行 EXE 與安裝測試。

Windows 升級前，依上方回復步驟停止登入啟動和 daemon，保留 AGENT_HOME。用舊版 CLI 解除已安裝的 Plugin，確認同名 marketplace 僅屬於舊安裝，再用下方 Claude Code 和 Codex 的 marketplace remove 指令移除對應來源。備份 `%LOCALAPPDATA%\Programs\agent-mesh`，將舊 EXE 移出原路徑。解壓新版 ZIP，執行 `.\install-local.ps1`。若要回復，使用已驗證的備份和同一套移除流程。

## 發布

主分支與 PR 觸發五個建置目標的驗證。只有經授權推送和 Cargo 版本一致的 vX.Y.Z tag 才會建立 GitHub Release。檢查 5 份原生 CLI、4 個含 Plugin 的 tarball、1 個 Windows ZIP 和 SHA256SUMS。透過 GitHub repo 安裝前，確認相同版本的 release 已公開。已發布版本如需修正，發布新版本並保持舊 tag 不變。

自管 marketplace 由 [Claude Code](https://code.claude.com/docs/en/plugin-marketplaces) 和 [Codex](https://developers.openai.com/plugins/build/plugins) 的 catalog 提供。[Antigravity](https://antigravity.google/docs/build-plugins/) 可用 GitHub URL 安裝。各家的官方目錄有獨立審核流程。Codex 公開目錄對 lifecycle hooks 有限制，這份套件以本機 CLI 和 repo marketplace 為目標。

## 回復

升級前先等任務結束，停止 daemon 並備份整個 AGENT_HOME。若已設定登入啟動，使用原 binary 切換至 on-demand。用 uninstall 移除對應 Plugin，保存目前 binary 與設定，安裝已驗證的前版。若需要還原資料，使用另外一個私有目錄載入備份並核對歷史後再切換。不要覆寫仍在使用的 SQLite。

<a id="local-upgrade"></a>
## macOS / Linux 從 0.4.0 本機原始碼安裝升級到 0.5.0

完成進行中的任務後，關閉使用中的 Agent。若啟用了登入服務，先用舊 CLI 切換至 `setup --startup on-demand --yes`。若 daemon 正在執行，用 `~/.local/bin/agent-mesh stop` 停止，備份原 CLI 與整個 AGENT_HOME。保留原本的設定和 SQLite。

本機 marketplace 的來源路徑包含版本。請先確認 Claude Code 和 Codex 的 `agent-mesh` marketplace 指向 `~/.local/share/agent-mesh/plugin-0.4.0`。同名 marketplace 指向其他來源時不要移除。直接執行新版安裝器可能會更新 CLI 後才遇到 marketplace 來源衝突。以下以三者都有安裝為例，只對已安裝的 CLI 執行對應步驟。從新版 repo 根目錄執行。

```sh
~/.local/bin/agent-mesh uninstall claude codex agy --yes
claude plugin marketplace remove agent-mesh --scope user
codex plugin marketplace remove agent-mesh
sh install.sh --local
```

重開各 CLI，檢查 Hook 權限，在原工作目錄恢復原對話。用 `agent-mesh list --all` 核對 ID 與狀態。舊版沒有記錄行程啟動時間，會等到下次 join 或啟動、輸入事件才重新綁定。已離線的歷史紀錄不會自動改判為在線。若先前使用登入啟動，按原設定恢復。

## macOS / Linux 從 0.3.0 本機安裝包升級到 0.4.0

這個流程只適用於用 install-local.sh 安裝的版本。先完成進行中的任務，關閉使用中的 Agent，停止 daemon 並備份 AGENT_HOME。若有啟用登入服務，先用舊 CLI 執行 `setup --startup on-demand --yes`。升級不需要清空 inbox 或重新建立資料庫。

確認要替換的是自己安裝的 agent-mesh marketplace，且來源是舊版 `~/.local/share/agent-mesh/plugin-0.3.0`。Claude Code、Codex 在移除 Plugin 後仍會記住這個來源。以下以三者都有安裝為例，只對已安裝的 CLI 執行對應步驟。在新版安裝包解壓目錄執行，確認備份檔名尚未被使用。

```sh
cli="$HOME/.local/bin/agent-mesh"
"$cli" uninstall claude codex agy --yes
claude plugin marketplace remove agent-mesh --scope user
codex plugin marketplace remove agent-mesh
mv -n "$cli" "$cli.0.3.0"
sh install-local.sh
"$cli" --version
```

重新開啟各 CLI，確認 Hook 信任狀態。請原本的 agent「列出所有使用過 Agent Mesh 的 session」檢查本機歷史，再以 discover 檢查未配對行程。0.4.0 的 CLI、daemon 和 Plugin 都要更新。先前未記錄的時間與 PID 會缺少，重新加入後才會取得新資料。
