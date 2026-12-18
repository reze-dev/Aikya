#!/usr/bin/env python3
"""Automated ASD-STE100 Issue 9, defect-mapping, and security audit harness.

Checks governed Stage A + Stage B Markdown documents, terminology.toml,
compliance.md, Rust crate boundaries/docstrings, CLI help output, and
repository hygiene without mutating any repository or user files.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import tomllib
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent

ALLOWED_STATUSES = (
    "NOT REVIEWED",
    "PARTIALLY REVIEWED",
    "CORRECTIONS NECESSARY",
    "REVIEW COMPLETE",
)

CONTRACTIONS = (
    "don't",
    "can't",
    "won't",
    "isn't",
    "aren't",
    "doesn't",
    "didn't",
    "it's",
    "that's",
    "there's",
    "here's",
    "what's",
    "who's",
    "we're",
    "you're",
    "they're",
    "let's",
    "shouldn't",
    "couldn't",
    "wouldn't",
    "haven't",
    "hasn't",
    "hadn't",
    "wasn't",
    "weren't",
    "i'm",
    "we've",
    "you've",
    "they've",
    "you'll",
    "we'll",
)

BRITISH_WORDS = (
    "cancelled",
    "colour",
    "colours",
    "behaviour",
    "behaviours",
    "analyse",
    "analysed",
    "optimise",
    "optimised",
    "centralise",
    "centralised",
    "realise",
    "realised",
    "recognise",
    "recognised",
    "serialise",
    "serialised",
    "synchronise",
    "synchronised",
    "visualise",
    "visualised",
    "summarise",
    "summarised",
    "standardise",
    "standardised",
    "initialise",
    "initialised",
    "finalise",
    "finalised",
    "catalogue",
    "dialogue",
    "programme",
    "favour",
    "honour",
    "labour",
)

FORBIDDEN_CRATES = ("tokio", "async-std", "smol", "ratatui", "tui", "duckdb")

GOVERNED_DOC_GLOBS = (
    "docs/standards/writing-policy.md",
    "docs/standards/compliance.md",
    "docs/adr/0001-ownership-and-zero-daemon.md",
    "docs/adr/0005-minimal-footprint-and-lifecycle-engine.md",
    "docs/adr/0006-nix-flake-and-sync-coexistence.md",
    "docs/architecture/*.md",
    ".scratch/aikya-platform/spec.md",
    ".scratch/aikya-platform/issues/*.md",
    ".scratch/aikya-platform/verification-report.md",
    "nix/templates/*/README.md",
)

BASELINE_DOC_PATHS = (
    "README.md",
    "PROJECT.md",
    "WORKFLOWS.md",
    "ROLLBACK.md",
    "CHANGELOG.md",
    "GLOSSARY.md",
    "docs/contracts.md",
    "docs/adr/0002-non-symlink-sync.md",
    "docs/adr/0003-discovery-division-tv-fzf-zoxide.md",
    "docs/adr/0004-worktree-and-ssh-isolation.md",
)


def governed_doc_paths() -> list[Path]:
    seen: set[Path] = set()
    out: list[Path] = []
    for pattern in GOVERNED_DOC_GLOBS:
        for p in sorted(REPO_ROOT.glob(pattern)):
            if p.is_file() and p not in seen:
                seen.add(p)
                out.append(p)
    return out


def baseline_doc_paths() -> list[Path]:
    out: list[Path] = []
    for rel in BASELINE_DOC_PATHS:
        p = REPO_ROOT / rel
        if p.is_file():
            out.append(p)
    return out


def strip_inline_code_and_links(line: str) -> str:
    # Keep link label text while removing link URL target `(target)`.
    no_links = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", line)
    # Remove inline code spans for punctuation/spelling checks; separate copy kept for word counts.
    return re.sub(r"`[^`]*`", " CODE ", no_links)


def strip_links_keep_inline_code_words(line: str) -> str:
    # Writing policy: inline code identifiers inside a sentence count toward word limit.
    no_links = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", line)
    return no_links.replace("`", "")


def check_markdown_file(
    path: Path,
    avoid_terms: list[str],
    *,
    max_proc_words: int = 20,
    max_desc_words: int = 25,
) -> dict[str, Any]:
    rel = path.relative_to(REPO_ROOT).as_posix()
    lines = path.read_text(encoding="utf-8").splitlines()
    in_fence = False

    contractions_found: list[dict[str, Any]] = []
    semicolons_found: list[dict[str, Any]] = []
    british_found: list[dict[str, Any]] = []
    avoid_found: list[dict[str, Any]] = []
    broken_links: list[dict[str, Any]] = []
    overlength_sentences: list[dict[str, Any]] = []
    slash_alternatives: list[dict[str, Any]] = []
    passive_candidates: list[dict[str, Any]] = []
    trailing_condition_candidates: list[dict[str, Any]] = []

    link_re = re.compile(r"\[([^\]]+)\]\(([^)]+)\)")
    passive_re = re.compile(
        r"\b(?:is|are|was|were|be|been|being)\s+[a-z]{3,}(?:ed|en)\b", re.IGNORECASE
    )
    slash_alt_re = re.compile(r"(?:\b[A-Za-z]{2,}\s*/\s*[A-Za-z]{2,}\b)")
    meta_line_re = re.compile(r"^\*\*[A-Za-z0-9 _-]+:\*\*\s*")

    prose_buffer: list[tuple[int, bool, str]] = []

    def flush_prose_buffer() -> None:
        if not prose_buffer:
            return
        start_line = prose_buffer[0][0]
        is_proc = any(p for _, p, _ in prose_buffer)
        joined = " ".join(txt for _, _, txt in prose_buffer)
        joined = strip_links_keep_inline_code_words(joined)
        for sent in re.split(r"(?<=[.!?])\s+", joined):
            sent = sent.strip()
            if not sent:
                continue
            words = [w for w in re.split(r"\s+", sent) if re.search(r"[A-Za-z0-9]", w)]
            limit = max_proc_words if is_proc else max_desc_words
            if len(words) > limit:
                overlength_sentences.append(
                    {
                        "line": start_line,
                        "kind": "procedural" if is_proc else "descriptive",
                        "words": len(words),
                        "limit": limit,
                        "sentence": sent[:160],
                    }
                )
            if is_proc and re.search(r"\b(?:if|when|unless)\b", sent.lower()):
                # Check if condition appears after the first few words of the imperative step.
                idx_cond = min(
                    [
                        m.start()
                        for kw in ("if", "when", "unless")
                        if (m := re.search(rf"\b{kw}\b", sent.lower()))
                    ]
                )
                if idx_cond > 15:
                    trailing_condition_candidates.append(
                        {"line": start_line, "sentence": sent[:160]}
                    )
        prose_buffer.clear()

    for lineno, raw in enumerate(lines, start=1):
        stripped = raw.strip()
        if stripped.startswith("```"):
            flush_prose_buffer()
            in_fence = not in_fence
            continue
        if in_fence:
            continue

        # Relative Markdown link check (including table cells & headings).
        for m in link_re.finditer(raw):
            target = m.group(2).strip()
            if target.startswith(("http://", "https://", "mailto:", "#")):
                continue
            target_path_str = target.split("#", 1)[0]
            if not target_path_str:
                continue
            resolved = (path.parent / target_path_str).resolve()
            if not resolved.exists():
                broken_links.append({"line": lineno, "target": target})

        is_heading = stripped.startswith("#")
        is_hr = stripped in ("---", "***", "___")
        is_table_sep = bool(re.match(r"^\|[\s:|\-]+\|$", stripped))
        is_table_row = stripped.startswith("|") and stripped.endswith("|")
        is_blockquote = stripped.startswith(">")

        cleaned = strip_inline_code_and_links(raw)
        cleaned_no_entities = re.sub(r"&[A-Za-z0-9#]+;", "", cleaned)

        if ";" in cleaned_no_entities:
            semicolons_found.append({"line": lineno, "text": stripped[:140]})

        lower = cleaned.lower()
        for c in CONTRACTIONS:
            if re.search(rf"(?<![a-z0-9]){re.escape(c)}(?![a-z0-9])", lower):
                contractions_found.append({"line": lineno, "token": c, "text": stripped[:140]})

        for bw in BRITISH_WORDS:
            if re.search(rf"\b{re.escape(bw)}\b", lower):
                british_found.append({"line": lineno, "token": bw, "text": stripped[:140]})

        for avoid in avoid_terms:
            if re.search(rf"\b{re.escape(avoid.lower())}\b", lower):
                avoid_found.append({"line": lineno, "term": avoid, "text": stripped[:140]})

        # Detect word/word alternatives while ignoring file paths and C/C++.
        cleaned_no_paths = re.sub(r"\b(?:[A-Za-z0-9_.-]+/){2,}[A-Za-z0-9_.*-]*", " PATH ", cleaned)
        cleaned_no_paths = re.sub(
            r"\b[A-Za-z0-9_-]+\.(?:md|toml|json|jsonl|rs|py|sh|fish|conf|lua|yaml|yml|db|nix|txt)\b",
            " FILE ",
            cleaned_no_paths,
        )
        for sm in slash_alt_re.finditer(cleaned_no_paths):
            tok = sm.group(0)
            norm_tok = re.sub(r"\s+", "", tok)
            if norm_tok in ("C/C++", "http/https", "JSON/JSONL"):
                continue
            if re.search(r"(?:docs|crates|tmux|fish|nvim|television|sync\.d|registry|scripts|tests)/", cleaned_no_paths):
                # Check if this specific token is directly part of a repo path like docs/contracts.
                if tok.startswith(("docs/", "crates/", "tmux/", "fish/", "nvim/", "sync.", "tests/", "scripts/")):
                    continue
            slash_alternatives.append({"line": lineno, "token": tok, "text": stripped[:140]})

        for pm in passive_re.finditer(cleaned):
            passive_candidates.append(
                {"line": lineno, "phrase": pm.group(0), "text": stripped[:140]}
            )

        if not stripped or is_heading or is_hr or is_table_sep or is_table_row or is_blockquote:
            flush_prose_buffer()
            continue

        if meta_line_re.match(stripped):
            flush_prose_buffer()
            continue

        proc_match = re.match(r"^\d+\.\s+(.*)$", stripped)
        bullet_match = re.match(r"^[-*]\s+(?:\[[ xX]\]\s+)?(.*)$", stripped)
        if proc_match:
            flush_prose_buffer()
            prose_buffer.append((lineno, True, proc_match.group(1)))
        elif bullet_match:
            flush_prose_buffer()
            prose_buffer.append((lineno, False, bullet_match.group(1)))
        else:
            prose_buffer.append((lineno, False, stripped))

    flush_prose_buffer()

    return {
        "file": rel,
        "contractions": contractions_found,
        "semicolons": semicolons_found,
        "british": british_found,
        "avoid_terms": avoid_found,
        "broken_links": broken_links,
        "overlength_sentences": overlength_sentences,
        "slash_alternatives": slash_alternatives,
        "passive_candidates": passive_candidates,
        "trailing_condition_candidates": trailing_condition_candidates,
    }


def check_terminology_and_compliance() -> dict[str, Any]:
    term_path = REPO_ROOT / "docs" / "standards" / "terminology.toml"
    comp_path = REPO_ROOT / "docs" / "standards" / "compliance.md"
    term_data = tomllib.loads(term_path.read_text(encoding="utf-8"))

    avoid_terms: list[str] = []
    for rule in term_data.get("avoid_rules", []):
        if "disallowed" in rule:
            avoid_terms.append(str(rule["disallowed"]))

    all_terms: list[str] = []
    for section in ("glossary_terms", "domain_terms", "technical_nouns", "technical_verbs"):
        for item in term_data.get(section, []):
            all_terms.append(str(item["term"]).lower())
    dup_terms = sorted({t for t in all_terms if all_terms.count(t) > 1})

    comp_text = comp_path.read_text(encoding="utf-8")
    dict_verified = bool(term_data.get("metadata", {}).get("dictionary_verified", False))
    invalid_status_rows: list[str] = []
    false_complete_rows: list[str] = []

    for lineno, line in enumerate(comp_text.splitlines(), start=1):
        s = line.strip()
        if not s.startswith("|") or s.startswith("|---"):
            continue
        cells = [c.strip() for c in s.strip("|").split("|")]
        if not cells or cells[0] in ("Document", "Document or Group", "Component or Document"):
            continue
        status_cell = cells[-1]
        if status_cell not in ALLOWED_STATUSES:
            invalid_status_rows.append(f"line {lineno}: invalid status `{status_cell}`")
        if status_cell == "REVIEW COMPLETE" and not dict_verified:
            false_complete_rows.append(f"line {lineno}: REVIEW COMPLETE while dictionary_verified=false")

    return {
        "dictionary_verified": dict_verified,
        "writing_rules": term_data.get("writing_rules", {}),
        "duplicate_terms": dup_terms,
        "avoid_terms": avoid_terms,
        "invalid_status_rows": invalid_status_rows,
        "false_complete_rows": false_complete_rows,
    }


def check_defect_and_req_coverage() -> dict[str, Any]:
    spec_path = REPO_ROOT / ".scratch" / "aikya-platform" / "spec.md"
    issues_dir = REPO_ROOT / ".scratch" / "aikya-platform" / "issues"
    corpus = spec_path.read_text(encoding="utf-8")
    for p in sorted(issues_dir.glob("*.md")):
        corpus += "\n" + p.read_text(encoding="utf-8")

    expected_defects = [f"D-{i:02d}" for i in range(1, 18)]
    expected_reqs = [f"REQ-{i:02d}" for i in range(1, 16)]
    missing_defects = [d for d in expected_defects if d not in corpus]
    missing_reqs = [r for r in expected_reqs if r not in corpus]

    report_path = REPO_ROOT / ".scratch" / "aikya-platform" / "verification-report.md"
    report_missing_defects: list[str] = []
    report_missing_reqs: list[str] = []
    if report_path.is_file():
        rep_txt = report_path.read_text(encoding="utf-8")
        report_missing_defects = [d for d in expected_defects if d not in rep_txt]
        report_missing_reqs = [r for r in expected_reqs if r not in rep_txt]

    return {
        "spec_missing_defects": missing_defects,
        "spec_missing_reqs": missing_reqs,
        "report_exists": report_path.is_file(),
        "report_missing_defects": report_missing_defects,
        "report_missing_reqs": report_missing_reqs,
    }


def check_cli_help_ste() -> dict[str, Any]:
    aikya_bin = REPO_ROOT / "target" / "debug" / "aikya"
    if not aikya_bin.is_file():
        return {"checked": False, "reason": "target/debug/aikya binary not built", "issues": []}

    issues: list[dict[str, Any]] = []
    visited: set[tuple[str, ...]] = set()
    queue: list[tuple[str, ...]] = [()]

    while queue:
        prefix = queue.pop(0)
        if prefix in visited:
            continue
        visited.add(prefix)
        proc = subprocess.run(
            [str(aikya_bin), *prefix, "--help"],
            capture_output=True,
            text=True,
            timeout=5,
        )
        if proc.returncode != 0:
            issues.append({"command": " ".join(("aikya", *prefix)), "error": proc.stderr.strip()})
            continue
        help_txt = proc.stdout
        lower = help_txt.lower()
        if ";" in help_txt:
            issues.append({"command": " ".join(("aikya", *prefix)), "issue": "semicolon in help"})
        for c in CONTRACTIONS:
            if re.search(rf"(?<![a-z0-9]){re.escape(c)}(?![a-z0-9])", lower):
                issues.append({"command": " ".join(("aikya", *prefix)), "issue": f"contraction `{c}`"})
        for bw in BRITISH_WORDS:
            if re.search(rf"\b{re.escape(bw)}\b", lower):
                issues.append({"command": " ".join(("aikya", *prefix)), "issue": f"British spelling `{bw}`"})

        in_commands = False
        for line in help_txt.splitlines():
            if line.strip() == "Commands:":
                in_commands = True
                continue
            if in_commands:
                if not line.strip():
                    in_commands = False
                    continue
                m = re.match(r"^\s{2}([a-z0-9-]+)\s{2,}(.+)$", line)
                if m:
                    sub, desc = m.group(1), m.group(2).strip()
                    if sub != "help":
                        queue.append((*prefix, sub))
                    words = [w for w in desc.split() if re.search(r"[A-Za-z0-9]", w)]
                    if len(words) > 20:
                        issues.append(
                            {
                                "command": " ".join(("aikya", *prefix, sub)),
                                "issue": f"help description {len(words)}w > 20w: {desc}",
                            }
                        )

    return {"checked": True, "commands_checked": len(visited), "issues": issues}


def check_rust_docstrings_ste() -> dict[str, Any]:
    candidates: list[dict[str, Any]] = []
    for rs in sorted((REPO_ROOT / "crates").glob("*/src/**/*.rs")):
        rel = rs.relative_to(REPO_ROOT).as_posix()
        for lineno, line in enumerate(rs.read_text(encoding="utf-8").splitlines(), start=1):
            stripped = line.strip()
            if not (stripped.startswith("///") or stripped.startswith("//!")):
                continue
            doc_txt = re.sub(r"^//[/!]\s?", "", stripped)
            if not doc_txt or doc_txt.startswith("```"):
                continue
            cleaned = strip_inline_code_and_links(doc_txt)
            lower = cleaned.lower()
            if ";" in cleaned:
                candidates.append({"file": rel, "line": lineno, "issue": "semicolon", "text": doc_txt})
            for c in CONTRACTIONS:
                if re.search(rf"(?<![a-z0-9]){re.escape(c)}(?![a-z0-9])", lower):
                    candidates.append({"file": rel, "line": lineno, "issue": f"contraction `{c}`", "text": doc_txt})
            for bw in BRITISH_WORDS:
                if re.search(rf"\b{re.escape(bw)}\b", lower):
                    candidates.append({"file": rel, "line": lineno, "issue": f"British `{bw}`", "text": doc_txt})
    return {"docstring_candidates": candidates}


def check_security_and_hygiene() -> dict[str, Any]:
    shell_c_hits: list[str] = []
    destructive_git_hits: list[str] = []
    auto_exec_hits: list[str] = []
    domain_io_hits: list[str] = []
    project_exec_hits: list[str] = []

    for rs in sorted((REPO_ROOT / "crates").glob("*/src/**/*.rs")):
        rel = rs.relative_to(REPO_ROOT).as_posix()
        txt = rs.read_text(encoding="utf-8")
        pending_cfg_test = False
        cfg_test_depth = 0
        in_untrusted_list = False
        for lineno, line in enumerate(txt.splitlines(), start=1):
            stripped = line.strip()
            if stripped.startswith("#[cfg(test)]"):
                pending_cfg_test = True
                continue
            if pending_cfg_test:
                cfg_test_depth += line.count("{") - line.count("}")
                if cfg_test_depth > 0:
                    pending_cfg_test = False
                continue
            if cfg_test_depth > 0:
                cfg_test_depth += line.count("{") - line.count("}")
                if cfg_test_depth <= 0:
                    cfg_test_depth = 0
                continue

            if "const UNTRUSTED_FILE_CANDIDATES" in stripped:
                in_untrusted_list = True
            if in_untrusted_list and stripped == "];":
                in_untrusted_list = False
                continue
            if stripped.startswith("//"):
                continue
            if (
                re.search(r'"(?:sh|bash|zsh)"\s*,\s*"-c"', line)
                or 'Command::new("sh")' in line
                or 'Command::new("bash")' in line
            ):
                shell_c_hits.append(f"{rel}:{lineno}: {stripped}")
            if re.search(r"reset.*--hard|push.*--force|clean.*-f", line):
                destructive_git_hits.append(f"{rel}:{lineno}: {stripped}")
            if not in_untrusted_list and (".envrc" in line or "activate.fish" in line):
                auto_exec_hits.append(f"{rel}:{lineno}: {stripped}")
            if rel == "crates/aikya-adapters/src/project.rs" and (
                "Command::new" in line or "runner.run(" in line
            ):
                project_exec_hits.append(f"{rel}:{lineno}: {stripped}")
            if rel.startswith("crates/aikya-domain/src/"):
                for forbidden_io in ("std::fs", "std::process", "std::net", "rusqlite", "tokio", "ratatui"):
                    if forbidden_io in line:
                        domain_io_hits.append(f"{rel}:{lineno}: {forbidden_io}")

    cable_shell_interp_hits: list[str] = []
    for toml_path in sorted((REPO_ROOT / "television" / "cable").glob("*.toml")):
        rel = toml_path.relative_to(REPO_ROOT).as_posix()
        raw = toml_path.read_text(encoding="utf-8")
        if re.search(r'(?:sh|bash)\s+-c\s+"[^"]*\{', raw):
            cable_shell_interp_hits.append(f"{rel}: interpolated {{...}} inside double-quoted sh -c")
        if toml_path.name in (
            "files.toml",
            "dirs.toml",
            "code.toml",
            "git-status.toml",
            "zoxide.toml",
            "git-repos.toml",
        ) and re.search(r"\b(?:sh|bash)\s+-c\b", raw):
            cable_shell_interp_hits.append(f"{rel}: unexpected sh -c wrapper in D-02/D-03/D-04 cable")

    script_eval_hits: list[str] = []
    for script in sorted((REPO_ROOT / "tmux" / "scripts").iterdir()):
        if not script.is_file():
            continue
        rel = script.relative_to(REPO_ROOT).as_posix()
        for lineno, line in enumerate(script.read_text(encoding="utf-8").splitlines(), start=1):
            stripped = line.strip()
            if stripped.startswith("#"):
                continue
            if re.search(r"(?:^|[;&|]\s*)eval\b", stripped):
                script_eval_hits.append(f"{rel}:{lineno}: {stripped}")

    hardcoded_home_hits: list[str] = []
    for pattern in (
        "flake.nix",
        "nix/**/*.nix",
        "crates/*/src/**/*.rs",
        "tmux/scripts/*",
        "fish/**/*.fish",
        "scripts/*",
    ):
        for p in sorted(REPO_ROOT.glob(pattern)):
            if not p.is_file():
                continue
            rel = p.relative_to(REPO_ROOT).as_posix()
            for lineno, line in enumerate(p.read_text(encoding="utf-8").splitlines(), start=1):
                if re.search(r"/(?:home|Users)/[A-Za-z0-9._-]+", line):
                    hardcoded_home_hits.append(f"{rel}:{lineno}: {line.strip()[:120]}")

    ai_launch_diff = subprocess.run(
        ["git", "-C", str(REPO_ROOT), "diff", "--name-only", "9aaf43e", "--", "tmux/scripts/ai-launch"],
        capture_output=True,
        text=True,
    )
    ai_launch_unchanged = ai_launch_diff.returncode == 0 and not ai_launch_diff.stdout.strip()

    cargo_toml = (REPO_ROOT / "Cargo.toml").read_text(encoding="utf-8")
    cargo_lock = (REPO_ROOT / "Cargo.lock").read_text(encoding="utf-8")
    forbidden_deps_found: list[str] = []
    for pkg in FORBIDDEN_CRATES:
        if re.search(rf'^name\s*=\s*"{re.escape(pkg)}"', cargo_lock, re.MULTILINE):
            forbidden_deps_found.append(f"Cargo.lock:{pkg}")
        if re.search(rf"^{re.escape(pkg)}\s*=", cargo_toml, re.MULTILINE):
            forbidden_deps_found.append(f"Cargo.toml:{pkg}")

    tracked_junk = subprocess.run(
        ["git", "-C", str(REPO_ROOT), "ls-files", "*__pycache__*", "*.pyc", "*.aikya.db"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.splitlines()

    return {
        "rust_shell_c_hits": shell_c_hits,
        "rust_destructive_git_hits": destructive_git_hits,
        "rust_auto_exec_hits": auto_exec_hits,
        "project_exec_hits": project_exec_hits,
        "domain_io_hits": domain_io_hits,
        "cable_shell_interp_hits": cable_shell_interp_hits,
        "script_eval_hits": script_eval_hits,
        "hardcoded_home_hits": hardcoded_home_hits,
        "ai_launch_unchanged_from_9aaf43e": ai_launch_unchanged,
        "forbidden_deps_found": forbidden_deps_found,
        "tracked_junk_files": tracked_junk,
    }


def run_full_audit() -> dict[str, Any]:
    term_comp = check_terminology_and_compliance()
    rules = term_comp["writing_rules"]
    max_proc = int(rules.get("max_procedural_words", 20))
    max_desc = int(rules.get("max_descriptive_words", 25))
    avoid_terms = term_comp["avoid_terms"]

    doc_reports = [
        check_markdown_file(
            p,
            avoid_terms,
            max_proc_words=max_proc,
            max_desc_words=max_desc,
        )
        for p in governed_doc_paths()
    ]
    baseline_reports = [
        check_markdown_file(
            p,
            avoid_terms,
            max_proc_words=max_proc,
            max_desc_words=max_desc,
        )
        for p in baseline_doc_paths()
    ]

    return {
        "terminology_and_compliance": term_comp,
        "docs": doc_reports,
        "baseline_docs": baseline_reports,
        "coverage": check_defect_and_req_coverage(),
        "cli_help": check_cli_help_ste(),
        "rust_docstrings": check_rust_docstrings_ste(),
        "security_and_hygiene": check_security_and_hygiene(),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Run AIKYA ASD-STE100 and security audit.")
    parser.add_argument("--json", type=Path, default=None, help="Optional JSON output path.")
    args = parser.parse_args()

    report = run_full_audit()
    if args.json is not None:
        args.json.parent.mkdir(parents=True, exist_ok=True)
        args.json.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")

    print("=== ASD-STE100 Issue 9 & Security Audit Summary ===")
    tc = report["terminology_and_compliance"]
    print(
        f"terminology.toml: dictionary_verified={tc['dictionary_verified']}, "
        f"duplicate_terms={len(tc['duplicate_terms'])}, "
        f"invalid_compliance_rows={len(tc['invalid_status_rows'])}, "
        f"false_complete_rows={len(tc['false_complete_rows'])}"
    )

    print("Governed Stage A + Stage B docs:")
    for doc in report["docs"]:
        hard_errs = (
            len(doc["contractions"])
            + len(doc["semicolons"])
            + len(doc["british"])
            + len(doc["avoid_terms"])
            + len(doc["broken_links"])
            + len(doc["overlength_sentences"])
        )
        print(
            f"  {doc['file']}: hard_issues={hard_errs} "
            f"(contr={len(doc['contractions'])}, semi={len(doc['semicolons'])}, "
            f"brit={len(doc['british'])}, avoid={len(doc['avoid_terms'])}, "
            f"links={len(doc['broken_links'])}, len={len(doc['overlength_sentences'])}, "
            f"slash={len(doc['slash_alternatives'])}, passive_cand={len(doc['passive_candidates'])}, "
            f"trail_cond={len(doc['trailing_condition_candidates'])})"
        )
        for item in doc["overlength_sentences"]:
            print(f"    [overlength L{item['line']} {item['kind']} {item['words']}w/{item['limit']}w] {item['sentence']}")
        for item in doc["slash_alternatives"]:
            print(f"    [slash L{item['line']} {item['token']}] {item['text']}")
        for item in doc["trailing_condition_candidates"]:
            print(f"    [trailing-cond L{item['line']}] {item['sentence']}")

    print("Pre-policy baseline docs (NOT REVIEWED):")
    for doc in report["baseline_docs"]:
        total = (
            len(doc["contractions"])
            + len(doc["semicolons"])
            + len(doc["british"])
            + len(doc["avoid_terms"])
            + len(doc["broken_links"])
            + len(doc["overlength_sentences"])
        )
        print(f"  {doc['file']}: candidate_findings={total}")

    cov = report["coverage"]
    print(f"coverage: {cov}")
    print(f"cli_help: {report['cli_help']}")
    print(f"rust_docstrings: {report['rust_docstrings']}")
    print(f"security_and_hygiene: {report['security_and_hygiene']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
