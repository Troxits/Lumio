# Lumio

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/badge/Version-v0.3.0-red.svg)](https://github.com/Troxits/Lumio/releases/tag/v0.3.0)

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
```

To build the frontend and release binary:

```bash
npm run build
cd src-tauri && cargo build --release
```

## License

This project is licensed under the [MIT License](LICENSE).
