# Security Policy

`@arkwarden/hcl-parser` is a published library that reads Terraform files. Programs that use it may
run it in CI on code from pull requests. So a parser bug matters: input that makes it hang, crash or
use unbounded memory, a file it reads differently from Terraform (a finding at the wrong line, or a
block it misses), or a compromised release.

`parse` is synchronous and its limits bound the work, not the time. Run untrusted sources in a worker
with a deadline and its own memory limit, and treat a parse error as a failure, never as a clean file.

## Reporting a vulnerability

**Do not open a public issue for security vulnerabilities.**

Report privately via GitHub's [private vulnerability reporting](https://github.com/arkwarden-io/arkwarden-hcl-parser/security/advisories/new)
(Security → Report a vulnerability), or email <security@arkwarden.io>. Include the affected version, the
input that shows the problem and what you expected.

## What to expect

The organisation's [`SECURITY.md`](https://github.com/arkwarden-io/.github/blob/main/SECURITY.md)
sets out how reports are handled: acknowledgement, assessment, fix and disclosure timelines. It
governs this repository too.

## Safe harbour

If you make a good-faith effort to follow this policy while researching a vulnerability, we will not
pursue or support legal action against you, and we will work with you to understand and resolve the issue
quickly. Good faith means: only test against your own files and repositories, do not access, modify or
retain data that is not yours, give us reasonable time to fix before public disclosure, and stop as soon
as you have enough to write the report. If you are unsure whether something is in bounds, ask first at
<security@arkwarden.io>. Asking is always in bounds.

This is not a bug-bounty programme; we pay no monetary rewards. We do credit researchers in the advisory
unless you would rather we didn't.
