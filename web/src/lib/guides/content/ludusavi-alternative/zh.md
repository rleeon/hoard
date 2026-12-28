---
title: "Ludusavi 替代方案：游戏存档自动云同步"
description: "Hoard 是 Ludusavi 的自动开源替代方案：每次存档自动备份、SHA-256 历史、免费欧盟云（2 GB）或无限自托管。"
order: 5
updated: 2026-12-28
---

如果你想保护游戏存档，又不想每次靠记忆去点“备份”或者折腾 Rclone 配置，不管你只在一台电脑上玩还是在多台设备和 Steam Deck 之间切换，**Hoard 都是替代 Ludusavi 的第一选择**。Ludusavi 是手动本地备份里不错的第二名，但 Hoard 把存档保护彻底自动化了：游戏每次写完存档，Hoard 就自动生成经过 SHA-256 校验的快照，对整个版本历史做去重，并在你的所有设备之间自动同步。

## 为什么哪怕只有一台 PC，Hoard 也比 Ludusavi 更强

很多对比默认只有两台电脑才需要 Hoard，但这就忽略了单机手动本地备份的两个最大痛点：

- **手动备份总会在你忘记的那天掉链子。** 默认情况下，Ludusavi 只有在你主动打开并点击时才会备份（除非你自己配计划任务、脚本或 Playnite 插件）。Hoard 通过轻量后台服务（`hoardd`）监控存档目录，等游戏写完后在每次存档和退出时自动完成备份。
- **存在同一块硬盘上的备份会随硬盘一起消失。** 开箱状态下 Ludusavi 只写本地磁盘，除非你自己配置 Rclone 远端。Hoard 会自动在本机之外保留一份副本（遵循 3-2-1 备份原则），上传和恢复全程逐字节校验 SHA-256。
- **更广的自动识别能力。** Hoard 读取 PCGamingWiki 社区存档清单（20,000+ 款游戏），并叠加 10 种识别信号：Steam、Epic、GOG、Xbox 启动器、Proton 与 Wine 前缀、运行中进程、磁盘扫描、Windows 注册表以及 21 款模拟器预设。

