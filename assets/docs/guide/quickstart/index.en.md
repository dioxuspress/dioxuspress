---
title: "Quickstart: Preview a docs site with Docker Compose"
sidebar_label: Quickstart
sidebar_position: 1
description: Create and check a Markdown site with the DioxusPress CLI, preview it with Docker Compose, or run the engine from source with optional community features.
keywords: [DioxusPress install, dioxuspress init, dioxuspress check, zero database setup, Docker docs]
---

# Quickstart

## Create and preview a docs site

Install **Cargo** and **Docker Compose** and start Docker. In Bash or Zsh, choose a directory where `my-docs` does not exist yet. The first run builds the CLI and downloads the site image.

```bash
cargo install dioxuspress-cli &&
dioxuspress init my-docs &&
cd my-docs &&
dioxuspress check &&
docker compose up -d
```

Open the [local preview](http://localhost:8080) once the container starts. Edit the Markdown files in `my-docs/docs/` to start writing. Run `docker compose down` from `my-docs` to stop the preview.

- **Already ran the homepage commands?** Open the preview directly. If port 8080 is busy, update the port mapping and `BASE_URL` in `docker-compose.yml`.
- **Prefer another template?** The default is `docs`. [Compare templates](/templates) and choose one when creating a new directory, for example `dioxuspress init my-blog --template blog`.
- **Only have Docker?** Run the command below from a content directory with at least one page, such as `docs/guide/index.md`. Press Ctrl+C to stop the preview.

```bash
docker run --rm -p 8080:8080 -e BASE_URL=http://localhost:8080 \
  -v "$PWD:/app/content:ro" ghcr.io/dioxuspress/dioxuspress-basic:latest
```

---

## Local Engine Development (Zero-Database Mode)

When modifying Rust RSX components or Tailwind CSS styles, use the `dx` CLI with hot reload:

### Prerequisites

- **Stable Rust toolchain** + WASM target:
  ```bash
  rustup update stable
  rustup target add wasm32-unknown-unknown
  ```
- **Dioxus CLI (`dx`)**:
  ```bash
  cargo install dioxus-cli --locked --version "=0.7.12"
  ```

### Run the `basic` Tier Dev Server

```bash
git clone https://github.com/dioxuspress/dioxuspress.git
cd dioxuspress/crates/app
BASE_URL=http://127.0.0.1:8080 dx serve --web --no-default-features
```

:::tip
Whenever `--no-default-features` is passed to `dx serve`, explicitly include `--web` so `dx` selects the fullstack web target.
:::

---

## Fullstack Community Mode (Auth, Forum & Courses)

To test OAuth2 sign-in, comments, forum topics, inline annotations, or the `/admin` dashboard locally, start PostgreSQL and run with default features:

```bash
# 1. Copy the environment template at the repo root and set JWT_SECRET (e.g. openssl rand -hex 32) and DATABASE_URL
cp .env.example .env

# 2. Start PostgreSQL 16 (SeaORM migrations run automatically on app startup)
docker compose up -d postgres

# 3. Launch the fullstack dev server
cd crates/app
dx serve
```

:::warning Avoid Mixing `localhost` and `127.0.0.1` During OAuth Testing
When testing GitHub, Google, Discord, or X OAuth locally, always open the exact hostname configured in `BASE_URL` (for example `http://127.0.0.1:8080`). Mixing `localhost` and `127.0.0.1` prevents the browser from sending the PKCE cookie on callback.
:::

## Next Steps

- Read the [`site.json` Configuration Reference](/docs/guide/site-config) to customize branding, navigation, and themes with IDE autocomplete;
- Follow the [Zero-Database Deployment Guide](/docs/operations/zero-db-deploy) to ship your content directory to any Linux VPS in seconds;
- Add `dioxuspress check` to GitHub Actions so every content PR catches broken links and syntax errors before merge.
