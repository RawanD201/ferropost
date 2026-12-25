<!-- Send pull requests to main. Every change needs an open issue: open one first if there is none. -->

### Issue

<!-- Write the number after the #. "Fixes" closes the issue; write "Part of" when work is left. -->
Fixes #

### Purpose

<!-- What changes and why. -->

### How it was tested

<!-- For mail sending and DKIM or SPF changes: also with a real message. -->

- [ ] Rust: `cd core-rs && cargo fmt --check && cargo clippy --all-targets && cargo test`
- [ ] Console: `cd core/frontend && pnpm lint && pnpm typecheck && pnpm test`
- [ ] After changing API routes or their fields: `python3 core-rs/api-docs.py`

### Notes

<!-- Screenshots, or what somebody updating a server has to know. -->
