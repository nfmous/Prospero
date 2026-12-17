# Repository instructions

- Never create a Git commit or push to a remote without the user's explicit consent for that action.
- Track program source and required project assets. Keep generated executables out of Git history; attach the flat executable to a release only with the user's explicit consent to publish it.
- Before requesting consent, show the proposed changes and any relevant verification results.
- Use the local `dev/Prospero.exe` build to test application changes before proposing a commit or push. Run `pwsh -File .\tools\build_dev.ps1 -Check` for the code checks, then smoke-test changed behavior in the dev app.
- Development trade traces are stored under ignored `dev/data/`. Do not include these user activity logs in commits or releases.
- Never document in-development or private features, their history, or internal tooling in public changelogs or release notes. Describe only changes available in the public release.
- Repository setup, local edits, inspection, and tests do not require consent.
