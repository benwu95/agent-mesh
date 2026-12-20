# 發行與回復

從乾淨的 main 建置。同步更新 Cargo.toml、Cargo.lock、三個 plugin.json、install.sh 及測試中的版本。確認 GitHub repo 是 benwu95/agent-mesh，負責人已用 benwu95 登入。不要從開發中的工作目錄直接安裝 marketplace。

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
sh tests/installer.sh
sh tests/plugins.sh
sh examples/demo.sh
```

最後一組 Plugin 測試需要本機有 Claude Code、Codex 和 agy。它會隔離 HOME，從 tarball 安裝，搬走原目錄後執行三個 launcher、測試收發並移除 Plugin。測試使用合成事件，不呼叫模型。

## 發布

主分支與 PR 觸發四平台驗證。只有經授權推送和 Cargo 版本一致的 vX.Y.Z tag 才會建立 GitHub Release。檢查 4 份原生 CLI、4 個含 Plugin 的 tarball 和 SHA256SUMS。透過 GitHub repo 安裝前，確認相同版本的 release 已公開。已發布版本如需修正，發布新版本並保持舊 tag 不變。

自管 marketplace 由 [Claude Code](https://code.claude.com/docs/en/plugin-marketplaces) 和 [Codex](https://developers.openai.com/plugins/build/plugins) 的 catalog 提供。[Antigravity](https://antigravity.google/docs/build-plugins/) 可用 GitHub URL 安裝。各家的官方目錄有獨立審核流程。Codex 公開目錄對 lifecycle hooks 有限制，這份套件以本機 CLI 和 repo marketplace 為目標。

## 回復

升級前先等任務結束，停止 daemon 並備份整個 AGENT_HOME。若已設定登入啟動，使用原 binary 切換至 on-demand。用 uninstall 移除對應 Plugin，保存目前 binary 與設定，安裝已驗證的前版。若需要還原資料，使用另外一個私有目錄載入備份並核對歷史後再切換。不要覆寫仍在使用的 SQLite。
