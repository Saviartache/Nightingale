cmake_minimum_required(VERSION 3.27)
get_filename_component(ROOT "${CMAKE_CURRENT_SOURCE_DIR}/../.." ABSOLUTE)
execute_process(
    COMMAND cargo metadata --format-version 1 --no-deps --locked
    WORKING_DIRECTORY "${ROOT}"
    OUTPUT_VARIABLE METADATA
    COMMAND_ERROR_IS_FATAL ANY
)
string(JSON VERSION GET "${METADATA}" packages 0 version)
string(JSON TARGET GET "${METADATA}" target_directory)
cmake_path(CONVERT "${TARGET}" TO_CMAKE_PATH_LIST TARGET NORMALIZE)
project(Nightingale VERSION "${VERSION}" LANGUAGES NONE)
if("$ENV{GITHUB_REF_TYPE}" STREQUAL "tag" AND NOT "$ENV{GITHUB_REF_NAME}" STREQUAL "v${VERSION}")
    message(FATAL_ERROR "The release tag must match v${VERSION} from Cargo.toml")
endif()

set(APP_ID io.github.saviartache.nightingale)
set(FONT_LICENSE "${ROOT}/vendor/rust-ui-kit/assets/fonts/LICENSE.md")
set(CPACK_PACKAGE_VENDOR Saviartache)
set(CPACK_PACKAGE_NAME Nightingale)
set(CPACK_PACKAGE_DESCRIPTION_SUMMARY "Native player for local and streaming music")
set(CPACK_PACKAGE_DIRECTORY "${TARGET}/installers")
set(CPACK_PACKAGE_CHECKSUM SHA256)

# Cargo chooses a different OUT_DIR for each build configuration.
string(JSON PACKAGE_ID GET "${METADATA}" packages 0 id)
execute_process(
    COMMAND cargo build --locked --release --bin "${PROJECT_NAME}" --message-format=json-render-diagnostics
    COMMAND jq -er --arg id "${PACKAGE_ID}" [=[select(.package_id == $id and .reason == "build-script-executed") | .out_dir]=]
    WORKING_DIRECTORY "${ROOT}"
    OUTPUT_VARIABLE ICONS
    OUTPUT_STRIP_TRAILING_WHITESPACE
    COMMAND_ERROR_IS_FATAL ANY
)
cmake_path(CONVERT "${ICONS}" TO_CMAKE_PATH_LIST ICONS NORMALIZE)

if(APPLE)
    set(BUNDLE "${CMAKE_BINARY_DIR}/stage/Nightingale.app")
    set(OUTPUT "${CPACK_PACKAGE_DIRECTORY}/Nightingale-${VERSION}-macos-${CMAKE_HOST_SYSTEM_PROCESSOR}.pkg")
    configure_file(Info.plist.in Info.plist @ONLY)
    install(PROGRAMS "${TARGET}/release/${PROJECT_NAME}" DESTINATION Nightingale.app/Contents/MacOS)
    install(FILES "${CMAKE_BINARY_DIR}/Info.plist" DESTINATION Nightingale.app/Contents)
    install(FILES "${FONT_LICENSE}" DESTINATION Nightingale.app/Contents/Resources RENAME FONT-LICENSE.md)
    add_custom_target(package
        COMMAND "${CMAKE_COMMAND}" --install "${CMAKE_BINARY_DIR}" --prefix "${CMAKE_BINARY_DIR}/stage"
        COMMAND iconutil --convert icns "${ICONS}/nightingale.iconset" --output "${BUNDLE}/Contents/Resources/nightingale.icns"
        COMMAND plutil -lint "${BUNDLE}/Contents/Info.plist"
        COMMAND codesign --force --sign - "${BUNDLE}"
        COMMAND codesign --verify --strict "${BUNDLE}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${CPACK_PACKAGE_DIRECTORY}"
        COMMAND productbuild --component "${BUNDLE}" /Applications "${OUTPUT}"
        VERBATIM
    )
    return()
elseif(WIN32)
    find_program(ISCC NAMES ISCC HINTS "$ENV{ProgramFiles}/Inno Setup 7" "C:/Program Files (x86)/Inno Setup 6" REQUIRED)
    set(CPACK_GENERATOR INNOSETUP)
    set(CPACK_INNOSETUP_EXECUTABLE "${ISCC}")
    set(CPACK_INNOSETUP_ARCHITECTURE x64)
    set(CPACK_INNOSETUP_ICON_FILE "${ICONS}/nightingale.ico")
    set(CPACK_INNOSETUP_SETUP_UninstallDisplayIcon "{app}\\\\nightingale.exe")
    set(CPACK_INNOSETUP_SETUP_AppId "${APP_ID}")
    set(CPACK_INNOSETUP_SETUP_PrivilegesRequired lowest)
    set(CPACK_INNOSETUP_IGNORE_LICENSE_PAGE ON)
    set(CPACK_INNOSETUP_IGNORE_README_PAGE ON)
    set(CPACK_PACKAGE_INSTALL_DIRECTORY Nightingale)
    set(CPACK_PACKAGE_EXECUTABLES nightingale Nightingale)
    set(CPACK_PACKAGE_FILE_NAME "Nightingale-${VERSION}-windows-x64")
    install(PROGRAMS "${TARGET}/release/${PROJECT_NAME}.exe" DESTINATION . RENAME nightingale.exe)
    install(FILES "${FONT_LICENSE}" DESTINATION . RENAME FONT-LICENSE.md)
elseif(CMAKE_SYSTEM_NAME STREQUAL "Linux")
    set(CPACK_GENERATOR DEB)
    set(CPACK_DEBIAN_FILE_NAME DEB-DEFAULT)
    set(CPACK_DEBIAN_PACKAGE_MAINTAINER Saviartache)
    set(CPACK_DEBIAN_PACKAGE_SECTION sound)
    set(CPACK_DEBIAN_PACKAGE_SHLIBDEPS ON)
    set(CPACK_DEBIAN_PACKAGE_DEPENDS "libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libx11-6, libvulkan1, libayatana-appindicator3-1 | libappindicator3-1")
    set(CPACK_DEBIAN_PACKAGE_RECOMMENDS "xdg-desktop-portal")
    set(CPACK_PACKAGING_INSTALL_PREFIX "/usr")
    install(PROGRAMS "${TARGET}/release/${PROJECT_NAME}" DESTINATION bin RENAME nightingale)
    install(FILES nightingale.desktop DESTINATION share/applications)
    install(FILES "${ICONS}/nightingale.png" DESTINATION share/icons/hicolor/512x512/apps)
    install(FILES "${ROOT}/assets/icon.svg" DESTINATION share/icons/hicolor/scalable/apps RENAME nightingale.svg)
    install(FILES "${FONT_LICENSE}" DESTINATION share/doc/nightingale RENAME FONT-LICENSE.md)
else()
    message(FATAL_ERROR "Unsupported operating system")
endif()
include(CPack)
