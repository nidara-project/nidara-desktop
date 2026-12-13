// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <stdexcept>
#include <string_view>
#include <cstdio>
#include <cstdlib>
#include <cmath>
#include <algorithm>
#include <string>
#include <fstream>
#include <vector>
#include <cstdint>
using namespace std;
struct V {
    float r, g, b;
    V operator+(V a) const { return {r + a.r, g + a.g, b + a.b}; }
    V operator*(float f) const { return {r * f, g * f, b * f}; }
};
float sq(float t) { return t * t; }
float sat(float t) { return min(1.f, max(t, 0.f)); }
float sm(float a, float b, float x) {
    float q = sat((x - a) / (b - a));
    return q * q * (3 - 2 * q);
}
float ga(float x) { return abs(x) > 3.3f ? 0 : expf(-x * x); }
float len(float x, float y) { return sqrtf(x * x + y * y); }
V mix(V a, V b, float t) { return a * (1 - t) + b * t; }
constexpr int K = 12, L = K * 176;
struct P {
    float x, y;
};
struct D {
    float d, n, m;
};
D grid[L][L];
// The design sources each have a single absolute M C ... Z body. The dot is animated separately.
void setup(const char *source) {
    ifstream file(source);
    string s((istreambuf_iterator<char>(file)), {});
    auto start = s.find("d=\"M ");
    if (start == string::npos)
        throw runtime_error("Missing Nidara outline");
    s = s.substr(start + 5);
    char *p = s.data();
    auto number = [&]() {
        char *end;
        float value = strtof(p, &end);
        if (p == end || !(value >= 0 && value <= 200))
            throw runtime_error("Invalid logo coordinate");
        p = end;
        return value;
    };
    P a{number(), number()};
    vector<P> path{a};
    while (*p == ' ' && p[1] == 'C') {
        p += 2;
        P b{number(), number()}, c{number(), number()}, d{number(), number()};
        int n = 2 + int((len(a.x - b.x, a.y - b.y) + len(c.x - b.x, c.y - b.y) +
                         len(d.x - c.x, d.y - c.y)) *
                        3);
        for (int j = 1; j <= n; j++) {
            float t = float(j) / n, u = 1 - t;
            auto f = [&](float a, float b, float c, float d) {
                return u * u * u * a + 3 * u * u * t * b + 3 * u * t * t * c + t * t * t * d;
            };
            path.push_back({f(a.x, b.x, c.x, d.x), f(a.y, b.y, c.y, d.y)});
        }
        a = d;
    }
    if (path.size() < 400 || string_view(p).substr(0, 2) != " Z")
        throw runtime_error("Expected the complete Ni outline");
// Rasterise distances to the line segments of the finely subdivided cubics.
#pragma omp parallel for schedule(dynamic)
    for (int i = 0; i < L; i++) {
        float y = i / float(K) + 12;
        float row[L];
        fill(row, row + L, 900.f);
        vector<float> cuts;
        P a = path.back();
        for (P b : path) {
            float dx = b.x - a.x, dy = b.y - a.y, vy = y - a.y;
            if ((y < a.y) != (y < b.y))
                cuts.push_back(a.x + dx * vy / dy);
            if (abs(vy) < 31) {
                float inv = 1.f / max(0.0000001f, dx * dx + dy * dy);
                int end = min(L, int((a.x - 12 + 31) * K));
                for (int j = max(0, int((a.x - 12 - 31) * K)); j < end; j++) {
                    float vx = j / float(K) + 12 - a.x, t = sat((vx * dx + vy * dy) * inv);
                    row[j] = min(row[j], sq(vx - t * dx) + sq(vy - t * dy));
                }
            }
            a = b;
        }
        sort(cuts.begin(), cuts.end());
        size_t k = 0;
        for (int j = 0; j < L; j++) {
            while (k < cuts.size() && cuts[k] < j / float(K) + 12)
                k++;
            grid[i][j].d = sqrtf(row[j]) * (k % 2 ? 1 : -1);
        }
    }
    for (int i = 5; i < L - 5; i++)
        for (int j = 5; j < L - 5; j++) {
            D &p = grid[i][j];
            p.n = (grid[i][j - 4].d - grid[i][j + 4].d) * (K / 8.f);
            p.m = (grid[i - 4][j].d - grid[i + 4][j].d) * (K / 8.f);
        }
}
D field(float x, float y) {
    float u = (x - 12) * K, v = (y - 12) * K;
    int i = int(u), j = int(v);
    if (i < 1 || j < 1 || i >= L - 1 || j >= L - 1)
        return {-30, 0, 0};
    u -= i;
    v -= j;
    auto f = [&](float D::*p) {
        return (1 - v) * ((1 - u) * (grid[j][i].*p) + u * (grid[j][i + 1].*p)) +
               v * ((1 - u) * (grid[j + 1][i].*p) + u * (grid[j + 1][i + 1].*p));
    };
    return {f(&D::d), f(&D::n), f(&D::m)};
}

// Emit raw RGB directly to FFmpeg. The boot study samples a faster clock on the same timeline.
template <class Scene> int render(const char *source, int n, bool boot = false) {
    setup(source);
    constexpr int h = 1080, w = 1920;
    float fps = boot ? 25.f : 60.f;
    vector<unsigned char> data(w * h * 3);
    for (int frame = 0; frame < n; frame++) {
        Scene scene(frame / fps, h, boot);
#pragma omp parallel for schedule(dynamic, 8)
        for (int y = 0; y < h; y++)
            for (int x = 0; x < w; x++) {
                V rgb = scene.pixel(x + .5 - w * .5, y + .5 - (boot ? 345 : h * .5), h);
                uint32_t hash = x + y * 32768;
                hash = (hash ^ (hash >> 16)) * 0x7feb352d;
                hash = (hash ^ (hash >> 15)) * 0x846ca68b;
                hash ^= hash >> 16;
                float noise = boot ? .5f : (hash / 4294967296.f - .5f) * 3.45 + .5;
                int i = (y * w + x) * 3;
                for (float c : {rgb.r, rgb.g, rgb.b})
                    data[i++] = clamp(int(255 * c + noise), 0, 255);
            }
        if (fwrite(data.data(), 1, data.size(), stdout) != data.size())
            return 1;
    }
    return fflush(stdout) == 0 ? 0 : 1;
}
