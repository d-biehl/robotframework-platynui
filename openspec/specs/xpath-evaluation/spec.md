# xpath-evaluation Specification

## Purpose

What the XPath engine returns for a path expression: its nodes in document order without duplicates, positional predicates counted per context node, and predicates on a parenthesized expression counted over the whole sequence. It also covers what finding the first result may read of the tree, which the keywords that act on one element depend on.

## Requirements

### Requirement: A path returns its nodes in document order without duplicates

The engine SHALL return the nodes that a path expression `E1/E2` selects in document order, each node once. This SHALL hold for every step shape: child, self, attribute, descendant, descendant-or-self, following, following-sibling, parent, ancestor, ancestor-or-self, preceding, preceding-sibling, a filter-expression step, and a path whose first operand is an arbitrary node sequence. It SHALL hold whether or not the model's nodes carry document-order keys.

#### Scenario: Matches at different depths come out in document order

- **GIVEN** the tree `r:[A:[X1],X2]`
- **WHEN** `//X` is evaluated
- **THEN** the result SHALL be `[X1, X2]`

#### Scenario: A descendant search over nested parents is in document order

- **GIVEN** the tree `W:[P1:[B1,B2],B3,P2:[B4,B5]]`
- **WHEN** `//B` is evaluated
- **THEN** the result SHALL be `[B1, B2, B3, B4, B5]`

#### Scenario: A child step over nested context nodes is in document order

- **GIVEN** the tree `r:[X1:[X2:[Y1],Y2]]`
- **WHEN** `//X/Y` is evaluated
- **THEN** the result SHALL be `[Y1, Y2]`

#### Scenario: Sibling and child steps from several context nodes are in document order

- **GIVEN** the tree `r:[a:[b1,b2],c]`
- **WHEN** `//*/following-sibling::*` and `//*/child::*` are evaluated
- **THEN** the results SHALL be `[b2, c]` and `[a, b1, b2, c]`

#### Scenario: A union step after // is in document order

- **GIVEN** the tree `W:[P1:[B1,B2],B3,P2:[B4,B5]]`
- **WHEN** `//(P|B)` and `//(P|B)[@id!='B1']` are evaluated
- **THEN** the results SHALL be `[P1, B1, B2, B3, P2, B4, B5]` and `[P1, B2, B3, P2, B4, B5]`

#### Scenario: following from nested context nodes keeps every result

- **GIVEN** the tree `r:[a1:[a2,c1]]`
- **WHEN** `//a/following::c` is evaluated
- **THEN** the result SHALL be `[c1]`

#### Scenario: A path from an arbitrary sequence is ordered and duplicate-free

- **GIVEN** the tree `r:[a,b,c]`
- **WHEN** `(//b, //c, //a)/.` and `(//c, //a, //c)/self::*` are evaluated
- **THEN** the results SHALL be `[a, b, c]` and `[a, c]`

#### Scenario: A parent step from nodes given out of order is in document order

- **GIVEN** the tree `W:[P1:[B1,B2],B3,P2:[B4,B5]]`
- **WHEN** `(//B[@id='B1'], //B[@id='B4'], //B[@id='B3'])/..` is evaluated
- **THEN** the result SHALL be `[W, P1, P2]`

#### Scenario: Keyless models give the same results

- **GIVEN** each tree above in a model whose nodes carry no document-order key
- **WHEN** the same expressions are evaluated
- **THEN** the results SHALL equal those of the keyed model

#### Scenario: A node missing from its parent's list does not break the order

- **GIVEN** a keyless model in which one node is missing from its parent's list of children
- **WHEN** a path that has to sort nodes including that node is evaluated
- **THEN** the evaluation SHALL complete without a panic, and SHALL return each node once, in the same order on every run

### Requirement: A result with nodes of different trees has a stable order

Nodes of different trees in one result SHALL keep a stable order without an error.

