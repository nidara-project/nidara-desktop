# nk-render

CPU painting for the shared nk-text Layout and nk-icons shapes. No text shaping,
font discovery, Wayland hosting or application logic lives here.

Raster::from_rgba validates dimensions and straight RGBA8 bytes, converting once
to the CPU engine's retained premultiplied pixmap. Canvas::image fits it into a
logical destination with explicit Contain/Cover, alpha and clipping. File IO,
decoding and work cancellation belong to application builders, outside paint.

A fresh canvas holds one scene. Vello's resources stay on the paint thread
and serve every canvas on that thread, including windows and shell layers.
Vello prunes its glyph caches at render completion.
Glyph runs reuse the ID of the font blob supplied by the shaper. The default
location of a variable font is passed as an empty slice to match Skrifa's
stored hinting location. Non-default locations keep every axis coordinate.
