#![cfg(target_os = "windows")]
// COM/Win32 FFI module: nearly every call it makes is `unsafe` by signature.
#![allow(unsafe_code)]

use platynui_core::types::Point as UiPoint;
use platynui_core::types::Rect;
use platynui_core::ui::{Namespace, UiValue};
use std::sync::OnceLock;
use windows::Win32::Foundation::POINT;
use windows::Win32::Foundation::{DECIMAL, VARIANT_BOOL};
use windows::Win32::System::Ole::VarR8FromDec;
use windows::Win32::System::Ole::{SafeArrayGetDim, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound};
use windows::Win32::System::Variant::{VARIANT, VariantClear};
use windows::Win32::System::Variant::{
    VT_ARRAY, VT_BOOL, VT_BSTR, VT_BYREF, VT_DATE, VT_DECIMAL, VT_EMPTY, VT_I2, VT_I4, VT_I8, VT_R4, VT_R8,
    VT_TYPEMASK, VT_UI2, VT_UI4, VT_UI8, VT_UNKNOWN,
};
use windows::Win32::UI::Accessibility::{
    IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationValuePattern,
    UIA_AnnotationAnnotationTypeIdPropertyId, UIA_AnnotationAnnotationTypeNamePropertyId,
    UIA_AnnotationAuthorPropertyId, UIA_AnnotationDateTimePropertyId, UIA_AnnotationTargetPropertyId,
    UIA_AppBarControlTypeId, UIA_ButtonControlTypeId, UIA_CalendarControlTypeId, UIA_CheckBoxControlTypeId,
    UIA_ComboBoxControlTypeId, UIA_CustomControlTypeId, UIA_DataGridControlTypeId, UIA_DataItemControlTypeId,
    UIA_DockDockPositionPropertyId, UIA_DocumentControlTypeId, UIA_DragDropEffectPropertyId,
    UIA_DragDropEffectsPropertyId, UIA_DragGrabbedItemsPropertyId, UIA_DragIsGrabbedPropertyId,
    UIA_DropTargetDropTargetEffectPropertyId, UIA_DropTargetDropTargetEffectsPropertyId, UIA_EditControlTypeId,
    UIA_ExpandCollapseExpandCollapseStatePropertyId, UIA_FullDescriptionPropertyId, UIA_GridColumnCountPropertyId,
    UIA_GridItemColumnPropertyId, UIA_GridItemColumnSpanPropertyId, UIA_GridItemContainingGridPropertyId,
    UIA_GridItemRowPropertyId, UIA_GridItemRowSpanPropertyId, UIA_GridRowCountPropertyId, UIA_GroupControlTypeId,
    UIA_HeaderControlTypeId, UIA_HeaderItemControlTypeId, UIA_HyperlinkControlTypeId, UIA_ImageControlTypeId,
    UIA_IsAnnotationPatternAvailablePropertyId, UIA_IsDockPatternAvailablePropertyId,
    UIA_IsDragPatternAvailablePropertyId, UIA_IsDropTargetPatternAvailablePropertyId,
    UIA_IsExpandCollapsePatternAvailablePropertyId, UIA_IsGridItemPatternAvailablePropertyId,
    UIA_IsGridPatternAvailablePropertyId, UIA_IsKeyboardFocusablePropertyId,
    UIA_IsLegacyIAccessiblePatternAvailablePropertyId, UIA_IsMultipleViewPatternAvailablePropertyId,
    UIA_IsRangeValuePatternAvailablePropertyId, UIA_IsScrollPatternAvailablePropertyId,
    UIA_IsSelectionItemPatternAvailablePropertyId, UIA_IsSelectionPattern2AvailablePropertyId,
    UIA_IsSelectionPatternAvailablePropertyId, UIA_IsSpreadsheetItemPatternAvailablePropertyId,
    UIA_IsStylesPatternAvailablePropertyId, UIA_IsTableItemPatternAvailablePropertyId,
    UIA_IsTablePatternAvailablePropertyId, UIA_IsTextPatternAvailablePropertyId,
    UIA_IsTogglePatternAvailablePropertyId, UIA_IsTransformPattern2AvailablePropertyId,
    UIA_IsTransformPatternAvailablePropertyId, UIA_IsValuePatternAvailablePropertyId,
    UIA_IsWindowPatternAvailablePropertyId, UIA_LegacyIAccessibleChildIdPropertyId,
    UIA_LegacyIAccessibleDefaultActionPropertyId, UIA_LegacyIAccessibleDescriptionPropertyId,
    UIA_LegacyIAccessibleHelpPropertyId, UIA_LegacyIAccessibleKeyboardShortcutPropertyId,
    UIA_LegacyIAccessibleNamePropertyId, UIA_LegacyIAccessibleRolePropertyId, UIA_LegacyIAccessibleSelectionPropertyId,
    UIA_LegacyIAccessibleStatePropertyId, UIA_LegacyIAccessibleValuePropertyId, UIA_ListControlTypeId,
    UIA_ListItemControlTypeId, UIA_MenuBarControlTypeId, UIA_MenuControlTypeId, UIA_MenuItemControlTypeId,
    UIA_MultipleViewCurrentViewPropertyId, UIA_MultipleViewSupportedViewsPropertyId, UIA_PATTERN_ID, UIA_PROPERTY_ID,
    UIA_PaneControlTypeId, UIA_ProgressBarControlTypeId, UIA_RadioButtonControlTypeId,
    UIA_RangeValueIsReadOnlyPropertyId, UIA_RangeValueLargeChangePropertyId, UIA_RangeValueMaximumPropertyId,
    UIA_RangeValueMinimumPropertyId, UIA_RangeValueSmallChangePropertyId, UIA_RangeValueValuePropertyId,
    UIA_ScrollBarControlTypeId, UIA_ScrollHorizontalScrollPercentPropertyId, UIA_ScrollHorizontalViewSizePropertyId,
    UIA_ScrollHorizontallyScrollablePropertyId, UIA_ScrollVerticalScrollPercentPropertyId,
    UIA_ScrollVerticalViewSizePropertyId, UIA_ScrollVerticallyScrollablePropertyId,
    UIA_Selection2CurrentSelectedItemPropertyId, UIA_Selection2FirstSelectedItemPropertyId,
    UIA_Selection2ItemCountPropertyId, UIA_Selection2LastSelectedItemPropertyId,
    UIA_SelectionCanSelectMultiplePropertyId, UIA_SelectionIsSelectionRequiredPropertyId,
    UIA_SelectionItemIsSelectedPropertyId, UIA_SelectionItemSelectionContainerPropertyId,
    UIA_SelectionSelectionPropertyId, UIA_SemanticZoomControlTypeId, UIA_SeparatorControlTypeId,
    UIA_SliderControlTypeId, UIA_SpinnerControlTypeId, UIA_SplitButtonControlTypeId,
    UIA_SpreadsheetItemAnnotationObjectsPropertyId, UIA_SpreadsheetItemAnnotationTypesPropertyId,
    UIA_SpreadsheetItemFormulaPropertyId, UIA_StatusBarControlTypeId, UIA_StylesExtendedPropertiesPropertyId,
    UIA_StylesFillColorPropertyId, UIA_StylesFillPatternColorPropertyId, UIA_StylesFillPatternStylePropertyId,
    UIA_StylesShapePropertyId, UIA_StylesStyleIdPropertyId, UIA_StylesStyleNamePropertyId, UIA_TabControlTypeId,
    UIA_TabItemControlTypeId, UIA_TableColumnHeadersPropertyId, UIA_TableControlTypeId,
    UIA_TableItemColumnHeaderItemsPropertyId, UIA_TableItemRowHeaderItemsPropertyId, UIA_TableRowHeadersPropertyId,
    UIA_TableRowOrColumnMajorPropertyId, UIA_TextControlTypeId, UIA_TextPatternId, UIA_ThumbControlTypeId,
    UIA_TitleBarControlTypeId, UIA_ToggleToggleStatePropertyId, UIA_ToolBarControlTypeId, UIA_ToolTipControlTypeId,
    UIA_Transform2CanZoomPropertyId, UIA_Transform2ZoomLevelPropertyId, UIA_Transform2ZoomMaximumPropertyId,
    UIA_Transform2ZoomMinimumPropertyId, UIA_TransformCanMovePropertyId, UIA_TransformCanResizePropertyId,
    UIA_TransformCanRotatePropertyId, UIA_TreeControlTypeId, UIA_TreeItemControlTypeId, UIA_ValueIsReadOnlyPropertyId,
    UIA_ValuePatternId, UIA_ValueValuePropertyId, UIA_WindowCanMaximizePropertyId, UIA_WindowCanMinimizePropertyId,
    UIA_WindowControlTypeId, UIA_WindowIsModalPropertyId, UIA_WindowIsTopmostPropertyId,
    UIA_WindowWindowInteractionStatePropertyId, UIA_WindowWindowVisualStatePropertyId,
    UiaGetReservedMixedAttributeValue, UiaGetReservedNotSupportedValue,
};
use windows::core::BSTR;
use windows::core::Interface;

