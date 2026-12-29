### Fixed

- **A new download address is compared with what is already downloaded**
  ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)): when the site
  gives nothing to tell the file by, MDM compares what it has with the file at the new address
  before it goes on, and says the file changed on the server when they differ. Up to 8 MB is
  compared whole; of more, 4 MB in places spread over it, so a copy that differs in only a few
  bytes can still pass there. Before, such a copy passed for the same file whatever the size, and
  the finished file could hold parts of both. When a site's links keep ending before the
  comparison does, the download stops and says that the link has expired.
