### Fixed

- **Zip preview: file names with accents, Cyrillic or Arabic letters came out garbled from some
  ZIPs** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)): some archivers
  write names in UTF-8 without marking them so, and `résumé.txt` was shown and saved as
  `r├⌐sum├⌐.txt`. Zip preview now reads such names right, as extracting the whole archive did.
