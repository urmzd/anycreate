# Security Policy

## Supported Versions

| Version | Supported |
|---------|-----------|
| 0.x | Yes |
| < 0.x | No |

Pre-1.0 projects: only the latest minor is supported.

## Reporting a Vulnerability

**Do not open a public GitHub issue for security vulnerabilities.**

Report privately via one of:

1. [GitHub Security Advisories](https://github.com/urmzd/native-editor/security/advisories/new) (preferred)
2. Email **hello@urmzd.com**

Include:

- Description of the vulnerability
- Steps to reproduce
- Affected versions
- Potential impact

### Response timeline

- **Acknowledgment** within 48 hours
- **Initial assessment** within 1 week
- **Fix target** within 90 days of confirmation

## What counts

A film script, a pack and a media file can come from a stranger. These are vulnerabilities:

- A script or a pack that uses the network or starts a program.
- A pack that reads a file outside its own folder.
- A pack that runs a program when a person adds it.
- A media file or a script that runs code outside the editor.

A script that draws slowly, or uses much memory, is a bug. Report it as an issue.

### Recognition

Contributors who responsibly disclose vulnerabilities will be credited in the
release notes unless they prefer to remain anonymous.
