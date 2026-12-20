# 發行與回復

從乾淨的 main 建置。同步更新 Cargo.toml、Cargo.lock、三個 plugin.json、install.sh 及測試中的版本。確認 GitHub repo 是 benwu95/agent-mesh，負責人已用 benwu95 登入。不要從開發中的工作目錄直接安裝 marketplace。

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
sh scripts/bundle.sh
sh tests/installer.sh
sh tests/processes.sh
sh tests/plugins.sh
sh tests/upgrade.sh
sh examples/demo.sh
```

Plugin 安裝與升級測試需要本機有 Claude Code、Codex 和 agy。它會隔離 HOME，從 tarball 安裝，搬走原目錄後執行三個 launcher、測試收發並移除 Plugin。升級測試從舊版來源開始，比對更新前後的 marketplace 登記、設定、三個平台的 Skill 與 Hook，再以本機 Git repo 驗證 Claude 和 Codex 的更新。測試使用合成事件，不呼叫模型。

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

在 macOS 使用 `cargo-xwin` 和 `clang-cl` 交叉建置時，Rust 和 C 相依套件都可能在 EXE 內嵌開發者的家目錄。以下指令會同時映射兩種編譯器的路徑。

```sh
TARGET_CFLAGS="/clang:-ffile-prefix-map=$HOME=/build/home /clang:-ffile-prefix-map=$PWD=/build/src" \
  cargo xwin build --release --locked --target x86_64-pc-windows-msvc \
  --config "target.x86_64-pc-windows-msvc.rustflags=['--remap-path-prefix=$HOME=/build/home','--remap-path-prefix=$PWD=/build/src']"
```

Windows 升級時，等待進行中的任務結束，關閉使用中的 Agent 與 daemon，從新版 ZIP 的解壓目錄執行 `.\install-local.ps1`。`-CliOnly` 僅更新共用 CLI。完成後重開 Agent 並檢查 Hook 權限。

## 發布

公開發行只使用 GitHub Actions 在乾淨的 runner 上建置的檔案。本機的 binary 和安裝包可能包含使用者名稱、原始碼路徑或封存檔擁有者資訊，請勿直接上傳。本機 macOS 和 Linux 的 `scripts/bundle.sh` 會重新建置 CLI，映射編譯路徑並清除 tar 的擁有者資訊。

主分支與 PR 觸發五個建置目標的驗證。只有經授權推送和 Cargo 版本一致的 vX.Y.Z tag 才會建立 GitHub Release。檢查 5 份原生 CLI、4 個含 Plugin 的 tarball、1 個 Windows ZIP 和 SHA256SUMS。透過 GitHub repo 安裝前，確認相同版本的 release 已公開。已發布版本如需修正，發布新版本並保持舊 tag 不變。

自管 marketplace 由 [Claude Code](https://code.claude.com/docs/en/plugin-marketplaces) 和 [Codex](https://developers.openai.com/plugins/build/plugins) 的 catalog 提供。[Antigravity](https://antigravity.google/docs/build-plugins/) 可用 GitHub URL 安裝。各家的官方目錄有獨立審核流程。Codex 公開目錄對 lifecycle hooks 有限制，這份套件以本機 CLI 和 repo marketplace 為目標。

<a id="local-upgrade"></a>
## 直接升級

從 0.5.1 開始，安裝器可直接更新 0.4.0、0.5.0 及後續版本的本機安裝。升級前等進行中的任務完成，備份 CLI、marketplace 來源目錄和 AGENT_HOME。若有執行中的 daemon，用 `agent-mesh stop` 停止，升級後依原本的啟動模式重新啟動。

| 來源 | 執行位置與指令 |
| --- | --- |
| macOS / Linux 原始碼 | 新版 checkout 執行 `sh install.sh --local`，選原本的平台和 `quick` |
| GitHub Release | 使用新版本的 `sh install.sh` |
| macOS / Linux 安裝包 | 新版解壓目錄執行 `sh install-local.sh`，可在後方指定平台名稱 |
| Windows ZIP | 新版解壓目錄執行 `.\install-local.ps1` |

新安裝將 marketplace 維持在固定目錄。macOS / Linux 使用 `~/.local/share/agent-mesh/marketplace`，Windows 使用 `%LOCALAPPDATA%\Programs\agent-mesh\marketplace`。從 0.5.2 開始，安裝器會將所選平台的使用者層級登記從同一安裝目錄的 `plugin-<版本>` 遷移至 `marketplace`。安裝器只會修改相符的 Claude Code 和 Codex 來源欄位，並用原生 CLI 核對遷移結果。確認更新成功後，只清理在已檢查設定中沒有引用、內容與目前套件或已知發行版本完全一致的舊目錄。自訂檔案、無法比對的版本、符號連結及平台快取都會保留。實際版本請用 `claude plugin list --json`、`codex plugin list` 或 `agy plugin list --json` 查看。若多個平台共用來源目錄，建議一起升級。

### GitHub marketplace

若是直接從 `benwu95/agent-mesh` 安裝 Plugin，先以新版 `sh install.sh --cli-only` 更新共用 CLI。再用 `agent-mesh install claude codex agy --yes` 更新所需的平台。Claude Code 會更新 marketplace 與使用者層級的 Plugin，Codex 會更新 Git snapshot 再套用 Plugin。agy 透過原生 install 更新。自訂本機 marketplace 請先更新該來源，再以 `agent-mesh install claude codex --source PATH --yes` 指定同一路徑。

同名 marketplace 指向其他來源時，安裝器會停止。請核對 `claude plugin marketplace list --json` 或 `codex plugin marketplace list --json`，沿用原本來源。若原生更新指令失敗，安裝器會嘗試還原來源登記和受管理的本機目錄，保留舊 CLI。各平台自行管理快取，已成功更新的平台可能保留新版。排除失敗原因後可重跑相同升級指令。

### 驗證與回復

重開各 Agent，檢查 Hook 權限，在原工作目錄恢復原對話。用 `agent-mesh --version` 核對 CLI，並用 `agent-mesh list --all` 核對身分。0.4.0 未記錄行程啟動時間，會等下次 join 或啟動、輸入事件才重新綁定，已離線的歷史紀錄不會自動改判為在線。

需要回復時先停止服務，保留目前的設定與資料，再還原升級前備份的 CLI 和對應的 marketplace 來源。若需要還原資料，請在另一個私有目錄載入備份，核對歷史後再切換。不要覆寫使用中的 SQLite。
