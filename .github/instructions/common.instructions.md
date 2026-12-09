---
description: 'Common instructions for all workflows.'
applyTo: '**'
---

## 1. Project Language

Use English for all code, comments, documentation, and communication. The exceptions are a few still-German living documents under `dev-docs/` (listed in AGENTS.md); when editing one, add a brief English summary at the top if feasible.

## 2. Commit Messages

- Use [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) format: `type(scope): subject`. The scope names a component already in use (`git log --format=%s` shows them), never a directory or path; commits that touch only OpenSpec artifacts use `openspec`.
- Use the present tense ("Add feature" not "Added feature").
- Limit the subject line to 72 characters.
- Use the body to explain why the change exists — what was wrong or missing, and why it matters; the diff already shows what changed.
- PlatynUI is 0.x: no `feat!:`/`fix!:` subjects and no `BREAKING CHANGE:` footers. Name behavior changes users will notice in the body instead.
- Reference issues and pull requests liberally.
