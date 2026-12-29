### Changed

- **The Source column tells a magnet link from a torrent file** ([#3707](https://github.com/anefzaoui/misterdownloadmanager/issues/3707), thanks to [@Jesencloud](https://github.com/Jesencloud)):
  a torrent added from a magnet link now shows **Magnet** there, and one added from a `.torrent`
  file **Torrent**. The column's filter offers both. Torrents added before this update stay
  **Torrent**, since where they came from wasn't kept, and so does every torrent downloaded
  through a debrid account.
