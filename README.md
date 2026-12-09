<div align="center">
  <img src="static/logo.svg" alt="Redix Logo" width="120" />
  <h1>Redix</h1>
  <p><strong>The next-generation Redis GUI for power users.</strong></p>
  <p>Fast, elegant, and lightweight. Built with Tauri v2, Rust, and Svelte 5.</p>
</div>

---

## 🚀 Overview

**Redix** is a modern desktop visualizer and manager for your Redis databases. Unlike bloated electron-based database managers, Redix leverages the power of **Tauri** and **Rust** to provide a blazing fast native experience while sporting a premium "Deep Dark Glassmorphism" UI built with Svelte 5.

## 📸 Screenshots

<img src="img/1.webp" alt="Redix Screenshot 1" width="600" />

<img src="img/2.webp" alt="Redix Screenshot 2" width="600" />

## ✨ Features

- **Modern & Premium UI:** Deep dark glassmorphism aesthetic with slick animations and micro-interactions. Includes a Light Mode toggle.
- **Tabbed Interface:** Work on multiple keys at once. Double-click any key from the sidebar to open it in a new, fully interactive tab.
- **Advanced Key Tree:** Visualize deeply nested Redis keys (`user:profile:123`) in an intuitive tree structure.
- **Support for All Data Types:** Rich, editable viewers for Strings, Hashes, Lists, Sets, and Sorted Sets. (Includes JSON auto-formatting).
- **Interactive Command Log / Console:** Open the bottom console to monitor commands executed by the app in real-time (with duration metrics), or type raw Redis commands directly!
- **Cross-Platform:** Available and highly optimized for macOS, Windows, and Linux.

### 🔥 Advanced Power Tools

Redix comes loaded with enterprise-grade features out of the box. Check out our **[Advanced Features Guide](docs/advanced-features.md)** for more details on:
* **📡 Live Pub/Sub Viewer**
* **🧠 Redis Memory Analyzer (Top Keys Scanner)**
* **🐌 Slow Log Profiler**
* **💾 Two-Way Data Import & Export (CSV)**
* **⏱️ Live TTL Monitoring**

### MCP Server for AI Agents

`redix mcp` speaks the Model Context Protocol over stdio, so a coding agent can read the connections you already saved in Redix. Point your agent's MCP config at the binary:

```json
{
  "mcpServers": {
    "redix": {
      "command": "redix",
      "args": ["mcp"]
    }
  }
}
```

Use `src-tauri/target/release/redix` or the bundled `Redix.app/Contents/MacOS/redix` when the binary is not on `PATH`. Run `redix mcp --help` for the same summary offline.

Tools: `list_connections`, `connect`, `disconnect`, `scan_keys`, `get_key`, `execute_command`, `server_info`.

Without `--allow` every tool is available. Restrict the agent with `--allow` or the `REDIX_MCP_ALLOW` environment variable:

```json
"args": ["mcp", "--allow", "scan_keys,get_key,server_info"]
```

`--allow none` exposes nothing, and an unknown name fails at startup instead of silently widening access. Restricted tools also disappear from `tools/list`, so the agent only sees what it may call. Credentials stay in the encrypted store: the agent gets ids, hosts, and flags, never passwords. Connections marked read-only still reject writes such as `SET` or `FLUSHALL`.

### MCP status in the app

The sidebar header shows the MCP state: a green dot with a count while agents are connected, amber when idle, red when MCP is off. Open it to see each agent (client name and version from its handshake, pid, tool calls and last tool) and to switch MCP access off.

Turning it off makes a running server reject calls immediately and exit within about five seconds, and a new `redix mcp` process refuses to start. The flag lives in `redix/mcp/settings.json` under your platform config directory, so agents that run without the GUI open follow the same switch.

## 🛠️ Tech Stack

- **Frontend:** [Svelte 5](https://svelte.dev/) + [Vite](https://vitejs.dev/)
- **Backend / Desktop Bridge:** [Tauri v2](https://tauri.app/) + [Rust](https://www.rust-lang.org/)
- **Package Manager:** [Bun](https://bun.sh/)

## 📦 Download & Install

Check out the [Releases](https://github.com/luqmannulhakim/redix/releases) page to download the latest `.exe` (Windows), `.dmg` (macOS), or `.deb`/`.AppImage` (Linux) installers.

*Note: GitHub Actions automatically build the installers on every release tag.*

## 💻 Development Setup

If you want to build or contribute to Redix locally, follow these steps:

### Prerequisites
1. Install **Bun**: [bun.sh](https://bun.sh/)
2. Install **Rust**: [rustup.rs](https://rustup.rs/)
3. (Linux only) Install Tauri OS dependencies: `sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`

### Running the App Locally

1. Clone the repository:
   ```bash
   git clone https://github.com/luqmannulhakim/redix.git
   cd redix
   ```
2. Install frontend dependencies:
   ```bash
   bun install
   ```
3. Run the development server (starts Vite and the Tauri Rust window):
   ```bash
   bun tauri dev
   ```

### Building for Production

To build the production installers for your current operating system:
```bash
bun tauri build
```
*The compiled installers will be available in `src-tauri/target/release/bundle/`.*

## 🛑 Troubleshooting

### macOS: "Redix is damaged and can't be opened"

If you download the application outside the Mac App Store and see an error saying the app is damaged and should be moved to the Trash, this is macOS Gatekeeper putting the app in quarantine because it is unsigned.

**To fix this:**

1. Move the `Redix.app` to your **Applications** folder.
2. Open the **Terminal** app.
3. Run the following command to remove the quarantine attribute:
   ```bash
   xattr -cr "/Applications/Redix.app"
   ```
4. Double-click the app to open it normally.

---
*Crafted with ❤️ for Redis Developers.*
