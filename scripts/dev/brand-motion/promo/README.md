# The Nidara film

A film, just under a minute long, of what Nidara is, drawn and scored by code. The shell appears as shapes only:
the bar, the dock, the Control Center's default grid and windows, with no real icons or text.

**The idea.** The dot of the *i* is the agent. Gota's drop writes the mark, the mark lets go of
the bar and the dock, and later a second drop is born of that
dot, which stays in its letter, to work beside the person. Warm light is
always the person; cool light is always the agent.

```sh
node scripts/dev/brand-motion/promo/render.mjs                    # target/brand-motion/Nidara-Film.mp4
node scripts/dev/brand-motion/promo/render.mjs --shots 9.3,24,41  # a picture of each instant
node scripts/dev/brand-motion/promo/render.mjs --height 2160 --density 3
```

Needs Node.js, FFmpeg with libx264, Google Chrome with a working GPU, and the Inter font
(`inter-font`). Chrome runs headless with a private profile. No npm packages, no network.

| File | What it holds |
|---|---|
| `timeline.mjs` | The whole film as functions of time: words, events, pointers, layout, camera |
| `paint.mjs` | What is flat: windows under the glass, content over it, the captions |
| `film.mjs` | The GPU passes: wallpaper and windows, glass, the sheet in space, light and words |
| `sound.mjs` | The score, at 90 beats a minute, with effects from the same event list |
| `render.mjs` | Draws both halves at once and joins them with the sound |

`film.mjs` ports the sky, the liquid glass and the letter's outline of `../gota.cpp`, so a change
to that study does not reach this one by itself.

`study/room.mjs film.mp4 out.mp4` is a trial of a filmed opening: a desk at night, path traced on
the GPU, with the film playing on its screen, and the camera going in until the screen is the
picture and the film takes over. Five seconds take about ten minutes; `--shots 1,3` draws stills.
