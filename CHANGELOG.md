# Changelog

Notable changes to TidyNest. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

## [1.1.0] - 2026-12-23

### Added
- **Files**: browse by kind or folder, rename, move, delete to the bin, share (phone), and look as a list, a compact list or a grid with small pictures

### Changed
- A simpler Home, and three tabs: Home, Files and Clean. Details stay folded until you tap them
- Find became part of Files; its kind, folder and date filters and the round arrow are gone
- Popups are shorter and scroll

### Fixed
- On some phones the screen stayed blank after coming back from Settings
- After the cache helper is switched on, clearing carries on by itself

## [1.0.0] - 2026-12-22

First release. TidyNest follows [Semantic Versioning](https://semver.org).

### Added
- **Home**: a dashboard with a map of what fills the PC (tap a part to see its biggest files), how much you freed, and what you did lately
- **Tidy**: sort a messy folder by what things are, with a check first and an undo after
- **Find**: search file names as you type, by kind, folder and date. Small typing mistakes are fine
- **Clean**: temporary files, browser and app caches, crash reports, old setup files, unfinished downloads, big forgotten files, empty folders, and leftovers of coding projects, for the whole PC or one folder
- **Same file twice**: finds copies that are equal in every byte and always keeps the newest one
- **Zip and unzip**: make zips that Windows opens by itself, using all processor cores; unzip zip, 7z, rar and tar files into a new folder. Originals are removed only after the zip has been read back, and only to the Recycle Bin
- **Old things**: suggests folders, projects and documents not touched for months that are worth zipping
- **Shrink**: compresses a folder with the compression built into Windows, so every file still opens as before; can be undone
- Drop a folder on the window to tidy it, or to clean it while on the Clean page
- **Android app** (7 and newer) with find, tidy, clean, copies, zip and unzip, and its own bin with restore
- Stays responsive on slow PCs: one search at a time, reports never block it, and the list of files is refreshed quietly
- Says what it is doing whenever something takes a moment, so it never looks frozen
- Three text sizes, and light or dark colours
- Links to the project on GitHub and to support it
- A short menu: Home, Tidy, Find and Clean. Zip opens from Home. On a phone, settings are in a menu at the top of Home
- On Android 8 and newer, see how big each app's cache is, and clear them: an accessibility service you switch on presses "Clear cache" in Settings
- Each page keeps your place when you switch away, and Back on a phone goes one step at a time
- Long lists show the first three, with a button for the rest
- The Windows installer shows the license
- `TidyNest-Setup.exe`, `TidyNest-Portable.exe` and `TidyNest.apk` are attached to every release
