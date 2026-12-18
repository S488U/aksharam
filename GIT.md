---
trigger: model_decision
description: Rules for staging changes, splitting atomic commits, and formatting Git commit messages. Apply whenever staging, committing, or writing commit messages.
---

# Git Commit Rules

## Atomicity & Staging
- Make atomic commits: one logical feature, fix, refactor, or doc change per commit.
- Never bundle unrelated changes into one commit; stage files selectively instead of running `git add -A` across unrelated work.
- Base each commit message strictly on staged changes (`git diff --cached`).
- Verify the build/tests pass before committing.
- Never amend pushed commits or force-push unless explicitly asked.

## Message Format
- Use Conventional Commits: `<type>(optional-scope): <summary>`
- Allowed types: `feat`, `fix`, `refactor`, `docs`, `style`, `test`, `chore`, `build`, `ci`, `perf`
- Omit the scope for repo-wide changes; keep scope names consistent across the repo.
- Mark breaking changes with `!` (e.g., `feat(api)!: ...`) and document migration details in a `BREAKING CHANGE:` footer.
- Summary: under 72 characters (aim for 50), lowercase, imperative mood ("add", "fix", not "added", "fixes"), no trailing period.
- No emojis or filler words ("properly", "cleanly", "various").
- Add a single blank line followed by a concise bulleted body ONLY when the *why* or non-obvious impact needs explanation.

## Example
fix(auth): refresh access token before expiry

- proactively renew tokens 60s before expiration
- prevents 401 failures during long-running API requests
