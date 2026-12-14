// SPDX-License-Identifier: GPL-3.0-only
#include "DistrhoPlugin.hpp"
#include "VocalCompressor.hpp"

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
    {"Gate", "gate", -80.0f, 0.0f, -80.0f},
    {"Compression", "compression", -36.0f, 0.0f, 0.0f},
    {"Gain", "gain", -36.0f, 0.0f, 0.0f},
};
}
class BaroqueVocalCompressor final : public Plugin {
public:
    BaroqueVocalCompressor() : Plugin(3, 0, 0)
    {
        sampleRateChanged(getSampleRate());
    }

protected:
    const char* getLabel() const override { return "BaroqueVocalCompressor"; }
    const char* getDescription() const override { return "Vocal compressor"; }
    const char* getMaker() const override { return "Baroque FX contributors"; }
    const char* getHomePage() const override { return DISTRHO_PLUGIN_URI; }
    const char* getLicense() const override { return "GPL-3.0-only"; }
    uint32_t getVersion() const override
    {
        return d_version(BAROQUE_VOCAL_COMPRESSOR_VERSION_MAJOR, BAROQUE_VOCAL_COMPRESSOR_VERSION_MINOR,
                         BAROQUE_VOCAL_COMPRESSOR_VERSION_PATCH);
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
        return settings[index];
    }

    void setParameterValue(uint32_t index, float value) override
    {
        const Control& control = controls[index];
        if (std::isfinite(value))
            settings[index] = std::clamp(value, control.min, control.max);
    }

    void activate() override
    {
        processor.reset(settings);
    }

    void sampleRateChanged(double rate) override
    {
        processor.prepare(rate);
        setLatency(processor.latency);
    }

    void run(const float** inputs, float** outputs, uint32_t frames) override
    {
        processor.setTarget(settings);
        for (uint32_t i = 0; i < frames; ++i) {
            const auto out = processor.process({inputs[0][i], inputs[1][i]});
            outputs[0][i] = out[0];
            outputs[1][i] = out[1];
        }
    }

private:
    VocalCompressor::Settings settings{controls[0].initial, controls[1].initial, controls[2].initial};
    VocalCompressor processor;
};
Plugin* createPlugin()
{
    return new BaroqueVocalCompressor;
}

END_NAMESPACE_DISTRHO
