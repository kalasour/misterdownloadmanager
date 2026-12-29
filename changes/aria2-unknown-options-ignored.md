### Fixed

- **aria2 RPC: an option MDM doesn't know no longer loses the download** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)):
  a program that sent such an option with a download (AList and OpenList send
  `check-certificate`) got an error, and nothing was added. MDM now adds the download, as aria2
  does, and ignores the option.
