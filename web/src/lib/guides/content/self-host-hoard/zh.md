---
title: "如何用 Docker 自托管 Hoard"
description: "用 Docker Compose 运行你自己的 Hoard 服务端，让所有设备通过它同步存档：免费开源，无需我们的账号，也没有配额限制。"
order: 0
featured: true
updated: 2026-12-28
---

Hoard 是开源且可自托管的。你可以不使用 Hoard One，而是在自己的机器上运行同一个 `hoard-server`，让每台设备都连接到它——无需我们的账号，容量只受你分配的磁盘大小限制。本指南用 Docker 在几分钟内把服务器跑起来。

## 为什么自托管 Hoard

- **完全掌控。** 你的存档保存在你自己掌控的硬件上，而不是别人的云端。
- **没有容量限制。** 空间仅受你自己的磁盘限制。
- **同一个应用，同样的功能。** 后台同步和版本历史与 Hoard One 一样，只有一项默认设置不同：服务器会随着时间推移精简旧版本（详见下文）。
- **开源。** 你可以阅读、审计并修改服务器代码。

这正是它与 [Ludusavi](/guides/ludusavi-alternative) 这类手动工具的关键区别：Ludusavi 默认停留在手动本地备份，除非你自己折腾脚本和 Rclone。Hoard 提供专用的备份与同步服务器，启动一次后，每台设备都能自动备份和同步，并保留经 SHA-256 校验的去重版本历史。

## 自托管对你的数据意味着什么

这一点值得直说，因为多数对比在 Hoard 上正是弄错了这里。

**Hoard One** 是托管方案，也是我们推荐所有人使用的方案：你登录，存档存放在我们位于欧盟的服务器上。

**自托管的 Hoard 完全属于你。** 你的设备只与你自己的服务器通信，不与任何其他地方通信。**没有我们这边的账号，没有发往我们的遥测，没有配额，也没有中转**——不经过我们的任何服务器，因为这条路径上根本没有我们的东西。我们看不到任何存档、游戏名或邮箱地址，原因很简单：这些从未到达我们这里。就算 Hoard One 明天关停，你的部署照常运行。

有一点需要说准确：你的服务器确实有它自己的登录——下面你要创建的用户，以及每台设备一个令牌。它们是你的，在你的机器上、你的数据库里。不存在的是"我们这边的账号"。

## 你需要准备

- 一台保持开机的机器（家庭服务器、运行 Docker 的 NAS，或一台小型 VPS）。
- 已安装 Docker 和 Docker Compose（群晖 NAS 上即 Container Manager 套件）。
- 可选：一个域名和用于 HTTPS 的反向代理（超出本地局域网的场景推荐）。

## 用 Docker Compose 安装

不需要克隆仓库。服务器是预先构建好的镜像（`ghcr.io/rleeon/hoard`，支持 amd64 和 arm64），你只需下载它的 `docker-compose.yml`：

```sh
mkdir hoard && cd hoard
curl -O https://raw.githubusercontent.com/rleeon/hoard/main/deploy/docker/docker-compose.yml

# Used only on the first start: they create that admin and print a device token in the log, once
HOARD_ADMIN_USERNAME=alice HOARD_ADMIN_PASSWORD='CHANGE_ME' docker compose up -d
docker compose logs -f server                  # wait for "listening", then copy the token
```

首次启动时，容器会在 compose 文件旁边的 `./config/` 里写入一份可用的 `config.toml`，所以直接用 `docker compose` 时无需任何准备。数据保存在一个命名的 Docker 卷（`hoard-data`）中——像备份其他卷一样备份它。容器内部监听 `12421` 端口；用 `HOARD_PORT=9000 docker compose up -d` 可映射到其他主机端口。

