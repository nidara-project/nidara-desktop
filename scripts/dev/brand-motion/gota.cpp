// SPDX-License-Identifier: GPL-3.0-or-later
#include "studio.hpp"

const V white{1, 1, 1}, ice{.66, .94, 1}, blue{.12, .39, 1}, lilac{.64, .52, 1}, peach{1, .56, .36},
    mint{.10, 1, .80};
float join(float a, float b, float k) {
    float v = max(k - abs(a - b), 0.f);
    return max(a, b) + .25f * v * v / k;
}
// Keep separate compiled scenes so the boot preview cannot change colour-render rounding.
template <bool boot> struct Scene {
    float t, zoom, travel, rise, cy, stretch, drop, bridge, breath, glint, lift, move, flow;
    Scene(float T, int h, bool) : t(T) {
        // Slow down the necking phase so the last thread is visible.
        t = T - .28f * sm(2.94f, 3.74f, T);
        zoom = h * (.00458 + .00077 * (1 - sm(0, 3.8, t)));
        if (boot)
            zoom = 192.f / 140.28f;
        travel = 216 * sm(.25, 2.4, t);
        rise = sm(2.12, 3.53, t);
        cy = 106 - 42 * rise - 3.35 * ga((t - 3.48) * 6.8) + 1.2 * ga((t - 3.77) * 8) -
             .43 * ga((t - 4.02) * 8);
        stretch = .22 * ga((t - 3.09) * 5.5) - .102 * ga((t - 3.36) * 9) +
                  .056 * ga((t - 3.55) * 10) - .021 * ga((t - 3.74) * 10);
        drop = 14 * sm(2.05, 2.78, t);
        bridge = 15.4 * sm(2.27, 2.88, t) * (1 - sm(3.06, 3.39, t)) + .001;
        breath = 3.0 * ga((t - 2.45) * 5) - 1.75 * ga((t - 3.36) * 10) + .65 * ga((t - 3.57) * 10);
        glint = ga((t - 3.27) * 6.2);
        lift = sm(.02, .42, t);
        move = sin(.91 * t - .63);
        flow = sm(.0, 5.25, t);
    }
    float sdf(float x, float y) const {
        float e = x - 141, f = y - 100;
        float pulse = breath * ga(e / 18) * ga(f / 29);
        float d = field(x, y + pulse).d;
        if (t < 2.45f) {
            // Wet the interior from the left foot, with a round cap at the leading end.

            float reach = 14.1 * lift + 7.7 * sm(.38, 1.08, t) + 13 * sm(2.04, 2.44, t);
            float l = min(65.f, travel);
            float ink = reach - len(x - 59, y - clamp(y, 131 - l, 131.f));
            if (travel > 65) {
                float step = clamp(((x - 59) * 82 + (y - 66) * 67) / 11213, 0.f,
                                   min(1.f, (travel - 65) / 106));
                float stem = reach - len(x - 59 - step * 82, y - 66 - step * 67);
                ink = join(ink, stem, 5 * sm(65, 84, travel) + .001f);
            }
            if (travel > 171) {
                float rr = reach - len(x - 141, y - clamp(y, 133 - min(34.f, travel - 171), 133.f));
                ink = join(ink, rr, 5 * sm(171, 186, travel) + .001f);
            }
            d = -join(-d, -ink, 7.2);
        }
        if (drop > .01f) {
            float dx = e * (1 + stretch), dy = (y - cy) / (1 + stretch);
            float r = drop - len(dx, dy);
            d = join(d, r, bridge);
        }
        return d;
    }
    V sky(float u, float v) const {
        float w = v + .34 * u - .072 * move - .075 * sinf(4.5 * u + .88 * t);
        float m = ga((u + .05) * 1.45);
        V base = V{.009, .024, .062} + V{.027, .058, .113} * m;
        base = base + blue * (.34 * ga((w - .095) * 5.45) * ga((u + .21) * 2.12));
        base = base + mint * (.23 * ga((w - .018) * 8.8) * ga((u + .45) * 2.55));
        base = base + lilac * (.265 * ga((w + .105) * 5.8) * ga((u - .38) * 2.52));
        base = base + peach * (.32 * ga((w + .125) * 9) * ga((u - .46) * 4.55));
        return base;
    }
    V glass(float x, float y, float d, float u, float v) const {
        // Surface normals from the evolving meniscus, smoothed on the crown.
        float k = 1.05 + sm(1, 10, d) * 4.1;
        float nx = (sdf(x - k, y) - sdf(x + k, y)) * .5 / k,
              ny = (sdf(x, y - k) - sdf(x, y + k)) * .5 / k;
        float z = max(0.f, d);
        float angle = .80 * sq(sat(1 - z / 6.4)) + .39 * ga(z / 10.4);
        float X = nx * angle, Y = ny * angle;
        float wake = len(x - 141, y - 80) - max(0.f, t - 3.21f) * 133;
        float impact = sm(3.10, 3.26, t) * ga(wake / 10.5);
        float A = 1.7 * X + 1.25 * Y + 2.6 * u + 1.3 * v + .18 * sinf(6 * u - 8 * v + t * 1.72) -
                  2.4 * flow + 1.05 + impact * .2;
        float B = Y * 2.35 - .78 * X + v * 3.1 - u * .89 + .35 * cosf(u * 9 + t * 1.5) - .48;
        V env = sky(u - X * .71, v - Y * .72 - .02);
        V c = V{.025, .080, .15} + env * 1.06;
        c = c + blue * (.31 * ga((A - .37) * 3.1)) + mint * (.32 * ga((A - .1) * 4.8));
        c = c + ice * (.72 * ga(8 * A) + .26 * ga((A + .095) * 2.3));
        c = c + lilac * (.38 * ga((B + .42) * 3.5)) + peach * (.49 * ga((B + .18) * 6));
        c = c + white * (.94 * ga(15 * B) + .64 * ga(22 * (A + .055)));
        float f = .5 + .5 * cosf(4.9 * nx + 2.3 * ny - t * 2.6 + u * 7);
        float rim = ga(d / .35);
        V edge = mix(blue, mint, f);
        c = c + edge * ((.46 + .47 * f) * ga((d - 1.6) * 1.06)) +
            ice * ((.62 + .54 * f) * rim + .31 * ga((d - .77) * 6));
        c = c + white * (.6 * ga((A - .32) * 8) * ga((B + .24) * 3.7) + .4 * impact);
        c = c + ice * (.48 * glint * ga(len(x - 141, y - 74) / 20));
        auto roll = [](float v) {
            return v < .69f ? v : .69f + .33f * (1 - expf((.69f - v) / .33f));
        };
        return {roll(c.r), roll(c.g), roll(c.b)};
    }
    V pixel(float U, float W, float h, bool sub = false) const {
        float u = U / h, v = W / h;
        float x = U / zoom + 99.38, y = W / zoom + 100.1;
        if (boot) {
            if (abs(U) > 96 || abs(W) > 96)
                return {0, 0, 0};
            x = U / zoom + 99.97;
            y = W / zoom + 99.53;
            u = (x - 99.38) * .00458;
            v = (y - 100.1) * .00458;
            float d = sdf(x, y);
            if (d < -.8f)
                return {0, 0, 0};
            if (!sub)
                return (pixel(U - .32f, W - .16f, h, true) + pixel(U + .32f, W + .16f, h, true) +
                        pixel(U + .16f, W - .32f, h, true) + pixel(U - .16f, W + .32f, h, true)) *
                       .25;
            V g = glass(x, y, d, u, v);
            float lum = .52 + .48 * (g.r * .21 + g.g * .72 + g.b * .07);
            return white * ((lum + (1 - lum) * sm(3.2, 4.0, t)) * lift * sm(-.34f, .34f, d * zoom));
        }
        V bg = sky(u, v);
        if (x < 22 || x > 179 || y < 21 || y > 175)
            return bg;
        float d = sdf(x, y);
        if (!sub && d > -.7f / zoom && d < 2.1f)
            return (pixel(U - .32f, W - .16f, h, true) + pixel(U + .32f, W + .16f, h, true) +
                    pixel(U + .16f, W - .32f, h, true) + pixel(U - .16f, W + .32f, h, true)) *
                   .25;
        float g = ga((d + 2) / 6.7);
        bg = bg + mix(blue, ice, .38) * (.075 * g * lift) +
             ice * (.22 * glint * ga(len(x - 141, y - 80) / 13));
        bg = bg * (1 - .19f * ga((d + 2.35) / 3.2) * lift);
        float aa = (sub ? .38f : .65f) / zoom;
        if (d < -aa)
            return bg;
        return mix(bg, glass(x, y, d, u, v), sm(-aa, aa, d) * lift);
    }
};

int main(int argc, char **argv) {
    bool boot = argc == 3 && string_view(argv[2]) == "boot";
    if (argc != 2 && !boot)
        return 2;
    return boot ? render<Scene<true>>(argv[1], 144, true) : render<Scene<false>>(argv[1], 342);
}
