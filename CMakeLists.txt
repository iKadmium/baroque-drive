cmake_minimum_required(VERSION 3.20)
project(BaroqueDrive VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

include(FetchContent)
find_package(Git REQUIRED)
FetchContent_Declare(
    dpf
    GIT_REPOSITORY https://github.com/DISTRHO/DPF.git
    GIT_TAG 4238e1c7f0351bbe488d79f0899c540543ac7583
    GIT_CONFIG core.autocrlf=false
    PATCH_COMMAND ${CMAKE_COMMAND}
        "-DGIT_EXECUTABLE=${GIT_EXECUTABLE}"
        -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/ApplyDpfPatch.cmake"
)
FetchContent_MakeAvailable(dpf)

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

include(CTest)
if(BUILD_TESTING)
    add_executable(BaroqueDriveLimiterTest tests/LookaheadLimiterTest.cpp)
    target_include_directories(BaroqueDriveLimiterTest PRIVATE src)
    add_test(NAME limiter COMMAND BaroqueDriveLimiterTest)
endif()
