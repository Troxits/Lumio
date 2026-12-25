# Lumio

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/badge/Version-v0.3.0-red.svg)](https://github.com/Troxits/Lumio/releases/tag/v0.3.0)

Desktop media hub built with **Tauri**, **Rust**, **Svelte**, and **TypeScript**, designed around a modular `.plugg` plugin architecture.

## Highlights

- **Modular Plugin Architecture (`.plugg`):** Core stays lightweight and clean; catalogs, players, sync integrations, and UI themes live as external plugins.
- **Built-in Plugin Library (`#/plugins/catalog`):** Browse, search, filter, install, and update plugins directly from a remote `registry.json` or a local file.
- **Security First:** Dual SHA-256 verification for plugin packages and trusted plugin definitions before installation.
- **Official Plugin Registry:** Hosted separately at [`Troxits/Lumio-plugins`](https://github.com/Troxits/Lumio-plugins).

## Installing Plugins (`v0.3.0` Note)

In this pre-release, automatic one-click installation from the remote registry may fail with a `404` error due to an outdated download path. Until `v0.3.1` is released, you can install plugins manually:

1. Download the `.plugg` files from [`Troxits/Lumio-plugins` Releases (`v0.3.0`)](https://github.com/Troxits/Lumio-plugins/releases/tag/v0.3.0).
2. Open **Lumio** → **Plugin Library** (`#/plugins/catalog`) and add the downloaded files manually (or load a local `registry.json` via the **Source** button).

## Tech Stack

- **Desktop Shell & Backend:** Tauri, Rust
- **Frontend:** Svelte, TypeScript, Vite, Tailwind CSS

## Development

```bash
npm install
npx tauri dev
```

To build the frontend and release binary:

```bash
npm run build
cd src-tauri && cargo build --release
```

## License

This project is licensed under the [MIT License](LICENSE).
