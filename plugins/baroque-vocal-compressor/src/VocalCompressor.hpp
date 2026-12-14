// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>

class VocalCompressor {
public:
    using Frame = std::array<float, 2>;
    using Settings = std::array<float, 3>; // Gate, compression and gain in dB
    static constexpr uint32_t latency = 64;

    void prepare(double rate)
    {
        smoothing = -std::expm1(-1.0 / (0.005 * rate));
        engage = -std::expm1(-1.0 / (0.250 * rate));
        recover = -std::expm1(-1.0 / (0.500 * rate));
        releaseStep = 1.0 / (0.165 * rate);
        fastDecay = std::exp(-1.0 / (0.001 * rate));
        fastHoldFrames = std::max(latency, static_cast<uint32_t>(0.003 * rate));
        release = std::exp(-1.0 / (0.150 * rate));
        holdFrames = std::max(latency, static_cast<uint32_t>(0.010 * rate));
    }

    void setTarget(Settings db)
    {
        target = {db[0] <= -80 ? 0.0f : linear(db[0]), linear(-db[1]), linear(db[2])};
    }

    void reset(Settings db)
    {
        setTarget(db);
        current = target;
        delay.fill({});
        gains.fill(0);
        sum = peak = fastPeak = 0;
        reduction = applied = 1;
        slot = hold = fastHold = 0;
    }

    Frame process(Frame input)
    {
        for (unsigned i = 0; i < current.size(); ++i)
            current[i] += smoothing * (target[i] - current[i]);

        const float level = std::max(std::abs(input[0]), std::abs(input[1]));
        follow(level, peak, hold, holdFrames, release);
        follow(level, fastPeak, fastHold, fastHoldFrames, fastDecay);

        // Below threshold the expander doubles the slope in dB.
        const auto [threshold, makeup, trim] = current;
        const float gate = peak < threshold ? peak / threshold : 1.0f;
        const float gatedPeak = fastPeak * gate;
        // Fit to steady tones. Makeup approaches unity gain at full scale.
        const float divisor = std::max(1 + (makeup - 1) * gatedPeak, makeup * gatedPeak);
        // The fast path catches transients. Sustained compression pulls a
        // second envelope down, slowing recovery after longer phrases.
        const double instant = 1.0 / divisor;
        reduction += (instant - reduction) * (instant < reduction ? engage : recover);
        // Deep sustained reduction also rounds the start of the release.
        const double relative = reduction / 0.21;
        const double step = std::min(1.0, releaseStep * (1 + relative * relative * relative));
        const double requested = std::min(instant, reduction);
        applied = std::min(requested, applied + step * (requested - applied));
        const float gain = 0.99f * trim * gate * makeup * applied;

        // Average the upcoming gain over the lookahead interval.
        sum += static_cast<double>(gain) - gains[slot];
        gains[slot] = gain;
        const Frame delayed = delay[slot];
        delay[slot] = input;
        slot = (slot + 1) % latency;
        const float scale = static_cast<float>(sum / latency);
        return {delayed[0] * scale, delayed[1] * scale};
    }

private:
    static void follow(float level, float& envelope, uint32_t& remaining,
                       uint32_t duration, float decay)
    {
        if (level >= envelope) {
            envelope = level;
            remaining = duration;
        } else if (remaining) {
            --remaining;
        } else {
            envelope = std::max(level, envelope * decay);
            if (envelope < 1e-20f)
                envelope = 0;
        }
    }

    static float linear(float db) { return std::pow(10.0f, db / 20); }

    Settings current{}, target{};
    std::array<Frame, latency> delay{};
    std::array<float, latency> gains{};
    double sum = 0;
    double reduction = 1, applied = 1, engage = 0, recover = 0, releaseStep = 0;
    float fastPeak = 0, fastDecay = 0;
    uint32_t fastHold = 0, fastHoldFrames = 0;
    float peak = 0, smoothing = 0, release = 0;
    uint32_t slot = 0, hold = 0, holdFrames = 0;
};