如果你想在启动前先阅读配置，或自己构建镜像，[仓库里的自托管指南](https://github.com/rleeon/hoard/blob/main/SELF-HOST_GUIDE.md)介绍了克隆仓库的做法。

### 在群晖（Synology）NAS 上（Container Manager）

Container Manager 没有命令行可以传入这两个变量；而且只要有一个绑定挂载的文件夹不存在，它就拒绝启动项目——这就是 `Bind mount failed: '…/config' does not exist` 错误。以下四步可以同时解决这两个问题：

1. 在 File Station 中为 Hoard 新建一个文件夹（例如 `docker/hoard`），并在其中新建一个空的 `config` 文件夹。
2. 在 Container Manager 中打开 **Project** → **Create**，把路径设为该文件夹，选择创建 `docker-compose.yml`，然后粘贴文件内容（在浏览器中打开上面 `curl` 那一行里的 URL 即可获取）。
3. 在粘贴的文件中，把 `${HOARD_ADMIN_USERNAME:-}` 和 `${HOARD_ADMIN_PASSWORD:-}` 换成你的管理员用户名和密码，每行其余部分保持不变，使这两行变成：

   ```yaml
   HOARD_ADMIN_USERNAME: alice
   HOARD_ADMIN_PASSWORD: 'CHANGE_ME'
   ```

4. 完成向导以启动它，然后在 **Container** 中打开 `hoard-server` 的日志：设备令牌会在那里显示，仅此一次。

按文件原样使用时，存档保存在 Docker 自己的存储中，不在你的共享文件夹里。若想把它们放进你已经在备份的共享文件夹，请在 `config` 旁再新建一个 `data` 文件夹，并把 `hoard-data:/var/lib/hoard` 这一行改为 `./data:/var/lib/hoard`。

## 创建用户和设备令牌

如果你启动时设置了 `HOARD_ADMIN_USERNAME` 和 `HOARD_ADMIN_PASSWORD`，这一步已经完成：用户已存在，令牌就在日志里。否则，请通过命令行创建（服务器没有注册页面）：

```sh
docker compose exec server hoard-admin --config /etc/hoard/config.toml \
    user create alice --admin --password 'CHANGE_ME'
docker compose exec server hoard-admin --config /etc/hoard/config.toml \
    token create alice --device 'desktop'
```

令牌只显示一次，**之后无法找回**，请立即复制。之后再添加设备时无需终端：在浏览器中打开服务器地址，用该用户名和密码登录网页面板，然后使用 **用户** → **新建令牌**。

## 连接桌面应用

在每台机器上安装 [Hoard 桌面应用](/download)。在初始引导中选择 **自托管**，然后粘贴你的服务器 URL 和刚创建的令牌。之后它的行为与 Hoard One 完全相同：检测你的游戏、自动备份存档、保留版本历史。日常用法请参见[在多台 PC 之间同步存档](/guides/sync-game-saves-across-pcs)。

## 保持服务器更新

怎么更新取决于你是怎么安装的，而且用错命令不会报错，只是什么都不做 —— 所以值得先弄清楚哪一种是你的情况。

**Docker Compose.** 拉取新镜像并重建容器。两条都要执行，按顺序：

```sh
docker compose pull
docker compose up -d
```

只执行第一条的话，旧容器会原封不动地继续运行：`/v1/health` 仍然报告旧版本，看起来就像更新悄悄失败了。`git pull` 两者都更新不了 —— 运行的是已发布的镜像，不是你的代码副本。如果你想自己决定什么时候用上新版本，把 `:latest` 换成固定版本（`ghcr.io/rleeon/hoard:2.0`）。

**群晖（Container Manager）.** 只需做一次：在项目的 YAML 里，把 `image:` 这一行换成下面两行。这是同一个镜像，只是改从 Docker Hub 拉取，你的数据不会动。

```yaml
    image: rleeon/hoard:latest
    pull_policy: always
```

Container Manager 只对 Docker Hub 上的 `:latest` 镜像显示 *Update available*，而且 **Build** 默认会复用磁盘上已有的镜像，所以删掉容器再重建不会有任何变化。加上这两行后，更新就是先 **Stop** 再 **Build**。

**Unraid.** *Docker* 标签页 → Hoard → 出现更新时点 *Apply update*。不需要输入任何命令。

**裸机（systemd）.** 先 `sudo hoard-server upgrade`，再 `sudo systemctl restart hoard-server`。它会原子地替换二进制文件，并且故意不自己重启服务，以免中断正在进行的同步。

`hoard-server upgrade` 只适用于裸机安装。在容器里它会故意拒绝执行 —— 替换后的二进制文件撑不过下一次 `docker compose up -d` —— 并改为打印上面那两条命令；想亲眼看看的话，执行 `docker compose exec server hoard-server upgrade`。数据库迁移由服务器在启动时应用，所以永远不需要单独的步骤。

## 保留多少历史

Hoard One 会保留每一个版本。自托管服务器在默认状态下会精简旧版本：最近的历史完整保留，越早的越稀疏。按默认设置，它保留每款游戏最新的 15 个版本，再在你玩过的最近 19 个小时、最近 11 天和最近 6 周里，各保留每个时段的最后一个版本。更早的版本会被移除，但你保护过的版本和每款游戏最新的版本不会动；被移除的版本会在服务器的回收站里留 30 天，然后才彻底删除。

想全部保留，就在 `config.toml`（位于 compose 文件旁边的 `./config/`）的 `[retention]` 段里设置 `snapshot_pruning = false`，然后重启服务器（Docker 下用 `docker compose restart`）。同一段里的 `data_saving` 可以调整取舍：`0.0` 几乎全部保留，`1.0` 只留最必要的。

## 在生产环境中运行

对于任何暴露到本地网络之外的部署，请在反向代理（Caddy、nginx 或 Traefik）上终止 TLS。从 2.0 开始，超过 64 MB 的文件会分块上传，限制单个请求大小的代理不会再卡住它们。更喜欢裸机部署？仓库还提供了 `systemd` 安装脚本，以及一个 `hoard-server upgrade` 命令，它会原子地替换二进制文件而不会中断正在进行的同步。

## 自托管还是 Hoard One？

如果你已经在运行服务器并希望完全掌控、没有容量限制，自托管是理想选择。其他所有人，我们推荐 [Hoard One](/pricing)：由我们托管的同样同步功能，并有免费档可供起步。无论哪种方式，应用和你的存档都保持可迁移——以后可以随时切换。

<!-- faq -->

## 常见问题

### 自托管的 Hoard 会回连你们吗？

不会。桌面应用只与你给它的服务器地址通信。你的存档、你的用户和你的日志都留在你的机器上，其中没有任何内容会到达我们这里。

### 自托管服务器和 Hoard One 是同一份代码吗？

是的，同一套 `hoard-server` 代码，采用 AGPL-3.0。托管版只多了公共服务才需要的部分，比如注册、方案和计费；查找、同步和管理存档版本的部分全部共用。没有功能删减的社区版。

### 存档实际保存在哪里？

默认在你分配给容器的 Docker 卷里，也就是你自己的磁盘上。如果你已经在跑对象存储，服务器同样支持 S3，MinIO、Garage 或 Backblaze B2 都可以作为后端。无论哪种方式，你的设备始终只与你的服务器通信。

### 可以跑在 NAS 上吗？

可以，任何能运行 Docker 的 NAS 都行。群晖请按照上文 Container Manager 的步骤操作；Unraid 可使用仓库里附带的模板。无论哪种方式，镜像都会降权到你指定的 `PUID`/`PGID`，这样绑定挂载的文件夹归属正确的用户，而不是 root。

### 需要域名和 HTTPS 吗？

在自家局域网里不需要。一旦服务器可以从外部访问，就在前面放一个反向代理并在那里终止 TLS——Caddy、nginx 或 Traefik 都可以。

### 如果我玩完时服务器正好没开呢？

快照是在本地生成的，不会丢失任何东西。等服务器重新响应，它会自行上传。

### 可以先用 Hoard One，以后再迁移吗？

可以，双向都行。你能在账号页面导出全部数据，应用也可以指向另一台服务器，无需重装。
