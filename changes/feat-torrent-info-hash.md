### Added

- **A torrent from its info hash alone**
  ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738), asked for by
  [@zuixiangsi](https://github.com/zuixiangsi) in
  [discussion 3297](https://github.com/anefzaoui/misterdownloadmanager/discussions/3297)): paste
  the 40 hex digits or 32 Base32 letters into **Add URL** or **Add torrent**, no magnet link
  needed. Copied with its name (`Info hash: ...`, `btih:...`), **Add torrent** opens by itself; a
  hash without its name doesn't, because a Git commit's id looks the same.
