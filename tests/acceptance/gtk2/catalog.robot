*** Settings ***
Documentation       Blueprint catalog acceptance for the GTK 2 fixture (the canonical test set of
...                 dev-docs/testing-strategy.md §5.1). The Suite Setup launches the fixture and
...                 pins it as the query root, so every locator below is relative and addresses
...                 catalog controls by their canonical @Name only, through the named container they
...                 belong to.
...
...                 The modeless dialog is open from the start. Activations report through the
...                 always-visible ``last-action-<ident>`` label. Every test that opens a menu ends with
...                 ``Close The Open Menus``: when the test failed, it first embeds a screenshot of the
...                 screen in the log, showing whether the menu was open and where; then it presses
...                 Escape twice (a submenu and its menu take one each), so a menu a failed test left
...                 open cannot swallow the next test's first click.
...
...                 Test order matters for the click-counter test (the counter is cumulative per
...                 instance), so it runs before anything else clicks button-basic.

Resource            resources/gtk2app.resource

Suite Setup         Launch GTK2 Test App
Suite Teardown      Terminate GTK2 Instance


*** Variables ***
# Core-tier and extended-tier controls that must be enumerable on an idle (untouched) fixture
# instance. Deliberately absent: menu/context-menu/combo ITEMS (checked by their own tests),
# collapsed tree children (appear after expansion), dialog-modal (own instance via --open-modal,
# see modal.robot), and the main window (matched by its launch title).
@{CATALOG_IDLE}     button-basic    status-label-clicks-0    last-action-none
...                 checkbox-basic
...                 groupbox-basic    radio-first    radio-second    textfield-basic
...                 textarea-basic    label-basic    text-basic    image-basic
...                 combobox-basic    list-basic    list-item-1    list-item-2
...                 list-item-3    list-item-4    list-item-5    tree-basic
...                 tree-node-a    tree-node-b    main-menubar    menu-file
...                 menu-edit    menu-help
...                 slider-basic    progress-basic    tabs-basic    tab-one    tab-two
...                 dialog-modeless    dialog-modeless-label    dialog-modeless-button


*** Test Cases ***
Core Catalog Controls Are Enumerable
    [Documentation]    Every idle-state catalog control resolves under its canonical @Name.
    FOR    ${name}    IN    @{CATALOG_IDLE}
        BM.Wait Until Exists    .//*[@Name="${name}"]
    END

Clicking The Catalog Button Updates The Click Counter
    BM.Wait Until Exists    .//*[@Name="status-label-clicks-0"]
    BM.Pointer Click    .//*[@Name="button-basic"]
    BM.Wait Until Exists    .//*[@Name="status-label-clicks-1"]
    BM.Pointer Click    .//*[@Name="button-basic"]
    BM.Wait Until Exists    .//*[@Name="status-label-clicks-2"]

Activating A Menu Bar Item Updates The Last Action
    BM.Pointer Click    .//*[@Name="menu-file"]
    BM.Pointer Click    .//*[@Name="menu-file"]//*[@Name="menu-file-new"]
    BM.Wait Until Exists    .//*[@Name="last-action-menu-file-new"]
    [Teardown]    Close The Open Menus

Activating A Menu Bar Submenu Item Updates The Last Action
    BM.Pointer Click    .//*[@Name="menu-edit"]
    BM.Pointer Click    .//*[@Name="menu-edit"]//*[@Name="menu-edit-more"]
    BM.Pointer Click    .//*[@Name="menu-edit"]//*[@Name="menu-edit-more"]//*[@Name="menu-edit-sub-one"]
    BM.Wait Until Exists    .//*[@Name="last-action-menu-edit-sub-one"]
    [Teardown]    Close The Open Menus

Activating A Context Menu Item Updates The Last Action
    BM.Pointer Click    .//*[@Name="label-basic"]    button=right
    BM.Pointer Click    .//*[@Name="context-menu"]//*[@Name="ctx-copy"]
    BM.Wait Until Exists    .//*[@Name="last-action-ctx-copy"]
    [Teardown]    Close The Open Menus

Activating A Context Submenu Item Updates The Last Action
    BM.Pointer Click    .//*[@Name="label-basic"]    button=right
    BM.Pointer Click    .//*[@Name="context-menu"]//*[@Name="ctx-more"]
    BM.Pointer Click    .//*[@Name="context-menu"]//*[@Name="ctx-more"]//*[@Name="ctx-sub-alpha"]
    BM.Wait Until Exists    .//*[@Name="last-action-ctx-sub-alpha"]
    [Teardown]    Close The Open Menus

