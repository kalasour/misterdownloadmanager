### Fixed

- **Stopping torrents that download through a debrid account**
  ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)): with four or more of
  them running, Stop All, or their queue's stop, froze every download and kept the processor busy
  until MDM was ended; on a computer with one core, stopping one was enough. One alone could be
  caught too, most of all just before its first file began. They now stop, and the other downloads
  go on.
