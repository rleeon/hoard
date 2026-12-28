---
title: "非 Steam ゲームのセーブ同期：Heroic・Lutris・Deck"
description: "非 Steam、Heroic、Lutris、DRM フリー、独自フォルダーの PC・Steam Deck セーブ保存先と、Hoard で自動バックアップ・同期する方法。"
order: 11.5
updated: 2026-12-28
---

Steam クラウドが使えるのは Steam で購入し開発元が対応したゲームだけです。GOG オフラインインストーラー、itch.io、Heroic・Lutris・Bottles 経由のゲーム、Steam Deck に追加した非 Steam ゲーム、スタンドアロンや独自構成の PC インストールは Steam クラウドの対象外です。[Hoard](/download) はディスク上のローカルフォルダーを直接監視するため、数千本の非 Steam タイトルを自動検出し、未登録の任意フォルダーも 1 クリックで履歴付き同期できます。

## 非 Steam ゲームのセーブ保存先

基本的には Windows 版と同じ構成ですが、Linux や Steam Deck では Wine / Proton プレフィックス内に配置されます。

| 環境 | 主な保存先 |
|---|---|
| **Windows（DRM フリー・itch.io・単体）** | `Documents\My Games`、`%USERPROFILE%\Saved Games`、`%APPDATA%`、`%LOCALAPPDATA%`、`AppData\LocalLow`、またはインストール先 |
| **Steam Deck（非 Steam として追加）** | `~/.local/share/Steam/steamapps/compatdata/<10桁のID>/pfx/drive_c/users/steamuser/...` |
| **Heroic（Epic・GOG・Amazon）** | `~/Games/Heroic/Prefixes/default/<ゲーム名>/pfx/drive_c/users/steamuser/...`（または `drive_c/users/<ユーザー名>/`） |
| **Lutris** | `~/Games/<ゲーム名>/drive_c/users/<ユーザー名>/...` |
| **Bottles** | `~/.var/app/com.usebottles.bottles/data/bottles/bottles/<ボトル>/drive_c/users/<ユーザー名>/...` |

Steam Deck で特に多い落とし穴：

- **非 Steam ショートカットのランダム ID：** `compatdata/` 内に 10 桁の自動生成 ID が作られます。Steam からショートカットを削除するとプレフィックスごとセーブが消えることがあるため、事前のバックアップが重要です。
- **データベース未登録の単体ビルド：** ランチャーに紐づいていなくてもディスク上に通常のセーブファイルが書かれます。

## 未登録ゲームのセーブフォルダーを 60 秒で見つける方法

1. ゲームを起動してセーブし、終了します。
2. **Windows：** エクスプローラーで `C:\Users\<ユーザー名>` を開き、`datemodified:today` で検索して更新日時順に並べます（インストールフォルダー内も確認）。
3. **Linux / Steam Deck：** ターミナルで `find ~ -type f -mmin -5 -not -path '*/.cache/*'` を実行すると直近に更新されたファイルが分かります。

詳しくは[PC ゲームのセーブデータの場所](/guides/where-are-pc-game-saves-stored)をご覧ください。

## Hoard で非 Steam ゲームを自動バックアップ・同期する

1. PC と Steam Deck に [Hoard をインストール](/download)し、**Hoard One Free**（2 GB・3 台まで無料、カード不要）へサインインするか[自分のサーバー](/guides/self-host-hoard)を接続します。
2. **コレクション**を開きます。Hoard はコミュニティデータベース（20,000 本以上）と Heroic・Lutris・Bottles・Proton プレフィックスや Steam に追加した非 Steam ショートカットを自動スキャンします。
3. 未登録や独自フォルダーのゲームは、**セーブフォルダーを手動で一度追加**するだけです。
4. あとは普通に遊ぶだけ。セーブ時と終了時に SHA-256 検証・重複排除付きのスナップショットを残し、起動中のゲームのセーブを上書きすることはありません。

ゲームの終了時だけ、最大で 10 分に 1 回、または自分で押したときだけバックアップしたい場合は、[バックアップのタイミングを選ぶ](/guides/back-up-game-saves#ハ-ックアッフ-のタイミンク-を選ふ)をご覧ください。

Steam Deck ではゲームモードの裏で `hoardd` が動作し、[Hoard の Decky プラグイン](/download#decky)を使えば、その場でバックアップ、好きなバージョンの復元、一時停止、新しいゲームの検索ができ、アップロード・ダウンロード・失敗も通知されます。

## Hoard One かセルフホスト

Hoard は無料のオープンソース（AGPL-3.0）です。EU 拠点の **Hoard One**（2 GB・3 台無料）または PC・NAS・Raspberry Pi の `hoard-server`（当方のアカウント・テレメトリー・容量制限なし）で運用できます。[セルフホストガイド](/guides/self-host-hoard)も参照してください。

<!-- faq -->

## よくある質問

### Steam に追加した非 Steam ゲームでも Steam クラウドは使えますか？

使えません。ショートカットと Proton プレフィックスが作られるだけで、セーブは Steam クラウドにアップロードされません。

### Steam Deck から非 Steam ゲームを削除するとセーブはどうなりますか？

対応する `compatdata/<10桁のID>` プレフィックスごとセーブが削除されることがあります。Hoard で事前に保護していれば全世代が残ります。

### データベースに載っていないゲームでも同期できますか？

はい。ランチャー不要で任意のローカルフォルダーを監視でき、自動スナップショット・クラッシュ時のロールバック・端末間同期が使えます。

### Windows PC と Steam Deck の Heroic・Lutris 間で同期できますか？

はい。Windows のフォルダーと Steam Deck の Proton / Wine プレフィックス内のフォルダーを 1 つの履歴として同期できます。

### Proton や Wine のゲームがまだ開いていることを Hoard はどう知るのですか？

ゲーム自身の `.exe` で判断します。Proton と Wine では、システム上どの Windows ゲームも Wine として表示されるため、Hoard は Wine が読み込んだファイルの中からゲームの実行ファイルを見つけ、ほかのゲームと同じように認識します。そのおかげで、別のマシンから届いたセーブはゲームを終了するまで待ち、終了したときに Hoard がもう一度バックアップを取ります。

### PC と Steam Deck の間でグラフィック設定が上書きされませんか？

既定では設定ファイルもバックアップされますが、別端末への復元時には上書きしないため、Steam Deck の解像度や操作設定は保たれます。
