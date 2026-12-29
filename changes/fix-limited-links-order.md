### Fixed

- **Links that work only a few times** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)):
  a download over several connections could stop with "the download link has expired" although
  the site still gave fresh links: one connection was refused before the fresh link's answers to
  the others had come, and MDM took the link for one that never worked.
