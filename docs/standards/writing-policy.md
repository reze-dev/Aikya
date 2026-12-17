# AIKYA Documentation and Writing Policy

## Standard and Scope

AIKYA uses ASD-STE100 Simplified Technical English, Issue 9 (2025-01-15), for all new or changed technical content.

Apply this policy to ADRs, architecture specifications, plans, issue tickets, README files, runbooks, and release notes. Apply the same rules to CLI help text, diagnostic messages, API docstrings, and code comments.

Keep CLI commands, identifiers, file paths, configuration keys, and SQL names unchanged inside code formatting. Use American English for all prose.

Note: Existing unchanged documents keep `NOT REVIEWED` status until an author edits them.

## Sentence and Paragraph Rules

| Rule | Limit or Requirement | Scope |
|---|---|---|
| Procedural sentence length | Maximum 20 words | Instructions and steps |
| Descriptive sentence length | Maximum 25 words | Explanations and design rationale |
| Voice | Active voice only | All prose |
| Procedural mood | Imperative mood | Steps and agent rules |
| Condition placement | Condition before instruction | Conditional procedures |
| Instructions per sentence | One instruction per sentence | All procedures |
| Contractions | Zero contractions | All prose and help text |
| Semicolons | Zero semicolons | All prose |
| English variant | American English | All prose and comments |

Write short sentences that name the actor performing each action. Avoid passive constructions such as "is stored" or "are executed". Write "SQLite stores" or "AIKYA executes" instead.

Put conditions before instructions in procedural sentences. For example, write "If the check fails, stop the deployment." Use "Note:" for informational remarks inside procedures.

Use one instruction per sentence unless two actions happen at the same time. Keep each paragraph focused on one topic.

## Vocabulary and Terminology Rules

Use the canonical terms in [GLOSSARY.md](../../GLOSSARY.md) and [terminology.toml](terminology.toml). Never replace canonical terms with the avoided synonyms listed in `GLOSSARY.md`.

Use technical nouns (`N7`, `N15`, `N19`) only as nouns or permitted noun modifiers. Use technical verbs (`V2b`, `V2c`) only for the defined computer operations in [terminology.toml](terminology.toml).

Prefer an approved general verb when it states the exact meaning. Do not invent new multi-word noun clusters longer than three words unless `terminology.toml` registers the term.

Do not join alternatives with slashes in prose. Write "and" or "or" between words instead. Keep slashes only for filesystem paths, URLs, and `C/C++`.

Do not use contractions such as "do not" shortened to an apostrophe form. Do not use semicolons in prose or inline prose code tokens.

## Word Counting and Automated Checks

Write procedural sentences at 18 words or fewer when possible. Write descriptive sentences at 22 words or fewer when possible. This margin protects against minor differences in automated word splitters.

Automated documentation checks skip fenced code blocks (` ``` `), Markdown link targets, and raw TOML or JSON blocks. Inline code identifiers inside a sentence still count toward the word limit of that sentence.

Automated scripts detect contractions, prose semicolons, avoided glossary terms, broken links, and overlength sentence candidates. Automated checks cannot verify ASD-STE100 Part 2 dictionary meanings or permitted word forms.

## Review Procedure

1. Read Parts 1 and 2 of the official ASD-STE100 Issue 9 reference if available.
2. Check all new or changed prose against [terminology.toml](terminology.toml) and [GLOSSARY.md](../../GLOSSARY.md).
3. Verify that every procedural sentence uses imperative mood and stays within 20 words.
4. Verify that every descriptive sentence uses active voice and stays within 25 words.
5. Remove all contractions, prose semicolons, avoided glossary synonyms, and British spellings.
6. Verify every technical statement, command, path, and exit code against source code or tests.
7. Run the repository automated documentation and keybinding checks.
8. Record the exact check scope, corrections, remaining work, and status in [compliance.md](compliance.md).

## Compliance Status Values

Use only these four exact status labels in [compliance.md](compliance.md):

- `NOT REVIEWED`: No Issue 9 editorial or automated check ran on this revision.
- `PARTIALLY REVIEWED`: Automated checks or partial manual rules ran, while full dictionary or technical verification remains open.
- `CORRECTIONS NECESSARY`: A reviewer or check found unresolved rule, terminology, or technical errors.
- `REVIEW COMPLETE`: A reviewer verified every applicable Issue 9 rule, dictionary entry, and technical fact.

Never record `REVIEW COMPLETE` without explicit manual verification against the official ASD-STE100 Issue 9 dictionary and technical evidence. Keep the official Issue 9 PDF (`SHA-256 d1f4ea9e7cd6e46b47aa9057209f99e78c0e9cfc4e27a5b07895b05c1a166431`) outside the distributable repository unless redistribution terms permit inclusion.
