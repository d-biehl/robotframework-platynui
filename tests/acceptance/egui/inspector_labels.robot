*** Settings ***
Documentation       Node labels of the real Inspector, read from the Inspector's OWN a11y tree (the
...                 Inspector is itself an AccessKit app): a tree row names the node's role the way
...                 a locator writes it, so the row of an application carries the ``app:`` prefix.
...                 The Inspector draws that prefix dimmed, and the row's accessible name must still
...                 hold the full label. Every provider places application nodes in the ``app``
...                 namespace, so the check is the same on every lane.

Resource            resources/testapp.resource
Resource            resources/inspector.resource

Suite Setup         Run Keywords    Launch Default Instance
...                     AND    Launch Inspector    inspector-labels-settings.ron
Suite Teardown      Run Keywords    Terminate Inspector    AND    Terminate Default Instance
Test Tags           real


*** Test Cases ***
An Application Row Carries The App Prefix
    [Documentation]    The test app's row under the Inspector's expanded desktop root is named
    ...    ``app:<Role> "<Name>"`` from the application node's own role and name — the prefix the
    ...    locator ``//app:Application`` needs, kept in the accessible name although it is dimmed.
    ${role}=    BM.Get Attribute Value    ${WINDOW}/..    Role
    ${name}=    BM.Get Attribute Value    ${WINDOW}/..    Name
    BM.Wait Until Exists    ${INSP_WIN}//*[@Name='app:${role} "${name}"']