#### Scenario: Nodes of different trees keep a stable order

- **GIVEN** two separate documents `d1:[x]` and `d2:[x]` whose nodes are combined in one expression
- **WHEN** a path that has to sort nodes of both trees is evaluated twice
- **THEN** both evaluations SHALL return the same order without an error

### Requirement: A final step's atomic values keep their order

A final step that yields atomic values SHALL keep their order.

#### Scenario: Atomic results keep their order

- **GIVEN** the document `root:[section:[item(5),item(9),item(1)],section:[item(7)]]`
- **WHEN** `/root//item/xs:integer(value)` is evaluated
- **THEN** the result SHALL stay `[5, 9, 1, 7]`
- **NOTE:** Unchanged; atomic values are not sorted.

### Requirement: A positional predicate in a step counts per context node

A predicate within a step that uses `position()` or `last()`, or that yields a number, SHALL be evaluated for each context node separately. It SHALL count along the step's axis from that context node: forward axes in document order, reverse axes in reverse document order. The step's result SHALL be the union of the per-context results, in document order. A non-positional predicate SHALL select a node by its condition alone, whether it is evaluated per context node or over the whole step.

#### Scenario: The first match of every parent

- **GIVEN** the tree `W:[P1:[B1,B2],B3,P2:[B4,B5]]`
- **WHEN** `//B[1]` and `count(//B[1])` are evaluated
- **THEN** the results SHALL be `[B1, B3, B4]` and `3`

#### Scenario: The last match of every parent

- **GIVEN** the same tree
- **WHEN** `//B[last()]` is evaluated
- **THEN** the result SHALL be `[B2, B3, B5]`

#### Scenario: A positional child step after a child step

- **GIVEN** the same tree
- **WHEN** `//P/B[2]` and `/W/*/B[1]` are evaluated
- **THEN** the results SHALL be `[B2, B5]` and `[B1, B4]`

#### Scenario: A position after a filter counts the filtered nodes of each parent

- **GIVEN** the same tree
- **WHEN** `//B[@id!='B1'][1]` is evaluated
- **THEN** the result SHALL be `[B2, B3, B4]`

#### Scenario: A positional predicate on a union step counts per parent

- **GIVEN** the same tree
- **WHEN** `//(P|B)[1]` and `//(P|B)[last()]` are evaluated
- **THEN** the results SHALL be `[P1, B1, B4]` and `[B2, P2, B5]`
- **NOTE:** Unchanged; each position counts among the P and B children of one node.

#### Scenario: Reverse axes count from each context node

- **GIVEN** the same tree
- **WHEN** `//B/ancestor::*[1]`, `//B/preceding-sibling::*[1]` and `//B/preceding::B[1]` are evaluated
- **THEN** the results SHALL be `[W, P1, P2]`, `[P1, B1, B4]` and `[B1, B2, B3, B4]`

#### Scenario: Forward axes from several context nodes count from each

- **GIVEN** the same tree, the tree `r:[x1,x2,y1,x3,y2]`, and the tree `r:[X1:[B1,X2:[B2]]]`
- **WHEN** `//B/following::B[1]`, `//x/following-sibling::y[1]` and `//X/descendant::B[1]` are evaluated
- **THEN** the results SHALL be `[B2, B3, B4, B5]`, `[y1, y2]` and `[B1, B2]`
- **NOTE:** Context minimization may not merge context nodes when a predicate is positional.

#### Scenario: Positions that match nothing

- **GIVEN** the tree `W:[P1:[B1,B2],B3,P2:[B4,B5]]`
- **WHEN** `//B[3]`, `//B[0]` and `//B[1.5]` are evaluated
- **THEN** each result SHALL be empty, and no error SHALL be raised

#### Scenario: Non-positional predicates select by their condition alone

- **GIVEN** the same tree
- **WHEN** `//B[@id='B4']` and `//P[B]` are evaluated
- **THEN** the results SHALL be `[B4]` and `[P1, P2]`

