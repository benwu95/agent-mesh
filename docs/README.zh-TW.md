# Agent Mesh 文件
[English](./README.md) • [專案首頁](../README.zh-TW.md)

先用[快速上手](../README.zh-TW.md#快速上手)在兩個 repo 之間提問。接著可以依需求調整 session 加入、接收工作或連接其他 daemon 的方式。

## 入門指南

[開始使用](./getting-started.zh-TW.md)涵蓋 GitHub Release、Plugin 和原生 Windows 安裝，以及如何驗證安裝並送出第一則訊息。

## 核心概念

[運作原理](./concepts/how-it-works.zh-TW.md)從一則請求看共用 Skill、CLI 和 daemon 如何分工，並說明通知能證明什麼、訊息存在哪裡，以及 ACP 和 A2A 的差異。

## 操作指南

| 我想要… | 指南 |
| --- | --- |
| 在其他 worktree 找到指定的 agent、開始討論或留言給離線的 session | [探索與聯絡 session](./guides/sessions.zh-TW.md) |
| 讓 agent 在第一次提問前上線，收到請求時自動回覆 | [Managed Agent](./guides/managed-agents.zh-TW.md) |
| 讓兩個 daemon 互相委派工作，或連接外部 peer | [透過 A2A 連線](./guides/a2a.zh-TW.md) |
| 直接升級 CLI 和 Plugin、檢查權限或移除整合 | [升級與移除](./guides/upgrading.zh-TW.md) |

## 參考資料

- [CLI 參考](./reference/cli-reference.zh-TW.md)列出指令、選項、session 身分與任務結果。
- [設定參考](./reference/configuration.zh-TW.md)整理設定值、預設行為、環境變數和喚醒方式。

## 開發

[開發指南](../CONTRIBUTING.zh-TW.md)涵蓋原始碼建置、本機範例、Plugin 開發與測試。
