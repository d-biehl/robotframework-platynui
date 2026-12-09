# jab-interface-attributes

## Purpose

The `jab-interface-attributes` capability exposes the data behind a Java Swing/AWT element's supported JAB accessibility interfaces (table, table cell, value, text, action, hypertext, key bindings, relations) as `native:<Interface>.<Property>` attributes on Windows — gated by the element's supported-interface bitfield, read live per access, with expensive per-cell table data resolved lazily — mirroring the UIA provider's `collect_native_properties` projection so Swing elements answer selectors and the Inspector with the same richness.

## Requirements

### Requirement: Interface-gated native attribute projection
The JAB provider SHALL expose the properties of the accessibility interfaces an element actually supports as `native:*` attributes, gated by the element's `interfaces` bitfield (the same source that already produces the `native:Interfaces` name-list). An element that does not support an interface SHALL NOT carry that interface's attributes, and no bridge call for that interface SHALL be issued.

#### Scenario: Only supported interfaces contribute attributes
- **WHEN** a plain label node (no `Table`/`Value`/`Text` interface) is inspected
- **THEN** it carries none of the `native:Table.*`, `native:Value.*`, or `native:Text.*` attributes, and the existing `native:Interfaces` name-list still lists exactly its supported interfaces
- **NOTE:** Real provider only: requires a live JVM with the bridge enabled and runs in the Windows acceptance lane against the Swing fixture app.

### Requirement: Interface attribute names follow the dotted Interface.Property convention
Attribute names SHALL follow the dotted convention `<Interface>.<Property>` (e.g. `Table.RowCount`, `Value.Current`, `Text.CaretIndex`), mirroring the UIA provider's programmatic-name convention.

#### Scenario: Attribute-name catalog is well-formed
- **WHEN** the property-name mapping unit test runs over the interface property catalog
- **THEN** every emitted name matches `<Interface>.<Property>` with a known interface prefix, and no two entries collide (mock-lane verifiable — pure mapping test)

### Requirement: Table interface attributes
For an element supporting `AccessibleTable`, the provider SHALL expose container-level table properties as `native:Table.*` attributes derived from `getAccessibleTableInfo` and the selection/header calls: at least `Table.RowCount`, `Table.ColumnCount`, and the selected-row/column counts, plus caption/summary presence where available.

#### Scenario: JTable reports its dimensions
- **WHEN** the fixture's `JTable` node is inspected
- **THEN** `@native:Table.RowCount` and `@native:Table.ColumnCount` equal the fixture table's actual row and column counts
- **NOTE:** Real provider only: requires a live JVM with the bridge enabled and runs in the Windows acceptance lane against the Swing fixture app.

### Requirement: Table cell interface attributes
Cells within a table SHALL expose `native:TableCell.*` attributes derived from `getAccessibleTableCellInfo` — at least `TableCell.Row`, `TableCell.Column`, `TableCell.RowExtent`, `TableCell.ColumnExtent`, and `TableCell.IsSelected`. Because the JDK's bridge resolves every JTable cell child to one shared cell-renderer component, the cell coordinate SHALL be derived from the node's enumeration index and its tree parent's table context, never from the cell's own bridge context or accessible name.

#### Scenario: A cell reports its coordinates
- **WHEN** a specific data cell of the fixture `JTable` is located and inspected
- **THEN** `@native:TableCell.Row` and `@native:TableCell.Column` equal that cell's actual position, and `@native:TableCell.IsSelected` reflects whether the cell is currently selected
- **NOTE:** Real provider only: requires a live JVM with the bridge enabled and runs in the Windows acceptance lane against the Swing fixture app.

### Requirement: Value, text, and action interface attributes
The provider SHALL expose these `native:` attributes:

- for an element supporting `AccessibleValue`, `Value.Current`, `Value.Minimum` and `Value.Maximum`;
- for `AccessibleText`, at least `Text.CharCount` and `Text.CaretIndex` (and the selection bounds, if any);
- for `AccessibleAction`, the available action names as `Action.Names`;
- for `AccessibleHypertext`, `Hypertext.LinkCount`;
- `AccessibleKeyBindings` and `AccessibleRelationSet` where present (key-binding list, relation targets).

#### Scenario: Slider reports its value range
- **WHEN** the fixture's slider (an `AccessibleValue` element) is inspected
- **THEN** `@native:Value.Current`, `@native:Value.Minimum`, and `@native:Value.Maximum` reflect the slider's live state
- **NOTE:** Real provider only: requires a live JVM with the bridge enabled and runs in the Windows acceptance lane against the Swing fixture app.

#### Scenario: Text field reports caret and length
- **WHEN** the caret is placed in the fixture's text field and the node is inspected
- **THEN** `@native:Text.CharCount` equals the field's character count and `@native:Text.CaretIndex` equals the caret position, read live on the same runtime
- **NOTE:** Real provider only: requires a live JVM with the bridge enabled and runs in the Windows acceptance lane against the Swing fixture app.

### Requirement: Live reads and lazy resolution of expensive properties
Interface attributes SHALL be read live from the bridge per access (no sticky cache), consistent with the provider's live-read model. Enumerating a node's attributes (`attributes()`) SHALL itself issue no per-cell bridge calls. Every per-cell value SHALL resolve lazily at read time (the targeted `attribute()` lookup resolves the same way), so a full tree walk of a large table that does not read per-cell values does not query any cell.

#### Scenario: Tree walk of a large table stays bounded
- **WHEN** the fixture window containing a multi-row `JTable` is walked and each node's attributes are enumerated
- **THEN** the walk completes within the normal per-call deadline budget and does not issue a per-cell `getAccessibleTableCellInfo` call for any cell whose `TableCell.*` values were not explicitly read
- **NOTE:** Real provider only: requires a live JVM with the bridge enabled and runs in the Windows acceptance lane against the Swing fixture app.

#### Scenario: Live value after a change
- **WHEN** the fixture slider's value is changed and its node's `@native:Value.Current` is read again on the same runtime
- **THEN** the attribute reflects the new value (no stale cached reading)
- **NOTE:** Real provider only: requires a live JVM with the bridge enabled and runs in the Windows acceptance lane against the Swing fixture app.

### Requirement: Attribute enumeration lists per-cell attributes only on table children
When a node's attributes are enumerated, container-level interface properties SHALL be listed per the bitfield gate, and the per-cell `TableCell.*` attributes only on children of a table — gated by the parent role captured at construction, without a bridge call — so an attribute consumer (e.g. the Inspector's attribute panel) can discover them.

#### Scenario: A selected cell shows its per-cell attributes in enumeration
- **WHEN** a data cell node of the fixture `JTable` enumerates its attributes and their values are read (the Inspector's attribute panel)
- **THEN** the `native:TableCell.*` attributes are listed with their live values, while nodes whose parent is not a table list none of them
- **NOTE:** Real provider only: requires a live JVM with the bridge enabled and runs in the Windows acceptance lane against the Swing fixture app.

### Requirement: Interface reads are bounded by the per-call deadline
All interface reads SHALL run on the provider's pump thread under the per-call deadline; a degraded/unresponsive `vmID` SHALL yield no interface attributes for the affected node rather than hang.

#### Scenario: Frozen JVM yields no interface attributes without hanging
- **WHEN** the fixture app's event-dispatch thread is suspended and a node's interface attributes are requested
- **THEN** the request returns within the configured deadline margin with those attributes absent (or an error surfaced for that node), and a concurrent UIA query completes normally
- **NOTE:** Real provider only: requires a live JVM with the bridge enabled and runs in the Windows acceptance lane against the Swing fixture app.
