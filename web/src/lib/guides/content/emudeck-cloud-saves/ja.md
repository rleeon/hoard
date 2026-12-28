---
title: "EmuDeck クラウドセーブ：Steam Deck と PC を自動同期"
description: "EmuDeck のエミュレーターセーブを Steam Deck と PC 間で自動同期・履歴保存する方法。~/Emulation/saves の仕組み、Decky プラグイン、設定手順。"
order: 14.5
updated: 2026-12-28
---

EmuDeck は Steam Deck 上のエミュレーター環境を整え、セーブを `~/Emulation/saves/` 配下にまとめてくれますが、Windows や Linux PC と履歴付きで自動同期し続けるのは別の課題です。[Hoard](/download) はゲームモードの裏で EmuDeck のセーブを自動バックアップ・同期し、[Decky Loader プラグイン](/download#decky)とも連携し、Steam Deck と PC の異なるパスをエミュレーター単位で自動的に結び付けます。

## EmuDeck のセーブ構成

EmuDeck は `~/Emulation/saves/`（SD カード構成では `<microSD>/Emulation/saves/`）にエミュレーターごとのフォルダーを置きます。多くは各 Flatpak 領域（`~/.var/app/<app-id>/...`）へのシンボリックリンクで、RetroArch は `~/Emulation/saves/retroarch/saves` を直接参照します。

主な EmuDeck のパス：

- **RetroArch：** `~/Emulation/saves/retroarch/saves`（ステートは `states`）
- **PCSX2（PS2）：** `~/Emulation/saves/pcsx2/saves`
- **Dolphin（GameCube / Wii）：** `~/Emulation/saves/dolphin/GC` と `Wii`
- **DuckStation（PS1）：** `~/Emulation/saves/duckstation/saves`
- **PPSSPP（PSP）：** `~/Emulation/saves/ppsspp/saves`
- **RPCS3（PS3）：** `~/Emulation/saves/rpcs3/saves`
- **Cemu（Wii U）：** `~/Emulation/saves/cemu/saves`

## EmuDeck のセーブを手動でバックアップする

`~/Emulation/saves` を USB メモリーにコピーすればバックアップになりそうですが、そうとは限りません。フォルダーがリンクになっている場所では、その先のセーブではなくリンクだけをコピーしてしまうことがあります。これは EmuDeck の公式 Wiki でも注意されています。

本物のファイルを取り出すには、エミュレーターを閉じて **デスクトップモード** に切り替え、Konsole を開いて、リンクをたどるアーカイブを作ります。

```
tar -chzf ~/emudeck-saves.tar.gz -C ~/Emulation saves
```

リンクをたどるのは `h` の働きです。EmuDeck が microSD カードにある場合は、`~/Emulation` をカード上のフォルダーに置き換えてください。ファイルが見つからないという警告は、たいていインストールしていないエミュレーターへのリンクで、残りはそのままコピーされます。最後に `emudeck-saves.tar.gz` を Deck 以外の場所へ移します。

これで手に入るのは、ある日のコピー 1 つです。セーブのたびに新しいバージョンを残したいなら、Hoard に任せてください。ゲームの終了時だけ、最大で 10 分に 1 回、または自分で押したときだけバックアップしたい場合は、[バックアップのタイミングを選ぶ](/guides/back-up-game-saves#ハ-ックアッフ-のタイミンク-を選ふ)をご覧ください。

## EmuDeck CloudSync と Hoard の違い

EmuDeck 標準の CloudSync は Rclone で Google Drive や OneDrive に上書きミラーするため、最新状態しか残らず、破損したメモリーカードがそのまま別端末を上書きするリスクがあります。

Hoard は Windows・Linux・macOS・Steam Deck（Flatpak・EmuDeck）の 21 種類のエミュレータープリセットに対応し、異なる OS 間のパスを自動で対応付け、**すべての世代をコンテンツハッシュ重複排除で保存**し、SHA-256 で検証します。

## EmuDeck と Decky でのセットアップ手順

1. Steam Deck を**デスクトップモード**に切り替え、[ダウンロードページ](/download)から Linux 版 **Hoard Setup** を実行します。ホームフォルダーに入るため SteamOS 更新で消えません。
2. **Hoard One Free**（2 GB・3 台まで無料、カード不要）にサインインするか、[自分のサーバー](/guides/self-host-hoard)を指定します。
3. **コレクション** を開きます。インストール済みのエミュレーターは自動で検出されます。EmuDeck が microSD にある場合は、各エミュレーターのセーブフォルダーを **設定 → 検出 → 手動で監視** で一度指定します。
4. 任意：Decky Loader を使っている場合は [Hoard の Decky プラグイン](/download#decky)を入れると、ゲームモードを離れずにバックアップ、好きなバージョンの復元、一時停止、新しいゲームの検索ができ、アップロード・復元・エラーも通知されます。
5. PC 側にも同じアカウントで Hoard を入れ、同じエミュレーターを有効にします。
6. ゲームモードに戻ります。`hoardd` が画面なしで自動同期します。

## 注意点

- **同じフォルダーに 2 つの同期ツールを併用しない：** Hoard を使うエミュレーターでは EmuDeck CloudSync をオフにしてください。
- **1 つ上ではなく、セーブが入っているフォルダーを追加する：** `~/Emulation/saves/retroarch` の中身はリンクだけで、Hoard はフォルダー内のリンクをたどりません。代わりに `~/Emulation/saves/retroarch/saves` を追加してください。Hoard が自動で検出したものは、すでに正しい場所を指しています。
- **スリープではなくエミュレーターを閉じる：** 終了時に最終スナップショットがアップロードされます。
- **メモリーカード方式を揃える：** [PCSX2](/guides/pcsx2-cloud-saves)、[Dolphin](/guides/dolphin-cloud-saves)、[DuckStation](/guides/duckstation-cloud-saves) は PC と Deck で同じカード方式にしてください。
- **microSD カード：** カード未挿入時は空のパスへ書き込まず安全に待機します。

## Hoard One かセルフホスト

Hoard は無料のオープンソース（AGPL-3.0）です。EU 拠点の **Hoard One**（2 GB・3 台無料）を使うか、PC・NAS・Raspberry Pi で `hoard-server` を運用できます（当方のアカウント・テレメトリー・容量制限なし）。[セルフホストガイド](/guides/self-host-hoard)と[Steam Deck と PC の同期ガイド](/guides/sync-saves-steam-deck-pc)もご覧ください。

<!-- faq -->

## よくある質問

### microSD カード上の EmuDeck でも使えますか？

はい。カード内の `Emulation/saves` 配下のフォルダーを一度指定すれば同期できます。カードを抜いている間は安全に待機します。

### ゲームモード向けの Decky Loader プラグインはありますか？

はい。同期自体はプラグインなしでも動作し、[Hoard の Decky プラグイン](/download#decky)を入れると、ゲームモードの中でゲームの一覧とそれぞれの状態を見ながら、バックアップ、好きなバージョンの復元、一時停止、新しいゲームの検索ができ、アップロード・復元・エラーが通知されます。

### Windows PC の単体エミュレーターと EmuDeck を同期できますか？

はい。フォルダー構成が異なっていても、Hoard がエミュレーターごとに Steam Deck と Windows を自動で対応付けます。

### EmuDeck CloudSync と併用すべきですか？

いいえ。同じフォルダーを 2 つのツールが同時に書き換えるのを防ぐため、どちらか一方だけを有効にしてください。

### EmuDeck のステートセーブも同期できますか？

バージョン差で壊れやすいため既定では通常のセーブ・メモリーカードのみ同期します。RetroArch には専用の States プリセットがあり、他もバージョンを揃えれば手動追加できます。