// Use VARENUM constants from the windows crate instead of redefining magic numbers

/// The control types whose elements are entries of a collection, exposed in the `item`
/// namespace (spec `menu-item-namespace`).
const ENTRY_CONTROL_TYPES: [i32; 5] = [
    UIA_ListItemControlTypeId.0,
    UIA_TreeItemControlTypeId.0,
    UIA_TabItemControlTypeId.0,
    UIA_DataItemControlTypeId.0,
    UIA_HeaderItemControlTypeId.0,
];

/// The namespace and role of an element of `control_type`, decided by the control type alone,
/// whatever UI Automation reports as `IsControlElement` (spec `menu-item-namespace`).
/// `selectable` tells whether the element supports the `SelectionItem` pattern: a `Tree` that
/// does is a node of a `WinForms` tree on .NET Framework, which reports its nodes with the tree's
/// control type, and becomes a `TreeItem`.
pub fn namespace_and_role(control_type: i32, selectable: bool) -> (Namespace, &'static str) {
    if is_tree(control_type) && selectable {
        return (Namespace::Item, "TreeItem");
    }
    let namespace = if ENTRY_CONTROL_TYPES.contains(&control_type) { Namespace::Item } else { Namespace::Control };
    (namespace, control_type_to_role(control_type))
}

/// Whether `control_type` is `Tree`, the only control type [`namespace_and_role`] needs the
/// `SelectionItem` pattern for.
pub fn is_tree(control_type: i32) -> bool {
    control_type == UIA_TreeControlTypeId.0
}

/// Whether the element supports the `SelectionItem` pattern, from the properties cached while
/// walking the tree (`cached`) or asked for now.
pub fn supports_selection_item(elem: &IUIAutomationElement, cached: bool) -> bool {
    let value = unsafe {
        if cached {
            elem.GetCachedPropertyValue(UIA_IsSelectionItemPatternAvailablePropertyId)
        } else {
            elem.GetCurrentPropertyValue(UIA_IsSelectionItemPatternAvailablePropertyId)
        }
    };
    value.is_ok_and(|var| unsafe {
        var.Anonymous.Anonymous.vt.0 == VT_BOOL.0 && var.Anonymous.Anonymous.Anonymous.boolVal.as_bool()
    })
}

/// Maps UIA `ControlType` IDs to `PlatynUI` role names. The namespace is decided by
/// [`namespace_and_role`].
pub fn control_type_to_role(control_type: i32) -> &'static str {
    match control_type {
        x if x == UIA_ButtonControlTypeId.0 => "Button",
        x if x == UIA_CalendarControlTypeId.0 => "Calendar",
        x if x == UIA_CheckBoxControlTypeId.0 => "CheckBox",
        x if x == UIA_ComboBoxControlTypeId.0 => "ComboBox",
        x if x == UIA_EditControlTypeId.0 => "Edit",
        x if x == UIA_HyperlinkControlTypeId.0 => "Hyperlink",
        x if x == UIA_ImageControlTypeId.0 => "Image",
        x if x == UIA_ListItemControlTypeId.0 => "ListItem",
        x if x == UIA_ListControlTypeId.0 => "List",
        x if x == UIA_MenuControlTypeId.0 => "Menu",
        x if x == UIA_MenuBarControlTypeId.0 => "MenuBar",
        x if x == UIA_MenuItemControlTypeId.0 => "MenuItem",
        x if x == UIA_ProgressBarControlTypeId.0 => "ProgressBar",
        x if x == UIA_RadioButtonControlTypeId.0 => "RadioButton",
        x if x == UIA_ScrollBarControlTypeId.0 => "ScrollBar",
        x if x == UIA_SliderControlTypeId.0 => "Slider",
        x if x == UIA_SpinnerControlTypeId.0 => "Spinner",
        x if x == UIA_StatusBarControlTypeId.0 => "StatusBar",
        x if x == UIA_TabControlTypeId.0 => "Tab",
        x if x == UIA_TabItemControlTypeId.0 => "TabItem",
        x if x == UIA_TextControlTypeId.0 => "Text",
        x if x == UIA_ToolBarControlTypeId.0 => "ToolBar",
        x if x == UIA_ToolTipControlTypeId.0 => "ToolTip",
        x if x == UIA_TreeControlTypeId.0 => "Tree",
        x if x == UIA_TreeItemControlTypeId.0 => "TreeItem",
        x if x == UIA_CustomControlTypeId.0 => "Custom",
        x if x == UIA_GroupControlTypeId.0 => "Group",
        x if x == UIA_ThumbControlTypeId.0 => "Thumb",
        x if x == UIA_DataGridControlTypeId.0 => "DataGrid",
        x if x == UIA_DataItemControlTypeId.0 => "DataItem",
        x if x == UIA_DocumentControlTypeId.0 => "Document",
        x if x == UIA_SplitButtonControlTypeId.0 => "SplitButton",
        x if x == UIA_WindowControlTypeId.0 => "Window",
        x if x == UIA_PaneControlTypeId.0 => "Pane",
        x if x == UIA_HeaderControlTypeId.0 => "Header",
        x if x == UIA_HeaderItemControlTypeId.0 => "HeaderItem",
        x if x == UIA_TableControlTypeId.0 => "Table",
        x if x == UIA_TitleBarControlTypeId.0 => "TitleBar",
        x if x == UIA_SeparatorControlTypeId.0 => "Separator",
        x if x == UIA_SemanticZoomControlTypeId.0 => "SemanticZoom",
        x if x == UIA_AppBarControlTypeId.0 => "AppBar",
        _ => "Element",
    }
}

pub fn get_name(elem: &IUIAutomationElement) -> Result<String, crate::error::UiaError> {
    unsafe { crate::error::uia_api("IUIAutomationElement::CurrentName", elem.CurrentName()).map(|b| b.to_string()) }
}

/// Reads the strict accessible description from `UIA_FullDescriptionPropertyId`.
///
/// Returns `None` when the property is empty, unset, or unsupported (it is a
/// Win10 1703+ property; older targets simply yield nothing). Deliberately does
/// NOT fall back to `HelpText` or `LegacyIAccessible.Description` — those remain
/// reachable only under the `native:` namespace. The value is returned
/// unmodified so `control:Description` matches the platform string exactly.
pub fn get_description(elem: &IUIAutomationElement) -> Option<String> {
    match read_uia_property(elem, UIA_FullDescriptionPropertyId) {
        Some(UiValue::String(s)) if !s.is_empty() => Some(s),
        _ => None,
    }
}

