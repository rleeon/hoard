---
title: "DuckStation 云存档：PC 与 Steam Deck 同步 PS1 记忆卡"
description: "DuckStation 没有内置云存档。如何在 PC 和 Steam Deck 之间自动同步 PS1 记忆卡并保留历史版本：路径、记忆卡模式与常见坑。"
order: 16.5
updated: 2026-12-28
---

DuckStation 本身不带云同步功能，你的 PS1 记忆卡只留在玩过游戏的那台机器上。[Hoard](/download) 为它补上自动云同步与历史版本：每次 DuckStation 写入记忆卡时自动备份 `memcards` 文件夹，在另一台 PC 或 Steam Deck 上自动拉取最新记忆卡，并保留每一次历史记录。

## DuckStation 存档在哪里

DuckStation 把 PlayStation 1 记忆卡（`.mcd` 文件）放在 `memcards` 文件夹中：

- **Windows：** `%LOCALAPPDATA%\DuckStation\memcards`。旧版安装可能在 `Documents\DuckStation\memcards`，便携版则与主程序同目录。
- **Linux：** `~/.local/share/duckstation/memcards`。
- **Steam Deck（Flatpak）：** `~/.var/app/org.duckstation.DuckStation/data/duckstation/memcards`（部分旧版在 `config/duckstation/memcards`）。使用 EmuDeck 时，`~/Emulation/saves/duckstation` 会链接到该目录。
- **macOS：** `~/Library/Application Support/DuckStation/memcards`。

在 DuckStation 内打开 **Settings → Folders** 即可确认实际路径。Hoard 会自动识别 Windows、Linux 和 Steam Deck Flatpak 路径；macOS 或便携版只需手动指定一次 `memcards`。

## 按游戏分卡与共享记忆卡

在 **Settings → Memory Cards** 中可以设置卡槽 1 的模式：

- **Separate Card Per Game (Title)（推荐）：** 按游戏编号生成独立 `.mcd`（例如 `SLUS-00707_1.mcd`）。只上传改动的游戏，历史记录也更清晰。
- **Shared Card：** 所有游戏共用一个 `shared_card_1.mcd`（128 KB）。

无论选哪一种，**所有设备必须保持相同设置**，否则文件名不一致，另一台设备会看到空记忆卡。

## 日常同步流程

在 PC 上玩并在游戏内存档后，Hoard 会在 `memcards` 停止变化后将变动的 `.mcd` 文件压缩并通过 SHA-256 校验上传。下次 Steam Deck 联网时，启动前就会自动拉取最新记忆卡，两台设备不需要同时开机。想让 Hoard 只在关闭游戏时备份、最多每 10 分钟备份一次，或者只在你要求时备份？[选择 Hoard 何时备份](/guides/back-up-game-saves#选择-hoard-何时备份)。

如果你在 Deck 上安装了 Decky Loader，可以搭配 [Hoard 的 Decky 插件](/download#decky)：不用离开游戏模式就能备份、恢复任意版本或暂停，存档上传或下载时也会通知你。

## 常见注意事项

- **关闭整个 DuckStation，而不只是退出游戏。** Steam Deck 休眠不会结束进程，切换设备前请先退出模拟器。
- **保持相同光盘区域。** NTSC-U（`SLUS`）、PAL（`SLES`）和 NTSC-J（`SLPS`）编号不同，无法共用按游戏分卡的存档。
- **即时存档（Save States）依赖版本。** `savestates/` 在模拟器升级后容易失效。Hoard 默认同步真正的记忆卡；如需同步即时存档，可手动添加 `savestates/` 并在各设备保持相同版本。

## 配置步骤

1. 在 PC 和 Steam Deck 上[安装 Hoard](/download)，登录免费的 Hoard One（2 GB、3 台设备、无需信用卡）或连接[自托管服务器](/guides/self-host-hoard)。
2. 打开**收藏**，看看 DuckStation 在不在。不在，或者用的是便携版，到 **设置 → 检测 → 手动监控** 的**模拟器**里添加，并指定你的 `memcards` 文件夹。
3. 确认两台设备的记忆卡模式一致。
4. 正常游戏、游戏内存档并关闭 DuckStation 即可。

## Hoard One 或自托管服务器

Hoard 免费且开源（AGPL-3.0）。**Hoard One** 是托管在欧盟的官方服务，免费提供 2 GB 与 3 台设备；也可在 PC、NAS 或树莓派上运行 `hoard-server` 自托管，无需我们的账号、无遥测且无配额。参见[自托管指南](/guides/self-host-hoard)与[模拟器存档同步](/guides/back-up-emulator-saves)。

<!-- faq -->

## 常见问题

### DuckStation 自带云存档吗？

没有。DuckStation 只把 PS1 记忆卡写在本地 `memcards` 文件夹里。Hoard 可以监控该目录并自动同步、保留完整历史。

### 可以在 Windows 和 Steam Deck 之间同步 DuckStation 存档吗？

可以。Hoard 会自动识别 Windows 与 Steam Deck Flatpak / EmuDeck 路径，合并到同一份历史记录中。

### 同步时应该选按游戏分卡还是共享记忆卡？

推荐 Separate Card Per Game（按标题分卡），每款游戏独立一个 `.mcd`，历史更清楚、同步更快，只需确保各设备设置一致。

### Hoard 会同步 DuckStation 即时存档吗？

默认不会，因为模拟器更新后即时存档容易无法读取。如有需要可手动添加 `savestates` 并保持各设备版本一致。

### 支持 Android 版 DuckStation 吗？

目前暂不支持。Hoard 支持 Windows、macOS、Linux 与 Steam Deck。
