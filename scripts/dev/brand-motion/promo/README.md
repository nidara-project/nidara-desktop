# The Nidara film

A film, just under a minute long, of what Nidara is, drawn and scored by code. The shell appears as shapes only:
the bar, the dock, the Control Center's default grid and windows, with no real icons or text.

**The idea.** The dot of the *i* is the agent. Gota's drop writes the mark, the mark lets go of
the bar and the dock, and later a second drop is born of that dot, which stays in its letter, to
work beside the person. Warm light is always the person; cool light is always the agent.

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

`film.mjs` ports the sky, the drop's glass and the finished letter's outline of `../gota.cpp`, so a
change to that study does not reach this one by itself. The stroke that writes the letter is its own.

**The opening on a desk.** `study/room.mjs` path traces a desk at night with the film on its
screen; the camera goes in until the screen is the picture. Ten seconds take over twenty minutes.

```sh
cd target/brand-motion; P=../../scripts/dev/brand-motion/promo
node $P/render.mjs --desk --part screen --from 0 --to 9.75 --out . --crf 8   # what its screen shows
node $P/study/room.mjs screen.mp4 desk.mp4 --spp 128                          # `. --shots 1,3` for stills
ffmpeg -i desk.mp4 -i Nidara-Film.mp4 -filter_complex "[1:v]trim=start=9.1999,setpts=PTS-STARTPTS,fps=60,settb=1/60[b];[0:v]fps=60,settb=1/60[a];[a][b]xfade=duration=0.4:offset=9.2[v]" -map "[v]" -map 1:a -crf 16 -c:a copy Nidara-Film-desk.mp4
```