pub fn get_control_type(elem: &IUIAutomationElement) -> Result<i32, crate::error::UiaError> {
    unsafe { crate::error::uia_api("IUIAutomationElement::CurrentControlType", elem.CurrentControlType()).map(|v| v.0) }
}

pub fn get_bounding_rect(elem: &IUIAutomationElement) -> Result<Rect, crate::error::UiaError> {
    unsafe {
        let r =
            crate::error::uia_api("IUIAutomationElement::CurrentBoundingRectangle", elem.CurrentBoundingRectangle())?;

        let left = f64::from(r.left);
        let top = f64::from(r.top);
        let width = f64::from((r.right - r.left).max(0));
        let height = f64::from((r.bottom - r.top).max(0));
        Ok(Rect::new(left, top, width, height))
    }
}
pub fn get_clickable_point(elem: &IUIAutomationElement) -> Result<UiPoint, crate::error::UiaError> {
    unsafe {
        // UIA returns a POINT in desktop coordinates and a BOOL as return value indicating success
        let mut pt = POINT { x: 0, y: 0 };

        let got_clickable =
            crate::error::uia_api("IUIAutomationElement::GetClickablePoint", elem.GetClickablePoint(&raw mut pt))?;

        // Check if a clickable point was actually found
        if got_clickable.as_bool() {
            Ok(UiPoint::new(f64::from(pt.x), f64::from(pt.y)))
        } else {
            Err(crate::error::UiaError::NoClickablePoint)
        }
    }
}

/// Internal helper: returns the hex-dotted `RuntimeId` body without any scheme/prefix.
fn runtime_id_hex_body(elem: &IUIAutomationElement) -> Result<String, crate::error::UiaError> {
    use windows::Win32::System::Ole::SafeArrayDestroy;
    unsafe {
        let psa = crate::error::uia_api("IUIAutomationElement::GetRuntimeId", elem.GetRuntimeId())?;
        if psa.is_null() {
            return Err(crate::error::UiaError::Null("GetRuntimeId"));
        }
        let body = runtime_id_array_body(psa);
        // The caller owns the array `GetRuntimeId` returns; without this, every
        // node that computes its runtime id leaks it.
        let _ = SafeArrayDestroy(psa);
        body
    }
}

/// Formats the elements of a runtime-id array as hex, dotted.
///
/// # Safety
///
/// `psa` must be a valid one-dimensional `SAFEARRAY` of `i32`.
unsafe fn runtime_id_array_body(
    psa: *mut windows::Win32::System::Com::SAFEARRAY,
) -> Result<String, crate::error::UiaError> {
    use windows::Win32::System::Ole::{
        SafeArrayAccessData, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData,
    };
    unsafe {
        let lb = crate::error::uia_api("SafeArrayGetLBound", SafeArrayGetLBound(psa, 1))?;
        let ub = crate::error::uia_api("SafeArrayGetUBound", SafeArrayGetUBound(psa, 1))?;
        // SAFEARRAY bounds satisfy ub >= lb - 1 (an empty array has ub == lb - 1), so
        // the element count is never negative.
        #[allow(clippy::cast_sign_loss)]
        let count = (ub - lb + 1) as usize;
        let mut data: *mut i32 = std::ptr::null_mut();
        crate::error::uia_api("SafeArrayAccessData", SafeArrayAccessData(psa, (&raw mut data).cast()))?;
        let slice = std::slice::from_raw_parts(data, count);
        // Keep formatting identical to legacy behavior to avoid breaking changes.
        let body = slice.iter().map(|v| format!("{v:x}")).collect::<Vec<_>>().join(".");
        crate::error::uia_api("SafeArrayUnaccessData", SafeArrayUnaccessData(psa))?;
        Ok(body)
    }
}

// Note: legacy unscoped formatter removed; use `format_scoped_runtime_id` instead.

/// Scope for composing unique, view-aware `RuntimeId` URIs within our combined trees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiaIdScope {
    /// Desktop `TopLevel` view
    Desktop,
    /// Application-grouped view; disambiguate by process id
    App { pid: i32 },
}

/// How an element that UI Automation reports no runtime id for is told apart from its siblings
/// (spec `uia-runtime-id`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SiblingKey {
    /// Its MSAA child id, on which UI Automation's own identity of such an element rests.
    ChildId(i32),
    /// Its 0-based position among its parent's raw-view children.
    Position(usize),
}

impl SiblingKey {
    /// The MSAA child id when it names a child (greater than 0), otherwise the position, which is
    /// only asked for then.
    pub(crate) fn choose(child_id: Option<i32>, position: impl FnOnce() -> Option<usize>) -> Option<Self> {
        match child_id {
            Some(id) if id > 0 => Some(Self::ChildId(id)),
            _ => position().map(Self::Position),
        }
    }
}

/// The runtime id of an element that UI Automation reports none for: its parent's runtime id
/// followed by `/child:<n>` or `/index:<n>`. A reported body consists of hex digits and dots, so a
/// derived id never equals a reported one.
pub(crate) fn derived_runtime_id(parent_id: &str, key: SiblingKey) -> String {
    match key {
        SiblingKey::ChildId(id) => format!("{parent_id}/child:{id}"),
        SiblingKey::Position(position) => format!("{parent_id}/index:{position}"),
    }
}

/// How many ancestors the provider walks up at most, so that a parent chain that a broken provider
/// closes into a circle cannot hold it.
pub(crate) const MAX_ANCESTORS: usize = 256;

/// The id of an element's parent could not be formed: no ancestor with a reported runtime id was
/// reached within [`MAX_ANCESTORS`] elements, or an ancestor on the way has no sibling key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UnresolvedParent;

/// The runtime id of an element's parent, found by walking up from `first_parent` without
/// recursion: the id of the nearest ancestor with a reported id, with the ids of the ancestors
/// below it derived on the way back down (spec `uia-runtime-id`). `Ok(None)` when the element has
/// no parent.
pub(crate) fn resolve_parent_id<E>(
    first_parent: Option<E>,
    parent_of: impl Fn(&E) -> Option<E>,
    reported: impl Fn(&E) -> Option<String>,
    key: impl Fn(&E) -> Option<SiblingKey>,
) -> Result<Option<String>, UnresolvedParent> {
    let Some(mut current) = first_parent else {
        return Ok(None);
    };
    // The ancestors without a reported id, the element's parent first.
    let mut below: Vec<E> = Vec::new();
    for _ in 0..MAX_ANCESTORS {
        if let Some(id) = reported(&current) {
            return below
                .iter()
                .rev()
                .try_fold(id, |id, ancestor| key(ancestor).map(|key| derived_runtime_id(&id, key)))
                .map(Some)
                .ok_or(UnresolvedParent);
        }
        let next = parent_of(&current).ok_or(UnresolvedParent)?;
        below.push(std::mem::replace(&mut current, next));
    }
    Err(UnresolvedParent)
}

/// The body of the runtime id UI Automation reported, or `None` when it reported none: an empty
/// array, or a read that failed.
pub(crate) fn reported_runtime_id_body(read: Result<String, crate::error::UiaError>) -> Option<String> {
    read.ok().filter(|body| !body.is_empty())
}

/// The scoped runtime id of `elem` when UI Automation reports one, `None` when it reports none.
pub(crate) fn reported_scoped_runtime_id(elem: &IUIAutomationElement, scope: UiaIdScope) -> Option<String> {
    let body = reported_runtime_id_body(runtime_id_hex_body(elem))?;
    Some(scoped_runtime_id(&body, scope))
}

