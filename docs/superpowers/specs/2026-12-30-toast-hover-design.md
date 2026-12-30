# Toast with hover buttons: design

## Intent

The user asked for a check of the song toast and for features to add, and chose all six ideas (A to F).
They picked "buttons on hover" over "always visible". The six problems found in the check are fixed
separately, before this work. The user gave no reason for the features; "do more from the toast, without
making it bigger or louder" is our reading.

## Goals

- **A. Heart:** like the playing song from the toast.
- **B. Right-click closes** the toast and opens nothing.
- **C. "Show in games"** setting for song toasts.
- **D. Play count** beside the artist.
- **E. "Up next"** toast shortly before a song ends.
- **F. Previous and play/pause** buttons.

**Not goals:** a larger toast, other corners per game, buttons on short messages (volume, alarm).
**It would be a failure if** the toast took clicks away from a game, titles got shorter, or anybody
who changes no setting got more toasts than today.

## Approaches

1. **Buttons on hover (picked by the user):** 340 x 88 as today; with the mouse on the toast the buttons
   take the place of the artist line. Calm, but found only by hovering.
2. **Always visible:** a row of buttons below, about 30 px higher. Seen at once, but covers more.
3. **All buttons beside the title:** dropped, long titles would lose about half their room.

## What the user sees

    Normal                                      Mouse on it
    [cover]  NOW PLAYING                        [cover]  NOW PLAYING
    [     ]  Golden Hour Drive          >>|     [     ]  Golden Hour Drive          >>|
    [     ]  The Paper Moons · 37 plays         [     ]  heart   |<<   pause

- The skip button stays where it is. The title never moves or gets shorter.
- The button under the mouse gets the round highlight of the widget's own buttons, and a hand cursor.
- A click beside the buttons does what it does today (setting "Clicking the notification opens Spotify").

## Behaviour

- **Heart:** the like of the widget (`App::like`). Filled when liked. Hidden unless Spotify is connected
  with the permission to like. Before Spotify has told which song it is, a click asks again and changes
  nothing.
- **Previous, play/pause:** the widget's own actions (`App::act`). The picture follows play and pause.
- **Right-click:** closes every toast, messages too. In games it goes on to the game.
- **Games:** no hover buttons there. Only skip takes clicks, as today.
- **"Show in games"** (`toast_games`, default on): off means no song toast and no "Up next" over a
  fullscreen program. Shortcut messages and the alarm still show.
- **Play count:** from the saved and imported history, shown from 2 plays on. The artist is shortened
  first, so the count can always be read.
- **"Up next"** (`toast_next`, default off): once per song, when 10 to 3 seconds are left, for 5 seconds.
  The label says "UP NEXT"; cover, title and artist are those of the next song. Without its cover yet: the
  music sign, then the cover when it arrives. It has the skip button but no hover buttons, because a
  heart there would like the wrong song.
  It does not come when: paused, repeating one song, the song is under 30 seconds, the queue is empty,
  old or offline, Coverglow is skipping to a picked song, a message that comes once is showing, or a
  normal song toast would not show either (widget in view, games switched off).
- Both settings are on the Notifications page, below "Notify on song change", and only while that is on.

## Constraints

- No new library, no extra request to Spotify except the next song's cover (cached like the others).
  The queue is the one already loaded, up to 30 seconds old; a change after that can be missed.
- Drawing stays in `widget/toast.rs`, behaviour in `app/toast.rs`. New texts in both language files.
- Colours from the palette, all three designs, light and dark, both languages, every size.
- The play count is looked up once per toast. If that takes over 5 ms with a large history, it runs as a `Job`.
- At rest and without a count, the picture equals today's, so the comparison with Python stays valid.

## Tests

With the made-up desktop of `tests/app.rs`: each button sends its one command; hovering shows and
leaving hides the buttons; right-click opens nothing; a game gets every click except on skip; each
"does not come when" case above; the count and its limit of 2. Pictures: every button lies inside the
toast at every size, and its picture agrees with where it can be clicked.
No test contacts Spotify. The user asked that tests run only when they say so.

## Left to the builder

Exact button positions and the order of the work.
