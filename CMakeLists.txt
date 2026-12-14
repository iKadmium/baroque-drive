cmake_minimum_required(VERSION 3.20)
project(BaroqueFX VERSION 0.1.0 LANGUAGES C CXX)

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

include(CTest)
add_subdirectory(plugins/baroque-drive)
add_subdirectory(plugins/baroque-vocal-compressor)
