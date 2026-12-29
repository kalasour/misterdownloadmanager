### Fixed

- **Import and Link grabber: an address with an apostrophe is read whole**
  ([#3043](https://github.com/anefzaoui/misterdownloadmanager/issues/3043)): from a text with
  `https://…/Don't%20Stop.mp3` in it, MDM took `https://…/Don`, which the server doesn't have. A
  list exported as text lost such downloads when it was imported again, and a magnet link with an
  apostrophe in its name lost the trackers after it.
