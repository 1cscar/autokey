# 與上游同步

本專案修改自 [BopoMola](https://github.com/Nanako0129/BopoMola)，基準是 commit `d7d300216689a6a9e8515089dd600521f5d196ba`。平時固定在基準上，需要時才手動同步。

1. 在乾淨的工作樹執行 `scripts/sync-upstream.sh <上游 commit>`。它從目前分支開出 `sync/<commit>`，合併該 commit，再跑身分檢查。
2. 有衝突時腳本會停下。解完並提交後，執行 `scripts/sync-upstream.sh --check`。
3. 依 `CONTRIBUTING.md` 跑完受影響的測試，再把同步分支併回。腳本不會推送。
4. 更新本檔與「關於」頁的基準 commit。

同步時要確認：

- `windows/proto/src/ids.rs` 保留本專案的兩組身分。
- `windows/settings/src/updater.rs` 的更新來源、下載網址與公鑰仍是本專案的（公鑰和 `macos/update-key.pub` 相同），沒有被改回上游的。
- 安裝資料夾、UpgradeCode、捷徑與產品名稱沒有被改回。
- 按鍵習慣 0、1、2 的測試不變。
