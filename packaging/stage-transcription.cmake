# Build and stage the local transcription engine used by desktop packages.
# Invoked only at packaging time. Neither the app nor this helper's executable
# downloads models at runtime.
cmake_minimum_required(VERSION 3.20)

if(NOT DEFINED MODEL_DIR OR NOT DEFINED BIN_DIR OR NOT DEFINED WORK_DIR)
    message(FATAL_ERROR "Set MODEL_DIR, BIN_DIR and WORK_DIR to stage offline transcription")
endif()

set(whisper_revision 5eaee0cc9024eb9e9a99469199920c8b7f5cb9ec)
set(model_revision 5359861c739e955e79d9a303bcbc70fb988958b1)
set(model_name ggml-base-q5_1.bin)
file(MAKE_DIRECTORY "${WORK_DIR}" "${MODEL_DIR}" "${BIN_DIR}")

function(fetch name url sha256)
    set(path "${WORK_DIR}/${name}")
    if(EXISTS "${path}")
        file(SHA256 "${path}" found)
        if(found STREQUAL sha256)
            return()
        endif()
    endif()
    file(DOWNLOAD "${url}" "${path}.download" TLS_VERIFY ON EXPECTED_HASH "SHA256=${sha256}")
    file(RENAME "${path}.download" "${path}")
endfunction()

fetch(whisper-source.tar.gz
    "https://codeload.github.com/ggml-org/whisper.cpp/tar.gz/${whisper_revision}"
    2779bca626cadd18674fdd41ffa73e4fbf2dd90df5977d96fd36c97c1c9b68c9)
fetch(${model_name}
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/${model_revision}/${model_name}"
    422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898)
fetch(LICENSE-Whisper-model
    "https://raw.githubusercontent.com/openai/whisper/86098128c0b4f24f0e2aa2994de830614b474227/LICENSE"
    b5d65a59060e68c4ff940e1eddfa6f94b2d68fdf58ed7f4dd57721c997e35e9d)

set(source "${WORK_DIR}/whisper.cpp-${whisper_revision}")
if(NOT EXISTS "${source}/CMakeLists.txt")
    file(ARCHIVE_EXTRACT INPUT "${WORK_DIR}/whisper-source.tar.gz" DESTINATION "${WORK_DIR}")
endif()
set(build "${WORK_DIR}/build-${whisper_revision}")
set(platform_options)
set(program whisper-cli)
if(CMAKE_HOST_WIN32)
    list(APPEND platform_options -A x64 -DCMAKE_POLICY_DEFAULT_CMP0091=NEW -DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded)
    set(program Release/whisper-cli.exe)
elseif(CMAKE_HOST_APPLE)
    if(NOT DEFINED APPLE_ARCH)
        message(FATAL_ERROR "Set APPLE_ARCH to a single macOS architecture")
    endif()
    string(APPEND build "-${APPLE_ARCH}")
    list(APPEND platform_options "-DCMAKE_OSX_ARCHITECTURES=${APPLE_ARCH}")
endif()

execute_process(
    COMMAND "${CMAKE_COMMAND}" -S "${source}" -B "${build}" ${platform_options}
        -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5
        -DBUILD_SHARED_LIBS=OFF -DGGML_NATIVE=OFF -DGGML_METAL=OFF -DGGML_OPENMP=OFF
        -DGGML_AVX=OFF -DGGML_AVX2=OFF -DGGML_F16C=OFF -DGGML_FMA=OFF
        -DGGML_BMI2=OFF -DGGML_SSE42=OFF
        -DWHISPER_BUILD_TESTS=OFF -DWHISPER_BUILD_SERVER=OFF -DWHISPER_CURL=OFF
    COMMAND_ERROR_IS_FATAL ANY)
execute_process(COMMAND "${CMAKE_COMMAND}" --build "${build}" --config Release --target whisper-cli --parallel 4
    COMMAND_ERROR_IS_FATAL ANY)

file(INSTALL "${build}/bin/${program}" DESTINATION "${BIN_DIR}" TYPE PROGRAM)
file(INSTALL "${WORK_DIR}/${model_name}" "${WORK_DIR}/LICENSE-Whisper-model" DESTINATION "${MODEL_DIR}")
file(INSTALL "${source}/LICENSE" DESTINATION "${MODEL_DIR}" RENAME LICENSE-whisper.cpp)

# Confirm that the packaged program and model can recognize real speech together.
# A foreign macOS slice is checked by the package build on its native runner.
if(CMAKE_HOST_APPLE)
    execute_process(COMMAND uname -m OUTPUT_VARIABLE host_arch OUTPUT_STRIP_TRAILING_WHITESPACE
        COMMAND_ERROR_IS_FATAL ANY)
endif()
if(NOT CMAKE_HOST_APPLE OR APPLE_ARCH STREQUAL host_arch)
    get_filename_component(executable "${program}" NAME)
    file(REMOVE "${build}/speech-smoke.json")
    execute_process(
        COMMAND "${BIN_DIR}/${executable}" -m "${MODEL_DIR}/${model_name}"
            -f "${source}/samples/jfk.wav" -l auto -ng -oj -of "${build}/speech-smoke"
        TIMEOUT 90 OUTPUT_QUIET ERROR_VARIABLE recognizer_log RESULT_VARIABLE result)
    if(NOT result STREQUAL "0")
        message(FATAL_ERROR "Bundled transcription smoke test failed: ${result}\n${recognizer_log}")
    endif()
    file(READ "${build}/speech-smoke.json" report)
    string(TOLOWER "${report}" report)
    if(NOT report MATCHES "what your country can do for you")
        message(FATAL_ERROR "Bundled transcription smoke test did not recognize the public recording")
    endif()
    message(STATUS "Bundled transcription recognized the public JFK recording")
endif()
