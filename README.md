License: MIT
Version: v0.3.0
# Lumio

Desktop media hub built with **Tauri**, **Rust**, **Svelte**, and **TypeScript**, designed around a modular `.plugg` plugin architecture.

## Highlights

- **Modular Plugin Architecture (`.plugg`):** Core stays lightweight and clean; catalogs, players, sync integrations, and UI themes live as external plugins.
- **Built-in Plugin Library (`#/plugins/catalog`):** Browse, search, filter, install, and update plugins directly from a remote `registry.json` or a local file.
- **Security First:** Dual SHA-256 verification for plugin packages and trusted plugin definitions before installation.
- **Official Plugin Registry:** Hosted separately at [`Troxits/Lumio-plugins`](https://github.com/Troxits/Lumio-plugins).

## Tech Stack

- **Desktop Shell & Backend:** Tauri, Rust
- **Frontend:** Svelte, TypeScript, Vite, Tailwind CSS

## Development

```bash
npm install
npx tauri dev
