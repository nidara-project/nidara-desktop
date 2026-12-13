// SPDX-License-Identifier: GPL-3.0-or-later
#include "studio.hpp"

const V white{1, 1, 1}, ice{.66, .92, 1}, blue{.16, .47, 1}, violet{.55, .29, 1}, pink{1, .53, .78},
    sea{.08, .91, .92};
struct Scene {
    float t, pull, rot, co, si, ax, ay, z, zoom, cx, cy, dy, light, flash, fade, solid;
    Scene(float T, int h, bool /*boot*/) : t(T) {
        pull = sm(.28, 3.54, t);
        float q = 1 - pull;
        rot = -.41f * q - .08f * (1 - sm(0, 1.8, t));
        co = cosf(rot);
        si = sinf(rot);
        ax = .46 * q;
        ay = .74 * q;
        z = 1 / sqrtf(1 + ax * ax + ay * ay);
        zoom = h * (.00372f * expf(2.29f * q)) * (1 + .05f * (1 - sm(2.6, 4.35, t)));
        cx = 99.45f + q * (-24 + 26 * sm(-.45, 2.4, t));
        cy = 100 + q * (-35 + 29 * sm(-.5, 2.2, t));
        dy = -85 * (1 - sm(2.07, 3.27, t)) + 1.9f * ga((t - 3.29f) * 12) -
             .55 * ga((t - 3.47f) * 11);
        light = -1.52 + 3.45 * sm(-.38, 4.55, t);
        flash = ga((t - 3.35) * 4.7);
        fade = sm(-.08, .48, t);
        solid = sm(3.35, 4.65, t);
    }
    V glass(D obj, float x, float y, bool dot, float depth) {
        float d = max(0.f, obj.d), nx = obj.n, ny = obj.m;
        // Broad crown and a rolled bevel. Reflect the long lights in the studio.
        float bevel = sqrtf(sat(1 - sq(min(d / 3.15f, 1.f) - 1)));
        float bend = (1 - bevel) * .95 + .24 * ga(d / 6.1) * sm(13, 7, d);
        float X = (x - 100) * .018f, Y = (y - 100) * .018f;
        float u = X + .55 * Y, v = Y - .34 * X;
        float rx = nx * bend + .19 * ax, ry = ny * bend + .19 * ay;
        float a = u + .28f * sinf(3 * v + 2 * t) + rx * 2.7 + ry * 1.6 - light;
        float b = v + .18f * cosf(4 * u - 1.6f * t) + ry * 2.55 - rx * .8 + .64f - .38f * t;
        V tint = mix(blue, violet, sm(-1, 1, u + v + .34));
        V c = V{.014, .028, .075} + tint * (.09 + .18 * ga(b * 1.5));
        c = c + blue * (.34 * ga(a * 1.4)) + sea * (.42 * ga((a - .25) * 3.2)) +
            violet * (.44 * ga((b - .42) * 2.1));
        c = c + ice * (.67 * ga(4.6 * a)) + pink * (.35 * ga((b + .18) * 6));
        c = c + ice * (.46 * ga(8 * (b - .04))) + white * (.58 * ga(a * 19));
        float rim = ga(d / .24), f = nx * cosf(t * 2.6) + ny * sinf(t * 2.6);
        c = c + mix(violet, ice, .5 + .48 * f) * (.48 * ga((d - 1.5) / 1.17) + .18 * ga(d / 4));
        c = c + ice * ((.52 + .44 * f) * rim + .47 * ga((d - .55) * 7));
        if (depth > 0) {
            float h = min(1.f, depth);
            float strip =
                nx * .65 + ny * .53 + .15 * sinf(Y * 9 + t * 2) + .32 * sin(t * 2.8) + .18 * h;
            c = (tint * (.23 + .46 * ga((h - .7) * 4)) +
                 ice * (.47 * ga(strip * 9) + .24 * ga((strip - .12) * 15)) +
                 violet * (.46 * ga((strip + .39) * 6))) +
                ice * (.55 * ga((h - .87) * 10));
        }
        auto roll = [](float v) {
            return v < .73f ? v : .73f + .30f * (1 - expf((.73f - v) / .30f));
        };
        c = {roll(c.r), roll(c.g), roll(c.b)};
        float wave = len(x - 141, y - 64) - (t - 3.22) * 110;
        c = c + ice * ((.83 * ga(wave / 10) + .12 * ga(wave / 26)) * sm(3.05, 3.25, t));
        if (dot)
            c = c + ice * (flash * .50);
        float porcelain = sm(3.2, 4.75, t) * .7 + sm(3.18, 4.7, t) * .3 * sm(-5, 17, -wave);
        c = mix(c, V{.946, .97, 1} + V{.035, .021, 0} * (-Y), porcelain);
        return c;
    }
    V pixel(float U, float W, float h, bool aaPass = false) {
        float X = U / zoom, Y = W / zoom;
        float u = U / h, v = W / h, vx = X * co + Y * si, vy = Y * co - X * si;
        float k = (vx * ax + vy * ay) * z / (1 + z);
        float x = cx + vx + k * ax, y = cy + vy + k * ay;
        float px = x - 141, py = y - 64 - dy, r = max(.01f, len(px, py));
        D ball = {14 - r, px / r, py / r};
        D body = field(x, y);
        bool isdot = ball.d > body.d;
        D obj = isdot ? ball : body;
        float pulse = flash * ga(r / 25);
        float l = u + .45 * v - .36 * sinf(.86 * t - .8);
        float halo = ga((v - .12) * 1.6) * ga(l * 1.48);
        V bg = V{.013, .021, .05} + V{.035, .086, .165} * (halo * (1 - solid * .63)) +
               violet * (.116 * ga((u - .38) * 2.4) * ga((v - .12) * 2.1) * (1 - solid * .87)) +
               sea * (.046 * ga((u + .42) * 3.5) * ga((v + .3) * 2) * (1 - solid));
        bg = bg +
             mix(blue, violet, sm(58, 149, x)) * ((.146 * ga(obj.d / 13) + .10 * ga(obj.d / 4.5)) *
                                                  (1 - solid) * (.7 + .30 * sinf(t * 3 + x * .06)));
        bg = bg + ice * (.395 * pulse);
        if (!aaPass && obj.d > -(9 * len(ax, ay) + 1.4f / zoom) && obj.d < 2.8f && zoom < 12)
            return (pixel(U - .32f, W - .16f, h, true) + pixel(U + .32f, W + .16f, h, true) +
                    pixel(U + .16f, W - .32f, h, true) + pixel(U - .16f, W + .32f, h, true)) *
                   .25;
        float aa = (aaPass ? .34 : .6) / zoom;
        float edge = obj.d;
        V c = bg;
        if (edge < aa && edge > -(9 * len(ax, ay) + aa) && ax > .0001) {
            float f = 0;
            D side = obj;
            for (int i = 0; i < 7 && f < 1; i++) {
                f = min(1.f, f + max(.001f, -side.d / (9 * len(ax, ay))));
                float xx = x - 9 * f * ax, yy = y - 9 * f * ay;
                side = field(xx, yy);
                float R = max(.001f, len(xx - 141, yy - 64 - dy));
                if (14 - R > side.d)
                    side = {14 - R, (xx - 141) / R, (yy - 64 - dy) / R};
                if (side.d > -.012 || f == 1)
                    break;
            }
            float cov = sm(-aa, aa, side.d + (1 - f) * 9 * max(0.f, side.n * ax + side.m * ay));
            c = mix(bg, glass(side, x, y, isdot, f), cov * sm(.018f, .115f, ax));
        }
        if (edge > -aa)
            c = mix(c, glass(obj, x, y, isdot, 0), sm(-aa, aa, edge));
        return c * fade;
    }
};

int main(int argc, char **argv) {
    if (argc != 2)
        return 2;
    return render<Scene>(argv[1], 336);
}
