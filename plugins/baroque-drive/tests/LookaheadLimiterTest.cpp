// SPDX-License-Identifier: GPL-3.0-only
#include "LookaheadLimiter.hpp"

#include <cmath>
#include <iostream>

namespace {
constexpr float quiet = 0.01f;

bool near(float actual, float expected)
{
    return std::abs(actual - expected) < 0.00001f;
}

bool checkLimiter(double sampleRate)
{
    LookaheadLimiter limiter;
    limiter.prepare(sampleRate);
    const auto delay = limiter.latency();
    if (delay != static_cast<uint32_t>(std::round(sampleRate * 0.002))) {
        std::cerr << "Unexpected lookahead delay\n";
        return false;
    }

    for (uint32_t frame = 0; frame <= delay; ++frame) {
        const auto output = limiter.process({quiet, -quiet});
        const float expected = frame == delay ? quiet : 0.0f;
        if (!near(output[0], expected) || !near(output[1], -expected)) {
            std::cerr << "Quiet signal failed latency or unity-gain check\n";
            return false;
        }
    }

    limiter.process({4.0f, quiet});
    for (uint32_t frame = 1; frame < delay; ++frame)
        limiter.process({quiet, quiet});

    const auto peak = limiter.process({quiet, quiet});
    if (!near(peak[0], 0.37f) || !near(peak[1], quiet * peak[0] / 4.0f)) {
        std::cerr << "Peak exceeded the fitted ceiling or stereo attenuation differed\n";
        return false;
    }

    for (uint32_t frame = 0; frame < 3 * delay; ++frame)
        limiter.process({quiet, quiet});

    const auto recovered = limiter.process({quiet, quiet});
    if (!near(recovered[0], quiet) || !near(recovered[1], quiet)) {
        std::cerr << "Gain failed to recover after an isolated peak\n";
        return false;
    }

    limiter.reset();
    const auto reset = limiter.process({quiet, quiet});
    if (reset[0] != 0.0f || reset[1] != 0.0f) {
        std::cerr << "Reset left samples in the delay line\n";
        return false;
    }
    return true;
}
}

int main()
{
    for (double sampleRate : {44100.0, 48000.0, 96000.0}) {
        if (!checkLimiter(sampleRate)) {
            std::cerr << "Sample rate was " << sampleRate << " Hz\n";
            return 1;
        }
    }
}
