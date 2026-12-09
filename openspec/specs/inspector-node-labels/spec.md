# inspector-node-labels Specification

## Purpose

How the Inspector names a node wherever it shows one, so that the role a user reads can be written into an XPath locator as it stands: the namespace-qualified role, the quoted name, one label for every place, and a dimmed prefix.

## Requirements

### Requirement: A node label shows the role as an XPath name test writes it

The Inspector SHALL label a node with its role prefixed by the node's namespace (`ns:Role`) for every namespace except the default `control` namespace, whose roles SHALL stay unprefixed. A non-empty name SHALL follow, separated by a space and in double quotes. A line break in the name SHALL appear as one space, another control character as an escape sequence. A node with an empty name SHALL be labelled with the qualified role alone.

#### Scenario: An item node carries the item prefix

- **GIVEN** a node in the `item` namespace with role `ListItem` and name `Item 1`
- **WHEN** the Inspector builds its label
- **THEN** the label SHALL be `item:ListItem "Item 1"`

#### Scenario: A control node carries no prefix

- **GIVEN** a node in the `control` namespace with role `Button` and name `OK`
- **WHEN** the Inspector builds its label
- **THEN** the label SHALL be `Button "OK"`

#### Scenario: An app node carries the app prefix

- **GIVEN** a node in the `app` namespace with role `Application` and name `MyApp`
- **WHEN** the Inspector builds its label
- **THEN** the label SHALL be `app:Application "MyApp"`

#### Scenario: A native node carries the native prefix

- **GIVEN** a node in the `native` namespace with role `Widget` and name `Custom`
- **WHEN** the Inspector builds its label
- **THEN** the label SHALL be `native:Widget "Custom"`

#### Scenario: An unnamed node shows the qualified role alone

- **GIVEN** a node in the `item` namespace with role `TableRow` and an empty name
- **WHEN** the Inspector builds its label
- **THEN** the label SHALL be `item:TableRow`, without quotes

#### Scenario: A line break in the name appears as one space

- **GIVEN** a node in the `item` namespace with role `ListItem` and the name `Line 1`, line feed, `Line 2`
- **WHEN** the Inspector builds its label
- **THEN** the label SHALL be `item:ListItem "Line 1 Line 2"`

#### Scenario: Another control character in the name appears escaped

- **GIVEN** a node in the `control` namespace with role `Text` and the name `A`, tab, `B`
- **WHEN** the Inspector builds its label
- **THEN** the label SHALL be `Text "A\x09B"`

### Requirement: A node carries the same label everywhere the Inspector names it

The tree row, the node entry in the XPath result list and the header of the attributes panel SHALL show the same label for the same node, and the result list's "Copy Label" action SHALL copy exactly that label.

#### Scenario: The result list labels a node like the tree

- **GIVEN** a node in the `item` namespace with role `ListItem` and name `Item 1`
- **WHEN** the node appears as a tree row and as a node result of an XPath search
- **THEN** both SHALL be labelled `item:ListItem "Item 1"`

#### Scenario: The attributes panel header shows the selected node's label

- **GIVEN** the tree row `item:ListItem "Item 1"`
- **WHEN** the user selects it
- **THEN** the attributes panel header SHALL read `item:ListItem "Item 1"`

#### Scenario: Copy Label copies the label

- **GIVEN** the node result `item:ListItem "Item 1"` in the result list
- **WHEN** the user chooses "Copy Label" on it
- **THEN** the clipboard SHALL hold `item:ListItem "Item 1"`

### Requirement: The namespace prefix of a label is drawn dimmed

Where the Inspector draws a node label (tree row, node result, attributes panel header), it SHALL draw the namespace prefix including its colon in the weak text colour and the rest of the label in the text colour of that place. The text of the label SHALL stay unchanged: copied text and the label's accessible name SHALL be the full label including the prefix.

#### Scenario: The item prefix is dimmed

- **GIVEN** the label `item:ListItem "Item 1"`
- **WHEN** the Inspector draws it
- **THEN** `item:` SHALL be drawn in the weak text colour
- **AND** `ListItem "Item 1"` SHALL be drawn in the colour the place uses for labels

#### Scenario: A label without prefix has no dimmed part

- **GIVEN** the label `Button "OK"`
- **WHEN** the Inspector draws it
- **THEN** no part of it SHALL be drawn in the weak text colour

#### Scenario: The accessible name keeps the prefix

- **GIVEN** a tree row whose label is drawn with a dimmed prefix
- **WHEN** the Inspector's own accessibility tree is read
- **THEN** the row's name SHALL be the full label including the prefix
- **NOTE:** Verifiable only against a real provider, through the egui acceptance suites that read the Inspector's own accessibility tree.

### Requirement: The label shows the namespace the provider reports

The prefix SHALL be the namespace the provider reports for the node. The Inspector SHALL NOT map, unify or hide namespaces, so a role that a provider places in another namespace than a different provider does is labelled differently on each.

#### Scenario: An application row carries the app prefix

- **GIVEN** a running application and the Inspector with its tree root expanded
- **WHEN** the application's row is read
- **THEN** its label SHALL start with `app:`
- **NOTE:** Verifiable only against a real provider: the egui acceptance suites check it on X11, in the compositor and on Windows, where every provider places application nodes in the `app` namespace.
