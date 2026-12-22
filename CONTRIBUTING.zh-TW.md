# 參與 Agent Mesh 開發
[English](./CONTRIBUTING.md) • [首頁](./README.zh-TW.md) • [文件](./docs/README.zh-TW.md)

開發時請使用原始碼 checkout。安裝發布版本請參閱[入門指南](./docs/getting-started.zh-TW.md)，更新現有安裝請參閱[升級指南](./docs/guides/upgrading.zh-TW.md)。

## 從原始碼建置

安裝 Git、Rust stable、Cargo、rustfmt、Clippy，以及編譯內建 SQLite 所需的 C 編譯器。Windows x64 請使用 MSVC toolchain 和 Visual Studio C++ Build Tools。第一次建置可能需要下載相依套件。

```sh
git clone https://github.com/benwu95/agent-mesh.git
cd agent-mesh
cargo build --locked
cargo run --locked -- --help
```

之後的指令都在 repo 根目錄執行。`cargo run --locked --` 會視需要重新建置，並執行目前 checkout 的 CLI。CLI 和 daemon 共用同一個執行檔，執行中的 daemon 要重新啟動才會套用新版程式碼。

在 macOS 或 Linux 上，不需安裝 Agent Mesh 或登入模型服務就能試跑一次委派。範例會沿用現有的 release 執行檔，因此修改後要先重新建置。

```sh
cargo build --release --locked
sh examples/demo.sh
```

確認輸出包含 `Review complete` 和 `completed`。範例會啟動獨立的 daemon、註冊兩個手動 session，並在結束時清除暫存的 `AGENT_HOME`。

## 安裝目前的 checkout

在 macOS 或 Linux 上，需要更新自己帳號下的安裝版本時才執行下列指令。安裝程式會從同一份 checkout 建置 CLI 並打包 Plugin。即使在 repo 內，省略 `--local` 仍會從 GitHub Releases 下載。

```sh
sh install.sh --local
```

選擇偵測到的平台、核對安裝計畫，再輸入 `yes` 套用。若只需要 CLI，請加上 `--cli-only`。確認 `PATH` 包含 `~/.local/bin`，重新啟動各平台 CLI、審查 Hook 權限，並各開啟一段對話。Codex 可用 `/hooks` 查看。另開終端機確認結果。

```sh
agent-mesh --version
agent-mesh doctor
agent-mesh list --all --skill agent-communication
```

在 Windows 上，先依[測試](#測試)中的 PowerShell 指令建置 ZIP。解壓縮至空目錄，確認[指令碼執行原則](./docs/getting-started.zh-TW.md#windows-10--11-x64)後，在該目錄執行 `.\install-local.ps1`。加上 `-CliOnly` 可略過 Plugin。

## 從原始碼測試 Plugin

若要在隔離環境測試，請執行下方的 Plugin 測試套件。在 macOS 或 Linux 上手動開發時，以下指令會修改目前帳號的安裝版本與平台登記。請使用尚未登記 Agent Mesh marketplace 的帳號，並保留登記的目錄。

開始前確認 `target/agent-mesh-plugin` 尚未存在。打包指令碼會建立乾淨的目錄，只放入發行所需的檔案。避免直接登記開發中的工作目錄。

```sh
sh install.sh --local --cli-only
sh scripts/package.sh
src="$PWD/target/agent-mesh-plugin"
```

在同一個 shell 只執行要測試的平台指令，再核對 Plugin 清單與 session 登記。

**Claude Code**

```sh
claude plugin install agent-mesh --marketplace "$src"
claude plugin list --json
```

**Codex**

```sh
codex plugin marketplace add "$src"
codex plugin add agent-mesh@agent-mesh
codex plugin list
```

**Antigravity CLI**

```sh
agy plugin install "$src"
agy plugin list --json
```

## 測試

在目前平台執行 Rust 檢查。整合測試需要本機 IPC 與 loopback 監聽權限。若要單獨驗證 session 路由，執行 `cargo test --locked --test local`。若要驗證 peer 通訊，執行 `cargo test --locked --test a2a`。這兩個測試套件各自驗證四個參與者之間的十二種傳送方向。

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -- --test-threads=1
```

**macOS 和 Linux。** 先打包，再進行設定與行程測試。互動式安裝測試需要 Python 3，行程測試使用 `script` 配置終端機。

```sh
sh tests/installer.sh
sh scripts/bundle.sh
sh tests/setup.sh
sh tests/processes.sh
sh examples/demo.sh
```

變更 Plugin 或升級流程時，先確認 `PATH` 能找到 `claude`、`codex` 和 `agy`，再執行以下兩個測試套件。測試使用暫存家目錄、實際的平台 CLI 及模擬事件，無須呼叫模型。

```sh
sh tests/plugins.sh
sh tests/upgrade.sh
```

**Windows x64。** 先確認[指令碼執行原則](./docs/getting-started.zh-TW.md#windows-10--11-x64)，再使用 PowerShell 7 建置並測試原生安裝包。安裝測試會使用暫存安裝目錄。

```powershell
cargo build --release --locked
.\scripts\package-windows.ps1
.\tests\installer-windows.ps1
```

## 提出變更

1. 從 `main` 建立分支。查閱 `prospec/CONSTITUTION.md` 與 `prospec/specs/features/` 中的相關規格。變更行為時，先說明預期結果，再用隔離的測試環境補上回歸測試。
2. 同步維護 CLI 說明、JSON 輸出、共用的 `skills/agent-communication/SKILL.md` 和雙語文件。新增成對的頁面時，在 `scripts/doc-pages.txt` 加入不含語言和副檔名的路徑。
3. 使用 Conventional Commits 格式提交單一主題的變更，例如 `fix(sessions): preserve queued replies`。向 `main` 提出 pull request，列出重現步驟、測試結果與未驗證的平台。請移除範例和記錄檔中的憑證、私人路徑與對話內容。

原生平台檢查定義在 `.github/workflows/ci.yml`，發行流程也會使用這些檢查。維護者發布版本時請參閱[發行清單](./RELEASE.md)。Agent Mesh 採用 MIT License。
