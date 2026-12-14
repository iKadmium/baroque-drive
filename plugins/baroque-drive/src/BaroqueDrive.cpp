// SPDX-License-Identifier: GPL-3.0-only
#include "DistrhoPlugin.hpp"
#include "LookaheadLimiter.hpp"

#include <algorithm>
#include <cmath>

START_NAMESPACE_DISTRHO

namespace {
struct Control {
    const char* name;
    const char* symbol;
    float min;
    float max;
    float initial;
};

constexpr Control controls[] = {
    {"Gain", "gain", -30.0f, 30.0f, 30.0f},
    {"Output Trim", "output_trim", -18.0f, 18.0f, 0.0f},
};

float linearGain(float decibels)
{
    return std::pow(10.0f, decibels / 20.0f);
}

float flushTinySample(float sample)
{
    // Silence far below the audio floor keeps subnormals out of the delay line.
    return std::abs(sample) < 1.0e-20f ? 0.0f : sample;
}
}

class BaroqueDrive final : public Plugin {
public:
    BaroqueDrive() : Plugin(2, 0, 0)
    {
        sampleRateChanged(getSampleRate());
    }

protected:
    const char* getLabel() const override { return "BaroqueDrive"; }
    const char* getDescription() const override { return "Vocal distortion"; }
    const char* getMaker() const override { return "Baroque Drive contributors"; }
    const char* getHomePage() const override { return DISTRHO_PLUGIN_URI; }
    const char* getLicense() const override { return "GPL-3.0-only"; }
    uint32_t getVersion() const override
    {
        return d_version(BAROQUE_DRIVE_VERSION_MAJOR, BAROQUE_DRIVE_VERSION_MINOR,
                         BAROQUE_DRIVE_VERSION_PATCH);
    }

    void initAudioPort(bool input, uint32_t index, AudioPort& port) override
    {
        Plugin::initAudioPort(input, index, port);
        port.groupId = kPortGroupStereo;
    }

    void initParameter(uint32_t index, Parameter& parameter) override
    {
        const Control& control = controls[index];
        parameter.name = control.name;
        parameter.symbol = control.symbol;
        parameter.unit = "dB";
        parameter.hints = kParameterIsAutomatable;
        parameter.ranges = ParameterRanges(control.initial, control.min, control.max);
    }

    float getParameterValue(uint32_t index) const override
    {
        return decibels[index];
    }

    void setParameterValue(uint32_t index, float value) override
    {
        const Control& control = controls[index];
        if (std::isfinite(value))
            decibels[index] = std::clamp(value, control.min, control.max);
    }

    void activate() override
    {
        drive = linearGain(decibels[0]);
        trim = linearGain(decibels[1]);
        limiter.reset();
    }

    void sampleRateChanged(double rate) override
    {
        smoothing = smoothingAt(rate);
        limiter.prepare(rate);
        setLatency(limiter.latency());
    }

    void run(const float** inputs, float** outputs, uint32_t frames) override
    {
        const float targetDrive = linearGain(decibels[0]);
        const float targetTrim = linearGain(decibels[1]);

        for (uint32_t frame = 0; frame < frames; ++frame) {
            drive += smoothing * (targetDrive - drive);
            trim += smoothing * (targetTrim - trim);

            const auto limited = limiter.process({flushTinySample(inputs[0][frame]) * drive,
                                                  flushTinySample(inputs[1][frame]) * drive});
            const float outputGain = trim / LookaheadLimiter::fittedCeiling;
            outputs[0][frame] = limited[0] * outputGain;
            outputs[1][frame] = limited[1] * outputGain;
        }
    }

private:
    static float smoothingAt(double rate)
    {
        constexpr double timeSeconds = 0.005;
        return static_cast<float>(-std::expm1(-1.0 / (rate * timeSeconds)));
    }

    float decibels[2] = {controls[0].initial, controls[1].initial};
    float drive = linearGain(decibels[0]);
    float trim = linearGain(decibels[1]);
    float smoothing = 0.0f;
    LookaheadLimiter limiter;
};

Plugin* createPlugin()
{
    return new BaroqueDrive;
}

END_NAMESPACE_DISTRHO
