---
title: "バルダーズ・ゲート3（Baldur's Gate 3）のセーブデータの場所（PC・Steam Deck）"
description: "Baldur's Gate 3のセーブデータがWindows、Steam Deck、Macのどこにあるか、セーブとModや設定の違い、オナーモード、バックアップと同期の方法を解説。"
order: 23
updated: 2026-12-28
---

Windows では、Baldur's Gate 3 のセーブデータは `%LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story` にあり、セーブ 1 つにつきフォルダーが 1 つです。Larian が自社のサポート FAQ で案内しているパスです。以下では Steam Deck と Mac のパス、セーブの隣にあるもの、オナーモード、そしてすべてをバックアップしながら PC と Steam Deck で同期する方法を説明します。

## Baldur's Gate 3 のセーブデータの場所

- **Windows:** `%LOCALAPPDATA%\Larian Studios\Baldur's Gate 3\PlayerProfiles\Public\Savegames\Story`
- **Steam Deck**（ネイティブ版。2025 年 9 月以降の標準）: `~/.local/share/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`
- **Proton で動かす Steam Deck と、その他の Linux PC:** `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/AppData/Local/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`
- **Mac:** `~/Documents/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`

2025 年 9 月の Hotfix 34 以降、Steam Deck ではゲームのネイティブ版が動き、セーブは Proton の外、上の 1 つ目のフォルダーに保存されます。Larian がこのネイティブ版をサポートしているのは Steam Deck だけで、ほかの Linux PC では引き続き Windows 版を Proton で動かし、セーブは Steam が用意する Proton プレフィックスの中にあります。`1086940` はこのゲームの Steam アプリ ID です。切り替え前のセーブはそのプレフィックスに残ります。Steam Cloud がオンなら最新のセーブは自動で新しいフォルダーに届き、オフならデスクトップモードで `Savegames` フォルダーを一度コピーしてください。microSD カードにインストールしている場合、そのプレフィックスの `compatdata` フォルダーはカード上にあります。

## セーブとそれ以外

各セーブは `Story` の中の **フォルダー** で、`.lsv` ファイルとサムネイルが入っています。周りにあるものは別物です。

- **`Mods`**（`Baldur's Gate 3` の下）には Mod のファイルが入っています。
- **`modsettings.lsx`**（`PlayerProfiles\Public` の下）は、有効な Mod の一覧と読み込み順です。
- **設定**（グラフィックや操作など）はプロファイルの隣にある設定ファイルで、セーブの一部ではありません。

つまずきやすいのは Mod です。Mod を入れて作ったセーブは、読み込むときに同じ Mod が有効であることを前提にします。Mod 入りのセーブを別の PC に移すなら Mod の一覧も一緒に移してください。そうしないと Mod 不足の警告が出て、セーブが期待どおりに読み込めないことがあります。

## Baldur's Gate 3 のセーブの容量

セーブ 1 つだけなら大きくありません。問題は、手動でもクイックでもオートでも、残しているセーブがそれぞれ `Story` の中の別フォルダーになり、長いキャンペーンでどんどん増えていくことです。`Story` フォルダーが 1 GB を超えることは珍しくなく、数 GB になる場合もあります。

減らすには、もう読み込まないセーブをゲームのロード画面から削除するか、ゲームを終了した状態で `Story` からそのフォルダーを削除します。新しいものをいくつかと、大きな選択の前に戻りたいセーブは残しておきましょう。

## オナーモード

オナーモードではセーブは 1 つだけで、プレイ中にゲームが上書きしていきます。パーティーが全滅するとオナーでの冒険は終わりです（オナーを失ったうえでカスタムモードとして続けることはできます）。このセーブをバックアップするかはあなた次第です。難しい戦闘の前のコピーは技術的には「戻る手段」で、クラッシュやバグの後にまさにそれを求める人もいれば、モードへのズルだと考える人もいます。バックアップツールはどちらにせよバージョンを残します。それを復元するかどうかは、あなたとダイスの問題です。

## Baldur's Gate 3 にクラウドセーブはありますか？

