<!-- Send pull requests to main. For a larger change, open an issue first. -->

### Purpose

<!-- What changes and why. "Fixes #123" closes the issue. -->

### How it was tested

<!-- For mail sending and DKIM or SPF changes: also with a real message. -->

- [ ] Rust: `cd core-rs && cargo fmt --check && cargo clippy --all-targets && cargo test`
- [ ] Console: `cd core/frontend && pnpm lint && pnpm typecheck && pnpm test`
- [ ] After changing API routes or their fields: `python3 core-rs/api-docs.py`

### Notes

<!-- Screenshots, or what somebody updating a server has to know. -->
