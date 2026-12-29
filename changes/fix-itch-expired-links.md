### Fixed

- **itch.io downloads that ended with 403** ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)):
  itch.io's file addresses stop working after a minute. MDM now asks the game's page you started
  from for a fresh one and goes on, also after a pause, a restart or a wait in a queue. For a
  purchase it uses the key of its download page, as the page's own button does; that key stays
  out of an exported unfinished download.
