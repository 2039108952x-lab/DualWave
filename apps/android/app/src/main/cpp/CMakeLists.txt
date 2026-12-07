cmake_minimum_required(VERSION 3.22.1)
project("dualwave_android_native" LANGUAGES CXX)

find_package(oboe REQUIRED CONFIG)

# Import prebuilt Rust shared library `libdualwave_ffi.so` compiled per ABI
add_library(dualwave_ffi SHARED IMPORTED)
set_target_properties(dualwave_ffi PROPERTIES
    IMPORTED_LOCATION "${CMAKE_CURRENT_SOURCE_DIR}/../jniLibs/${ANDROID_ABI}/libdualwave_ffi.so"
    IMPORTED_SONAME "libdualwave_ffi.so"
)

add_library(dualwave_jni SHARED
    dualwave_jni.cpp
)

target_compile_features(dualwave_jni PRIVATE cxx_std_17)
target_link_options(dualwave_jni PRIVATE "-Wl,-z,max-page-size=16384")

target_link_libraries(dualwave_jni
    dualwave_ffi
    oboe::oboe
    log
    android
)
