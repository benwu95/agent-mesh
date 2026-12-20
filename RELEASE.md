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

## 發布

主分支與 PR 觸發四平台驗證。只有經授權推送和 Cargo 版本一致的 vX.Y.Z tag 才會建立 GitHub Release。檢查 4 份原生 CLI、4 個含 Plugin 的 tarball 和 SHA256SUMS。透過 GitHub repo 安裝前，確認相同版本的 release 已公開。已發布版本如需修正，發布新版本並保持舊 tag 不變。

自管 marketplace 由 [Claude Code](https://code.claude.com/docs/en/plugin-marketplaces) 和 [Codex](https://developers.openai.com/plugins/build/plugins) 的 catalog 提供。[Antigravity](https://antigravity.google/docs/build-plugins/) 可用 GitHub URL 安裝。各家的官方目錄有獨立審核流程。Codex 公開目錄對 lifecycle hooks 有限制，這份套件以本機 CLI 和 repo marketplace 為目標。

## 回復

升級前先等任務結束，停止 daemon 並備份整個 AGENT_HOME。若已設定登入啟動，使用原 binary 切換至 on-demand。用 uninstall 移除對應 Plugin，保存目前 binary 與設定，安裝已驗證的前版。若需要還原資料，使用另外一個私有目錄載入備份並核對歷史後再切換。不要覆寫仍在使用的 SQLite。

## 從 0.2.0 本機安裝包升級到 0.3.0

這個流程只適用於用 install-local.sh 安裝的版本。先完成進行中的任務，關閉使用中的 Agent，停止 daemon 並備份 AGENT_HOME。若有啟用登入服務，先用舊 CLI 執行 `setup --startup on-demand --yes`。升級不需要清空 inbox 或重新建立資料庫。

確認要替換的是自己安裝的 agent-mesh marketplace，且來源是舊版 `~/.local/share/agent-mesh/plugin-0.2.0`。Claude Code、Codex 在移除 Plugin 後仍會記住這個來源。以下以三者都有安裝為例，只對已安裝的 CLI 執行對應步驟。在新版安裝包解壓目錄執行，確認備份檔名尚未被使用。

```sh
cli="$HOME/.local/bin/agent-mesh"
"$cli" uninstall claude codex agy --yes
claude plugin marketplace remove agent-mesh --scope user
codex plugin marketplace remove agent-mesh
mv -n "$cli" "$cli.0.2.0"
sh install-local.sh
"$cli" --version
```

重新開啟各 CLI，確認 Hook 信任狀態。請原本的 agent「列出所有使用過 Agent Mesh 的 session」檢查本機歷史，再以 discover 檢查未配對行程。0.3.0 的 CLI、daemon 和 Plugin 都要更新。先前未記錄的時間與 PID 會缺少，重新加入後才會取得新資料。
