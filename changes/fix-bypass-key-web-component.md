### Fixed

- **Browser add-on: the bypass key works on a link inside a web component**
  ([#332](https://github.com/anefzaoui/misterdownloadmanager/issues/332)): on pages that build their
  links and buttons as web components, a link clicked with **Alt** (or the key chosen in **Options →
  General → Keys...**) held still went to MDM. Now the browser keeps it, as any other link.