#### Scenario: A predicate error is raised

- **GIVEN** the same tree
- **WHEN** `//B[(1, 2)]` is evaluated
- **THEN** the evaluation SHALL fail with `FORG0006`

### Requirement: A predicate on a parenthesized expression counts over the whole sequence

A predicate on a parenthesized expression, `(E)[p]`, SHALL count `position()` and `last()` over the whole result of `E` in its order, independent of the steps inside `E`.

#### Scenario: The n-th match overall

- **GIVEN** the tree `W:[P1:[B1,B2],B3,P2:[B4,B5]]`
- **WHEN** `(//B)[1]`, `(//B)[2]`, `(//B)[last()]` and `(//P/B)[3]` are evaluated
- **THEN** the results SHALL be `B1`, `B2`, `B5` and `B4`

#### Scenario: The first match overall at different depths

- **GIVEN** the tree `r:[A:[X1],X2]`
- **WHEN** `(//X)[1]` is evaluated
- **THEN** the result SHALL be `X1`

#### Scenario: A position past the end

- **GIVEN** the tree `W:[P1:[B1,B2],B3,P2:[B4,B5]]`
- **WHEN** `(//B)[6]` is evaluated
- **THEN** the result SHALL be empty

#### Scenario: Positional predicates over an atomic sequence count within it

- **GIVEN** any context
- **WHEN** `(1 to 100)[position() > 3][position() <= 5][2]` is evaluated
- **THEN** the result SHALL be `5`

### Requirement: The first result does not require reading the rest of the tree

For the shapes `//T[p]`, `.//T[p]`, `A//T[p]`, `//A/T[p]`, `(//T[p])[1]`, `//T[n]`, `.//T[p][n]`, `.//(A|B)[p]` whose predicates do not count positions, and chains of child steps after them, finding the first item of a streamed evaluation SHALL read only the lists of children of the item's ancestors, of the item itself, and of nodes that precede it in document order. A positional predicate `[1]`, `[k]` or `[position() <= k]` SHALL stop before it reads an item that it can no longer match.

#### Scenario: The first match reads only what precedes it

- **GIVEN** a keyless tree of one `W` with 50 `P` children of 20 `B` children each (1,052 nodes), which records whose children were read
- **WHEN** the first item of `//B[@id='B0_3']`, `//B`, `(//B)[1]`, `//B[1]`, `//P/B[1]`, `//P/B[@id='B0_3']`, `//W/P[@id='P0']`, `//(P|B)[@id='B0_3']`, and of `.//B[2]` from `W` is taken
- **THEN** each SHALL be the first item of the full result, and every list read SHALL belong to that item, one of its ancestors, or a node before it in document order, while the full evaluation of `//B` reads 1,052 lists
- **NOTE:** A guard against sorting where streaming is possible.

#### Scenario: The runtime's first match reads only the lists up to it

- **GIVEN** the lazy fake provider of the runtime's lifetime tests (`root → 2 Window → [Pane, Button, Pane] → [Button, Text, Button] → [Button]`) without a retained snapshot
- **WHEN** the first item of the runtime's evaluation stream for `//Button` is taken, which is what `evaluate_single` returns
- **THEN** it SHALL be `root/0/0/0`, and only the lists of `root`, `root/0` and `root/0/0` SHALL have been read

#### Scenario: A child by position of a container taken with (…)[1] reads only that container

- **GIVEN** the keyless tree of one `W` with 50 `P` children of 20 `B` children each, which records whose children were read
- **WHEN** `(//P[@id='P0'])[1]/*[20]` is evaluated in full
- **THEN** the result SHALL be `B0_19`, and only the lists of the document, `W` and `P0` SHALL have been read
- **NOTE:** The idiom BareMetal recommends for a container known to be unique. Before the fix it read all 1,052 lists.

#### Scenario: Cancellation stops a sort

