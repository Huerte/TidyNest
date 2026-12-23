# Free up space

1. Click **Clean**, then **Junk files**. **More ways** has **Same file saved twice** and **Check one folder**.
2. Safe things are ticked. Open **Your own files** or **For programmers** to see and tick the rest.
3. Click **Clean**, read the question, and click **Clean** again.

On Windows, close your browser and other apps first. Apps that are open are skipped.

On a phone, files go to TidyNest's own bin instead of the Recycle Bin, and **App cache** clears other apps' cache by pressing the buttons in Settings for you. [More](android.md#app-cache)

## Safe

Ticked for you, and deleted for good. Apps make these again when they need them.

- **Temporary files** older than a week
- **Browser cache.** Your passwords, history and bookmarks stay. Some websites open a little slower the first time.
- **App cache** and **crash reports**

## Yours: look first

Never ticked for you. Files go to the **Recycle Bin**, so you can get them back. The space is free after you empty the Recycle Bin.

- **Big and forgotten:** bigger than 500 MB and not opened for 6 months, as far as Windows knows
- **Old setup files:** older than 2 months. The apps you installed stay.
- **Broken downloads** that never finished
- **Empty folders:** these are simply removed
- **Same file twice:** only when every byte is equal. The one saved last always stays, and you see which one. A copy can have been downloaded or copied later than the first, so the file that stays may be called `report (1).pdf`.

## For programmers

Never ticked for you, and deleted for good. Your tools can make these again, but that takes time and often internet.

- **Project leftovers:** `node_modules`, `target`, `build`, `.venv`, `__pycache__` and similar. TidyNest checks that the project can make them again, and leaves folders that are saved in git. **Built apps inside, such as an APK or an installer, are deleted too.** Copy those out first.
- **Tool downloads:** the caches of npm, pip, Yarn, Gradle, Cargo and NuGet

## What TidyNest does not clean

Windows itself, installed apps, settings, saved games, cookies and passwords. It also does not guess about folders left by apps you uninstalled, because a wrong guess could delete your settings.
