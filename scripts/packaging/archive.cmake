cmake_minimum_required(VERSION 3.27)
get_filename_component(ROOT "${CMAKE_CURRENT_LIST_DIR}/../.." ABSOLUTE)
set(PROJECT_NAME Nightingale)
execute_process(
    COMMAND cargo metadata --format-version 1 --no-deps --locked
    WORKING_DIRECTORY "${ROOT}"
    OUTPUT_VARIABLE METADATA
    COMMAND_ERROR_IS_FATAL ANY
)
string(JSON VERSION GET "${METADATA}" packages 0 version)
string(JSON PACKAGE_ID GET "${METADATA}" packages 0 id)
string(JSON TARGET GET "${METADATA}" target_directory)
cmake_path(CONVERT "${TARGET}" TO_CMAKE_PATH_LIST TARGET NORMALIZE)
if("$ENV{GITHUB_REF_TYPE}" STREQUAL "tag" AND NOT "$ENV{GITHUB_REF_NAME}" STREQUAL "v${VERSION}")
    message(FATAL_ERROR "The release tag must match v${VERSION} from Cargo.toml")
endif()

execute_process(
    COMMAND rustc --print host-tuple
    WORKING_DIRECTORY "${ROOT}"
    OUTPUT_VARIABLE HOST
    OUTPUT_STRIP_TRAILING_WHITESPACE
    COMMAND_ERROR_IS_FATAL ANY
)
if(HOST STREQUAL "aarch64-apple-darwin")
    set(PLATFORM macos-arm64)
elseif(HOST STREQUAL "x86_64-apple-darwin")
    set(PLATFORM macos-x64)
elseif(HOST MATCHES "^x86_64-pc-windows-")
    set(PLATFORM windows-x64)
elseif(HOST STREQUAL "x86_64-unknown-linux-gnu")
    set(PLATFORM linux-x64)
else()
    message(FATAL_ERROR "Unsupported release target: ${HOST}")
endif()

# Use the binary and icon directory reported by the same Cargo build.
execute_process(
    COMMAND cargo build --locked --release --bin "${PROJECT_NAME}" --message-format=json-render-diagnostics
    COMMAND jq -ne --arg id "${PACKAGE_ID}" [=[
        [inputs | select(.package_id == $id)] |
        {icons: (.[].out_dir // empty), binary: (.[].executable // empty)}
    ]=]
    WORKING_DIRECTORY "${ROOT}"
    OUTPUT_VARIABLE ARTIFACTS
    COMMAND_ERROR_IS_FATAL ANY
)
string(JSON ICONS GET "${ARTIFACTS}" icons)
string(JSON BINARY GET "${ARTIFACTS}" binary)
cmake_path(CONVERT "${ICONS}" TO_CMAKE_PATH_LIST ICONS NORMALIZE)
cmake_path(CONVERT "${BINARY}" TO_CMAKE_PATH_LIST BINARY NORMALIZE)

set(STAGE "${TARGET}/packaging/${PLATFORM}")
set(FONT_LICENSE "${ROOT}/vendor/rust-ui-kit/assets/fonts/LICENSE.md")
set(EXTENSION zip)
set(FORMAT cf)
set(OPTIONS --format=zip)
file(LOCK "${STAGE}.lock" TIMEOUT 60)
file(REMOVE_RECURSE "${STAGE}")
file(MAKE_DIRECTORY "${STAGE}")
if(APPLE)
    set(APP_ID io.github.saviartache.nightingale)
    set(BUNDLE "${STAGE}/Nightingale.app")
    set(RESOURCES "${BUNDLE}/Contents/Resources")
    file(COPY "${BINARY}" DESTINATION "${BUNDLE}/Contents/MacOS")
    configure_file("${CMAKE_CURRENT_LIST_DIR}/Info.plist.in" "${BUNDLE}/Contents/Info.plist" @ONLY)
    configure_file("${FONT_LICENSE}" "${RESOURCES}/FONT-LICENSE.md" COPYONLY)
    execute_process(COMMAND iconutil --convert icns "${ICONS}/nightingale.iconset"
        --output "${RESOURCES}/nightingale.icns" COMMAND_ERROR_IS_FATAL ANY)
    execute_process(COMMAND plutil -lint "${BUNDLE}/Contents/Info.plist" COMMAND_ERROR_IS_FATAL ANY)
    execute_process(COMMAND codesign --force --sign - "${BUNDLE}" COMMAND_ERROR_IS_FATAL ANY)
    execute_process(COMMAND codesign --verify --strict "${BUNDLE}" COMMAND_ERROR_IS_FATAL ANY)
    set(FILES Nightingale.app)
else()
    configure_file("${FONT_LICENSE}" "${STAGE}/FONT-LICENSE.md" COPYONLY)
    if(WIN32)
        file(COPY "${BINARY}" DESTINATION "${STAGE}")
        set(FILES Nightingale.exe FONT-LICENSE.md)
    else()
        configure_file("${BINARY}" "${STAGE}/nightingale" COPYONLY)
        file(COPY "${CMAKE_CURRENT_LIST_DIR}/nightingale.desktop" "${ICONS}/nightingale.png" DESTINATION "${STAGE}")
        set(FILES nightingale nightingale.desktop nightingale.png FONT-LICENSE.md)
        set(EXTENSION tar.gz)
        set(FORMAT czf)
        unset(OPTIONS)
    endif()
endif()

set(BUILD "${VERSION}")
if("$ENV{GITHUB_REF_TYPE}" STREQUAL "branch")
    string(SUBSTRING "$ENV{GITHUB_SHA}" 0 7 BUILD)
endif()
set(ARCHIVE "${ROOT}/dist/nightingale-${BUILD}-${PLATFORM}.${EXTENSION}")
file(MAKE_DIRECTORY "${ROOT}/dist")
execute_process(
    COMMAND "${CMAKE_COMMAND}" -E tar ${FORMAT} "${ARCHIVE}.tmp" ${OPTIONS} ${FILES}
    WORKING_DIRECTORY "${STAGE}"
    COMMAND_ERROR_IS_FATAL ANY
)
file(RENAME "${ARCHIVE}.tmp" "${ARCHIVE}")
message(STATUS "Created ${ARCHIVE}")
