# ASD-STE100 documentation policy and review

Use ASD-STE100 Simplified Technical English, Issue 9, dated 2025-01-15. The audit obtained the official PDF. It examined the writing rules, the dictionary guide, and applicable dictionary entries. The review below records the limits of this pass. [Official Issue 9 PDF](https://www.asd-ste100.org/assets/files/ASD-STE100_ISSUE9.pdf), [STEMG](https://www.asd-ste100.org/)

The PDF has 434 pages. Its SHA-256 value is `d1f4ea9e7cd6e46b47aa9057209f99e78c0e9cfc4e27a5b07895b05c1a166431`. Keep the reference outside the distributable source unless its terms permit redistribution.

## Proposed addition to AGENTS.md

Add this policy after review. Apply it to all agents and all persistent technical documents, including audits, plans, configurations with comments, and user-facing output.

> Use ASD-STE100 Issue 9 for new or changed technical content. Read Parts 1 and 2 of the official reference. Use the AIKYA terminology register for approved technical terms. Keep commands, identifiers, paths, data, and configuration values unchanged.
>
> Apply the writing rules to architecture, requirements, procedures, README files, release notes, and instructions for agents. Apply the same rules to CLI help, diagnostics, API documentation, and code comments. Use American English.
>
> Give each requirement an ID, conditions, inputs, measurable results, and a verification method. Mark recommendations as recommendations.
>
> Run the versioned checks before review. Examine each changed document against the writing rules and dictionary. Record incomplete checks and correct errors as engineering defects.

Use the imperative for a procedure. Put its conditions before its instruction. Use one instruction per sentence unless the rule for simultaneous actions applies. Use notes for information. Keep sentences and paragraphs within the applicable limits.

## Terminology register

N19 means technical noun category 19 in Rule 1.5. N7 and N15 mean categories 7 and 15. V2b and V2c mean technical verb categories 2(b) and 2(c) in Rule 1.12.

Use nouns as nouns or as permitted noun modifiers. Use the verbs only for the specified computer operations. Prefer an approved dictionary verb when it gives the exact meaning. The register does not add general words to the dictionary.

| Term | Definition | Part of speech | Subject field | STE category | Permitted use | Abbreviation | Source |
|---|---|---|---|---|---|---|---|
| Command-line interface | Interface that accepts process commands and arguments. | Noun | Software engineering | N19 | User or process entry point. | CLI | [Rust arguments](https://doc.rust-lang.org/std/env/fn.args_os.html) |
| Process | Running instance of a program. | Noun | Unix | N19 | OS process and lifetime. | — | [POSIX definitions](https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/V1_chap03.html) |
| Process ID | Number that identifies a process in its PID namespace. | Noun | Linux | N19 | Use with namespace and lifetime when necessary. | PID | [Linux proc](https://docs.kernel.org/filesystems/proc.html) |
| Unix socket | Local socket with a Unix address. | Noun | Unix | N19 | Tmux or Neovim IPC endpoint. | — | [Neovim remote interface](https://neovim.io/doc/user/remote.html) |
| Inter-process communication | Method for processes to exchange data. | Noun | Computer science | N19 | Local adapter exchanges. | IPC | [Neovim API](https://neovim.io/doc/user/api.html) |
| Remote procedure call | Interface for an operation on another process. | Noun | Computer science | N19 | Neovim MessagePack operation. | RPC | [Neovim API](https://neovim.io/doc/user/api.html) |
| Argument vector | Ordered argument values supplied to a program. | Noun | Unix | N19 | Native process input. | argv | [Rust Command](https://doc.rust-lang.org/std/process/struct.Command.html) |
| Symbolic link | Filesystem entry that refers to another path. | Noun | Linux | N19 | Path resolution or ownership. | — | [POSIX definitions](https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/V1_chap03.html) |
| Worktree | Git working directory associated with a repository. | Noun | Software engineering | N19 | Git root or linked worktree. | — | [Git worktree](https://git-scm.com/docs/git-worktree) |
| Managed Editor | Designated Neovim process for one workspace. | Noun | AIKYA | N19 | Use only for the verified editor process. | — | [Glossary](../../GLOSSARY.md) |
| Origin Pane | Tmux pane that started the request. | Noun | AIKYA | N19 | Carry with the matching server identity. | — | [Glossary](../../GLOSSARY.md) |
| Runway | Shell-only Tmux session with the home directory as its root. | Noun | AIKYA | N19 | Use for default startup without an eligible project. | — | [Glossary](../../GLOSSARY.md) |
| Cargo package | Rust project unit that Cargo builds. | Noun | Rust | N19 | Package and lock scope. | — | [Cargo manifest](https://doc.rust-lang.org/cargo/reference/manifest.html) |
| Nix flake | Nix project with declared inputs and outputs. | Noun | Nix | N19 | Distribution or consuming project interface. | — | [Nix flake manual](https://nixos.org/manual/nix/stable/command-ref/new-cli/nix3-flake) |
| Derivation | Nix description of a build action. | Noun | Nix | N19 | Package or check build. | — | [Nix derivations](https://nixos.org/manual/nix/stable/language/derivations) |
| Home Manager generation | Versioned result of a Home Manager configuration. | Noun | Nix | N19 | Activation and rollback. | — | [Home Manager manual](https://nix-community.github.io/home-manager/) |
| Kubeconfig | File that specifies Kubernetes clusters, users, and contexts. | Noun | Platform engineering | N19 | Refer to selection metadata. Exclude credential values. | — | [Kubernetes kubeconfig](https://kubernetes.io/docs/concepts/configuration/organize-cluster-access-kubeconfig/) |
| Namespace | Kubernetes resource group within a cluster. | Noun | Platform engineering | N19 | Resource scope in the platform workflow. | — | [Kubernetes namespaces](https://kubernetes.io/docs/concepts/overview/working-with-objects/namespaces/) |
| Domain Name System | Network system for domain names and associated records. | Noun | Network engineering | N19 | DNS queries and records. | DNS | [IETF RFC 1034](https://www.rfc-editor.org/rfc/rfc1034) |
| Uniform Resource Identifier | Identifier for a resource under a URI scheme. | Noun | Network engineering | N19 | Note and handler identifiers. | URI | [IETF RFC 3986](https://www.rfc-editor.org/rfc/rfc3986) |
| Authentication | Check of a claimed identity. | Noun | Information security | N19 | Use for identity checks only. | — | [NIST glossary](https://csrc.nist.gov/glossary/term/authentication) |
| Test fixture | Controlled input and state for a test. | Noun | Software testing | N7 | Use for repeatable engineering tests. | — | [Rust tests](https://doc.rust-lang.org/book/ch11-00-testing.html) |
| Acceptance test | Test that checks a specified acceptance criterion. | Noun | Software testing | N15 | Use in verification records. | — | Issue 9, Rule 1.5, category 15 |
| Debug | Examine a program with debugger operations. | Verb | Software engineering | V2c | Use for program diagnosis with debugging operations. | — | Issue 9, Rule 1.12, category 2(c) |
| Format | Apply a defined representation to source or data. | Verb | Software engineering | V2c | Use for a formatter operation. | — | Issue 9, Rule 1.12, category 2(c) |
| Encrypt | Use a cryptographic process to change plaintext into ciphertext. | Verb | Information security | V2b | Use only for data encryption. | — | Issue 9, Rule 1.12, category 2(b) |
| Validate | Check application data against a defined specification. | Verb | Software testing | V2b | Use for schema and application input validation. | — | Issue 9, Rule 1.12, category 2(b) |

This is a project register. Review each entry and its applicable Part 2 entry before final approval. Add a technical term only when the subject field and STE category support it.

## Validation procedure

1. Confirm the issue and date of the official PDF.
2. Record the revision of each document under review.
3. Mark each applicable procedural and descriptive section.
4. Run the versioned documentation check.
5. Examine each diagnostic in its sentence.
6. Check approved meanings, parts of speech, and forms in Part 2.
7. Check technical terms against Section 1 and the register.
8. Check procedures against Sections 3 through 5.
9. Check paragraphs and sentence topics against Section 6.
10. Check applicable safety instructions against Section 7.
11. Check punctuation and word counts against Section 8.
12. Check terminology and the general recommendations in Section 9.
13. Verify technical statements against their sources and tests.
14. Record corrections and remaining errors for each document.

Examine multi-word nouns, conditions, voice, tense, and the use of articles manually. Check relevant hyphens, parentheses, identifiers, and quoted text against the Section 8 counting rules. Check the text inside parentheses separately when required.

## Tool evaluation and reproducibility

| Tool | Useful checks | Review limit and decision |
|---|---|---|
| Vale | Markdown scopes, expression checks, spelling, preferred terms, and diagnostics with lines. | Use only as an optional local editor aid or later pinned dependency. General spelling cannot verify approved meaning. [Vale markup scopes](https://vale.sh/features/markup) |
| Standard-library repository check | Markdown structure, excluded code blocks, forbidden prose punctuation, approximate length, duplicate requirement IDs, and missing report fields. | Use as the first offline check. Add fixtures for counting and parsing. Human review resolves ambiguous sentence boundaries. |
| HyperSTE or Congree | Vendor language and rule checks with project terminology. | Evaluate coverage and exact Issue 9 version on a local fixture before any adoption. Keep vendor tools optional. Run no private text through an external service without approval. [STEMG tool list](https://www.asd-ste100.org/software.html), [Congree](https://www.congree.com/en/ste-simplified-technical-english) |
| Official dictionary and manual review | Word meaning, word form, approved alternatives, technical category, procedure quality, and intended meaning. | Required for final review. Use the official PDF and reviewer evidence. [STEMG guidance](https://www.asd-ste100.org/STEsoftware.html) |

During Phase 5, put the checker, rules, fixtures, and technical terms under version control. Use only pinned dependencies from `devShells.default`. Add `checks.${system}.docs` for a network-free run over repository text. CI runs the same check. An optional Git hook can run it on staged changes.

Check fenced code, links, and literal identifiers with parser fixtures. Include failure fixtures for overlength instructions, repeated IDs, and prose semicolons. Report approximate counts as diagnostics until the fixtures establish their limits. Keep the official dictionary outside the repository unless redistribution terms permit it.

The initial audit check scanned prose for semicolons and checked local link targets. It checked table structure and 15 unique requirement IDs. A simple word-count scan found no overlength sentence candidates after the last editorial pass.

The word-count scan used punctuation and whitespace. It does not implement the full counting rules. The acceptance procedure still requires the full manual review.

## Compliance report

Applicable version for each entry is Issue 9. The audit used official rule and dictionary references with an editorial pass and basic automated checks. It did not complete a line-by-line dictionary, grammar, or subject-matter sign-off.

| Document path | Method and rules examined | Errors and corrections | Remaining review | Status |
|---|---|---|---|---|
| `docs/audit/README.md` | Editorial pass, punctuation scan, and link check. Sections 1, 4, 6, 8, and 9 in part. | Rephrased findings and added explicit evidence states. | Full dictionary, forms, multi-word nouns, and line-by-line sentence lengths. | PARTIALLY REVIEWED |
| `docs/audit/inventory.md` | Source comparison, table checks, and punctuation scan. Sections 1, 6, and 8 in part. | Distinguished observations, report values, and absent PATH entries. | Names and dictionary use in prose. | PARTIALLY REVIEWED |
| `docs/audit/workflows.md` | Technical and editorial pass. Sections 1, 4–6, 8, and 9 in part. | Identified absent runtime and GUI proof. Added measurable checks. | Sentence counts, procedure and description scope, dictionary, and manual key review. | PARTIALLY REVIEWED |
| `docs/audit/architecture.md` | Technical and editorial pass. Sections 1–4, 6, 8, and 9 in part. | Separated option proposals from observed current behavior. | Word forms, terminology, sentence counts, and evaluated example configurations. | PARTIALLY REVIEWED |
| `docs/audit/plan.md` | Procedure pass, IDs, evidence review, punctuation and links. Sections 4–6, 8, and 9 in part. | Distinguished requirements, measurements, and proposed targets. | Full manual procedure review and external target verification. | PARTIALLY REVIEWED |
| `docs/audit/documentation.md` | Official reference, terminology review, procedure review, and automated structural scan. | Added categories and machine-check limits. | Full dictionary and independent technical review. | PARTIALLY REVIEWED |

Use NOT REVIEWED before a review. Use PARTIALLY REVIEWED when some checks remain. Use CORRECTIONS NECESSARY when the reviewer records known unresolved errors. Use REVIEW COMPLETE only when the reviewer verifies all applicable rules and technical meaning.

Existing Markdown documents and unchanged code comments were source evidence in this audit. Their STE review status is NOT REVIEWED. Apply the policy to each when it changes. Record the path, review scope, failures, corrections, and remaining checks for that revision.
