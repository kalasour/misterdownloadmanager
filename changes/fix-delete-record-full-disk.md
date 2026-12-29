### Fixed

- **Files deleted while the disk is full no longer stay behind** ([#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728)):
  when MDM can't write down what it is deleting, it does so as soon as the first files have made
  room, so that closing it halfway leaves nothing the next start doesn't finish.
