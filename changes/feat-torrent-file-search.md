### Added

- **Excluded file names work for every torrent, and show** ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738), [#2696](https://github.com/anefzaoui/misterdownloadmanager/issues/2696)):
  files named in **Add torrent → Excluded names...** (`*.lnk`, `*.exe`) are now also left out of
  torrents added without asking: from the watched folder, Link grabber, a paired phone or an aria2
  program, and magnet links sent to a debrid account. A torrent's files say **Excluded** where a
  name left one out; tick it to download it anyway.