あります。Steam では Steam クラウドを使い、同じアカウントのマシン間で最新のセーブをそろえます。保持するのは現在の状態だけなので、セーブが壊れたり Mod の更新で壊れたりすると、そのバージョンが同期されます。

## 手動でバックアップする

1. ゲームを完全に終了します。
2. 上記のパスから `PlayerProfiles` フォルダーを丸ごとコピーします（`Savegames` と `modsettings.lsx` を含みます）。
3. 復元するときは、ゲームを終了してコピーし戻します。

## Hoard で自動バックアップと同期

[Hoard](/download) は、ゲームがセーブするたびと終了時にセーブフォルダーをバックアップし、すべてのバージョンを保持します。Mod の更新やパッチで壊れたセーブも、復元 1 回で戻せます。さらにフォルダーを PC と Steam Deck の間で同期します。ゲームの終了時だけ、最大で 10 分に 1 回、または自分で押したときだけバックアップしたい場合は、[バックアップのタイミングを選ぶ](/guides/back-up-game-saves#ハ-ックアッフ-のタイミンク-を選ふ)をご覧ください。

1. Hoard をインストールして、すべての人におすすめの Hoard One にサインインするか、[自分のサーバー](/guides/self-host-hoard)を指定します。
2. **コレクション** を開きます。Baldur's Gate 3 は Steam ライブラリとコミュニティのセーブデータベースから検出されます。
3. プレイします。ゲームがセーブすると、まもなく最初のバージョンが履歴に表示されます。

バックアップのたびに、すべてのセーブを含むバージョンが追加されます。戻りたいときは履歴を開いて[以前のバージョンを復元](/guides/restore-a-game-save)してください。今 PC にあるものは先にバックアップされるので、古いバージョンを試しても片道切符にはなりません。

### セーブフォルダーが大きいとき

Hoard は `Story` フォルダー全体を 1 つのセーブとして扱うので、数えられるのはフォルダー全体のサイズです。ただし中のセーブはそれぞれ別のファイルで、バックアップがアップロードするのは新しいファイルと変更されたファイルだけです。保存済みのセーブは再送も再保存もされないため、フォルダーを 10 バージョン残しても、必要な容量は 1 バージョン分より少し多い程度で、10 倍にはなりません。

Hoard One の無料プランでは 1 つのセーブにつき 1 GB まで、アプリの **アカウント** の **セーブあたりのサイズ** で 1.5 GB まで上げられます。[Pro](/pricing) なら 1 つのセーブにつき 10 GB、合計 100 GB です。自分のサーバーでは上限を自分で決められます。設定の `max_snapshot_size_mb` で、サンプルファイルでは 4 GB です。フォルダーが上限を超えると Hoard が知らせ、フォルダーが変わるまで待ちます。PC 上のファイルには何も手を加えません。

<!-- faq -->

## よくある質問

### Steam Deck での Baldur's Gate 3 のセーブデータはどこですか？

2025 年 9 月以降の標準であるネイティブ版なら `~/.local/share/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story` です。ゲームのプロパティで Proton を強制している場合は、そのプレフィックスの中です: `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/AppData/Local/Larian Studios/Baldur's Gate 3/PlayerProfiles/Public/Savegames/Story`。

### Mod 入りのセーブを別の PC に移せますか？

はい。移し先の PC に同じ Mod がインストールされ、同じ順番で有効になっていれば可能です。セーブと一緒に `modsettings.lsx` をコピーし、同じ Mod ファイルをインストールしてください。

### オナーモードのセーブをバックアップできますか？

セーブは普通のフォルダーなので、どのバックアップツールでもコピーできます。それを復元することがモードの精神に合うかどうかは、あなたが決めてください。

### Baldur's Gate 3 のセーブがバックアップされないのはなぜですか？

たいていは `Story` フォルダーがセーブあたりの上限（Hoard One の無料プランでは 1 GB）を超えたためです。不要なセーブをゲームのロード画面から削除するか、**アカウント** の **セーブあたりのサイズ** で上限を 1.5 GB に上げてください。

### セーブに「Mod が不足している」と表示されるのはなぜですか？

今は有効になっていない Mod を使って作られたセーブだからです。同じ Mod を同じ順番で有効にすれば、普通に読み込めます。
