### Fixed

- **The "download complete" sound waits for Start** ([#3695](https://github.com/anefzaoui/misterdownloadmanager/issues/3695), thanks to @yzyx16):
  a small file that finished while **Download File Info** was still open played the sound before
  **Start Download** was pressed, and again after it when the file got another name or folder. The
  sound now plays once, after Start. It isn't played after **Cancel**, or after
  **Download Later** on a file that was already complete. The "download failed" sound waits the
  same way.
