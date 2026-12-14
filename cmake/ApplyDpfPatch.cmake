# Keep DPF's VST3 latency reporting without listing a third control.
set(patch "${CMAKE_CURRENT_LIST_DIR}/dpf-vst3-latency.patch")

execute_process(
    COMMAND "${GIT_EXECUTABLE}" apply --reverse --check "${patch}"
    RESULT_VARIABLE already_applied
    ERROR_QUIET
)
if(NOT already_applied EQUAL 0)
    execute_process(
        COMMAND "${GIT_EXECUTABLE}" apply "${patch}"
        COMMAND_ERROR_IS_FATAL ANY
    )
endif()
