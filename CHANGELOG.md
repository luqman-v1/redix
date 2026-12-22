# Changelog

All notable changes to this project are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

Nothing yet.

## [0.5.0] - 2026-12-22

Lighter load on the Redis server: no per-key `TTL` on scan, paged value
viewers and bounded string reads.

### Changed

- **Lighter first connect.** Scanning keys no longer runs one `TTL` per key.
  TTL badges are fetched in batches of up to 100 for the keys that scroll
  into view, so connecting to a large database sends a handful of `TTL`
  commands instead of about a thousand.
- **Dashboard polls `INFO` every 30 seconds** instead of every 5.
- **Key tree scans in smaller steps.** `SCAN` uses `COUNT 200` with a 50 ms
  pause between rounds instead of back-to-back `COUNT 1000` rounds. The
  Memory Analyzer uses the same `COUNT` and pause, and also pauses between
  its `MEMORY USAGE` batches.
- **Hash, set, list, sorted set and geo viewers load in pages** (`HSCAN` and
  `SSCAN` with `COUNT 200`, `LRANGE` and `ZRANGE` 500 at a time) with a
  "Load more" button, instead of `HGETALL`, `SMEMBERS` and `LRANGE 0 -1` on
  the whole key. The filter, column sort and CSV export cover the loaded
  part only.
- **String and bitmap viewers read at most 1 MiB** (64 KiB for bitmaps) with
  `STRLEN` and `GETRANGE`. A truncated string shows its real size and cannot
  be edited.
- **MCP `scan_keys` leaves TTLs out** unless `include_ttl` is true, and `count`
  is capped at 1000 instead of 5000.

## [0.4.0] - 2026-12-09

MCP access for AI agents, faster cluster connects, a reworked key tree and
consistent value viewers.

### Added

- **MCP server.** `redix mcp` serves the saved connections over stdio to
  agents such as Claude Code, Cursor, Codex and omp. Operations are limited
  with `--allow` (default: all), connections keep their read-only flag, and
  credentials are never sent to the agent. An indicator in the sidebar shows
  connected agents and switches MCP on or off.
- **Connect timings.** Each connect phase (SSH tunnel, seed connect,
  `CLUSTER SLOTS`, node connect) is written to the Command Log as a
  `CONNECT ...` line with its duration.
- **Key tree.** Search streams results as they arrive and can be stopped
  with Stop or Esc. Load All stops at 50,000 keys and asks first on
  databases above 100,000 keys.
- **New Key dialog** with type tabs and Enter/Escape handling.
- **Grid background** on the workspace pane in both themes.

### Changed

- **Cluster connect.** Only the seed and `CLUSTER SLOTS` are awaited. Other
  nodes connect on first use, once per node, and commands sent to every
  node connect the missing ones first. The seed probe runs only after a
  failed connect, to name the cause.
- **Value viewers.** String, Hash, List, Set, Sorted Set, Stream, Geo,
  HyperLogLog and Bitmap share one layout, with scrolling inside the viewer.

## [0.3.0] - 2026-09-26

Performance work on the Redis path, a UI bug that made the app unusable
without a stored connection, and a first pass at update visibility.

### Added

- **Update banner.** The sidebar now reports when a newer GitHub release
  exists and links to it. Drafts and prereleases are ignored, and the probe
  is cached for six hours so the unauthenticated GitHub API rate limit is
  not exhausted by repeated launches. Downloads stay manual: the release
  pipeline is unsigned, so a real auto-updater would not be installable.
- **Test coverage.** 39 Rust unit tests, 23 frontend unit tests, 10 Playwright
  specs and 6 Redis integration tests, covering the helpers introduced by
  the performance work below.
- **Connection database switch.** Switching DB on an open connection no longer
  discards the open tabs.

### Fixed

- **The connection modal could not be dismissed.** The auto-open effect read
  `showConnections` alongside `active`, so closing the dialog immediately
  reopened it. With no stored connection the backdrop stayed up permanently
  and the theme toggle, connection selector and "Connect Now" action were
  all unclickable.

### Changed

- **Key scan is pipelined.** `scan_keys` issued one `TTL` round-trip per key;
  a 1000-key page meant 1000 requests. It now sends a single pipeline, and a
  new `get_key_meta` command returns type and TTL together so opening a key
  costs one round-trip instead of two. Verified against a real Redis to
  confirm the pipelined values match the per-key ones exactly.
- **Key scan is bounded.** A wildcard pattern could pull 200k keys into
  memory and rebuild the whole tree on every page. It is now capped at 10k
  keys, with a hint to refine the pattern.
- **TTL countdown uses a single interval.** Every visible key subscribed to a
  shared ticker, so a large tree meant hundreds of callbacks per second. One
  timer in the key tree now drives them all.
- **Credential handling.** Four near-identical URL builders, none of which
  escaped credentials, were collapsed into one. Passwords containing `@`,
  `:` or `/` previously produced a malformed connection URL.
- **Read-only enforcement is centralised.** Twelve-plus inline copies with
  three different error messages now share one guard, which also applies to
  pipelines. A mixed read/write pipeline is rejected outright rather than
  partially applied.
- **Config store is cached.** PBKDF2 derivation ran on every store
  construction and the encrypted file was re-read and decrypted on every
  mutation. Both are now done once and cached, refreshed on write.
- **Command log noise.** `PING`, `SCAN`, `TYPE`, `TTL`, `INFO` and pipelines
  were emitting a Tauri event per call, spamming IPC on every dashboard poll
  and tree render. They are filtered out.
- **Memory analyzer bounds.** `sample_size` is clamped to 50k and processed
  in smaller chunks, so an oversized request no longer monopolises the
  connection. Pipeline failures are logged instead of printed.
- **Dashboard polling pauses when the window is hidden**, removing twelve
  `INFO` round-trips per minute per idle connection.
- **Build and release.** Migrated from pnpm to bun, which also fixed
  `bun run test:e2e`, previously unable to start without pnpm installed.
  Release bundling is scoped per platform instead of building every format
  on every runner. Dependency trimming removed `ssh2` (and its `libssh2`
  C dependency), `once_cell` and unused `rustls` crates.
- **Screenshots are WebP**, cutting 272 KB to 67 KB in the repository.

### Removed

- Dead SSH tunnel implementation. `SshTunnel` bound a local port, dropped
  the listener and the channel, and had no caller. The `ssh` field on a saved
  connection is still accepted for compatibility but is ignored.
- Scratch files left in `src-tauri/` by earlier experiments.

### Known issues

- macOS builds are ad-hoc signed, so Gatekeeper reports the app as damaged.
  A Developer ID signature and notarization are required before distributing
  a `.dmg` publicly.

## [0.2.1] - 2026-07-27

## [0.2.0]

## [0.1.0]