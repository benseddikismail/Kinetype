# Security

Please report vulnerabilities privately through **Security → Report a vulnerability** on the [repository page](https://github.com/benseddikismail/Kinetype/security), not in a public issue. Include the version, the steps to reproduce, and the impact. Only the latest release receives fixes.

## What to expect from Kinetype

- **Scene files are Python programs.** `kinetype render file.py` runs the file with your permissions, as `python file.py` would. Read scenes from people you do not know, and those written by an AI, before running them, or run them in a sandbox.
- **`kinetype preview`** serves on `127.0.0.1` only and rejects requests for other host names.
- **Media and fonts** you supply are parsed by the engine and by ffmpeg. Take care with files from untrusted sources.
- Kinetype makes no network requests of its own and collects no usage data.
