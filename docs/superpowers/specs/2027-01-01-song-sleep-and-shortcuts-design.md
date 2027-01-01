# Sleep at the end of the song, and shortcuts you can choose

Approved 2027-01-01.

## Sleep timer: "End of this song"

- A row in the Sleep timer page. Spotify pauses in the last half second of the song; no fade.
- A skipped song passes the timer on to the new one. With less than 13 seconds left a new song counts as the
  end: Spotify can blend songs for up to 12 seconds.
- Used once, and not kept after Coverglow closes. The widget shows only the moon.

## Shortcuts

- Click a row in Keyboard shortcuts, press the new keys. Esc, another click or closing the menu cancels.
- Ctrl or Alt (and maybe Shift) with a letter, digit, arrow or F key.
- Refused: keys of another Coverglow shortcut, keys another program has registered, and the ones every program
  needs (Ctrl+C, Ctrl+V, Alt+F4, ...).
- While it waits for keys, no shortcut is registered, or the old one would fire instead.
- Settings: `"shortcuts": {"hk_next": "Alt+Shift+N"}`, only the changed ones.

## Approaches

- In the menu (chosen): no new window. A window of its own would be more work for the same result; ready-made
  sets could still clash with a game.

Left out: no keys at all for a single shortcut; media and mouse keys.
