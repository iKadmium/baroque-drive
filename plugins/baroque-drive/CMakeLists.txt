set(BAROQUE_DRIVE_FORMATS "vst3;clap;lv2" CACHE STRING "DPF plugin formats to build")
dpf_add_plugin(BaroqueDrive
    TARGETS ${BAROQUE_DRIVE_FORMATS}
    FILES_DSP src/BaroqueDrive.cpp
)
target_include_directories(BaroqueDrive PUBLIC src)
target_compile_definitions(BaroqueDrive PUBLIC
    BAROQUE_DRIVE_VERSION_MAJOR=${PROJECT_VERSION_MAJOR}
    BAROQUE_DRIVE_VERSION_MINOR=${PROJECT_VERSION_MINOR}
    BAROQUE_DRIVE_VERSION_PATCH=${PROJECT_VERSION_PATCH}
)

if(BUILD_TESTING)
    add_executable(BaroqueDriveLimiterTest tests/LookaheadLimiterTest.cpp)
    target_include_directories(BaroqueDriveLimiterTest PRIVATE src)
    add_test(NAME BaroqueDrive.limiter COMMAND BaroqueDriveLimiterTest)
endif()