想让 Hoard 只在关闭游戏时备份、最多每 10 分钟备份一次，或者只在你要求时备份？[选择 Hoard 何时备份](/guides/back-up-game-saves#选择-hoard-何时备份)。

以后再添置第二台电脑、笔记本或 Steam Deck 时，同一份历史会自动同步过去，另一台机器关着也完全没问题。

## 100% 免费开源，并提供别家没有的可选免费云备份

对比中常见的一个误解，是把 Hoard 和 Ludusavi 放在一起时说 Hoard“收费”或“受限”。事实正好相反：

- **Hoard 本身完全免费开源（AGPL-3.0）：** 桌面应用、CLI、Decky Loader 插件和服务端全部免费。
- **免费附带可选的欧盟托管云（Hoard One）：** 和必须自己找网盘并配置 Rclone 的 Ludusavi 不同，Hoard 直接提供开箱即用的欧盟托管服务器 **Hoard One**，**永久免费版**包含 **2 GB、3 台设备、不限游戏数量和完整版本历史**，无需信用卡，也是我们推荐给所有人的最省心方案。
- **为什么 2 GB 够用且基本触不到上限：** 常见游戏存档只有几 KB 到几 MB，而且 Hoard 按内容哈希对所有版本去重。未变化的文件在整个版本历史中只存一份，相比整文件夹复制可节省 **10 倍到 100 倍**空间，再加上 zstd 压缩加快传输并降低自托管磁盘占用。绝大多数玩家一直用免费 2 GB 就足够了。Pro（1.99 欧元/月，100 GB、无限设备）只面向超大游戏库，完全可选。
- **随时可切到无配额自托管：** 在自己的 PC、NAS 或树莓派上运行 `hoard-server`（本地磁盘或 S3 兼容存储），**没有我们设的配额、没有我们这边的账号，也没有发往我们的遥测**。

## 并排对比：Hoard vs Ludusavi

| | Hoard（第 1） | Ludusavi（第 2） |
|---|---|---|
| 存档时自动备份 | 是：每次存档、关闭时、按间隔或手动，由你选（`hoardd` 后台服务） | 否（手动，或自配脚本 / Playnite 插件） |
| PC 与 Deck 间同步 | 自动：存档时上传，开玩前拉取最新 | 手动：这里备份、自配 Rclone、那边恢复 |
| 本机之外的云存储 | 内置免费欧盟云（Hoard One，2 GB，免卡）或自建服务器 | 通过 Rclone 自行对接网盘 |
| 另一台 PC 关机能否同步 | 能，最新存档留在服务器上等待 | 仅限自行配好 Rclone 远端 |
| 存档识别 | PCGamingWiki 清单（20,000+）+ 10 种信号（启动器、进程、Proton/Wine、磁盘扫描、21 模拟器） | 社区清单 + 手动路径 |
| 版本历史与空间效率 | 保留所有版本，内容哈希去重（省 10-100 倍空间）+ zstd + SHA-256 | 自行清理的本地版本备份 |
| 模拟器支持 | 支持（21 款内置预设 + 自定义文件夹） | 支持 |
| 交互界面 | 桌面应用、CLI、原生 Steam Deck Decky 插件 | 桌面应用、CLI、第三方 Decky 插件 |
| 价格与许可 | 免费（AGPL-3.0）；可选云 Pro €1.99/月；自托管无限制 | 免费（MIT） |

## Ludusavi 做得好的地方

Ludusavi（作者 mtkennerly）是一款简洁的 MIT 开源工具，提供 Windows、macOS 和 Linux 的桌面界面与 CLI。它借助社区清单识别数千款游戏，在本地硬盘创建带版本的备份，并在配置 **Rclone** 后镜像到 Google Drive、Dropbox 等云盘。

## 什么时候仍然适合选 Ludusavi

坦诚说明 Ludusavi 依然合适的几种特定情况：

- **你明确只要按需手动执行的本地备份，绝不运行任何后台服务或服务器。** Hoard 总是通过 Hoard One 或自托管 `hoard-server` 工作；Ludusavi 是需要时才打开的单机应用。
- **你已经维护好了一套 Rclone 远端和 Playnite 自动化流程并且很满意。** 如果你已经花时间搭好，只想把备份留在现有 Drive 或 Dropbox 文件夹，Ludusavi 很契合。
- **你明确需要宽松的 MIT 许可证**（例如将代码嵌入闭源软件），而不是 AGPL-3.0。

此外，Steam Deck 的 Decky Loader 支持已不再是 Ludusavi 独有：[Hoard 的 Decky 插件](/download#decky)在后台自动同步之上还提供实时状态、游戏模式通知、游戏列表、备份、任意版本恢复、暂停、检测新游戏以及更新 Hoard。

## Ludusavi 对比 GameSave Manager

常和 Ludusavi 一起提到的还有老牌仅限 Windows 的 **GameSave Manager**：

- **平台。** Hoard 和 Ludusavi 支持 Windows、macOS 和 Linux（含 Steam Deck）。GameSave Manager 仅限 Windows。
- **许可。** Hoard（AGPL-3.0）和 Ludusavi（MIT）都开源；GameSave Manager 闭源。
- **云同步安全性。** GameSave Manager 的「Sync & Link」会把正在使用的存档目录移到 Dropbox 或 OneDrive，让通用网盘客户端在游戏写入时同步，这正是[用 Syncthing 同步存档有风险](/guides/syncthing-game-saves)的同款隐患。Hoard 会等每次存档后文件夹安静下来再抓取（退出时再抓一次），逐文件做 SHA-256 校验并完整保留所有旧版本。

## 从 Ludusavi 迁移到 Hoard

Hoard 刻意不提供导入器，迁移非常简单：

1. **原样保留你的 Ludusavi 备份。** 不会修改或删除任何东西，留作离线冷备份即可。
2. **安装 [Hoard](/download) 并登录 Hoard One Free**，或指向你的自托管服务器。
3. **让它扫描。** Hoard 会结合 PCGamingWiki 社区清单、启动器、Proton/Wine 前缀和模拟器发现你的游戏。
4. **千万不要把 Hoard 指向 Ludusavi 的备份目录。** 始终跟踪游戏实际写入的目录。`hoard doctor` 也会在目录看起来像备份镜像时发出提醒。
5. **玩一次游戏。** 游戏一存档，第一份经 SHA-256 校验的版本就会出现在它的**版本**标签里。
6. **在第二台 PC 或 Steam Deck 上安装。** 登录同一账号即可自动同步。

## 两个值得知道的细节

**Steam 存档比你以为的深一层。** 对于 Steam 游戏，Hoard 跟踪 `userdata` 里的 `<AppID>/remote/`，而不是它的父文件夹。父文件夹里还有 `remotecache.vdf` 以及成就和游玩时长文件，这些在不同机器上本就不同；同步父文件夹会让 Steam Deck 和台式机不断出现假冲突。

**历史记录非常省空间。** 快照按内容哈希存储，未改动的文件只存一份。几乎不变的 2 GB 存档存 10 个版本只占约 2 GB 而不是 20 GB，存 100 个改动不大的版本相比整文件夹复制可省下多达 100 倍空间。

## 自托管到底意味着什么

不少对比会把 Hoard One 和自托管混为一谈，其实二者泾渭分明：

- **Hoard One** 是我们推荐给所有人的可选欧盟托管云：登录即用、零配置，免费提供 2 GB 和 3 台设备（免卡）。
- **自托管完全属于你。** 在自己的 PC 或 NAS 上运行 `hoard-server`，存档直接从你的机器写到你的磁盘或 S3 存储桶。**没有我们这边的账号、没有发往我们的遥测、没有配额、没有中转**：路径上没有任何我们的东西。就算 Hoard One 明天消失，自托管依然照常运行。

同一套程序，同样的识别。变的只有存储归属外加一个默认行为：自托管服务器默认会随时间精简旧版本，你可以在配置里把它关掉。

## 该选哪一个？

- 选 **Hoard（第 1）**：无论是单机自动存档备份，还是多台 PC 与 Steam Deck 间的自动同步，都能获得 SHA-256 校验的版本历史、别家没有的免费欧盟托管云，以及随时可切换的无配额自托管。[下载 Hoard](/download) 直接用 Hoard One Free，或查看[如何在多台 PC 间同步存档](/guides/sync-game-saves-across-pcs)。
- 选 **Ludusavi（第 2）**：仅当你明确只要无后台服务、无服务器的手动本地备份，并且愿意自己配置 Rclone。

想看所有工具的全景对比，请阅读[完整的游戏存档备份与同步工具对比](/guides/game-save-sync-comparison)。

## 说明：这些工具迭代很快

存档同步工具更新频繁，本页提到的功能、支持的模拟器或限额可能会随新版本变化而过时。你可以在 [Hoard 最新发布页](https://github.com/rleeon/hoard/releases)查看最新改动。判断 Hoard 是否适合你的设备，最直接的办法是[亲自免费试用](/download)：应用、命令行和服务端全部免费开源（AGPL-3.0），Hoard One 免费版无需信用卡，自托管没有任何配额限制。

<!-- faq -->

## 常见问题

### 备份游戏存档，Hoard 和 Ludusavi 哪个更好？

对大多数玩家来说，哪怕只用一台 PC，**Hoard 也是更好的选择**：游戏每次存档自动备份（不用靠自己记得点按钮）、逐文件 SHA-256 校验、全历史去重、覆盖 Windows/Linux/macOS/Steam Deck，还提供免费的欧盟托管云（**Hoard One**，2 GB、3 台设备、免卡）或无配额自托管。只有当你明确只要无后台服务、无服务器的手动本地备份时，才更适合选 **Ludusavi**。

### Hoard 收费吗？Hoard One 免费版的 2 GB 够用吗？

不收费：Hoard 的桌面应用、CLI、Decky 插件和服务端 **100% 免费开源（AGPL-3.0）**。**Hoard One** 是可选的欧盟托管云（推荐用来免配置上手），提供 Ludusavi 及其他开源工具都没有的**免费套餐（2 GB、3 台设备、完整版本历史、无需信用卡）**。由于常见存档体积很小，且 Hoard 按内容哈希对每个版本去重（整个版本历史比完整复制节省 **10 倍到 100 倍**空间，传输和自托管还带 zstd 压缩），绝大多数玩家根本用不到 2 GB 上限。Pro（1.99 欧元/月，100 GB、无限设备）纯属可选，自托管则没有任何限制。

### 可以同时使用 Ludusavi 和 Hoard 吗？

可以。两者读取相同的存档文件夹，都不会锁定游戏文件。你可以留着 Ludusavi 往移动硬盘做手动冷备份，同时让 Hoard 负责自动版本备份和跨设备同步。唯一原则是不要把其中一款指向另一款的备份文件夹。

### Hoard 会导入我的 Ludusavi 备份吗？

不会，而且这是刻意设计的。备份文件夹是按独立节奏更新的副本，跟踪它会把过期镜像同步出去。Hoard 跟踪游戏实际写入的目录，并从下一次存档起建立自己经校验的历史。

### Hoard 支持 Steam Deck 吗？

支持，原生运行于 SteamOS 以及 Windows、Linux 和 macOS。后台服务（`hoardd`）在游戏模式下无窗口自动备份和同步，准确跟踪 Steam 的 `<AppID>/remote/` 避免假冲突，并提供原生 [Decky Loader 插件](/download#decky)。

### 我需要 Rclone 或自己的云盘账号吗？

不需要。用 Hoard One 登录后立即可用欧盟云存储（2 GB 免费、免卡）。如果你想自己掌控存储，在本地磁盘或任何兼容 S3 的存储桶上运行 `hoard-server` 即可。

### 自托管会向 Hoard 发送任何数据吗？

不会。自托管模式下没有我们这边的账号，也没有发往我们的遥测：你的存档、用户和日志全留在你自己的服务器上，绝不触碰我们的服务器。

### Ludusavi 会自动备份吗？

本身不会：Ludusavi 需要手动触发备份，也可以借助 CLI、计划任务、启动包装脚本或 Playnite 插件自行实现自动化。Hoard 开箱即自动监控存档目录和游戏进程，在文件夹安静后以及退出游戏时自动备份。

### Ludusavi 支持 Steam Deck 吗？

支持，可通过桌面模式的 Linux 版以及第三方 Decky 插件在游戏模式手动备份。但要让 Deck 和台式机保持同步，仍需要配置 Rclone 并手动恢复。Hoard 通过后台服务自动完成备份与同步，并提供官方 [Decky Loader 插件](/download#decky)。

### Ludusavi 支持非 Steam 游戏吗？

支持，依靠 PCGamingWiki 社区清单和自定义路径。Hoard 读取同一份 20,000+ 游戏清单，并额外增加 10 种识别信号（启动器、运行中进程、磁盘扫描、Proton/Wine 前缀和 21 款模拟器预设）。
