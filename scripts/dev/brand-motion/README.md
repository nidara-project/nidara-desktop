# Nidara motion studies

These offline studies capture the motion, sound and timing of the Ni mark. They have no
runtime hooks. The desktop, installer and Plymouth theme do not run the renderer.

## Reproduce the previews

From the repository root, use Bash, GCC with OpenMP, Node.js, librsvg's
`rsvg-convert` and FFmpeg with libx264 and AAC. No npm dependencies or display required.

```sh
bash scripts/dev/brand-motion/render.sh boot
bash scripts/dev/brand-motion/render.sh gota prisma trazo
```

With no arguments the script renders all four previews, one at a time. Outputs go to
`target/brand-motion/`. Rendering the same study again replaces its previews. Intermediate
frames and executables live in a temporary directory under that output directory.
Use `OMP_NUM_THREADS=1` to limit the CPU renderer to one worker. FFmpeg has its own threads.

| Study | Output at 60 fps | Length | Design |
| --- | --- | --- | --- |
| `boot` | `Gota-arranque.mp4` | 144 frames, 2.4 s | Silent monochrome sketch. The drop separates and settles into the white mark on black. |
| `gota` | `Nidara-Gota.mp4` | 342 frames, 5.7 s | A liquid front traces the N. A thread stretches and releases the dot, with a synthesized water sound. |
| `prisma` | `Nidara-Prisma.mp4` | 336 frames, 5.6 s | A close view of the reflective bevel pulls back as the dot descends. |
| `trazo` | `Nidara-Trazo.svg` and `Nidara-Trazo.mp4` | 96 video frames, 1.6 s | CSS reveals the outline and dot in 1.01 s. The square preview holds the final frame. The SVG respects reduced motion. |

The wide studies render at 1920 × 1080. Trazo renders at 1080 × 1080. The colour studies
include original stereo audio at 48 kHz from `agua.cjs` and `sonido.cjs`.

The one-minute film of what Nidara is has its own folder and guide: [promo](promo/README.md).

## Editing the studies

- `studio.hpp` samples the single absolute cubic path of the two known SVGs into a signed
  distance field. The shaders animate the dot separately around (141, 64), radius 14.
  Keep the original SVG coordinate system and path syntax when experimenting.
- `gota.cpp` uses the master in [assets/brand](../../../assets/brand). The boot preview
  samples the same scene at an accelerated rate and switches to a 192 px raster of
  `nidara-symbolic.svg` for the final still, matching nidara-system 11 at this revision.
- `prisma.cpp` and `trazo.cjs` use the archived `nidara-v15.svg` to preserve the original
  studies. The desktop's current mark lives in [assets/brand](../../../assets/brand).
- The boot MP4 is a timing reference. A future Plymouth experiment needs its own frames
  and a way to hand off to Hyalo. The installed theme in nidara-project/nidara-repo
  still uses a static watermark and a separate spinner.

## Reference render

Tested on x86-64 Linux with GCC 16.2.1, FFmpeg 9.1, Node.js 26.15 and librsvg 2.63.4.
Encoders and floating-point optimizations can change the bytes across toolchains.
To inspect the frame counts and audio tracks after rendering, run this from the checkout root.

```sh
for video in target/brand-motion/*.mp4; do
    echo "$video"
    ffprobe -v error -show_entries stream=codec_name,nb_frames,duration -of compact "$video"
done
```
