set(BAROQUE_VOCAL_COMPRESSOR_FORMATS "vst3;clap;lv2" CACHE STRING "DPF plugin formats to build")
dpf_add_plugin(BaroqueVocalCompressor
    TARGETS ${BAROQUE_VOCAL_COMPRESSOR_FORMATS}
    FILES_DSP src/BaroqueVocalCompressor.cpp
)
target_include_directories(BaroqueVocalCompressor PUBLIC src)
target_compile_definitions(BaroqueVocalCompressor PUBLIC
    BAROQUE_VOCAL_COMPRESSOR_VERSION_MAJOR=${PROJECT_VERSION_MAJOR}
    BAROQUE_VOCAL_COMPRESSOR_VERSION_MINOR=${PROJECT_VERSION_MINOR}
    BAROQUE_VOCAL_COMPRESSOR_VERSION_PATCH=${PROJECT_VERSION_PATCH}
)

if(BUILD_TESTING)
    add_executable(BaroqueVocalCompressorTest tests/VocalCompressorTest.cpp)
    target_include_directories(BaroqueVocalCompressorTest PRIVATE src)
    add_test(NAME BaroqueVocalCompressor.dynamics COMMAND BaroqueVocalCompressorTest)
endif()
