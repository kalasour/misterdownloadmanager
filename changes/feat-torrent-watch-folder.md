### Changed

- **The watched folder for `.torrent` files works with MDM out of sight, and has settings of its own** ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738)):
  a `.torrent` saved in the folder chosen in **Torrent settings** is added while MDM is hidden in
  the notification area or minimized too, where it waited until the window showed. The new
  **Watched folder...** button sets where its torrents are saved, whether they start or wait in the
  main queue, and what becomes of the `.torrent` file once added: it stays (as before), is renamed
  to end in `.torrent.added`, or goes to the Recycle Bin. A file still being copied waits until it
  is whole, several at once come one after the other, excluded file names are left out, and a drive
  or server that comes back doesn't bring its old files again. MDM no longer lists the folder every
  5 seconds: the system tells it when something changed. MDM without a window (`--headless`) now
  follows the folder too, and adds and starts its torrents without asking, as nobody is there to
  answer.
