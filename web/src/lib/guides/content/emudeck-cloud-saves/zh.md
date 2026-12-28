---
title: "EmuDeck 云存档：自动同步 Steam Deck 与 PC 模拟器"
description: "在 Steam Deck 和 PC 之间自动同步 EmuDeck 模拟器存档并保留历史版本：~/Emulation/saves 路径、Hoard Decky 插件与配置步骤。"
order: 14.5
updated: 2026-12-28
---

EmuDeck 会在 Steam Deck 上配置好模拟器，并把存档统一整理到 `~/Emulation/saves/` 下，但要想把这些存档和 Windows 或 Linux PC 自动同步，并在记忆卡损坏时能回退历史版本，还需要专门的同步工具。[Hoard](/download) 可在游戏模式后台自动备份与同步 EmuDeck 模拟器，提供配套的 [Decky Loader 插件](/download#decky)，并能把 Deck 的目录直接对应到 PC 上同一款模拟器。

## EmuDeck 如何存放存档

EmuDeck 在 `~/Emulation/saves/`（装在 SD 卡上则是 `<microSD>/Emulation/saves/`）下为每个模拟器建立目录。底层大多是指向 Flatpak 目录（`~/.var/app/<app-id>/...`）的符号链接，而 RetroArch 直接写入 `~/Emulation/saves/retroarch/saves`。

常见 EmuDeck 存档路径：

- **RetroArch：** `~/Emulation/saves/retroarch/saves`（即时存档在 `states`）
- **PCSX2（PS2）：** `~/Emulation/saves/pcsx2/saves`
- **Dolphin（GameCube / Wii）：** `~/Emulation/saves/dolphin/GC` 与 `Wii`
- **DuckStation（PS1）：** `~/Emulation/saves/duckstation/saves`
- **PPSSPP（PSP）：** `~/Emulation/saves/ppsspp/saves`
- **RPCS3（PS3）：** `~/Emulation/saves/rpcs3/saves`
- **Cemu（Wii U）：** `~/Emulation/saves/cemu/saves`

## 手动备份 EmuDeck 存档

把 `~/Emulation/saves` 复制到 U 盘看起来像是备份，但未必真的是：如果某个文件夹其实是链接，你复制到的可能只是链接，而不是它背后的存档。EmuDeck 自己的 Wiki 也提醒了这一点。

要拿到真正的文件，请关闭模拟器，切换到**桌面模式**，打开 Konsole，创建一个会跟随链接的压缩包：

```
tar -chzf ~/emudeck-saves.tar.gz -C ~/Emulation saves
```

跟随链接靠的就是 `h`。如果 EmuDeck 装在 microSD 卡上，请把 `~/Emulation` 换成卡上的文件夹。出现找不到文件的警告，通常是因为链接指向了你没有安装的模拟器，其余内容仍会照常复制。最后把 `emudeck-saves.tar.gz` 移到 Deck 以外的地方。

这样你得到的是某一天的一份副本。想在每次存档后都留下新版本，就交给 Hoard。想让 Hoard 只在关闭游戏时备份、最多每 10 分钟备份一次，或者只在你要求时备份？[选择 Hoard 何时备份](/guides/back-up-game-saves#选择-hoard-何时备份)。

## EmuDeck CloudSync 对比 Hoard

EmuDeck 自带的 CloudSync 基于 Rclone 镜像到 Google Drive、OneDrive 或 Dropbox，只保存最新一份副本：一旦损坏的记忆卡被同步，另一台设备的好档就会被覆盖且无法回退。

Hoard 内置 21 款模拟器预设，覆盖 Windows、Linux、macOS 和 Steam Deck（Flatpak 与 EmuDeck），自动对齐两端不同的路径，**按内容哈希去重保留每一次历史版本**，并用 SHA-256 校验每次传输。

## 搭配 EmuDeck 和 Decky 配置 Hoard

1. 在 Steam Deck 切换到**桌面模式**，打开[下载页](/download)运行 Linux 版 **Hoard Setup**。文件安装在用户目录内，SteamOS 系统更新不会清除它。
2. 登录 **Hoard One 免费版**（2 GB、3 台设备、无需信用卡）或连接[自托管服务器](/guides/self-host-hoard)。
3. 打开**收藏**：Hoard 会自动检测已安装的模拟器。如果 EmuDeck 装在 microSD 卡上，在 **设置 → 检测 → 手动监控** 里把每个模拟器的存档文件夹添加一次。
4. 可选：如果安装了 Decky Loader，装上 [Hoard 的 Decky 插件](/download#decky)，不用离开游戏模式就能备份、恢复任意版本、暂停和查找新游戏，上传、恢复或出错时都会通知你。
5. 在 Windows 或 Linux PC 上用同一账号安装 Hoard 并启用对应模拟器。
6. 切回游戏模式，后台服务 `hoardd` 无需窗口即可自动同步。

## 常见注意事项

- **不要在同一目录同时开两套同步工具：** 改用 Hoard 后关闭对应模拟器的 EmuDeck CloudSync，避免互相覆盖。
- **添加真正放存档的文件夹，而不是它的上一级：** `~/Emulation/saves/retroarch` 里只有链接，而 Hoard 不会跟随文件夹里的链接。请改为添加 `~/Emulation/saves/retroarch/saves`。Hoard 自动识别出来的位置本来就是对的。
- **切换设备前先退出模拟器：** 休眠不会结束进程，退出模拟器才会触发结束快照。
- **保持记忆卡模式一致：** 在 PC 和 Deck 上为 [PCSX2](/guides/pcsx2-cloud-saves)、[Dolphin](/guides/dolphin-cloud-saves) 与 [DuckStation](/guides/duckstation-cloud-saves) 使用相同格式。
- **microSD 卡：** 拔出存储卡时，Hoard 会安全跳过而不是写入空路径。

## Hoard One 或自托管服务器

Hoard 免费开源（AGPL-3.0）。可使用托管在欧盟的 **Hoard One**（免费版 2 GB、3 台设备），也可在 PC、NAS 或树莓派运行 `hoard-server`，无需我们的账号、无遥测且无配额。参见[自托管指南](/guides/self-host-hoard)与 [Steam Deck 与 PC 同步指南](/guides/sync-saves-steam-deck-pc)。

<!-- faq -->

## 常见问题

### EmuDeck 装在 microSD 卡上，Hoard 支持吗？

支持。只需在 Hoard 中指定一次 SD 卡上的 `Emulation/saves` 对应目录；卡未插入时会自动暂停同步。

### Hoard 有游戏模式用的 Decky Loader 插件吗？

有。不装插件后台同步也会运行，装上 [Hoard 的 Decky 插件](/download#decky)后，可以在游戏模式里看到游戏列表和每款的状态，备份、恢复任意版本、暂停、查找新游戏，上传、恢复或出错时也会收到通知。

### 能把 EmuDeck 存档同步到 Windows 上的独立模拟器吗？

可以。即使两端文件夹路径完全不同，Hoard 也会按模拟器自动匹配 Steam Deck 与 Windows。

### 要同时保留 EmuDeck CloudSync 和 Hoard 吗？

不要。每个模拟器目录只启用一款同步工具，避免双写冲突。

### Hoard 会同步 EmuDeck 的即时存档吗？

默认同步真正的记忆卡与存档文件，因为跨版本即时存档容易失效。RetroArch 有独立的 States 预设，其他模拟器在两端版本一致时也可手动添加目录。
