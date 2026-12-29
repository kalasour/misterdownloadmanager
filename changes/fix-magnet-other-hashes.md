### Fixed

- **Torrents: a magnet link that names other networks' hashes too is looked up**
  ([#2732](https://github.com/anefzaoui/misterdownloadmanager/issues/2732)): a link made for several
  networks (`xt=urn:ed2k:` or `urn:sha1:` beside `urn:btih:`) was refused. MDM now reads its
  BitTorrent hash and leaves the others out.
