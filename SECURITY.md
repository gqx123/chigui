# Security Policy

## Supported versions

Chigui `1.0.x` is the current supported release line.

## Reporting a vulnerability

Please **do not** open a public issue for security-sensitive reports. Use GitHub's private vulnerability reporting on this repository (Security → Report a vulnerability) or contact the maintainer through their GitHub profile. Include:

- affected version and operating system,
- a minimal reproducing script or command,
- the impact you believe the issue has.

We will acknowledge reports as soon as possible and coordinate a fix and disclosure.

## Scope

Chigui processes local drawing scripts and 3D model files. Relevant security areas include:

- arbitrary file reads/writes through CLI paths or the MCP server (`chigui mcp --root` is the recommended sandbox for agent use),
- command execution when invoking an external `sculta` binary,
- denial of service through malformed scripts or oversized geometry (see built-in limits).

Scripts and models from untrusted sources should be run in a restricted directory; do not expose `chigui mcp` without `--root` to untrusted clients.