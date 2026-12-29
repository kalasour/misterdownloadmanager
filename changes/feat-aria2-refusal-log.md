### Added

- **aria2 RPC: MDM's log says why a request was refused**
  ([#3274](https://github.com/anefzaoui/misterdownloadmanager/issues/3274)): a program that only
  says "failed" can be helped from the log, which now names the method, the option and the reason
  (`refused aria2.addUri, option dir: a folder's whole path`). It never holds the secret, an
  address, a header, a folder or a file's name.
