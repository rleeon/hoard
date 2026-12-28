---
title: "GTA 6 セーブデータの場所と PC バックアップ（PS5・Xbox・PC）"
description: "GTA 6 の PS5・Xbox でのセーブ保存先、PC 版で予想されるパス、そして非 Steam や独自フォルダーの PC セーブを Hoard で自動バックアップ・同期する方法。"
order: 25
updated: 2026-12-28
---

GTA 6 は現在 **PS5 と Xbox Series X|S のコンソール版のみ**で、Rockstar から公式の PC 版発売日は発表されていません。コンソール版のセーブは本体のクローズドな領域とコンソール側のクラウドに保管され、PC からフォルダーとして開くことはできません。以下ではコンソールでの保存先、過去の Rockstar PC 作品から予想されるパス、そして **一覧にない PC インストールや独自フォルダーのセーブを [Hoard](/download) で自動バックアップ・同期する方法**をまとめます。

## コンソールでの GTA 6 セーブデータの場所

- **PS5：** 本体ストレージに保存されます。PlayStation Plus に加入していれば自動でクラウドにもアップロードされますが、未加入の場合は本体内の 1 コピーのみです。
- **Xbox Series X|S：** 本体に保存され、Microsoft アカウントの Xbox クラウドへ無料・自動で同期されます。

どちらも PC から通常のフォルダーとして参照はできません。PS5 の USB バックアップ機能は本体丸ごとの退避用で、PS5 以外では復元できません。

## PC 版 GTA 6 のセーブ保存先（予想）

最近の Rockstar PC 作品はすべて `Documents\Rockstar Games` 配下の同じ構成を使っています。

- **GTA V Legacy：** `%USERPROFILE%\Documents\Rockstar Games\GTA V\Profiles\<プロフィールID>`
- **GTA V Enhanced：** `%USERPROFILE%\Documents\Rockstar Games\GTAV Enhanced\Profiles\<プロフィールID>`
- **Red Dead Redemption 2：** `%USERPROFILE%\Documents\Rockstar Games\Red Dead Redemption 2\Profiles\<プロフィールID>`

アカウントごとに `Profiles\<プロフィールID>` のフォルダーが作られます。前例からすると公式 PC 版も `Documents\Rockstar Games\<ゲーム名>\Profiles\<プロフィールID>` になる可能性が高いですが、**まだ公式発表ではありません**。PC 版が出次第このページを実パスへ更新します。

Windows で `Documents` が OneDrive に同期されている場合は `%USERPROFILE%\OneDrive\Documents\Rockstar Games` に移動し、プレイ中の競合原因になります。[OneDrive とセーブデータ](/guides/onedrive-game-saves)も参照してください。

## PC の GTA 6 セーブをバックアップ・同期する方法（任意フォルダー対応）

Hoard は Steam クラウドや Rockstar Games Launcher、コミュニティデータベースへの登録に依存しません。**ディスク上のローカルフォルダーを直接監視**するため、非 Steam・スタンドアロン・独自パスの PC インストールでもすぐにバックアップと同期ができます。

データベース未登録や独自フォルダーを保護する手順：

1. **実際のセーブフォルダーを特定する。** `Documents\Rockstar Games`、`%APPDATA%`、`%LOCALAPPDATA%`、`%USERPROFILE%\Saved Games`、またはゲーム本体のインストールフォルダー内を確認します。確実に見つけるには、ゲーム内でセーブして終了した直後にエクスプローラーで `C:\Users\<ユーザー名>` 内を `datemodified:today` で検索します（Linux・Steam Deck なら `find ~ -type f -mmin -5 -not -path '*/.cache/*'`）。詳しくは[PC ゲームのセーブデータの場所](/guides/where-are-pc-game-saves-stored)を参照してください。
2. **Hoard にフォルダーを手動登録する。** [Hoard をダウンロード](/download)（Windows・Linux・macOS・Steam Deck 対応）し、Hoard One Free（2 GB・3 台まで無料、カード不要）へサインインするか[自分のサーバー](/guides/self-host-hoard)を接続します。**コレクション**からそのフォルダーをカスタムゲームとして一度指定するだけです。
3. **履歴付きで自動保護・同期する。** ゲームがセーブするたび、そして終了時にもう一度、Hoard が SHA-256 検証・重複排除付きのスナップショットを残します。クラッシュでセーブが破損しても履歴から 1 クリックで前の状態へ戻せ、別の PC や Steam Deck とも同期できます。

ゲームの終了時だけ、最大で 10 分に 1 回、または自分で押したときだけバックアップしたい場合は、[バックアップのタイミングを選ぶ](/guides/back-up-game-saves#ハ-ックアッフ-のタイミンク-を選ふ)をご覧ください。

その他の非 Steam タイトルについては[非 Steam ゲームのセーブ同期](/guides/non-steam-game-saves)をご覧ください。

## PC 版における Rockstar 独自のクラウドセーブ

GTA V や Red Dead Redemption 2 の PC 版では、Steam 購入版でも Steam クラウドではなく Rockstar Games Launcher 経由で同期します。最新状態のみを保持し履歴はないため、破損したセーブが同期されると正常なデータも上書きされます。Hoard を併用すれば全世代の履歴が残ります。

## それまで PC で GTA V や Red Dead Redemption 2 を遊ぶなら

どちらもすでに PC 版があり、Hoard が使うコミュニティのセーブデータベースにも載っています。フォルダーを指定する必要はなく、Hoard が `Profiles` フォルダーを自分で見つけます。Rockstar のランチャーが残すのは最新のコピーだけなので、クラッシュや相性の悪い Mod のあとに昨日のセーブへ戻してくれるのは履歴です。設定はほかのゲームと同じです。[ゲームのセーブをバックアップする方法](/guides/back-up-game-saves)と[複数の PC でセーブを同期する方法](/guides/sync-game-saves-across-pcs)をご覧ください。

## コンソール版のセーブは Hoard でバックアップできますか？

PS5・Xbox では使えません。Hoard は Windows・macOS・Linux・Steam Deck のローカルファイル専用です。

<!-- faq -->

## よくある質問

### GTA 6 の PC 版は出ていますか？

公式にはまだ出ていません。PS5 と Xbox Series X|S が先行しており、Rockstar から PC 版の公式発売日は未発表です。

### PS5・Xbox の GTA 6 セーブはどこにありますか？

PS5 は本体と（自動アップロード有効時の）PlayStation Plus クラウド、Xbox Series X|S は本体と無料の Xbox クラウドにあります。

### データベース未登録やランチャーなしの GTA 6 PC セーブも Hoard でバックアップできますか？

はい。Hoard は Steam や Rockstar Launcher を使わずローカルフォルダー単位で監視できます。カスタムゲームとしてフォルダーを一度指定すれば、毎回のセーブを履歴付きで自動バックアップし、クラッシュによる破損時も 1 クリックで復元できます。

### オートセーブが 1 枠しかなく上書き・破損した場合は？

ゲーム側が 1 つのオートセーブファイルを上書きしていても、Hoard は書き込みごとに重複排除された別バージョンとして履歴に保存します。破損しても過去の任意時点へ戻せます。

### オンラインの進行データもセーブフォルダーに入りますか？

Rockstar の PC タイトル（GTA オンライン等）ではオンライン進行は Rockstar のサーバー側に保存されるため、ローカルバックアップの対象はストーリーモードのみです。
