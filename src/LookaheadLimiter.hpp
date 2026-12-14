// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <vector>

class LookaheadLimiter {
public:
    using StereoFrame = std::array<float, 2>;

    void prepare(double sampleRate)
    {
        constexpr double lookaheadSeconds = 0.002;
        constexpr double peakHoldSeconds = 0.00009;
        const auto frames = static_cast<uint32_t>(
            std::max(1.0, std::round(sampleRate * lookaheadSeconds)));
        delay.resize(frames);
        gainHistory.resize(frames);
        const auto hold = static_cast<uint32_t>(std::round(sampleRate * peakHoldSeconds));
        peakWindow = frames + hold;
        peaks.resize(peakWindow + 2);
        reset();
    }

    uint32_t latency() const { return static_cast<uint32_t>(delay.size()); }

    void reset()
    {
        std::fill(delay.begin(), delay.end(), StereoFrame{});
        std::fill(gainHistory.begin(), gainHistory.end(), 1.0f);
        gainSum = static_cast<double>(gainHistory.size());
        frame = 0;
        head = tail = 0;
        slot = 0;
    }

    StereoFrame process(StereoFrame input)
    {
        // One detector drives both channels to preserve the stereo image.
        const float peak = std::max(std::abs(input[0]), std::abs(input[1]));
        const float windowPeak = updatePeak(peak);
        constexpr float fittedThreshold = 0.37f;
        const float target = fittedThreshold / std::max(fittedThreshold, windowPeak);

        // Hold each peak briefly past the delayed attack. The moving average
        // ramps the gain both into and out of attenuation.
        gainSum += static_cast<double>(target) - gainHistory[slot];
        gainHistory[slot] = target;
        const float gain = static_cast<float>(gainSum / gainHistory.size());

        const StereoFrame delayed = delay[slot];
        delay[slot] = input;
        if (++slot == delay.size())
            slot = 0;
        ++frame;
        return {delayed[0] * gain, delayed[1] * gain};
    }

private:
    struct Peak {
        uint64_t frame;
        float magnitude;
    };

    float updatePeak(float magnitude)
    {
        // Monotonic queue for the window maximum, with storage allocated in prepare().
        const auto capacity = peaks.size();
        if (head != tail && frame - peaks[head].frame > peakWindow)
            head = (head + 1) % capacity;

        while (head != tail) {
            const auto last = (tail + capacity - 1) % capacity;
            if (peaks[last].magnitude > magnitude)
                break;
            tail = last;
        }

        peaks[tail] = {frame, magnitude};
        tail = (tail + 1) % capacity;
        return peaks[head].magnitude;
    }

    std::vector<StereoFrame> delay;
    std::vector<float> gainHistory;
    std::vector<Peak> peaks;
    double gainSum = 0.0;
    uint32_t peakWindow = 0;
    uint64_t frame = 0;
    std::size_t head = 0;
    std::size_t tail = 0;
    std::size_t slot = 0;
};
