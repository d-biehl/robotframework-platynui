# Spec Delta

## MODIFIED Requirements

### Requirement: Picker events appear as transient messages

A completed pick SHALL produce a transient message in the left segment identifying the picked element: `Picked: ` followed by the label the Inspector's tree shows for that element (capability `inspector-node-labels`). Transient picker messages SHALL use the same message slot as search/result statuses.

#### Scenario: Completed pick is announced

- **WHEN** the user picks an element and releases the activation combination
- **THEN** the left segment SHALL show `Picked: ` followed by the picked element's tree label
- **NOTE** End-to-end verifiable via the BareMetal egui acceptance lane reading the Inspector's own AccessKit tree.

#### Scenario: A picked item is announced with its prefix

- **GIVEN** an element in the `item` namespace with role `ListItem` and name `Item 1`
- **WHEN** the user picks it
- **THEN** the left segment SHALL show `Picked: item:ListItem "Item 1"`

#### Scenario: A picked unnamed element is announced by its qualified role

- **GIVEN** an element in the `item` namespace with role `TableRow` and an empty name
- **WHEN** the user picks it
- **THEN** the left segment SHALL show `Picked: item:TableRow`
