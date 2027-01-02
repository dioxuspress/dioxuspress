---
title: 快速开始：用 Docker Compose 预览文档站
sidebar_label: 快速开始
sidebar_position: 1
description: 使用 DioxusPress CLI 创建并校验 Markdown 文档站，通过 Docker Compose 在本地预览，也可以从源码开发或启用社区功能。
keywords: [DioxusPress 安装, dioxuspress init, dioxuspress check, 零数据库启动, Docker 建站]
---

# 快速开始

## 创建并预览文档站

准备好 **Cargo** 和 **Docker Compose**，启动 Docker。在 Bash 或 Zsh 中选择一个不含 `my-docs` 子目录的工作目录，运行以下命令。首次运行需要编译 CLI 并下载站点镜像。

```bash
cargo install dioxuspress-cli &&
dioxuspress init my-docs &&
cd my-docs &&
dioxuspress check &&
docker compose up -d
```

容器启动后，打开 [本地预览](http://localhost:8080)。修改 `my-docs/docs/` 下的 Markdown 文件即可开始写作。预览结束后，在 `my-docs` 目录运行 `docker compose down`。

- **已运行首页命令**？直接打开预览，无需重复初始化。如果端口 8080 已占用，在 `docker-compose.yml` 中同步调整端口映射和 `BASE_URL`。
- **想换模板**？默认模板是 `docs`。在[模板中心](/templates)比较其他布局，创建新目录时可指定模板，例如 `dioxuspress init my-blog --template blog`。
- **只安装了 Docker**？在包含 `docs/` 的内容目录执行以下命令。请确保至少有一篇文章，例如 `docs/guide/index.md`。按 Ctrl+C 停止预览。

```bash
docker run --rm -p 8080:8080 -e BASE_URL=http://localhost:8080 \
  -v "$PWD:/app/content:ro" ghcr.io/dioxuspress/dioxuspress-basic:latest
```

---

## 克隆引擎源码本地开发（零数据库模式）

当你需要修改 Rust 组件或 Tailwind CSS 样式时，使用 `dx` CLI 本地热重载：

### 前置工具

- **Rust 稳定版工具链**与 WASM 编译目标：
  ```bash
  rustup update stable
  rustup target add wasm32-unknown-unknown
  ```
- **Dioxus CLI (`dx`)**：
  ```bash
  cargo install dioxus-cli --locked --version "=0.7.12"
  ```

### 启动 `basic` 无数据库开发服

```bash
git clone https://github.com/dioxuspress/dioxuspress.git
cd dioxuspress/crates/app
BASE_URL=http://127.0.0.1:8080 dx serve --web --no-default-features
```

:::tip
当传入 `--no-default-features` 时，请务必显式附带 `--web`，以便 `dx` 识别全栈 Web 平台目标。
:::

---

## 完整全栈社区模式（含登录、论坛、课程）

需要本地体验 OAuth 登录、评论、论坛、段落划线标注或管理后台时，启动 PostgreSQL 并使用默认特性集：

```bash
# 1. 在仓库根目录复制环境变量模板，填写 JWT_SECRET（可用 openssl rand -hex 32 生成）与 DATABASE_URL
cp .env.example .env

# 2. 启动本地 PostgreSQL（应用启动时会自动执行 SeaORM 迁移建表）
docker compose up -d postgres

# 3. 启动完整全栈开发服
cd crates/app
dx serve
```

:::warning 本地开发 `localhost` 与 `127.0.0.1` 混用陷阱
若配置了 GitHub / Google 等 OAuth 登录，请务必使用 `.env` 中 `BASE_URL` 完全一致的主机名（如 `http://127.0.0.1:8080`）访问浏览器；混用 `localhost` 与 `127.0.0.1` 会导致回调时 PKCE Cookie 域名不匹配。
:::

## 下一步

- 阅读 [site.json 完整配置参考](/docs/guide/site-config)，借助编辑器自动补全定制品牌、导航与双模主题；
- 阅读 [零数据库部署指南](/docs/operations/zero-db-deploy)，了解如何将内容目录秒级部署到任意云服务器；
- 在 CI 中加入 `dioxuspress check`，让每次文档 PR 自动拦截死链与语法错误。
