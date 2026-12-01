*** Settings ***
Documentation       BareMetal pointer/keyboard/focus interaction coverage against
...                 the egui app, verified through observable UI changes on the
...                 accessibility tree. The app instance is shared across the run,
...                 so the click tests assert a delta, not an absolute count.
...
...                 The launcher scopes the whole suite to the app window with
...                 ``Set Root``, so the widget locators are relative
...                 (``.//*[@Id=...]``). Status-bar effects are awaited with
...                 ``Wait Until Query``: the app updates a label a frame or more
...                 after the input, so a single read can come too early.

Resource            resources/testapp.resource

Suite Setup         Launch Default Instance
Suite Teardown      Terminate Default Instance


*** Test Cases ***
Pointer Click Increments The Click Counter
    ${before}=    Get Click Count
    BM.Pointer Click    .//*[@Id="btn-click-me"]
    BM.Wait Until Query    .//*[@Id="status-clicks"]/@Name    ==    Clicks: ${{ $before + 1 }}
    ...    assertion_message=click did not increment the counter

The Containers Of The Menu Button Are Visible
    [Documentation]    AccessKit gives egui's panels and its menu bar no geometry; UI Automation
    ...    reports them with an empty rectangle. They still count as shown, so the button below them is
    ...    in view.
    ${hidden}=    BM.Query    .//*[@Id="menu-file"]/ancestor::*[@IsVisible=false()]    only_first=${True}
    Should Be Equal    ${hidden}    ${None}
    BM.Get Attribute Value    .//*[@Id="menu-file"]    IsInView    ==    ${True}

The Entries Of An Open Menu Are In View
    [Documentation]    AccessKit hangs the open File menu below the ``menu-file`` button without bounds
    ...    of its own, and the entries lie outside that button. They are judged against the window,
    ...    so they are in view and visible in full.
    BM.Pointer Click    .//*[@Id="menu-file"]
    BM.Wait Until Attribute Value    .//*[@Id="menu-file-new"]    IsInView    ==    ${True}
    ${bounds}=    BM.Get Attribute Value    .//*[@Id="menu-file-new"]    Bounds
    BM.Get Attribute Value    .//*[@Id="menu-file-new"]    VisibleBounds    ==    ${bounds}
    [Teardown]    BM.Keyboard Type    ${None}    <Escape>

Selecting A Radio Button Updates The Status Bar
    BM.Pointer Click    .//*[@Id="radio-option-c"]
    BM.Wait Until Query    .//*[@Id="status-radio"]/@Name    ==    Radio: Option C
    ...    assertion_message=radio selection not reflected in status bar

Focus Plus Keyboard Activates The Focused Button
    ${before}=    Get Click Count
    BM.Focus    .//*[@Id="btn-click-me"]
    BM.Keyboard Type    ${None}    <Return>
    BM.Wait Until Query    .//*[@Id="status-clicks"]/@Name    ==    Clicks: ${{ $before + 1 }}
    ...    assertion_message=keyboard activation did not register a click

Highlight Does Not Error
    [Documentation]    Highlight draws its overlay around the window (the current root) without
    ...    raising; Take Screenshot is covered on both backends by auto_activate.robot.
    ${win}=    BM.Query    .    only_first=${True}
    BM.Highlight    ${win}    duration=0.5

A Click Goes Through A Highlight
    [Documentation]    A highlight takes no input: a click on the outline, where it runs across a
    ...    button, reaches the button beneath it, and its counter counts it. A frame's left edge lies
    ...    1 to 4 px left of its rectangle, so a rectangle starting 2 px right of the click point runs
    ...    that edge across it.
    ${before}=    Get Click Count
    ${button}=    BM.Get Attribute Value    .//*[@Id="btn-click-me"]    Bounds
    VAR    ${x}    ${{ $button.width / 2 }}
    VAR    ${y}    ${{ $button.height / 2 }}
    BM.Highlight    rect=${{ ($button.x + $x + 2, $button.y, 40, $button.height) }}    duration=10
    BM.Pointer Click    .//*[@Id="btn-click-me"]    x=${x}    y=${y}
    BM.Wait Until Query    .//*[@Id="status-clicks"]/@Name    ==    Clicks: ${{ $before + 1 }}
    ...    assertion_message=the click did not reach the highlighted button

Typing Reaches The Focused Field While Its Window Is Highlighted
    [Documentation]    A highlight never takes the keyboard focus: the field focused before the window
    ...    is highlighted still receives the text typed afterwards.
    BM.Focus    .//*[@Id="input-notes"]
    BM.Highlight    .    duration=10
    BM.Keyboard Type    ${None}    through-a-highlight
    BM.Wait Until Attribute Value    .//*[@Id="input-notes"]    control:Text    contains    through-a-highlight

A Selector Stops Matching An Element That No Longer Fits It
    [Documentation]    The status label keeps its identity across a click — stable ``@Id``, and the
    ...    element stays alive and valid — but its ``@Name`` carries the count, so a selector keyed on
    ...    the old name must match nothing afterwards. This is what a live app can show and the static
    ...    mock tree cannot: an element that is still perfectly valid, yet no longer the answer to the
    ...    selector that once found it. Reusing it would act on the wrong element.
    ${before}=    Get Click Count
    VAR    ${old_name}    Clicks: ${before}
    ${captured}=    BM.Query    .//*[@Name="${old_name}"]    only_first=${True}
    BM.Get Attribute Value    .//*[@Name="${old_name}"]    Id    ==    status-clicks
    BM.Pointer Click    .//*[@Id="btn-click-me"]
    BM.Wait Until Query    .//*[@Id="status-clicks"]/@Name    ==    Clicks: ${{ $before + 1 }}
    ...    assertion_message=precondition: the click must have renamed the label
    Should Be True    ${{ $captured.is_valid() }}
    ...    msg=precondition: the element must still be alive — otherwise this proves nothing
    Run Keyword And Expect Error    *${old_name}*within timeout of 2.0 seconds*
    ...    BM.Get Attribute Value    .//*[@Name="${old_name}"]    Id    query_overrides={'timeout': 2}

A Selector Follows The Element That Now Fits It
    [Documentation]    The other direction of the same property: after the rename, the selector for
    ...    the *new* name resolves the label again — the selector follows the tree, the tree does not
    ...    follow the selector.
    ${before}=    Get Click Count
    BM.Pointer Click    .//*[@Id="btn-click-me"]
    VAR    ${new_name}    Clicks: ${{ $before + 1 }}
    BM.Get Attribute Value    .//*[@Name="${new_name}"]    Id    ==    status-clicks