Opening The Combo Box Reveals Its Items
    [Documentation]    GAIL keeps the combo items on the tree while the list is closed, out of
    ...    view; opening the list brings them into view, and selecting one closes it again
    ...    (apps/test-app-gtk2/README.md).
    BM.Get Attribute Value    .//*[@Name="combobox-basic"]//*[@Name="combo-item-2"]    IsInView    ==    ${False}
    BM.Pointer Click    .//*[@Name="combobox-basic"]
    BM.Wait Until Attribute Value    .//*[@Name="combobox-basic"]//*[@Name="combo-item-2"]    IsInView    ==    ${True}
    BM.Pointer Click    .//*[@Name="combobox-basic"]//*[@Name="combo-item-2"]
    BM.Wait Until Attribute Value    .//*[@Name="combobox-basic"]//*[@Name="combo-item-2"]    IsInView    ==    ${False}

Expanding Tree Nodes Reveals Descendants
    [Documentation]    Double-click expands a collapsed row (the cross-toolkit expansion gesture),
    ...    revealing child and grandchild — proving all three catalog tree levels. GAIL keeps
    ...    every row on the tree, a collapsed one out of view, so expansion shows in IsInView
    ...    (apps/test-app-gtk2/README.md).
    BM.Get Attribute Value    .//*[@Name="tree-basic"]//*[@Name="tree-node-a-1"]    IsInView    ==    ${False}
    BM.Pointer Multi Click    .//*[@Name="tree-basic"]//*[@Name="tree-node-a"]
    BM.Wait Until Attribute Value    .//*[@Name="tree-basic"]//*[@Name="tree-node-a-1"]    IsInView    ==    ${True}
    BM.Get Attribute Value    .//*[@Name="tree-basic"]//*[@Name="tree-node-a-1-i"]    IsInView    ==    ${False}
    BM.Pointer Multi Click    .//*[@Name="tree-basic"]//*[@Name="tree-node-a-1"]
    BM.Wait Until Attribute Value    .//*[@Name="tree-basic"]//*[@Name="tree-node-a-1-i"]    IsInView    ==    ${True}

Clicking The Modeless Dialog Button Lands Inside The Dialog
    [Documentation]    ``last-action-dialog-modeless-button`` only appears if the pointer action
    ...    really landed inside the dialog — the bounds-correctness observable of the blueprint.
    BM.Wait Until Gone    .//*[@Name="last-action-dialog-modeless-button"]
    BM.Pointer Click    .//*[@Name="dialog-modeless"]//*[@Name="dialog-modeless-button"]
    BM.Wait Until Exists    .//*[@Name="last-action-dialog-modeless-button"]

The Main Window Is Found By Its Launch Title
    ${windows}=    BM.Query    .//(Frame|Window)[@Name="PlatynUI GTK2 TestApp"]
    Length Should Be    ${windows}    1

The Radio Buttons Are Inside The Group
    BM.Wait Until Exists    .//*[@Name="groupbox-basic"]//*[@Name="radio-first"]
    BM.Wait Until Exists    .//*[@Name="groupbox-basic"]//*[@Name="radio-second"]

The Content Of The Current Notebook Page Is In View
    [Documentation]    The content of the current notebook page is in view; that of the other page
    ...    is not shown.
    BM.Get Attribute Value    .//*[@Name="tabs-basic"]//*[@Name="tab-one content"]    IsInView    ==    ${True}
    BM.Get Attribute Value    .//*[@Name="tabs-basic"]//*[@Name="tab-two content"]    IsInView    ==    ${False}

An Unknown Argument Fails Fast
    ${result}=    Run Process    ${GTK2_APP_BIN}    --bogus    stderr=STDOUT    timeout=60s
    Should Not Be Equal As Integers    ${result.rc}    0
    Should Contain    ${result.stdout}    --bogus
    Should Contain    ${result.stdout}    usage


*** Keywords ***
Close The Open Menus
    IF    $TEST_STATUS == 'FAIL'
        Run Keyword And Ignore Error    BM.Take Screenshot    filename=EMBED
    END
    Run Keyword And Ignore Error    BM.Keyboard Type    ${None}    <Escape><Escape>
