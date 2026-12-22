# 發行與回復

從乾淨的 main 建置。同步更新 Cargo.toml、Cargo.lock、三個 plugin.json、install.sh、install.ps1 的 bootstrap tag 及測試中的版本。確認 GitHub repo 是 benwu95/agent-mesh，負責人已用 benwu95 登入。不要從開發中的工作目錄直接安裝 marketplace。

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -- --test-threads=1
sh scripts/bundle.sh
sh tests/installer.sh
sh tests/setup.sh
sh tests/processes.sh
sh tests/plugins.sh
sh tests/upgrade.sh
sh examples/demo.sh
```

Plugin 安裝與升級測試需要本機有 Claude Code、Codex 和 agy。它會隔離 HOME，從 tarball 安裝，搬走原目錄後執行三個 launcher、測試收發並移除 Plugin。升級測試從舊版來源開始，比對更新前後的 marketplace 登記、設定、三個平台的 Skill 與 Hook，再以本機 Git repo 驗證 Claude 和 Codex 的更新。測試使用合成事件，不呼叫模型。

## Windows x64 建置與測試

在 Windows 安裝 Rust MSVC toolchain 和 Visual Studio C++ Build Tools，確認[指令碼執行原則](./docs/getting-started.zh-TW.md#windows-10--11-x64)，再從 repo 根目錄使用 PowerShell 7 執行。Windows 使用靜態 CRT，避免額外安裝 Visual C++ Redistributable。

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -- --test-threads=1
cargo build --release --locked
.\scripts\package-windows.ps1
powershell.exe -NoProfile -NonInteractive -File .\tests\online-windows.ps1
.\tests\online-windows.ps1
.\tests\installer-windows.ps1
```

從其他平台交叉打包時，先建置相同版本的本機 release 和 `x86_64-pc-windows-msvc` release，再執行 `pwsh -File scripts/package-windows.ps1 -CrossBuild`。此模式只檢查版本與內嵌 Skill，Windows CI 另行執行 EXE 與安裝測試。

在 macOS 使用 `cargo-xwin` 和 `clang-cl` 交叉建置時，Rust 和 C 相依套件都可能在 EXE 內嵌開發者的家目錄。以下指令會同時映射兩種編譯器的路徑。

```sh
TARGET_CFLAGS="/clang:-ffile-prefix-map=$HOME=/build/home /clang:-ffile-prefix-map=$PWD=/build/src" \
  cargo xwin build --release --locked --target x86_64-pc-windows-msvc \
  --config "target.x86_64-pc-windows-msvc.rustflags=['--remap-path-prefix=$HOME=/build/home','--remap-path-prefix=$PWD=/build/src']"
```

## 發布

公開發行只使用 GitHub Actions 在乾淨的 runner 上建置的檔案。本機的 binary 和安裝包可能包含使用者名稱、原始碼路徑或封存檔擁有者資訊，請勿直接上傳。本機 macOS 和 Linux 的 `scripts/bundle.sh` 會重新建置 CLI，映射編譯路徑並清除 tar 的擁有者資訊。

`ci.yml` 在 main 和 PR 執行五個建置目標的驗證。確認 main 的 CI 通過後，才對該 commit 推送已核准的 `vX.Y.Z` tag。`release.yml` 會重跑相同檢查，核對 tag 和各平台的 CLI 版本，再發布 GitHub Release。檢查 4 個 tarball、1 個 Windows ZIP 和 SHA256SUMS，每個壓縮檔都包含原生 CLI 和 Plugin。發布後，在隔離的 HOME 驗證 README 的安裝指令可取得最新版本，並確認 `AGENT_MESH_INSTALL_VERSION` 可指定版本。已發布版本如需修正，發布新版本並保持舊 tag 不變。

自管 marketplace 由 [Claude Code](https://code.claude.com/docs/en/plugin-marketplaces) 和 [Codex](https://developers.openai.com/plugins/build/plugins) 的 catalog 提供。[Antigravity](https://antigravity.google/docs/build-plugins/) 可用 GitHub URL 安裝。各家的官方目錄有獨立審核流程。Codex 公開目錄對 lifecycle hooks 有限制，這份套件以本機 CLI 和 repo marketplace 為目標。

<a id="local-upgrade"></a>

## 直接升級

備份、升級 CLI 與 Plugin、驗證及失敗時的還原步驟，請參閱[繁體中文升級指南](./docs/guides/upgrading.zh-TW.md)或 [English upgrade guide](./docs/guides/upgrading.md)。