/// The MSAA child id of an element that UI Automation reaches through its MSAA proxy; `None` when
/// the property cannot be read.
pub(crate) fn msaa_child_id(elem: &IUIAutomationElement) -> Option<i32> {
    match read_uia_property(elem, UIA_LegacyIAccessibleChildIdPropertyId)? {
        UiValue::Integer(id) => i32::try_from(id).ok(),
        _ => None,
    }
}

/// A reported runtime-id body in its view: `uia://desktop/<body>` or `uia://app/<pid>/<body>`.
fn scoped_runtime_id(body: &str, scope: UiaIdScope) -> String {
    match scope {
        UiaIdScope::Desktop => format!("uia://desktop/{body}"),
        UiaIdScope::App { pid } => format!("uia://app/{pid}/{body}"),
    }
}

pub fn get_is_enabled(elem: &IUIAutomationElement) -> Result<bool, crate::error::UiaError> {
    unsafe {
        crate::error::uia_api("IUIAutomationElement::CurrentIsEnabled", elem.CurrentIsEnabled())
            .map(windows::core::BOOL::as_bool)
    }
}

pub fn get_is_offscreen(elem: &IUIAutomationElement) -> Result<bool, crate::error::UiaError> {
    unsafe {
        crate::error::uia_api("IUIAutomationElement::CurrentIsOffscreen", elem.CurrentIsOffscreen())
            .map(windows::core::BOOL::as_bool)
    }
}

pub fn get_process_id(elem: &IUIAutomationElement) -> Result<i32, crate::error::UiaError> {
    unsafe { crate::error::uia_api("IUIAutomationElement::CurrentProcessId", elem.CurrentProcessId()) }
}

// get_activation_point and is_visible moved into attribute-level caching logic.

