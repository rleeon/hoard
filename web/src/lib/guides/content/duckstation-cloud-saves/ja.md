---
title: "DuckStation クラウドセーブ：PS1 を PC と Deck で同期"
description: "DuckStation にはクラウドセーブがありません。PS1 メモリーカードを PC と Steam Deck で自動同期・履歴保存する方法、保存先と注意点。"
order: 16.5
updated: 2026-12-28
---

DuckStation には標準のクラウド同期機能がなく、PS1 メモリーカードはプレイした端末のローカルフォルダーに留まります。[Hoard](/download) を組み合わせれば、DuckStation がカードに書き込むたびに `memcards` フォルダーを自動バックアップし、別の PC や Steam Deck へ最新データを同期し、全世代の履歴をいつでも復元できます。

## DuckStation のセーブデータの場所

DuckStation は PlayStation 1 のメモリーカード（`.mcd` ファイル）を `memcards` フォルダーに保存します。

- **Windows：** `%LOCALAPPDATA%\DuckStation\memcards`。古い環境では `Documents\DuckStation\memcards`、ポータブル版では実行ファイル横の `memcards` です。
- **Linux：** `~/.local/share/duckstation/memcards`。
- **Steam Deck（Flatpak）：** `~/.var/app/org.duckstation.DuckStation/data/duckstation/memcards`（旧ビルドは `config/duckstation/memcards` の場合あり）。EmuDeck では `~/Emulation/saves/duckstation` がそこを指します。
- **macOS：** `~/Library/Application Support/DuckStation/memcards`。

DuckStation の **Settings → Folders** で実際のフォルダーを確認できます。Hoard は Windows・Linux・Steam Deck の Flatpak を自動検出し、macOS やポータブル版も一度 `memcards` を指定するだけで対応します。

## ゲーム別カードと共有カード

**Settings → Memory Cards** で Slot 1 の方式を選べます。

- **Separate Card Per Game (Title)（推奨）：** ゲームのシリアルごとに `SLUS-00707_1.mcd` のような `.mcd` を作成します。遊んだタイトルだけ更新されるため転送量が小さく、履歴も分かりやすくなります。
- **Shared Card：** 全ゲームを 1 つの `shared_card_1.mcd`（128 KB）にまとめます。

どちらを使う場合も、**すべての端末で同じ設定に揃えてください**。設定が違うとファイル名が一致せず、片方で空のカードに見えてしまいます。

## 日常の同期の流れ

PC で遊んでゲーム内セーブすると、`memcards` の変化が止まった時点で Hoard が変更された `.mcd` ファイルを圧縮・SHA-256 検証付きでアップロードします。次に Steam Deck をオンラインにした際、起動前に最新カードが自動ダウンロードされます。両方の端末を同時に起動しておく必要はありません。ゲームの終了時だけ、最大で 10 分に 1 回、または自分で押したときだけバックアップしたい場合は、[バックアップのタイミングを選ぶ](/guides/back-up-game-saves#ハ-ックアッフ-のタイミンク-を選ふ)をご覧ください。

Decky Loader を使っている場合は、[Hoard の Decky プラグイン](/download#decky)で、ゲームモードを離れずにバックアップ、好きなバージョンの復元、一時停止ができ、セーブのアップロードやダウンロードも通知されます。

## 注意点

- **ゲームだけでなく DuckStation 本体を閉じる。** スリープではプロセスが終了しないため、端末を切り替える前にエミュレーターを閉じてください。
- **同じリージョンのディスクを使う。** NTSC-U・PAL・NTSC-J はシリアルが異なるためゲーム別カードを共有できません。
- **ステートセーブはバージョン依存。** `savestates/` は DuckStation のバージョンが変わると壊れやすいため、Hoard は通常のメモリーカードのみを既定で同期します。ステートも必要な場合は手動追加し、全端末で同じバージョンを保ってください。

## セットアップ手順

1. PC と Steam Deck に [Hoard をインストール](/download)し、Hoard One Free（2 GB・3 台まで無料、カード不要）へサインインするか[自分のサーバー](/guides/self-host-hoard)を接続します。
2. **コレクション** を開き、DuckStation があるか確認します。ない場合やポータブル版の場合は **設定 → 検出 → 手動で監視** の **エミュレーター** で追加します（`memcards` フォルダーを指定）。
3. 両端末の DuckStation でメモリーカード方式が一致しているか確認します。
4. プレイしてゲーム内セーブ後、DuckStation を閉じます。

## Hoard One か自分のサーバーで

Hoard は無料のオープンソース（AGPL-3.0）です。管理サーバー **Hoard One** は EU 拠点で 2 GB・3 台まで無料。PC・NAS・Raspberry Pi で `hoard-server` をセルフホストすれば、当方のアカウントもテレメトリーも容量制限もありません。[セルフホストガイド](/guides/self-host-hoard)と[エミュレーター同期ガイド](/guides/back-up-emulator-saves)もご覧ください。

<!-- faq -->

## よくある質問

### DuckStation にクラウドセーブ機能はありますか？

ありません。ローカルの `memcards` フォルダーに保存されるだけです。Hoard でそのフォルダーを監視すれば履歴付きで自動同期できます。

### Windows と Steam Deck で DuckStation のセーブを同期できますか？

はい。Hoard は Windows のパスと Steam Deck の Flatpak・EmuDeck パスを自動検出し、1 つの履歴として同期します。

### ゲーム別カードと共有カードはどちらがおすすめですか？

Separate Card Per Game（タイトル別）がおすすめです。タイトル単位で `.mcd` が分かれるため履歴管理が明確になります。すべての端末で同じ設定にしてください。

### ステートセーブも同期できますか？

バージョン更新で壊れやすいため既定では対象外です。必要な場合は `savestates` を手動追加し、各端末の DuckStation バージョンを揃えてください。

### Android 版 DuckStation には対応していますか？

現在は非対応です。Hoard は Windows・macOS・Linux・Steam Deck で動作します。
