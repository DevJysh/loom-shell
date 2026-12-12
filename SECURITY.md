# Security Policy

## Supported Versions

Loom Shell is currently in pre-`1.0` development. Security fixes are applied directly to the `main` branch and included in the latest release.

## Scope

Security-sensitive areas of Loom Shell include:

- Session locking (`ext-session-lock-v1`) and PAM authentication
- Polkit authentication agent dialogs
- Sandboxed Luau plugin execution and capability boundaries
- Prebuilt release SHA-256 verification and atomic updates (`loom update`)
- Local IPC socket permissions

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities privately through **GitHub Security Advisories** on this repository (`Security` -> `Advisories` -> `Report a vulnerability`).

Include:

- A clear description of the vulnerability and potential impact
- Steps to reproduce or a minimal proof of concept
- Affected Loom Shell version, Niri version, and Linux distribution

We aim to acknowledge reports within 72 hours and coordinate a fix before public disclosure.
