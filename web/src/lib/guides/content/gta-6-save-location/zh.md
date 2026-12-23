---
title: "GTA 6 存档位置与 PC 备份同步（PS5、Xbox 与 PC）"
description: "GTA 6 在 PS5 和 Xbox 的存档位置、PC 版预计路径，以及如何用 Hoard 自动备份并同步任意独立或自定义 PC 存档文件夹。"
order: 25
updated: 2026-12-23
---

GTA 6 目前**仅登陆主机平台（PS5 与 Xbox Series X|S）**，Rockstar 尚未公布官方 PC 版发售日。在主机上，存档保存在主机系统与主机云端，无法像电脑文件夹一样直接打开。下文列出主机存档位置、按 Rockstar 历代 PC 版推算的预计路径，以及如何用 [Hoard](/download) 自动备份并同步**任意独立、未收录或自定义路径的 PC 存档文件夹**，防止崩溃或坏档毁掉进度。

## GTA 6 主机存档在哪里

- **PS5：** 保存在主机内置存储中。订阅 PlayStation Plus 后会自动上传到 PlayStation 云存档；未订阅则只有本机一份副本。
- **Xbox Series X|S：** 保存在主机中，并免费自动同步到你的微软账号 Xbox 云存档，无需订阅。

主机存档都无法直接从电脑作为普通文件夹浏览。PS5 支持整机备份到 U 盘（含存档），但只能在 PS5 上恢复。

## GTA 6 PC 版预计存档路径

Rockstar 近年来的 PC 作品全部采用 `Documents\Rockstar Games` 下的同一结构：

- **GTA V Legacy：** `%USERPROFILE%\Documents\Rockstar Games\GTA V\Profiles\<账号ID>`
- **GTA V Enhanced：** `%USERPROFILE%\Documents\Rockstar Games\GTAV Enhanced\Profiles\<账号ID>`
- **荒野大镖客 2：** `%USERPROFILE%\Documents\Rockstar Games\Red Dead Redemption 2\Profiles\<账号ID>`

每个账号在 `Profiles\<账号ID>` 下各自独立。按此惯例，官方 PC 版大概率会使用 `Documents\Rockstar Games\<游戏名>\Profiles\<账号ID>`，但**目前尚未官方确认**，PC 版发布后本页会第一时间更新。

注意 OneDrive：如果 Windows 把“文档”同步到了 OneDrive，`Rockstar Games` 会位于 `%USERPROFILE%\OneDrive\Documents\Rockstar Games`，游戏运行时容易被 OneDrive 锁文件或覆盖。参见 [OneDrive 与游戏存档](/guides/onedrive-game-saves)。

## 如何在 PC 上备份与同步 GTA 6 存档（任意版本或自定义文件夹）

Hoard 不依赖 Steam 云、Rockstar Games Launcher，也不要求游戏必须先被社区存档库收录。它直接基于**硬盘上的本地存档文件夹**工作，因此可以立刻为任意独立版、非 Steam 版或自定义路径的 PC 安装提供自动备份与同步。

保护未收录或自定义 PC 存档文件夹只需三步：

1. **找到实际存档目录。** 检查 `Documents\Rockstar Games`、`%APPDATA%`、`%LOCALAPPDATA%`、`%USERPROFILE%\Saved Games` 或游戏安装目录内部。最稳妥的办法是在游戏里存档后退出，在 Windows 资源管理器的 `C:\Users\<用户名>` 下搜索 `datemodified:today`（Linux 与 Steam Deck 可运行 `find ~ -type f -mmin -5 -not -path '*/.cache/*'`）。参见 [PC 游戏存档位置汇总](/guides/where-are-pc-game-saves-stored)。
2. **在 Hoard 中手动添加该文件夹。** [下载 Hoard](/download)（支持 Windows、Linux、macOS 与 Steam Deck），登录免费的 Hoard One（2 GB、3 台设备、无需信用卡）或连接[自托管服务器](/guides/self-host-hoard)，在**游戏库**中把该文件夹作为自定义游戏添加一次即可。
3. **自动保留每次存档的历史版本。** 游戏每次写入存档以及退出时，Hoard 都会生成经过 SHA-256 校验与去重的快照。如果版本不稳定导致崩溃坏档，一键即可回退到上一个正常版本，并自动同步到另一台 PC 或 Steam Deck。

想让 Hoard 只在关闭游戏时备份、最多每 10 分钟备份一次，或者只在你要求时备份？[选择 Hoard 何时备份](/guides/back-up-game-saves#选择-hoard-何时备份)。

其他启动器与独立安装的用法，见[同步非 Steam 游戏存档](/guides/non-steam-game-saves)。

## Rockstar 在 PC 上的自带云存档

在 GTA V 和荒野大镖客 2 的 PC 版中，云同步走的是 Rockstar Games Launcher 而非 Steam 云（即使在 Steam 购买也一样）。它只保留最新一份存档、没有历史版本，一旦上传坏档就会覆盖好档。配合 Hoard 可以补上完整历史记录。

## 在此期间，在 PC 上玩 GTA V 或荒野大镖客 2？

这两款都已经有 PC 版，也都收录在 Hoard 使用的社区存档数据库里，所以不需要指定任何文件夹：Hoard 会自己找到 `Profiles` 文件夹。Rockstar 的启动器只保留最新的一份，因此在崩溃或装错 Mod 之后，能让你回到昨天存档的是历史记录。设置方法和其他游戏一样：参见[如何备份游戏存档](/guides/back-up-game-saves)和[如何在多台 PC 之间同步存档](/guides/sync-game-saves-across-pcs)。

## Hoard 能备份主机版存档吗？

不能用于 PS5 或 Xbox。Hoard 仅支持 Windows、macOS、Linux 和 Steam Deck 上的本地文件。

<!-- faq -->

## 常见问题

### GTA 6 出 PC 版了吗？

官方尚未发布。GTA 6 首发于 PS5 和 Xbox Series X|S，Rockstar 还未公布官方 PC 版日期。

### GTA 6 在 PS5 和 Xbox 上的存档在哪里？

PS5 存于主机本地及开启自动上传后的 PlayStation Plus 云端；Xbox Series X|S 存于主机本地并免费自动同步到 Xbox 云端。

### 如果 GTA 6 PC 版不在存档库里或没有启动器云，Hoard 能备份吗？

可以。Hoard 直接监控硬盘上的任何本地文件夹，不依赖 Steam 或 Rockstar 启动器。手动添加一次文件夹后，它会在每次存档时自动保留快照，崩溃坏档时一键回滚，并可在多台 PC 与 Steam Deck 之间同步。

### 如果游戏只有一个自动存档位、崩溃把存档写坏了怎么办？

即使游戏本身反复覆盖同一个自动存档文件，Hoard 也会把每次写入保存为独立且去重的历史版本。坏档后随时可以恢复到之前的任意时间点。

### 存档文件夹包含线上模式进度吗？

在 Rockstar 现有 PC 游戏（GTA Online、Red Dead Online）中，线上进度保存在 Rockstar 服务器而非本地文件，本地备份只覆盖单人故事模式。
