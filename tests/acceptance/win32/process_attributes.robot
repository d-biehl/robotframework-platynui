*** Settings ***
Documentation       A 32-bit process on 64-bit Windows reports its own architecture (spec
...                 *application-process-attributes*).
...
...                 The suite launches the Win32 test window, built for 32-bit x86, and reads the
...                 architecture of its application node. The answer must describe the process, not the
...                 64-bit machine the runtime runs on or the 64-bit build of the runtime.

Resource            resources/win32_window.resource

Suite Setup         Launch Win32 Test Window    PlatynUI Win32 Process Attributes
Suite Teardown      Terminate Win32 Test Window


*** Test Cases ***
A 32-Bit Process Reports Its Own Architecture
    BM.Get Attribute Value    .    app:Architecture    ==    x86