/// Reads a single UIA property value from an element, handling COM fallback
/// and UIA sentinel filtering (`NotSupported` / `MixedAttribute`).
fn read_uia_property(elem: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> Option<UiValue> {
    let mut var: VARIANT = match unsafe { elem.GetCurrentPropertyValueEx(id, true) } {
        Ok(v) => v,
        Err(_) => match unsafe { elem.GetCurrentPropertyValue(id) } {
            Ok(v) => v,
            Err(_) => return None,
        },
    };

    let vt = unsafe { var.Anonymous.Anonymous.vt.0 };
    if vt == VT_EMPTY.0 {
        return None;
    }
    if vt == VT_UNKNOWN.0 {
        let mut skip = false;
        unsafe {
            if let Ok(ns) = UiaGetReservedNotSupportedValue() {
                let p = var.Anonymous.Anonymous.Anonymous.punkVal.clone();
                if let Some(u) = p.as_ref()
                    && u.as_raw() == ns.as_raw()
                {
                    skip = true;
                }
            }
            if !skip && let Ok(mx) = UiaGetReservedMixedAttributeValue() {
                let p = var.Anonymous.Anonymous.Anonymous.punkVal.clone();
                if let Some(u) = p.as_ref()
                    && u.as_raw() == mx.as_raw()
                {
                    skip = true;
                }
            }
        }
        if skip {
            unsafe {
                let _ = VariantClear(&raw mut var);
            }
            return None;
        }
    }

    let result = unsafe { variant_to_ui_value(&var) };
    unsafe {
        let _ = VariantClear(&raw mut var);
    }
    result
}

/// Whether this element exposes readable text content for the canonical
/// `control:Text` attribute (`TextContent`) — i.e. it supports the UIA
/// `TextPattern` or `ValuePattern`. Used to gate the attribute so it is
/// absent (not empty) on elements with neither pattern. Never considers the
/// accessible name.
pub fn supports_text_content(elem: &IUIAutomationElement) -> bool {
    is_pattern_available(elem, UIA_IsTextPatternAvailablePropertyId)
        || is_pattern_available(elem, UIA_IsValuePatternAvailablePropertyId)
}

fn is_pattern_available(elem: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> bool {
    matches!(read_uia_property(elem, id), Some(UiValue::Bool(true)))
}

/// What UIA reports for `IsKeyboardFocusable`, keeping "the provider says no"
/// apart from "the provider says nothing".
///
/// This distinction is invisible through `IUIAutomationElement::CurrentIsKeyboardFocusable`,
/// whose documented default value is `FALSE` — an unimplemented property and an
/// explicit denial come back identically. Reading with `ignoreDefaultValue` set
/// yields the `NotSupported` sentinel instead, which [`read_uia_property`] maps to
/// `None`. Measured: static `Text` labels report an explicit `false`, buttons and
/// edits an explicit `true`, while an Electron window (VS Code, accessibility not
/// switched on) and several plain Win32 panes supply nothing at all.
pub fn keyboard_focusable(elem: &IUIAutomationElement) -> Option<bool> {
    match read_uia_property(elem, UIA_IsKeyboardFocusablePropertyId) {
        Some(UiValue::Bool(value)) => Some(value),
        _ => None,
    }
}

/// Whether the text content of this element is read-only, for `control:IsReadOnly`
/// and the `TextEditable` capability marker.
///
/// `ValuePattern.CurrentIsReadOnly` is the authoritative signal; an element that
/// exposes only a `TextPattern` (document viewers, read-only rich text) has no
/// write surface at all and therefore counts as read-only. Callers must gate on
/// [`supports_text_content`] first — for an element with neither pattern the
/// answer is meaningless, and this returns `true` rather than claiming the
/// element is editable.
pub fn is_text_read_only(elem: &IUIAutomationElement) -> bool {
    resolve_read_only(value_pattern_read_only(elem))
}

/// What the element's `ValuePattern` reports for `IsReadOnly`, or `None` when
/// there is no `ValuePattern` to ask — a `TextPattern`-only element such as a
/// document viewer — or when the read fails.
fn value_pattern_read_only(elem: &IUIAutomationElement) -> Option<bool> {
    let pattern = unsafe {
        elem.GetCurrentPattern(UIA_PATTERN_ID(UIA_ValuePatternId.0))
            .ok()
            .and_then(|unk| unk.cast::<IUIAutomationValuePattern>().ok())
    }?;
    unsafe { pattern.CurrentIsReadOnly() }.map(windows::core::BOOL::as_bool).ok()
}

/// Resolves the read-only state from what the `ValuePattern` reported.
///
/// No answer means read-only. This is the opposite default from the focusability
/// gate ([`crate::node`]), and deliberately so: there the question is whether to
/// *withdraw* a capability the element may well have, here it is whether to
/// *claim* one. An element with no write surface to ask about has none, and a
/// pattern that fails to report its state has not confirmed one — the provider
/// must not advertise editability it could not establish.
fn resolve_read_only(reported: Option<bool>) -> bool {
    reported.unwrap_or(true)
}

/// Whether this element's text content can be edited — the predicate behind the
/// `TextEditable` capability marker. Editing itself stays keyboard-driven; the
/// marker only tells clients that typing into this element is meaningful.
pub fn supports_text_editing(elem: &IUIAutomationElement) -> bool {
    // Short-circuits deliberately: `is_text_read_only` costs two cross-process
    // reads, and for an element with no text surface at all the answer cannot
    // change the outcome.
    supports_text_content(elem) && !is_text_read_only(elem)
}

/// Reads the element's textual content for the canonical `control:Text`
/// attribute: the UIA `TextPattern` document text first (the actually
/// displayed text via `DocumentRange().GetText(-1)`), falling back to the
/// `ValuePattern` value (which may be a formatted/adapted string) when there
/// is no `TextPattern`. Never falls back to the accessible name. Returns
/// `Some("")` for an empty text field and `None` only when the element
/// supports neither pattern (or both reads fail).
pub fn get_text_content(elem: &IUIAutomationElement) -> Option<String> {
    unsafe {
        if let Ok(unk) = elem.GetCurrentPattern(UIA_PATTERN_ID(UIA_TextPatternId.0))
            && let Ok(text_pattern) = unk.cast::<IUIAutomationTextPattern>()
            && let Ok(range) = text_pattern.DocumentRange()
            && let Ok(text) = range.GetText(-1)
        {
            return Some(text.to_string());
        }
        if let Ok(unk) = elem.GetCurrentPattern(UIA_PATTERN_ID(UIA_ValuePatternId.0))
            && let Ok(value_pattern) = unk.cast::<IUIAutomationValuePattern>()
            && let Ok(value) = value_pattern.CurrentValue()
        {
            return Some(value.to_string());
        }
        None
    }
}

/// Categorized UIA property catalog: separates base element properties from
/// pattern-specific properties so we only query pattern properties when the
/// pattern is actually supported by the element.
struct CategorizedCatalog {
    /// Base element properties — always queried for every element.
    base: Vec<(UIA_PROPERTY_ID, String)>,
    /// Pattern-specific groups: (`pattern_availability_property_id`, properties).
    /// The availability ID is queried first; its properties are only read when
    /// the pattern is available.
    pattern_groups: Vec<(UIA_PROPERTY_ID, Vec<(UIA_PROPERTY_ID, String)>)>,
}

/// Pattern groups: (availability-check property, the pattern's property IDs).
/// Property IDs that don't appear in any group are classified as base.
const PATTERN_GROUPS: &[(UIA_PROPERTY_ID, &[UIA_PROPERTY_ID])] = &[
    // --- Classic patterns (Windows 7+) ---
    (UIA_IsDockPatternAvailablePropertyId, &[UIA_DockDockPositionPropertyId]),
    (UIA_IsExpandCollapsePatternAvailablePropertyId, &[UIA_ExpandCollapseExpandCollapseStatePropertyId]),
    (
        UIA_IsGridItemPatternAvailablePropertyId,
        &[
            UIA_GridItemRowPropertyId,
            UIA_GridItemColumnPropertyId,
            UIA_GridItemRowSpanPropertyId,
            UIA_GridItemColumnSpanPropertyId,
            UIA_GridItemContainingGridPropertyId,
        ],
    ),
    (UIA_IsGridPatternAvailablePropertyId, &[UIA_GridRowCountPropertyId, UIA_GridColumnCountPropertyId]),
    // Invoke pattern has no properties.
    (
        UIA_IsMultipleViewPatternAvailablePropertyId,
        &[UIA_MultipleViewCurrentViewPropertyId, UIA_MultipleViewSupportedViewsPropertyId],
    ),
    (
        UIA_IsRangeValuePatternAvailablePropertyId,
        &[
            UIA_RangeValueValuePropertyId,
            UIA_RangeValueIsReadOnlyPropertyId,
            UIA_RangeValueMinimumPropertyId,
            UIA_RangeValueMaximumPropertyId,
            UIA_RangeValueLargeChangePropertyId,
            UIA_RangeValueSmallChangePropertyId,
        ],
    ),
    (
        UIA_IsScrollPatternAvailablePropertyId,
        &[
            UIA_ScrollHorizontalScrollPercentPropertyId,
            UIA_ScrollHorizontalViewSizePropertyId,
            UIA_ScrollVerticalScrollPercentPropertyId,
            UIA_ScrollVerticalViewSizePropertyId,
            UIA_ScrollHorizontallyScrollablePropertyId,
            UIA_ScrollVerticallyScrollablePropertyId,
        ],
    ),
    // ScrollItem pattern has no properties.
    (
        UIA_IsSelectionItemPatternAvailablePropertyId,
        &[UIA_SelectionItemIsSelectedPropertyId, UIA_SelectionItemSelectionContainerPropertyId],
    ),
    (
        UIA_IsSelectionPatternAvailablePropertyId,
        &[
            UIA_SelectionSelectionPropertyId,
            UIA_SelectionCanSelectMultiplePropertyId,
            UIA_SelectionIsSelectionRequiredPropertyId,
        ],
    ),
    (
        UIA_IsTablePatternAvailablePropertyId,
        &[UIA_TableRowHeadersPropertyId, UIA_TableColumnHeadersPropertyId, UIA_TableRowOrColumnMajorPropertyId],
    ),
    (
        UIA_IsTableItemPatternAvailablePropertyId,
        &[UIA_TableItemRowHeaderItemsPropertyId, UIA_TableItemColumnHeaderItemsPropertyId],
    ),
    // Text pattern has no simple property IDs (uses TextRange).
    (UIA_IsTogglePatternAvailablePropertyId, &[UIA_ToggleToggleStatePropertyId]),
    (
        UIA_IsTransformPatternAvailablePropertyId,
        &[UIA_TransformCanMovePropertyId, UIA_TransformCanResizePropertyId, UIA_TransformCanRotatePropertyId],
    ),
    (UIA_IsValuePatternAvailablePropertyId, &[UIA_ValueValuePropertyId, UIA_ValueIsReadOnlyPropertyId]),
    (
        UIA_IsWindowPatternAvailablePropertyId,
        &[
            UIA_WindowCanMaximizePropertyId,
            UIA_WindowCanMinimizePropertyId,
            UIA_WindowWindowVisualStatePropertyId,
            UIA_WindowWindowInteractionStatePropertyId,
            UIA_WindowIsModalPropertyId,
            UIA_WindowIsTopmostPropertyId,
        ],
    ),
    (
        UIA_IsLegacyIAccessiblePatternAvailablePropertyId,
        &[
            UIA_LegacyIAccessibleChildIdPropertyId,
            UIA_LegacyIAccessibleNamePropertyId,
            UIA_LegacyIAccessibleValuePropertyId,
            UIA_LegacyIAccessibleDescriptionPropertyId,
            UIA_LegacyIAccessibleRolePropertyId,
            UIA_LegacyIAccessibleStatePropertyId,
            UIA_LegacyIAccessibleHelpPropertyId,
            UIA_LegacyIAccessibleKeyboardShortcutPropertyId,
            UIA_LegacyIAccessibleSelectionPropertyId,
            UIA_LegacyIAccessibleDefaultActionPropertyId,
        ],
    ),
    // --- Windows 8+ patterns ---
    (
        UIA_IsAnnotationPatternAvailablePropertyId,
        &[
            UIA_AnnotationAnnotationTypeIdPropertyId,
            UIA_AnnotationAnnotationTypeNamePropertyId,
            UIA_AnnotationAuthorPropertyId,
            UIA_AnnotationDateTimePropertyId,
            UIA_AnnotationTargetPropertyId,
        ],
    ),
    (
        UIA_IsDragPatternAvailablePropertyId,
        &[
            UIA_DragIsGrabbedPropertyId,
            UIA_DragDropEffectPropertyId,
            UIA_DragDropEffectsPropertyId,
            UIA_DragGrabbedItemsPropertyId,
        ],
    ),
    (
        UIA_IsDropTargetPatternAvailablePropertyId,
        &[UIA_DropTargetDropTargetEffectPropertyId, UIA_DropTargetDropTargetEffectsPropertyId],
    ),
    (
        UIA_IsSpreadsheetItemPatternAvailablePropertyId,
        &[
            UIA_SpreadsheetItemFormulaPropertyId,
            UIA_SpreadsheetItemAnnotationObjectsPropertyId,
            UIA_SpreadsheetItemAnnotationTypesPropertyId,
        ],
    ),
    (
        UIA_IsStylesPatternAvailablePropertyId,
        &[
            UIA_StylesStyleIdPropertyId,
            UIA_StylesStyleNamePropertyId,
            UIA_StylesFillColorPropertyId,
            UIA_StylesFillPatternStylePropertyId,
            UIA_StylesShapePropertyId,
            UIA_StylesFillPatternColorPropertyId,
            UIA_StylesExtendedPropertiesPropertyId,
        ],
    ),
    (
        UIA_IsTransformPattern2AvailablePropertyId,
        &[
            UIA_Transform2CanZoomPropertyId,
            UIA_Transform2ZoomLevelPropertyId,
            UIA_Transform2ZoomMinimumPropertyId,
            UIA_Transform2ZoomMaximumPropertyId,
        ],
    ),
    (
        UIA_IsSelectionPattern2AvailablePropertyId,
        &[
            UIA_Selection2FirstSelectedItemPropertyId,
            UIA_Selection2LastSelectedItemPropertyId,
            UIA_Selection2CurrentSelectedItemPropertyId,
            UIA_Selection2ItemCountPropertyId,
        ],
    ),
];

/// Builds the categorized catalog once and returns a static reference.
///
/// Pattern-specific property IDs are mapped to their owning pattern's
/// availability-check property. Any property ID not covered by a known
/// pattern group is treated as a base property.
fn categorized_catalog() -> &'static CategorizedCatalog {
    static INSTANCE: OnceLock<CategorizedCatalog> = OnceLock::new();
    INSTANCE.get_or_init(|| {
        use std::collections::HashMap;

        let groups = PATTERN_GROUPS;

        // Build reverse map: property ID → group index
        let mut prop_to_group: HashMap<i32, usize> = HashMap::new();
        for (idx, (_, props)) in groups.iter().enumerate() {
            for prop_id in *props {
                prop_to_group.insert(prop_id.0, idx);
            }
        }

        let mut base = Vec::new();
        let mut pattern_props: Vec<Vec<(UIA_PROPERTY_ID, String)>> = vec![Vec::new(); groups.len()];

        if let Ok(uia) = crate::com::uia() {
            for id_num in 30000i32..31050i32 {
                let id = UIA_PROPERTY_ID(id_num);
                if let Ok(name_bstr) = unsafe { uia.GetPropertyProgrammaticName(id) } {
                    let name = name_bstr.to_string();
                    if !name.is_empty() {
                        if let Some(&group_idx) = prop_to_group.get(&id_num) {
                            pattern_props[group_idx].push((id, name));
                        } else {
                            base.push((id, name));
                        }
                    }
                }
            }
        }

        let pattern_groups = groups
            .iter()
            .zip(pattern_props)
            .map(|((avail_id, _), props)| (*avail_id, props))
            .filter(|(_, props)| !props.is_empty())
            .collect();

        CategorizedCatalog { base, pattern_groups }
    })
}

/// Collects native UIA properties, querying only pattern-specific properties
/// when the corresponding pattern is actually supported by the element.
///
/// This avoids the cost of blindly probing all ~1050 property IDs in the UIA
/// range. Instead we query ~50 base element properties unconditionally plus
/// one boolean availability check per pattern group (~20 cheap COM calls),
/// then only read the properties of patterns the element actually supports.
pub fn collect_native_properties(elem: &IUIAutomationElement) -> Vec<(String, UiValue)> {
    let catalog = categorized_catalog();
    let mut out: Vec<(String, UiValue)> = Vec::new();

    // 1. Always query base element properties.
    for (id, name) in &catalog.base {
        if let Some(value) = read_uia_property(elem, *id) {
            out.push((name.clone(), value));
        }
    }

    // 2. For each pattern group, check availability first (single boolean
    //    COM call), then read pattern-specific properties only if supported.
    for (avail_id, props) in &catalog.pattern_groups {
        let available = unsafe { elem.GetCurrentPropertyValue(*avail_id) }
            .ok()
            .and_then(|var| {
                let vt = unsafe { var.Anonymous.Anonymous.vt.0 };
                if vt == VT_BOOL.0 {
                    Some(unsafe { var.Anonymous.Anonymous.Anonymous.boolVal.as_bool() })
                } else {
                    None
                }
            })
            .unwrap_or(false);

        if available {
            for (id, name) in props {
                if let Some(value) = read_uia_property(elem, *id) {
                    out.push((name.clone(), value));
                }
            }
        }
    }

    out
}

/// Looks up a single native UIA property by its programmatic name, avoiding
/// the cost of collecting all properties.
///
/// Uses a lazily-built reverse map (name → property ID) so subsequent lookups
/// are O(1) hash-table probes plus a single COM property read.
pub fn get_native_property_by_name(elem: &IUIAutomationElement, prop_name: &str) -> Option<(String, UiValue)> {
    use std::collections::HashMap;

    static NAME_TO_ID: OnceLock<HashMap<String, UIA_PROPERTY_ID>> = OnceLock::new();
    let map = NAME_TO_ID.get_or_init(|| {
        let mut m = HashMap::new();
        if let Ok(uia) = crate::com::uia() {
            for id_num in 30000i32..31050i32 {
                let id = UIA_PROPERTY_ID(id_num);
                if let Ok(name_bstr) = unsafe { uia.GetPropertyProgrammaticName(id) } {
                    let name = name_bstr.to_string();
                    if !name.is_empty() {
                        m.insert(name, id);
                    }
                }
            }
        }
        m
    });

    let id = map.get(prop_name)?;
    read_uia_property(elem, *id).map(|v| (prop_name.to_string(), v))
}

// One dispatch arm per VARIANT element type, for arrays and scalars alike.
#[allow(clippy::too_many_lines)]
unsafe fn variant_to_ui_value(variant: &VARIANT) -> Option<UiValue> {
    let vt = unsafe { variant.Anonymous.Anonymous.vt.0 };

    // Handle SAFEARRAY values
    if (vt & VT_ARRAY.0) != 0 {
        if (vt & VT_BYREF.0) != 0 {
            return None; // unsupported indirection for now
        }
        let base = vt & VT_TYPEMASK.0;
        // Element-reference arrays (VT_UNKNOWN base) hold pointers to other UI
        // elements (e.g. ControllerFor, DescribedBy, FlowsTo/FlowsFrom,
        // Selection, table header items). Those name elements to navigate to
        // via XPath axes, not values to match in a predicate, and cannot be
        // decoded here anyway, so drop them like the scalar VT_UNKNOWN case.
        if base == VT_UNKNOWN.0 {
            return None;
        }
        let psa = unsafe { variant.Anonymous.Anonymous.Anonymous.parray };
        if psa.is_null() {
            return None;
        }
        // Only support 1D arrays for now
        let dim = unsafe { SafeArrayGetDim(psa) };
        if dim != 1 {
            return None;
        }
        let lb = unsafe { SafeArrayGetLBound(psa, 1) }.ok()?;
        let ub = unsafe { SafeArrayGetUBound(psa, 1) }.ok()?;
        let mut items: Vec<UiValue> = Vec::new();
        for i in lb..=ub {
            match base {
                x if x == VT_BSTR.0 => {
                    let mut b: BSTR = BSTR::new();
                    if unsafe { SafeArrayGetElement(psa, &raw const i, (&raw mut b).cast()) }.is_ok() {
                        items.push(UiValue::from(b.to_string()));
                    }
                }
                x if x == VT_BOOL.0 => {
                    let mut v: VARIANT_BOOL = VARIANT_BOOL(0);
                    if unsafe { SafeArrayGetElement(psa, &raw const i, (&raw mut v).cast()) }.is_ok() {
                        items.push(UiValue::from(v.as_bool()));
                    }
                }
                x if x == VT_I2.0 => {
                    let mut v: i16 = 0;
                    if unsafe { SafeArrayGetElement(psa, &raw const i, (&raw mut v).cast()) }.is_ok() {
                        items.push(UiValue::from(i64::from(v)));
                    }
                }
                x if x == VT_UI2.0 => {
                    let mut v: u16 = 0;
                    if unsafe { SafeArrayGetElement(psa, &raw const i, (&raw mut v).cast()) }.is_ok() {
                        items.push(UiValue::from(i64::from(v)));
                    }
                }
                x if x == VT_I4.0 => {
                    let mut v: i32 = 0;
                    if unsafe { SafeArrayGetElement(psa, &raw const i, (&raw mut v).cast()) }.is_ok() {
                        items.push(UiValue::from(i64::from(v)));
                    }
                }
                x if x == VT_UI4.0 => {
                    let mut v: u32 = 0;
                    if unsafe { SafeArrayGetElement(psa, &raw const i, (&raw mut v).cast()) }.is_ok() {
                        items.push(UiValue::from(i64::from(v)));
                    }
                }
                x if x == VT_I8.0 => {
                    let mut v: i64 = 0;
                    if unsafe { SafeArrayGetElement(psa, &raw const i, (&raw mut v).cast()) }.is_ok() {
                        items.push(UiValue::from(v));
                    }
                }
                x if x == VT_UI8.0 => {
                    let mut v: u64 = 0;
                    if unsafe { SafeArrayGetElement(psa, &raw const i, (&raw mut v).cast()) }.is_ok() {
                        // UiValue has no unsigned integer; values above i64::MAX wrap, as before.
                        items.push(UiValue::from(v.cast_signed()));
                    }
                }
                x if x == VT_R4.0 => {
                    let mut v: f32 = 0.0;
                    if unsafe { SafeArrayGetElement(psa, &raw const i, (&raw mut v).cast()) }.is_ok() {
                        items.push(UiValue::from(f64::from(v)));
                    }
                }
                x if x == VT_R8.0 => {
                    let mut v: f64 = 0.0;
                    if unsafe { SafeArrayGetElement(psa, &raw const i, (&raw mut v).cast()) }.is_ok() {
                        items.push(UiValue::from(v));
                    }
                }
                x if x == VT_DATE.0 => {
                    let mut v: f64 = 0.0;
                    if unsafe { SafeArrayGetElement(psa, &raw const i, (&raw mut v).cast()) }.is_ok() {
                        items.push(UiValue::from(v));
                    }
                }
                x if x == VT_DECIMAL.0 => {
                    let mut d: DECIMAL = unsafe { std::mem::zeroed() };
                    if unsafe { SafeArrayGetElement(psa, &raw const i, (&raw mut d).cast()) }.is_ok() {
                        if let Ok(v) = unsafe { VarR8FromDec(&raw const d) } {
                            items.push(UiValue::from(v));
                        } else {
                            items.push(UiValue::from("DECIMAL(..)".to_string()));
                        }
                    }
                }
                _ => {}
            }
        }
        return Some(UiValue::Array(items));
    }

    match vt {
        x if x == VT_BOOL.0 => {
            let b = unsafe { variant.Anonymous.Anonymous.Anonymous.boolVal.as_bool() };
            Some(UiValue::from(b))
        }
        x if x == VT_I2.0 => {
            let v = unsafe { variant.Anonymous.Anonymous.Anonymous.iVal };
            Some(UiValue::from(i64::from(v)))
        }
        x if x == VT_I4.0 => {
            let v = unsafe { variant.Anonymous.Anonymous.Anonymous.lVal };
            Some(UiValue::from(i64::from(v)))
        }
        x if x == VT_UI2.0 => {
            let v = unsafe { variant.Anonymous.Anonymous.Anonymous.uiVal };
            Some(UiValue::from(i64::from(v)))
        }
        x if x == VT_UI4.0 => {
            let v = unsafe { variant.Anonymous.Anonymous.Anonymous.ulVal };
            Some(UiValue::from(i64::from(v)))
        }
        x if x == VT_I8.0 => {
            let v = unsafe { variant.Anonymous.Anonymous.Anonymous.llVal };
            Some(UiValue::from(v))
        }
        x if x == VT_UI8.0 => {
            let v = unsafe { variant.Anonymous.Anonymous.Anonymous.ullVal };
            // UiValue has no unsigned integer; values above i64::MAX wrap, as before.
            Some(UiValue::from(v.cast_signed()))
        }
        x if x == VT_R4.0 => {
            let v = unsafe { variant.Anonymous.Anonymous.Anonymous.fltVal };
            Some(UiValue::from(f64::from(v)))
        }
        x if x == VT_R8.0 => {
            let v = unsafe { variant.Anonymous.Anonymous.Anonymous.dblVal };
            Some(UiValue::from(v))
        }
        x if x == VT_DATE.0 => {
            let v = unsafe { variant.Anonymous.Anonymous.Anonymous.date };
            Some(UiValue::from(v))
        }
        // The string as reported, the empty one included (spec `attribute-values`).
        x if x == VT_BSTR.0 => {
            let s = unsafe { variant.Anonymous.Anonymous.Anonymous.bstrVal.to_string() };
            Some(UiValue::from(s))
        }
        x if x == VT_DECIMAL.0 => {
            let dec = unsafe { &variant.Anonymous.decVal };
            if let Ok(v) = unsafe { VarR8FromDec(dec) } {
                Some(UiValue::from(v))
            } else {
                Some(UiValue::from("DECIMAL(..)".to_string()))
            }
        }
        _ => None,
    }
}

/// Spec `menu-item-namespace`: UI Automation's entries are items by their control type.
#[cfg(test)]
mod namespace_tests {
    use super::namespace_and_role;
    use platynui_core::ui::Namespace;
    use windows::Win32::UI::Accessibility::{
        UIA_ButtonControlTypeId, UIA_DataItemControlTypeId, UIA_HeaderControlTypeId, UIA_HeaderItemControlTypeId,
        UIA_ListControlTypeId, UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId, UIA_TabControlTypeId,
        UIA_TabItemControlTypeId, UIA_TreeControlTypeId, UIA_TreeItemControlTypeId, UIA_WindowControlTypeId,
    };

    #[test]
    fn entries_of_a_collection_are_items() {
        for (control_type, role) in [
            (UIA_ListItemControlTypeId.0, "ListItem"),
            (UIA_TreeItemControlTypeId.0, "TreeItem"),
            (UIA_TabItemControlTypeId.0, "TabItem"),
            (UIA_DataItemControlTypeId.0, "DataItem"),
            (UIA_HeaderItemControlTypeId.0, "HeaderItem"),
        ] {
            assert_eq!(namespace_and_role(control_type, false), (Namespace::Item, role));
            assert_eq!(namespace_and_role(control_type, true), (Namespace::Item, role));
        }
    }

    #[test]
    fn other_control_types_are_controls() {
        for (control_type, role) in [
            (UIA_MenuItemControlTypeId.0, "MenuItem"),
            (UIA_ListControlTypeId.0, "List"),
            (UIA_TreeControlTypeId.0, "Tree"),
            (UIA_TabControlTypeId.0, "Tab"),
            (UIA_HeaderControlTypeId.0, "Header"),
            (UIA_ButtonControlTypeId.0, "Button"),
            (UIA_WindowControlTypeId.0, "Window"),
        ] {
            assert_eq!(namespace_and_role(control_type, false), (Namespace::Control, role));
        }
    }

    /// A `WinForms` tree on .NET Framework reports its nodes as `Tree`; only the nodes support
    /// `SelectionItem`, the tree itself `Selection`.
    #[test]
    fn a_selectable_tree_is_a_tree_item() {
        assert_eq!(namespace_and_role(UIA_TreeControlTypeId.0, true), (Namespace::Item, "TreeItem"));
    }

    #[test]
    fn being_selectable_makes_no_other_control_an_item() {
        assert_eq!(namespace_and_role(UIA_ListControlTypeId.0, true), (Namespace::Control, "List"));
        assert_eq!(namespace_and_role(UIA_MenuItemControlTypeId.0, true), (Namespace::Control, "MenuItem"));
    }
}

#[cfg(test)]
mod text_editability_tests {
    use super::resolve_read_only;

    #[test]
    fn a_writable_value_pattern_is_not_read_only() {
        assert!(!resolve_read_only(Some(false)));
    }

    #[test]
    fn an_explicitly_read_only_value_pattern_is_read_only() {
        assert!(resolve_read_only(Some(true)));
    }

    /// A `TextPattern`-only element (document viewer) has no write surface to
    /// ask about, and a `ValuePattern` that fails to report has confirmed
    /// nothing — both count as read-only rather than as editable.
    #[test]
    fn no_answer_counts_as_read_only() {
        assert!(resolve_read_only(None));
    }
}

/// Spec `attribute-values`: a string property is the string UIA reported.
#[cfg(test)]
mod variant_string_tests {
    use super::{VARIANT, variant_to_ui_value};
    use platynui_core::ui::UiValue;

    fn converted(value: &str) -> Option<UiValue> {
        let variant = VARIANT::from(value);
        // SAFETY: `variant` is an initialized VT_BSTR that outlives the call.
        unsafe { variant_to_ui_value(&variant) }
    }

    /// *An empty UIA native property is listed*: the empty string is a value.
    #[test]
    fn an_empty_string_is_a_value() {
        assert_eq!(converted(""), Some(UiValue::from("")));
    }

    #[test]
    fn a_padded_string_stays_padded() {
        assert_eq!(converted(" Press F1 "), Some(UiValue::from(" Press F1 ")));
    }
}

/// Spec `uia-runtime-id`: how an id is formed when UI Automation reports none.
#[cfg(test)]
mod derived_runtime_id_tests {
    use super::{SiblingKey, derived_runtime_id, reported_runtime_id_body};
    use crate::error::UiaError;

    /// *`WinForms` tab headers get distinct ids from their child ids*.
    #[test]
    fn an_msaa_child_id_names_the_element() {
        let key = SiblingKey::choose(Some(3), || panic!("the position is not needed")).expect("a key");
        assert_eq!(derived_runtime_id("uia://app/7/2a.e062c", key), "uia://app/7/2a.e062c/child:3");
    }

    /// *An element without a child id is numbered by its position*.
    #[test]
    fn without_a_child_id_the_position_names_the_element() {
        for child_id in [None, Some(0), Some(-1)] {
            let key = SiblingKey::choose(child_id, || Some(2)).expect("a key");
            assert_eq!(derived_runtime_id("uia://app/7/2a.10", key), "uia://app/7/2a.10/index:2", "{child_id:?}");
        }
    }

    #[test]
    fn without_a_child_id_or_a_position_there_is_no_key() {
        assert_eq!(SiblingKey::choose(None, || None), None);
    }

    /// *A parent without a reported id passes its derived id on*.
    #[test]
    fn a_derived_parent_id_nests() {
        let parent = derived_runtime_id("uia://app/7/2a.10", SiblingKey::ChildId(1));
        assert_eq!(derived_runtime_id(&parent, SiblingKey::ChildId(2)), "uia://app/7/2a.10/child:1/child:2");
    }

    /// *A reported runtime id is kept*.
    #[test]
    fn a_reported_body_is_kept_unchanged() {
        assert_eq!(reported_runtime_id_body(Ok("2a.e062c".to_string())), Some("2a.e062c".to_string()));
    }

    /// *A failed runtime id read is treated like an empty one*.
    #[test]
    fn an_empty_array_and_a_failed_read_report_no_id() {
        assert_eq!(reported_runtime_id_body(Ok(String::new())), None);
        assert_eq!(reported_runtime_id_body(Err(UiaError::Null("GetRuntimeId"))), None);
        let failed = UiaError::Api { context: "IUIAutomationElement::GetRuntimeId", message: "E_FAIL".to_string() };
        assert_eq!(reported_runtime_id_body(Err(failed)), None);
    }
}

/// Spec `uia-runtime-id`: the parent's id of an element found without a parent node, by walking
/// up a fake raw view whose elements are indexes into `Fake`.
#[cfg(test)]
mod parent_id_resolution_tests {
    use super::{MAX_ANCESTORS, SiblingKey, UnresolvedParent, resolve_parent_id};

    /// Per element: its parent, the id UI Automation reports for it, and its sibling key.
    struct Fake(Vec<(Option<usize>, Option<&'static str>, Option<SiblingKey>)>);

    impl Fake {
        fn parent_id_of(&self, element: usize) -> Result<Option<String>, UnresolvedParent> {
            resolve_parent_id(
                self.0[element].0,
                |&e| self.0[e].0,
                |&e| self.0[e].1.map(str::to_string),
                |&e| self.0[e].2,
            )
        }
    }

    #[test]
    fn a_parent_with_a_reported_id_gives_it() {
        let fake = Fake(vec![(None, Some("uia://app/7/2a.10"), None), (Some(0), None, Some(SiblingKey::ChildId(1)))]);
        assert_eq!(fake.parent_id_of(1), Ok(Some("uia://app/7/2a.10".to_string())));
    }

    /// *A parent without a reported id passes its derived id on*, two levels up.
    #[test]
    fn ancestors_without_an_id_are_derived_on_the_way_down() {
        let fake = Fake(vec![
            (None, Some("uia://app/7/2a.10"), None),
            (Some(0), None, Some(SiblingKey::ChildId(1))),
            (Some(1), None, Some(SiblingKey::Position(4))),
            (Some(2), None, Some(SiblingKey::ChildId(2))),
        ]);
        assert_eq!(fake.parent_id_of(3), Ok(Some("uia://app/7/2a.10/child:1/index:4".to_string())));
    }

    #[test]
    fn an_element_without_a_parent_has_no_parent_id() {
        let fake = Fake(vec![(None, None, Some(SiblingKey::ChildId(1)))]);
        assert_eq!(fake.parent_id_of(0), Ok(None));
    }

    /// A broken provider closes the parent chain into a circle of elements without ids: the walk
    /// stops after `MAX_ANCESTORS` elements instead of running on.
    #[test]
    fn a_circle_of_parents_without_ids_is_unresolved() {
        let fake = Fake(vec![
            (Some(1), None, Some(SiblingKey::ChildId(1))),
            (Some(0), None, Some(SiblingKey::ChildId(2))),
            (Some(0), None, Some(SiblingKey::ChildId(3))),
        ]);
        assert_eq!(fake.parent_id_of(2), Err(UnresolvedParent));
    }

    #[test]
    fn a_chain_longer_than_the_limit_is_unresolved() {
        let depth = MAX_ANCESTORS + 10;
        let mut elements = vec![(None, Some("uia://app/7/2a.10"), None)];
        elements.extend((0..depth).map(|i| (Some(i), None, Some(SiblingKey::ChildId(1)))));
        let fake = Fake(elements);
        assert_eq!(fake.parent_id_of(depth), Err(UnresolvedParent));
        assert!(fake.parent_id_of(MAX_ANCESTORS).is_ok(), "a chain within the limit resolves");
    }

    #[test]
    fn an_ancestor_without_a_key_or_a_parent_is_unresolved() {
        let without_key =
            Fake(vec![(None, Some("uia://app/7/2a.10"), None), (Some(0), None, None), (Some(1), None, None)]);
        assert_eq!(without_key.parent_id_of(2), Err(UnresolvedParent));
        let without_root = Fake(vec![(None, None, Some(SiblingKey::ChildId(1))), (Some(0), None, None)]);
        assert_eq!(without_root.parent_id_of(1), Err(UnresolvedParent));
    }
}