- **GIVEN** a cancellation flag that is set while a path sorts its nodes
- **WHEN** the evaluation continues
- **THEN** it SHALL stop with the cancellation error, as streaming evaluations do

### Requirement: The first streamed item is the first in document order

The first item of a streamed evaluation (the first item of the engine's stream, and what the runtime's `evaluate_single` returns) SHALL be the first item of the full result in document order.

#### Scenario: The first match of a descendant search

- **GIVEN** the tree `W:[P1:[B1,B2],B3,P2:[B4,B5]]`
- **WHEN** the first item of `//B` is taken
- **THEN** it SHALL be `B1`

#### Scenario: A shape that has to sort still returns the first node in document order

- **GIVEN** the tree `W:[P1:[B1,B2],B3,P2:[B4,B5]]`
- **WHEN** the first item of `//B/..` is taken
- **THEN** it SHALL be `W`

### Requirement: Walks end when siblings share an identity

When a model reports two or more siblings as the same node but tells each listed node's position among its siblings, as the runtime does for every provider, every step over children and siblings SHALL end, SHALL reach every node that follows those siblings in document order, and SHALL count positions over the listed children. A result SHALL hold no more nodes than the tree has; which equal sibling it keeps is not specified.

#### Scenario: A descendant search past equal siblings finds the node after them

- **GIVEN** the keyless tree `W:[A,B,E]` in which `A` and `B` share one runtime id
- **WHEN** `//E` and `count(//*)` are evaluated
- **THEN** the first result SHALL be `[E]`, and the count SHALL be at most `4`
- **NOTE:** Exercised at the runtime integration level with a fake provider; the real-provider case is the WinForms suite of capability `uia-runtime-id`.

#### Scenario: A child step past equal siblings ends

- **GIVEN** the same tree
- **WHEN** `/W/*`, `/W/E` and `/W/*[3]` are evaluated
- **THEN** the first result SHALL contain `E` and at most three nodes, and the others SHALL be `[E]` and `[E]`

#### Scenario: Sibling axes over equal siblings end

- **GIVEN** the same tree
- **WHEN** `/W/*[1]/following-sibling::*` and `/W/E/preceding-sibling::*` are evaluated
- **THEN** the first result SHALL contain `E`, and both results SHALL hold at most two nodes

#### Scenario: A search for a missing node over many equal siblings finds nothing

- **GIVEN** a keyless tree of one `W` with 50 children that all share one runtime id
- **WHEN** `//Edit` and `/W/*[@Name='missing']` are evaluated
- **THEN** both results SHALL be empty, and each list of children SHALL have been read at most once

### Requirement: Cancellation stops every walk

When the cancel flag is set while an evaluation walks the tree, the evaluation SHALL stop with the cancellation error before it reads the children of more than one further node. This SHALL hold for every node test, whether or not a predicate filters the walk, and whether a path, a streamed result or a function such as `count()` consumes it.

#### Scenario: count() over a wildcard walk stops

- **GIVEN** a provider that sets the cancel flag when its fifth list of children is read
- **WHEN** `count(//*)` is evaluated
- **THEN** the evaluation SHALL fail with the cancellation error, and the provider SHALL have been asked for at most six lists of children
- **NOTE:** Exercised at the runtime integration level with a counting fake provider.

#### Scenario: A walk whose node test rejects every node stops

- **GIVEN** the same provider, in a tree that holds no `Edit`
- **WHEN** the first item of `//Edit` is taken
- **THEN** it SHALL be the cancellation error, and the provider SHALL have been asked for at most six lists of children

#### Scenario: A walk over equal siblings stops

- **GIVEN** the keyless tree `W:[A,B,E]` in which `A` and `B` share one runtime id, and a cancel flag set before the evaluation starts
- **WHEN** `count(//*)` is evaluated
- **THEN** the evaluation SHALL fail with the cancellation error
