---
title: "非 Steam 游戏存档同步：Heroic、Lutris 与 Steam Deck"
description: "非 Steam、Heroic、Lutris、免 DRM 与自定义 PC 游戏在 Windows 和 Steam Deck 上的存档路径，以及如何用 Hoard 自动备份同步。"
order: 11.5
updated: 2026-12-28
---

Steam 云只覆盖在 Steam 购买且开发者开启云存档的游戏。其余全部——GOG 离线安装包、itch.io 游戏、通过 Heroic、Lutris 或 Bottles 安装的游戏、添加到 Steam Deck 的非 Steam 快捷方式，以及独立或自定义路径的 PC 安装——都没有 Steam 云。[Hoard](/download) 直接基于硬盘上的本地文件夹工作，可自动识别数千款非 Steam 游戏，也支持一键添加任何自定义文件夹并保留完整历史版本。

## 非 Steam 游戏存档在哪里

绝大多数游戏仍遵循 Windows 目录习惯，在 Linux 和 Steam Deck 上则位于对应的 Wine 或 Proton 前缀内：

| 环境 | 常见存档位置 |
|---|---|
| **Windows（免 DRM、itch.io、独立版）** | `Documents\My Games`、`%USERPROFILE%\Saved Games`、`%APPDATA%`、`%LOCALAPPDATA%`、`AppData\LocalLow` 或游戏安装目录 |
| **Steam Deck（添加为非 Steam 游戏）** | `~/.local/share/Steam/steamapps/compatdata/<10位随机ID>/pfx/drive_c/users/steamuser/...` |
| **Heroic（Linux/Deck 上的 Epic、GOG、Amazon）** | `~/Games/Heroic/Prefixes/default/<游戏名>/pfx/drive_c/users/steamuser/...`（或 `drive_c/users/<用户名>/`） |
| **Lutris** | `~/Games/<游戏名>/drive_c/users/<用户名>/...` |
| **Bottles** | `~/.var/app/com.usebottles.bottles/data/bottles/bottles/<容器>/drive_c/users/<用户名>/...` |

Steam Deck 上最容易踩的两个坑：

- **非 Steam 快捷方式的随机前缀 ID：** Steam 游戏在 `compatdata/` 使用官方 AppID，而非 Steam 快捷方式会生成一串 10 位随机数字。从 Steam 中移除快捷方式可能会连带删掉整个前缀和里面的全部存档。
- **未收录或独立安装版本：** 即使不在任何商店或数据库里，游戏依然会在本地硬盘写出普通存档文件。

## 60 秒找到任何未收录游戏的存档文件夹

1. 打开游戏存档一次并退出。
2. **Windows：** 在资源管理器打开 `C:\Users\<用户名>`，搜索 `datemodified:today` 并按修改日期排序，同时检查游戏安装目录。
3. **Linux / Steam Deck：** 在终端运行 `find ~ -type f -mmin -5 -not -path '*/.cache/*'` 即可看到刚改动的文件。

完整常见路径表见 [PC 游戏存档位置汇总](/guides/where-are-pc-game-saves-stored)。

## 用 Hoard 自动备份和同步非 Steam 游戏

Hoard 按本地目录追踪，不绑定商店账号，因此 PC 上的免 DRM 版和 Steam Deck 上 Heroic 或 Proton 运行的版本可以共用同一份历史记录：

1. 在 PC 和 Steam Deck 上[安装 Hoard](/download)，登录 **Hoard One 免费版**（2 GB、3 台设备、无需信用卡）或连接[自托管服务器](/guides/self-host-hoard)。
2. 打开**收藏**，Hoard 会自动扫描社区存档库（20,000+ 款游戏）以及 Heroic、Lutris、Bottles、Proton 前缀和添加到 Steam 的非 Steam 快捷方式。
3. 对于独立版、自定义或未收录的游戏，**手动添加一次存档目录**即可。
4. 正常游戏即可：每次存档及退出时自动生成经过 SHA-256 校验与去重的快照，且绝不会覆盖正在运行的游戏存档。

想让 Hoard 只在关闭游戏时备份、最多每 10 分钟备份一次，或者只在你要求时备份？[选择 Hoard 何时备份](/guides/back-up-game-saves#选择-hoard-何时备份)。

在 Steam Deck 上，`hoardd` 会在游戏模式后台运行，搭配 [Hoard 的 Decky 插件](/download#decky)就能直接在那里备份、恢复任意版本、暂停和查找新游戏，存档上传、下载或失败时也会通知你。

## Hoard One 或自托管服务器

Hoard 免费开源（AGPL-3.0）。可使用托管在欧盟的 **Hoard One**（免费版 2 GB、3 台设备），也可在 PC、NAS 或树莓派运行 `hoard-server`，无需我们的账号、无遥测且无配额。参见[自托管指南](/guides/self-host-hoard)。

<!-- faq -->

## 常见问题

### 添加到 Steam 的非 Steam 游戏能用 Steam 云存档吗？

不能。添加外部可执行文件只会创建快捷方式和 Proton 前缀，Steam 不会上传其存档。

### 在 Steam Deck 删除非 Steam 游戏快捷方式会丢失存档吗？

有可能。Steam 可能会一并删除对应的 `compatdata/<10位ID>` 前缀目录。提前用 Hoard 备份就能保住全部版本。

### 数据库里没有的游戏，Hoard 能同步吗？

可以。Hoard 不依赖任何启动器，直接监控本地文件夹；手动添加一次后即可享受自动快照、崩溃回滚与跨设备同步。

### 能在 Windows 和 Steam Deck 的 Heroic / Lutris 之间同步吗？

可以。Hoard 会把 Windows 存档目录与 Steam Deck 上对应的 Proton 或 Wine 前缀目录关联到同一份历史中。

### Hoard 怎么知道 Proton 或 Wine 下的游戏还开着？

靠游戏自己的 `.exe`。在 Proton 和 Wine 下，系统把每个 Windows 游戏都显示为 Wine，所以 Hoard 会在 Wine 加载的文件中找到游戏的可执行文件，像识别其他游戏一样识别它。正因如此，来自另一台机器的存档会等到你退出游戏才写入，而你退出时 Hoard 还会再备份一次。

### PC 和 Steam Deck 同步非 Steam 游戏时会覆盖画质设置吗？

默认情况下 Hoard 会一并备份配置文件，但恢复时不会把另一台机器的画质配置覆盖过来，保留 Steam Deck 自己的分辨率和键位。
