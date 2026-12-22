# Security

## Supported versions

I only fix the latest release.

## What to know

- On Android, TidyNest asks for access to all files, because finding, tidying and cleaning need it. It still sends nothing anywhere.
- The GitHub and coffee buttons open your browser, only when you press them. The app itself can open no other address.
- On Android, clearing other apps' cache uses an accessibility service. It is off until you switch it on, is limited by Android to the Settings app, and presses only the storage row and **Clear cache**. It reads the sizes through usage access, which you allow separately, and it sees the list of installed apps to do that.
- TidyNest works without administrator rights and does not send anything over the internet. The installer may download Microsoft WebView2 if Windows does not have it.
- The list of file names (for search), the undo records and the dashboard numbers stay on your PC, in `%LOCALAPPDATA%\io.github.huerte.tidynest` and `%APPDATA%\io.github.huerte.tidynest`. They are not encrypted.
- The files are not code-signed. Download them only from the [releases page](https://github.com/Huerte/TidyNest/releases), and compare them with `SHA256SUMS.txt` if you want to be sure.

## Reporting a problem

Please do not open a public issue for a security problem, or for a way TidyNest could lose someone's files. Use "Report a vulnerability" in the Security tab of the GitHub repository. If that is not available, message me, [@Huerte](https://github.com/Huerte), on GitHub.

Include what you found, how to reproduce it, and the version. I will try to answer within a week.
