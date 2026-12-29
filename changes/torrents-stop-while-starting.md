### Fixed

- **Torrents: Stop stops one that is still starting**
  ([#2732](https://github.com/anefzaoui/misterdownloadmanager/issues/2732)): a torrent stopped
  while MDM was still starting it (checking its files, or making them) went on downloading under
  a row that said **Stopped**. Now it stops, one removed then doesn't come back either, and of
  several quick clicks on **Stop** and **Resume** the last one counts.
