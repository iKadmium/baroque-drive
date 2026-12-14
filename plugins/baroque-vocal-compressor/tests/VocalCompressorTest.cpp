// SPDX-License-Identifier: GPL-3.0-only
#include "VocalCompressor.hpp"
#include <cstdio>
#include <cstdlib>

static void check(bool ok, const char* message)
{
    if (!ok) {
        std::fprintf(stderr, "%s\n", message);
        std::exit(1);
    }
}

int main()
{
    VocalCompressor compressor;
    for (double rate : {44100., 48000., 96000.}) {
        compressor.prepare(rate);
        auto measure = [&](VocalCompressor::Settings settings, float db, float expected) {
            compressor.reset(settings);
            const float amplitude = std::pow(10.f, db / 20);
            const VocalCompressor::Frame input{amplitude, -amplitude / 2};
            for (unsigned i = 0; i < 64; ++i)
                check(compressor.process(input)[0] == 0, "Latency or reset failed");
            const auto out = compressor.process(input);
            check(std::abs(20 * std::log10(out[0]) - expected) < 0.15f, "Unexpected level");
            check(out[1] == -out[0] / 2, "Stereo link failed");
        };
        // RVox Stereo steady-state peak measurements, 441 Hz.
        measure({-80, 0, 0}, -12, -12.09f);
        measure({-40, 0, 0}, -54, -68.10f);
        measure({-80, -18, 0}, -24, -9.24f);
        measure({-80, -36, 0}, -36, -6.04f);
        measure({-80, 0, -18}, -12, -30.09f);

        // Follow a full-scale burst with a -42 dBFS bed. RVox releases
        // substantially faster after a short burst than a sustained note.
        auto recovery = [&](double burstSeconds, double elapsed, float expectedDb) {
            compressor.reset({-80, -18, 0});
            constexpr float quiet = 0.007943282f;
            auto feed = [&](double seconds, float amplitude) {
                const auto frames = static_cast<unsigned>(std::round(rate * seconds));
                for (unsigned i = 0; i < frames; ++i)
                    compressor.process({amplitude, amplitude});
            };
            feed(2, quiet);
            feed(burstSeconds, 1);
            feed(elapsed + compressor.latency / rate, quiet);
            const float gain = compressor.process({quiet, quiet})[0] / quiet;
            check(std::abs(20 * std::log10(gain) - expectedDb) < 0.75f,
                  "Recovery gain outside RVox tolerance");
        };
        recovery(0.05, 0.1, 16.21f);
        recovery(1, 0.1, 3.72f);
        recovery(1, 0.5, 14.13f);
        recovery(1, 1, 16.38f);
    }
}
